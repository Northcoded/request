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
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ResultItem {
    pub(crate) title: String,
    pub(crate) url: String,
    cover: Option<String>,
    details: Option<String>,
}
impl ResultItem {
    pub(crate) fn recording_candidate(&self) -> bool {
        let details = self.details.as_deref().unwrap_or_default().to_lowercase();
        ![
            "plays & theater",
            "plays & theatre",
            "radio drama",
            "stage adaptation",
            "soundtrack",
            "music album",
            "audio sample",
        ]
        .iter()
        .any(|tag| details.contains(tag))
            && !details
                .split(|c: char| !c.is_alphanumeric())
                .any(|t| matches!(t, "abridged" | "excerpt" | "incomplete"))
    }
}

const SOURCE_HOST: &str = "audiobookbay.lu";
// Serialize cache misses so repeated clicks share the first successful response.
static SEARCH_GATE: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

pub fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_AUDIOBOOKBAY_SEARCH").as_deref() == Ok("true")
}
fn parse_results(body: &str) -> Vec<ResultItem> {
    let html = Html::parse_document(body);
    let post = Selector::parse(".post, article").expect("selector");
    let heading =
        Selector::parse(".postTitle h2 a, .entry-title a, h2.postTitle a, .post-title a, a.postTitle, .postTitle > a").expect("selector");
    let image = Selector::parse("img").expect("selector");
    let info = Selector::parse(".postInfo, .entry-meta").expect("selector");
    let base = reqwest::Url::parse(&format!("https://{SOURCE_HOST}/")).expect("fixed URL");
    let mut seen = std::collections::HashSet::new();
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
            let mut target = base.join(href).ok()?;
            target.set_fragment(None);
            if !seen.insert(canonical(target.as_str())?) {
                return None;
            }
            let cover = node
                .select(&image)
                .next()
                .and_then(|img| {
                    img.value()
                        .attr("data-src")
                        .or_else(|| img.value().attr("data-lazy-src"))
                        .or_else(|| img.value().attr("src"))
                })
                .and_then(|src| base.join(src).ok())
                .filter(|url| {
                    url.scheme() == "https"
                        && url.port().is_none()
                        && url.username().is_empty()
                        && url.password().is_none()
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
type Recent = std::collections::HashMap<String, (Instant, Vec<ResultItem>)>;
static RECENT: OnceLock<Mutex<Recent>> = OnceLock::new();
fn search_url(query: &str) -> reqwest::Url {
    let mut url = reqwest::Url::parse(&format!("https://{SOURCE_HOST}/")).expect("fixed URL");
    url.query_pairs_mut()
        .append_pair("s", &query.trim().to_lowercase());
    url
}

#[test]
fn normalized_search_and_adaptation_filter() {
    assert_eq!(
        search_url("  Bram Stoker Dracula ").as_str(),
        "https://audiobookbay.lu/?s=bram+stoker+dracula"
    );
    let mut result = ResultItem {
        title: "Dracula - Bram Stoker".into(),
        url: String::new(),
        cover: None,
        details: Some("Category: Full Cast  Plays & Theater".into()),
    };
    assert!(!result.recording_candidate());
    result.details = Some("Unabridged".into());
    assert!(result.recording_candidate());
}
fn client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() <= 2
                && a.url().scheme() == "https"
                && a.url().host_str() == Some(SOURCE_HOST)
                && a.url().port().is_none()
                && a.url().username().is_empty()
                && a.url().password().is_none()
                && (a.url().path() != "/"
                    || a.url()
                        .query_pairs()
                        .any(|(k, v)| k == "s" && !v.is_empty()))
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .user_agent("Request/0.1 (+https://github.com/nickmackenzie1/request)")
        .build()
}
fn problem(code: u16) -> &'static str {
    match code {
        301..=399 => "AudiobookBay redirected away from the requested page. Try a shorter search.",
        401 | 403 => "AudiobookBay refused access. Check the site from the Request host.",
        429 => "AudiobookBay is rate limiting searches. Wait a few minutes.",
        500..=599 => "AudiobookBay reported a server error. Try later.",
        _ => "AudiobookBay did not return a search page.",
    }
}
fn parse_page(html: &str) -> Result<Vec<ResultItem>, &'static str> {
    let lower = html.to_lowercase();
    if lower.contains("cf-chl-")
        || lower.contains("<title>just a moment")
        || lower.contains("verify you are human")
    {
        return Err("AudiobookBay requires browser verification. Try another source.");
    }
    let results = parse_results(html);
    if results.is_empty()
        && ![
            "no results",
            "not found",
            "nothing found",
            "no posts",
            "no matches",
            "sorry, but",
        ]
        .iter()
        .any(|phrase| lower.contains(phrase))
    {
        return Err("AudiobookBay returned an unfamiliar page. Search results could not be read.");
    }
    Ok(results)
}
#[test]
fn separates_empty_blocked_and_changed_pages() {
    assert!(parse_page("<p>No results</p>").unwrap().is_empty());
    assert!(parse_page("<title>Just a moment...</title>").is_err());
    assert!(parse_page("<article>Changed</article>").is_err());
    assert_eq!(
        parse_page(r#"<article><h2 class="entry-title"><a href="/book/">Book</a></h2></article>"#)
            .unwrap()
            .len(),
        1
    );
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
    let key = q
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let client = client().map_err(|_| (StatusCode::BAD_GATEWAY, "Search unavailable"))?;
    cached_search(key, |url| fetch_page(&client, url))
        .await
        .map(Json)
}
type Failure = (StatusCode, &'static str);
fn cached(key: &str) -> Option<Vec<ResultItem>> {
    RECENT
        .get()?
        .lock()
        .ok()?
        .get(key)
        .filter(|(t, _)| t.elapsed() < Duration::from_secs(180))
        .map(|(_, items)| items.clone())
}
async fn cached_search<F, Fut>(key: String, fetch: F) -> Result<Vec<ResultItem>, Failure>
where
    F: Fn(reqwest::Url) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<ResultItem>, Failure>>,
{
    if let Some(items) = cached(&key) {
        remember(&items);
        return Ok(items);
    }
    let mut last = tokio::time::timeout(Duration::from_secs(15), SEARCH_GATE.lock())
        .await
        .map_err(|_| {
            (
                StatusCode::TOO_MANY_REQUESTS,
                "Another search is running. Please try again shortly.",
            )
        })?;
    if let Some(items) = cached(&key) {
        remember(&items);
        return Ok(items);
    }
    let mut attempt = 0;
    let items = loop {
        if let Some(t) = *last {
            tokio::time::sleep(Duration::from_secs(3).saturating_sub(t.elapsed())).await;
        }
        *last = Some(Instant::now());
        match fetch(search_url(&key)).await {
            Err((StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT, _))
                if attempt == 0 =>
            {
                attempt += 1
            }
            result => break result?,
        }
    };
    let cache = RECENT.get_or_init(|| Mutex::new(Recent::new()));
    if let Ok(mut m) = cache.lock() {
        if m.len() >= 32 {
            m.clear()
        }
        m.insert(key, (Instant::now(), items.clone()));
    }
    remember(&items);
    Ok(items)
}

async fn fetch_page(
    client: &reqwest::Client,
    url: reqwest::Url,
) -> Result<Vec<ResultItem>, Failure> {
    let mut response = client.get(url).send().await.map_err(|e| {
        if e.is_timeout() {
            (
                StatusCode::GATEWAY_TIMEOUT,
                "AudiobookBay took too long to respond. Try again later.",
            )
        } else if e.is_connect() {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Cannot connect to AudiobookBay. Check container DNS, network and TLS.",
            )
        } else {
            (StatusCode::BAD_GATEWAY, "AudiobookBay connection failed.")
        }
    })?;
    if !response.status().is_success() {
        let code = response.status().as_u16();
        let status = match code {
            429 => StatusCode::TOO_MANY_REQUESTS,
            502..=504 if !response.headers().contains_key("retry-after") => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            _ => StatusCode::BAD_GATEWAY,
        };
        return Err((status, problem(code)));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "AudiobookBay response interrupted.",
        )
    })? {
        if bytes.len() + chunk.len() > 1_500_000 {
            return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                "Search response exceeds size limit",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    parse_page(&String::from_utf8_lossy(&bytes)).map_err(|e| (StatusCode::BAD_GATEWAY, e))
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
    fn handles_lazy_covers_and_collapses_repeated_cards() {
        let rows=parse_page(r#"<article><h3 class="entry-title"><a href="/book">Book</a></h3><img data-src="/art.jpg"></article>
        <article><a class="postTitle" href="/book/#comments">Book</a></article>
        <article><a class="postTitle" href="https://audiobookbay.lu:8080/bad">Bad</a></article>"#).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].cover.as_deref(),
            Some("https://audiobookbay.lu/art.jpg")
        );
    }
    #[tokio::test]
    async fn recovers_once_and_coalesces_identical_searches() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let count = AtomicUsize::new(0);
        let fetch = |_| {
            std::future::ready(if count.fetch_add(1, Ordering::SeqCst) == 0 {
                Err((StatusCode::SERVICE_UNAVAILABLE, "temporary"))
            } else {
                Ok(vec![])
            })
        };
        let (a, b) = tokio::join!(
            cached_search("fixture".into(), fetch),
            cached_search("fixture".into(), fetch)
        );
        assert!(a.is_ok() && b.is_ok());
        assert_eq!(count.load(Ordering::SeqCst), 2);
        let denied = |_| {
            count.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Err((StatusCode::TOO_MANY_REQUESTS, "limit")))
        };
        assert_eq!(
            cached_search("limited".into(), denied).await.unwrap_err().0,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(count.load(Ordering::SeqCst), 3);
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
    direct_configured() && crate::pipeline::problem().is_none()
}
pub(crate) fn direct_configured() -> bool {
    enabled()
        && crate::acquisition::enabled()
        && ["REQUEST_ENABLE_ACQUISITION", "REQUEST_ENABLE_BAY_DOWNLOADS"]
            .iter()
            .all(|k| std::env::var(k).as_deref() == Ok("true"))
        && (crate::pipeline::cloud::enabled() || qbit_configured())
}
fn qbit_configured() -> bool {
    [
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
pub(crate) async fn resolve(input: &str) -> Result<(String, String), StatusCode> {
    let url = canonical(input).ok_or(StatusCode::BAD_REQUEST)?;
    let client = client().map_err(|_| StatusCode::BAD_GATEWAY)?;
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
    Ok((key, hash))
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
    let (key, hash) = resolve(&url).await?;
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
