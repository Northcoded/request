//! Optional listing discovery with operator-approved qBittorrent mappings.
//! The upstream project JamesRy96/audiobookbay-automated is used as a
//! behavioral reference, not a dependency. Never auto-submit magnets here.
use axum::{Json, extract::Query, http::StatusCode};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ResultItem {
    title: String,
    url: String,
    cover: Option<String>,
    details: Option<String>,
}
const SOURCE_HOST: &str = "audiobookbay.lu";
static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

pub fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_AUDIOBOOKBAY_SEARCH").as_deref() == Ok("true")
}
fn parse_results(body: &str) -> Vec<ResultItem> {
    let html = Html::parse_document(body);
    let post = Selector::parse(".post").expect("selector");
    let heading = Selector::parse(".postTitle > h2 > a").expect("selector");
    let image = Selector::parse("img").expect("selector");
    let info = Selector::parse(".postInfo").expect("selector");
    let base = reqwest::Url::parse(&format!("https://{SOURCE_HOST}/")).expect("fixed URL");
    html.select(&post)
        .take(30)
        .filter_map(|node| {
            let link = node.select(&heading).next()?;
            let title = link
                .text()
                .collect::<String>()
                .trim()
                .chars()
                .take(300)
                .collect::<String>();
            if title.is_empty() {
                return None;
            }
            let href = link.value().attr("href")?;
            let target = base.join(href).ok()?;
            if target.scheme() != "https"
                || target.host_str() != Some(SOURCE_HOST)
                || !target.username().is_empty()
                || target.password().is_some()
            {
                return None;
            }
            let cover = node
                .select(&image)
                .next()
                .and_then(|img| img.value().attr("src"))
                .and_then(|src| base.join(src).ok())
                .filter(|url| {
                    url.scheme() == "https"
                        && url
                            .host_str()
                            .is_some_and(|h| h == SOURCE_HOST || h.ends_with(".audiobookbay.lu"))
                })
                .map(|url| url.to_string());
            let details = node
                .select(&info)
                .next()
                .map(|n| n.text().collect::<Vec<_>>().join(" "))
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(240).collect());
            Some(ResultItem {
                title,
                url: target.to_string(),
                cover,
                details,
            })
        })
        .collect()
}
pub async fn search(
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<ResultItem>>, (StatusCode, &'static str)> {
    if !enabled() {
        return Err((
            StatusCode::FORBIDDEN,
            "AudiobookBay search is disabled by administrator",
        ));
    }
    let q = query.q.trim();
    if !(2..=120).contains(&q.chars().count()) {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    {
        let lock = LAST.get_or_init(|| Mutex::new(None));
        let mut last = lock
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Search unavailable"))?;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Please wait before searching again",
            ));
        }
        *last = Some(Instant::now());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Request/0.1 (+https://github.com/nickmackenzie1/request)")
        .build()
        .map_err(|_| (StatusCode::BAD_GATEWAY, "Search unavailable"))?;
    let mut url = reqwest::Url::parse(&format!("https://{SOURCE_HOST}/"))
        .map_err(|_| (StatusCode::BAD_GATEWAY, "Search unavailable"))?;
    url.query_pairs_mut().append_pair("s", q);
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| (StatusCode::BAD_GATEWAY, "AudiobookBay is unavailable"))?;
    if !response.status().is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            "AudiobookBay did not return results",
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > 1_500_000)
    {
        return Err((
            StatusCode::BAD_GATEWAY,
            "Search response exceeds size limit",
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| (StatusCode::BAD_GATEWAY, "Search response unreadable"))?;
    if bytes.len() > 1_500_000 {
        return Err((
            StatusCode::BAD_GATEWAY,
            "Search response exceeds size limit",
        ));
    }
    let html = String::from_utf8_lossy(&bytes);
    Ok(Json(parse_results(&html)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_and_bounds_search_cards() {
        let html = r#"<div class="post"><div class="postTitle"><h2><a href="/listing-one/"> Example Book </a></h2></div><div class="postInfo"> Language: English </div><img src="/covers/a.jpg"></div>"#;
        let items = parse_results(html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Example Book");
        assert_eq!(items[0].url, "https://audiobookbay.lu/listing-one/");
        assert_eq!(
            items[0].cover.as_deref(),
            Some("https://audiobookbay.lu/covers/a.jpg")
        );
        assert!(
            items[0]
                .details
                .as_deref()
                .unwrap_or("")
                .contains("English")
        );
    }
    #[test]
    fn refuses_links_off_source() {
        let html = r#"<div class="post"><div class="postTitle"><h2><a href="https://evil.example/item">Bad Link</a></h2></div></div>"#;
        assert!(parse_results(html).is_empty());
    }
}

#[derive(Serialize)]
pub struct Approved {
    pub url: String,
    pub title: String,
    pub key: String,
    pub bytes: i64,
    pub tracks: usize,
    #[serde(skip)]
    pub fingerprint: String,
}
pub fn canonical(input: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(input).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some(SOURCE_HOST)
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.path() == "/"
    {
        return None;
    }
    url.set_fragment(None);
    Some(url.as_str().trim_end_matches('/').to_owned())
}
pub async fn approved(
    axum::Extension(c): axum::Extension<std::sync::Arc<crate::pipeline::Catalog>>,
) -> Json<Vec<Approved>> {
    Json(c.bay_entries())
}
