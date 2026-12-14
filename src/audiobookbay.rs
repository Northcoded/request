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
    pub(crate) q: String,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ResultItem {
    pub(crate) title: String,
    pub(crate) url: String,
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
    let items = parse_results(&html);
    remember(&items);
    Ok(Json(items))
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

// Only recent, server-observed search results can be selected for an ad hoc transfer.
static SEEN: OnceLock<Mutex<std::collections::HashMap<String, (String, Instant)>>> =
    OnceLock::new();
pub fn direct_enabled() -> bool {
    enabled()
        && crate::acquisition::enabled()
        && ["REQUEST_ENABLE_ACQUISITION", "REQUEST_ENABLE_BAY_DOWNLOADS"]
            .iter()
            .all(|k| std::env::var(k).as_deref() == Ok("true"))
        && [
            "REQUEST_QBIT_URL",
            "REQUEST_QBIT_USERNAME",
            "REQUEST_QBIT_PASSWORD",
            "REQUEST_QBIT_SAVE_PATH",
        ]
        .iter()
        .all(|k| std::env::var(k).is_ok_and(|s| !s.trim().is_empty()))
}
fn remember(items: &[ResultItem]) {
    if !direct_enabled() {
        return;
    }
    if let Ok(mut map) = SEEN.get_or_init(Default::default).lock() {
        map.retain(|_, (_, time)| time.elapsed() < Duration::from_secs(1800));
        if map.len() > 2000 {
            map.clear()
        }
        for item in items {
            if let Some(url) = canonical(&item.url) {
                map.insert(url, (item.title.clone(), Instant::now()));
            }
        }
    }
}
fn listing_hash(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let mut hashes = std::collections::HashSet::new();
    let mut add = |v: &str| {
        let v = v.trim();
        if v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit()) {
            hashes.insert(v.to_ascii_lowercase());
        }
    };
    for row in doc.select(&Selector::parse("tr").ok()?) {
        let text = row.text().collect::<Vec<_>>().join(" ");
        let lower = text.trim().to_lowercase();
        if lower.starts_with("info hash") || lower.starts_with("infohash") {
            for token in lower.split(|c: char| !c.is_ascii_hexdigit()) {
                add(token)
            }
        }
    }
    for a in doc.select(&Selector::parse("a[href]").ok()?) {
        let Ok(url) = reqwest::Url::parse(a.value().attr("href")?) else {
            continue;
        };
        if url.scheme() == "magnet" {
            for (k, v) in url.query_pairs() {
                if k == "xt"
                    && let Some(hash) = v.to_ascii_lowercase().strip_prefix("urn:btih:")
                {
                    add(hash)
                }
            }
        }
    }
    (hashes.len() == 1).then(|| hashes.into_iter().next().unwrap())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Select {
    #[serde(skip)]
    pub(crate) book: Option<(String, String)>,
    pub(crate) url: String,
    pub(crate) authorized: bool,
}
pub async fn select(
    axum::extract::State(db): axum::extract::State<sqlx::SqlitePool>,
    Json(input): Json<Select>,
) -> Result<Json<crate::acquisition::Row>, StatusCode> {
    if !direct_enabled() || !input.authorized {
        return Err(StatusCode::FORBIDDEN);
    }
    let url = canonical(&input.url).ok_or(StatusCode::BAD_REQUEST)?;
    let title = SEEN
        .get()
        .and_then(|m| m.lock().ok()?.get(&url).cloned())
        .filter(|(_, t)| t.elapsed() < Duration::from_secs(1800))
        .ok_or(StatusCode::CONFLICT)?
        .0;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Request/0.1 (+https://github.com/nickmackenzie1/request)")
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let mut res = client
        .get(format!("{url}/"))
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !res.status().is_success() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut bytes = vec![];
    while let Some(chunk) = res.chunk().await.map_err(|_| StatusCode::BAD_GATEWAY)? {
        if bytes.len() + chunk.len() > 1_500_000 {
            return Err(StatusCode::BAD_GATEWAY);
        }
        bytes.extend_from_slice(&chunk);
    }
    let hash =
        listing_hash(&String::from_utf8_lossy(&bytes)).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    use sha2::{Digest, Sha256};
    let key = format!("bay:{:x}", Sha256::digest(hash.as_bytes()));
    let title = title
        .replace(['/', '\\'], " - ")
        .replace(char::is_control, " ");
    let mut title = title.trim_start_matches(['.', ' ']).to_owned();
    while title.len() > 135 {
        title.pop();
    }
    crate::acquisition::insert_book(
        &db,
        crate::acquisition::NewRequest { key, title },
        Some((format!("bt:{hash}"), url)),
        input.book,
    )
    .await
}
#[cfg(test)]
mod listing_tests {
    use super::*;
    #[test]
    fn accepts_only_unambiguous_labeled_hashes() {
        let hash = "a".repeat(40);
        let row = format!("<table><tr><td>Info Hash:</td><td>{hash}</td></tr></table>");
        assert_eq!(listing_hash(&row), Some(hash.clone()));
        assert!(listing_hash(&hash).is_none());
        let link = format!(
            "<a href='magnet:?xt=urn:btih:{}'>Download</a>",
            "b".repeat(40)
        );
        assert!(listing_hash(&link).is_some());
        assert!(listing_hash(&(row + &link)).is_none());
    }
}
