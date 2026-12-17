use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct LibraryStatus {
    configured: bool,
    authenticated: bool,
    library_count: Option<usize>,
    message: &'static str,
}

pub async fn status() -> Json<LibraryStatus> {
    let (Ok(base), Ok(token)) = (
        std::env::var("REQUEST_ABS_URL"),
        std::env::var("REQUEST_ABS_TOKEN"),
    ) else {
        return result(false, false, None, "Audiobookshelf URL and token required");
    };
    if token.trim().is_empty() {
        return result(false, false, None, "Audiobookshelf token required");
    }
    let Ok(url) = reqwest::Url::parse(&format!("{}/api/libraries", base.trim_end_matches('/')))
    else {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return result(true, false, None, "Unable to initialize client");
    };
    let Ok(response) = client.get(url).bearer_auth(token).send().await else {
        return result(true, false, None, "Audiobookshelf unreachable");
    };
    if !response.status().is_success() {
        return result(true, false, None, "Audiobookshelf rejected library request");
    }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return result(true, false, None, "Unexpected Audiobookshelf response");
    };
    match body.get("libraries").and_then(|v| v.as_array()) {
        Some(libraries) => result(true, true, Some(libraries.len()), "Library access verified"),
        None => result(true, false, None, "Unexpected Audiobookshelf response"),
    }
}

fn result(
    configured: bool,
    authenticated: bool,
    library_count: Option<usize>,
    message: &'static str,
) -> Json<LibraryStatus> {
    Json(LibraryStatus {
        configured,
        authenticated,
        library_count,
        message,
    })
}

#[derive(serde::Deserialize)]
pub struct MatchQuery {
    title: String,
    author: String,
}
#[derive(Serialize)]
pub struct MatchResult {
    title: String,
    author: String,
    item_id: String,
    url: String,
}

pub(crate) fn identity(title: &str, author: &str) -> String {
    format!("{}\0{}", normalize(title), initials(&normalize(author)))
}
fn normalize(s: &str) -> String {
    let lower = s.to_lowercase();
    let text = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    // Keep titles made only of symbols distinct.
    if text.is_empty() {
        lower.trim().to_owned()
    } else {
        text
    }
}
// "J.R.R. Tolkien", "J. R. R. Tolkien" and "JRR Tolkien" are one author.
fn initials(name: &str) -> String {
    let mut out = String::new();
    let mut single = false;
    for word in name.split(' ') {
        let initial = word.chars().count() == 1;
        if !out.is_empty() && !(single && initial) {
            out.push(' ');
        }
        out.push_str(word);
        single = initial;
    }
    out
}

pub(crate) fn audio_metadata(item: &serde_json::Value) -> Option<(&str, String)> {
    let media = &item["media"];
    if item["isMissing"] == true
        || item["isInvalid"] == true
        || (media["numAudioFiles"].as_u64().unwrap_or(0) == 0
            && media["audioFiles"].as_array().is_none_or(Vec::is_empty)
            && media["duration"].as_f64().unwrap_or(0.0) <= 0.0)
    {
        return None;
    }
    let meta = &media["metadata"];
    let author = meta["authorName"]
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            meta["authors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        });
    if author.is_empty() {
        return None;
    }
    Some((meta["title"].as_str()?, author))
}
pub async fn matches(
    axum::extract::Query(q): axum::extract::Query<MatchQuery>,
) -> Result<Json<Vec<MatchResult>>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    if q.title.trim().is_empty()
        || q.author.trim().is_empty()
        || q.title.len() > 500
        || q.author.len() > 500
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let base = std::env::var("REQUEST_ABS_URL").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let token = std::env::var("REQUEST_ABS_TOKEN").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let base = reqwest::Url::parse(&format!("{}/", base.trim_end_matches('/')))
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if !matches!(base.scheme(), "http" | "https")
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
        || token.trim().is_empty()
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let url = base
        .join("api/libraries")
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let response: serde_json::Value = client
        .get(url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
        .error_for_status()
        .map_err(|_| StatusCode::BAD_GATEWAY)?
        .json()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let libraries = response
        .get("libraries")
        .and_then(|v| v.as_array())
        .ok_or(StatusCode::BAD_GATEWAY)?;
    let mut found = Vec::new();
    for library in libraries
        .iter()
        .filter(|v| v.get("mediaType").and_then(|v| v.as_str()) == Some("book"))
        .take(10)
    {
        let Some(id) = library.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let mut url = base
            .join("api/libraries/")
            .map_err(|_| StatusCode::BAD_GATEWAY)?;
        url.path_segments_mut()
            .map_err(|_| StatusCode::BAD_GATEWAY)?
            .pop_if_empty()
            .push(id)
            .push("search");
        let data: serde_json::Value = client
            .get(url)
            .query(&[("q", q.title.as_str()), ("limit", "25")])
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|_| StatusCode::BAD_GATEWAY)?
            .error_for_status()
            .map_err(|_| StatusCode::BAD_GATEWAY)?
            .json()
            .await
            .map_err(|_| StatusCode::BAD_GATEWAY)?;
        let books = data
            .get("book")
            .and_then(|v| v.as_array())
            .ok_or(StatusCode::BAD_GATEWAY)?;
        for book in books {
            let item = &book["libraryItem"];
            let Some((title, author)) = audio_metadata(item) else {
                continue;
            };
            let Some(item_id) = item["id"].as_str() else {
                continue;
            };
            if identity(title, &author) == identity(&q.title, &q.author) {
                let mut link = base.clone();
                link.path_segments_mut()
                    .map_err(|_| StatusCode::BAD_GATEWAY)?
                    .pop_if_empty()
                    .push("item")
                    .push(item_id);
                found.push(MatchResult {
                    title: title.into(),
                    author,
                    item_id: item_id.into(),
                    url: link.to_string(),
                });
            }
        }
    }
    Ok(Json(found))
}

#[cfg(test)]
mod match_tests {
    #[test]
    fn normalizes_case_and_whitespace() {
        assert_eq!(super::normalize("  Stephen   KING "), "stephen king");
    }
    #[test]
    fn matches_author_punctuation_without_merging_people() {
        let id = |a: &str| super::identity("The Hobbit", a);
        for same in [
            "J. R. R. Tolkien",
            "J R R Tolkien",
            "JRR Tolkien",
            "j.r.r. tolkien",
        ] {
            assert_eq!(id("J.R.R. Tolkien"), id(same), "{same}");
        }
        for other in [
            "Christopher Tolkien",
            "J. Tolkien",
            "J.R.R. Tolkien, Alan Lee",
        ] {
            assert_ne!(id("J.R.R. Tolkien"), id(other), "{other}");
        }
        let title = |t: &str| super::identity(t, "A B");
        assert_eq!(title("Alice’s Adventures"), title("Alice's Adventures"));
        assert_ne!(title("It"), title("It Ends With Us"));
        assert_ne!(title("???"), title("!!!"));
    }
}

#[test]
fn requires_playable_audio() {
    let mut item = serde_json::json!({"media":{"metadata":{"title":"It","authors":[{"name":"Stephen King"}]},"numAudioFiles":0}});
    assert!(audio_metadata(&item).is_none());
    item["media"]["numAudioFiles"] = 1.into();
    assert_eq!(audio_metadata(&item), Some(("It", "Stephen King".into())));
    item["isMissing"] = true.into();
    assert!(audio_metadata(&item).is_none());
}
