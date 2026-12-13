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
    let (Ok(base), Ok(token)) = (std::env::var("REQUEST_ABS_URL"), std::env::var("REQUEST_ABS_TOKEN")) else {
        return result(false, false, None, "Audiobookshelf URL and token required");
    };
    if token.trim().is_empty() { return result(false, false, None, "Audiobookshelf token required"); }
    let Ok(url) = reqwest::Url::parse(&format!("{}/api/libraries", base.trim_end_matches('/'))) else {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    };
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    }
    let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build() else {
        return result(true, false, None, "Unable to initialize client");
    };
    let Ok(response) = client.get(url).bearer_auth(token).send().await else {
        return result(true, false, None, "Audiobookshelf unreachable");
    };
    if !response.status().is_success() { return result(true, false, None, "Audiobookshelf rejected library request"); }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return result(true, false, None, "Unexpected Audiobookshelf response");
    };
    match body.get("libraries").and_then(|v| v.as_array()) {
        Some(libraries) => result(true, true, Some(libraries.len()), "Library access verified"),
        None => result(true, false, None, "Unexpected Audiobookshelf response"),
    }
}

fn result(configured: bool, authenticated: bool, library_count: Option<usize>, message: &'static str) -> Json<LibraryStatus> {
    Json(LibraryStatus { configured, authenticated, library_count, message })
}

#[derive(serde::Deserialize)]
pub struct MatchQuery { title: String, author: String }
#[derive(Serialize)]
pub struct MatchResult { title: String, author: String, item_id: String, url: String }

fn normalize(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub async fn matches(axum::extract::Query(q): axum::extract::Query<MatchQuery>) -> Result<Json<Vec<MatchResult>>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    if q.title.trim().is_empty() || q.author.trim().is_empty() || q.title.len()>500 || q.author.len()>500 { return Err(StatusCode::BAD_REQUEST); }
    let base = std::env::var("REQUEST_ABS_URL").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let token = std::env::var("REQUEST_ABS_TOKEN").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let base = reqwest::Url::parse(&format!("{}/",base.trim_end_matches('/'))).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if !matches!(base.scheme(),"http"|"https") || !base.username().is_empty() || base.password().is_some() || base.query().is_some() || base.fragment().is_some() || token.trim().is_empty() { return Err(StatusCode::SERVICE_UNAVAILABLE); }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_| StatusCode::BAD_GATEWAY)?;
    let url = base.join("api/libraries").map_err(|_| StatusCode::BAD_GATEWAY)?;
    let response: serde_json::Value = client.get(url).bearer_auth(&token).send().await.map_err(|_| StatusCode::BAD_GATEWAY)?.error_for_status().map_err(|_| StatusCode::BAD_GATEWAY)?.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let libraries = response.get("libraries").and_then(|v|v.as_array()).ok_or(StatusCode::BAD_GATEWAY)?;
    let mut found = Vec::new();
    for library in libraries.iter().filter(|v|v.get("mediaType").and_then(|v|v.as_str())==Some("book")).take(10) {
        let Some(id)=library.get("id").and_then(|v|v.as_str()) else { continue };
        let mut url=base.join("api/libraries/").map_err(|_| StatusCode::BAD_GATEWAY)?;
        url.path_segments_mut().map_err(|_| StatusCode::BAD_GATEWAY)?.pop_if_empty().push(id).push("search");
        let data: serde_json::Value=client.get(url).query(&[("q",q.title.as_str()),("limit","25")]).bearer_auth(&token).send().await.map_err(|_| StatusCode::BAD_GATEWAY)?.error_for_status().map_err(|_| StatusCode::BAD_GATEWAY)?.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
        let books=data.get("book").and_then(|v|v.as_array()).ok_or(StatusCode::BAD_GATEWAY)?;
        for book in books {
            let item=&book["libraryItem"];
            let metadata=&item["media"]["metadata"];
            let (Some(title),Some(author),Some(item_id))=(metadata["title"].as_str(),metadata["authorName"].as_str(),item["id"].as_str()) else { continue };
            if normalize(title)==normalize(&q.title) && normalize(author)==normalize(&q.author) {
                let mut link=base.clone();
                link.path_segments_mut().map_err(|_| StatusCode::BAD_GATEWAY)?.pop_if_empty().push("item").push(item_id);
                found.push(MatchResult{title:title.into(),author:author.into(),item_id:item_id.into(),url:link.to_string()});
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
}
