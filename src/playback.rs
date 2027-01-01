//! Opt-in, authenticated playback for household-owned Jellyfin video items.
//! The client never receives a provider credential, filesystem path or upstream URL.
use axum::{
    Json,
    body::Body,
    extract::Path,
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::time::Duration;

const OFF: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const BAD: StatusCode = StatusCode::BAD_GATEWAY;

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn enabled() -> Result<(), StatusCode> {
    if std::env::var("REQUEST_ENABLE_IN_APP_PLAYBACK").as_deref() == Ok("true") {
        Ok(())
    } else {
        Err(OFF)
    }
}

/// Validate the exact item against the existing configured household library.
async fn item(id: &str) -> Result<Value, StatusCode> {
    enabled()?;
    if !valid_id(id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let (base, key) = crate::cinema::jelly()?;
    let req = crate::cinema::client()?
        .get(base.join("Items").map_err(|_| OFF)?)
        .header(header::AUTHORIZATION, key)
        .query(&[
            ("Ids", id),
            ("Recursive", "true"),
            ("IncludeItemTypes", "Movie,Episode"),
            ("Fields", "People,Chapters,MediaSources"),
            ("Limit", "1"),
        ]);
    let bytes = crate::cinema::bounded(req, 1_000_000).await?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    data["Items"]
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|r| {
                r["Id"].as_str().is_some_and(|v| v.eq_ignore_ascii_case(id))
                    && matches!(r["Type"].as_str(), Some("Movie" | "Episode"))
            })
        })
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)
}

fn describe(id: &str, item: &Value) -> Value {
    let duration = item["RunTimeTicks"].as_u64().filter(|v| *v > 0);
    // Only chapter offsets for an unambiguous media version. Names and summaries
    // may spoil the story; expose a neutral numbered marker instead.
    let mut chapters = Vec::new();
    if item["MediaSources"]
        .as_array()
        .is_some_and(|m| m.len() == 1)
    {
        if let Some(rows) = item["Chapters"].as_array() {
            for start in rows
                .iter()
                .take(500)
                .filter_map(|r| r["StartPositionTicks"].as_u64())
            {
                if duration.is_some_and(|d| start < d) {
                    chapters.push(start / 10_000);
                }
            }
        }
        chapters.sort_unstable();
        chapters.dedup();
    }
    let credits = item["People"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            matches!(
                r["Type"].as_str(),
                Some("Actor" | "Director" | "Writer" | "Composer")
            )
        })
        .filter_map(|r| {
            Some(
                json!({"name":r["Name"].as_str()?.chars().take(120).collect::<String>(),
            "type":r["Type"].as_str()?}),
            )
        })
        .take(40)
        .collect::<Vec<_>>();
    json!({
        "provider":"jellyfin",
        "itemId":id,
        "kind":if item["Type"] == "Episode" {"episode"} else {"movie"},
        "title":item["Name"].as_str().unwrap_or("Video").chars().take(180).collect::<String>(),
        "durationMs":duration.map(|v|v / 10_000),
        "mediaPath":format!("/api/v1/playback/jellyfin/{id}/media"),
        "method":"direct",
        "chapterStartsMs":chapters,
        "credits":credits,
        "sceneFacts":[],
    })
}

pub async fn info(Path(id): Path<String>) -> Result<Json<Value>, StatusCode> {
    let item = item(&id).await?;
    Ok(Json(describe(&id, &item)))
}

fn range_ok(value: &str) -> bool {
    let Some((start, end)) = value.strip_prefix("bytes=").and_then(|r| r.split_once('-')) else {
        return false;
    };
    let parse = |s: &str| s.parse::<u64>().ok().filter(|_| !s.starts_with('+'));
    match (start.is_empty(), end.is_empty()) {
        (true, false) => parse(end).is_some_and(|v| v > 0),
        (false, true) => parse(start).is_some(),
        (false, false) => parse(start).zip(parse(end)).is_some_and(|(a, b)| a <= b),
        _ => false,
    }
}

/// Stream without collecting the entire response. Only a single byte range
/// may be forwarded; upstream errors/redirects never expose their response body.
pub async fn media(
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    enabled()?;
    let range = headers.get(header::RANGE);
    if range.is_some_and(|r| !r.to_str().is_ok_and(range_ok)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    item(&id).await?;
    let (base, key) = crate::cinema::jelly()?;
    let url = base
        .join(&format!("Videos/{id}/stream?static=true"))
        .map_err(|_| OFF)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| BAD)?;
    let mut req = client
        .request(method.clone(), url)
        .header(header::AUTHORIZATION, key);
    if let Some(range) = range {
        req = req.header(header::RANGE, range.clone());
    }
    let mut upstream = req.send().await.map_err(|_| BAD)?;
    let status = upstream.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        let mut response = status.into_response();
        if let Some(value) = upstream.headers().get(header::CONTENT_RANGE) {
            response
                .headers_mut()
                .insert(header::CONTENT_RANGE, value.clone());
        }
        return Ok(response);
    }
    if !matches!(status, StatusCode::OK | StatusCode::PARTIAL_CONTENT) {
        return Err(BAD);
    }
    if !upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("video/") || v == "application/octet-stream")
        || (status == StatusCode::PARTIAL_CONTENT
            && !upstream.headers().contains_key(header::CONTENT_RANGE))
    {
        return Err(BAD);
    }
    let mut response = Response::builder().status(status);
    for name in [
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
        header::ACCEPT_RANGES,
    ] {
        if let Some(value) = upstream.headers().get(&name) {
            response = response.header(name, value.clone());
        }
    }
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from_stream(async_stream::stream! {
            loop {
                match upstream.chunk().await {
                    Ok(Some(bytes)) => yield Ok::<_, reqwest::Error>(bytes),
                    Ok(None) => break,
                    Err(error) => { yield Err(error); break; }
                }
            }
        })
    };
    response
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(body)
        .map_err(|_| BAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        for valid in ["bytes=0-", "bytes=12-22", "bytes=-10"] {
            assert!(range_ok(valid));
        }
        for invalid in [
            "bytes=0-2,3-4",
            "bytes=-",
            "bytes=10-2",
            "bytes=+1-",
            "bytes=-0",
            "items=0-2",
        ] {
            assert!(!range_ok(invalid));
        }
        assert!(valid_id(&"a".repeat(32)));
        assert!(!valid_id("../Users"));
    }
    #[test]
    fn neutral_chapters_and_credits() {
        let item = json!({
            "Type":"Episode", "Name":"Fixture", "RunTimeTicks": 100000000,
            "MediaSources":[{"Path":"/private/file.mkv"}],
            "Chapters":[{"StartPositionTicks":30000000,"Name":"Ending spoiler"},{"StartPositionTicks":0},{"StartPositionTicks":30000000},{"StartPositionTicks":100000000}],
            "People":[{"Name":"Actor","Type":"Actor","Role":"Secret villain"},{"Name":"Director","Type":"Director"}],
            "Overview":"Plot spoiler"
        });
        let info = describe(&"a".repeat(32), &item);
        assert_eq!(info["chapterStartsMs"], json!([0, 3000]));
        assert_eq!(info["sceneFacts"], json!([]));
        assert_eq!(info["credits"][0]["name"], "Actor");
        let text = info.to_string();
        for hidden in [
            "Ending spoiler",
            "Secret villain",
            "Plot spoiler",
            "/private/file",
        ] {
            assert!(!text.contains(hidden));
        }
        let mut multiple = item;
        multiple["MediaSources"] = json!([{}, {}]);
        assert_eq!(
            describe(&"a".repeat(32), &multiple)["chapterStartsMs"],
            json!([])
        );
    }
}
