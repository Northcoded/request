//! One read-only snapshot per configured household library. Publish only complete page sets.
use super::{artwork, clients, env, safe};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, RwLock};

#[derive(Default, Clone)]
pub struct Cache(Arc<Inner>);
#[derive(Default)]
struct Inner {
    snapshot: RwLock<Option<Snapshot>>,
    refresh: Mutex<Option<Instant>>,
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    items: Vec<Item>,
    synced: u64,
    stale: bool,
    progress_available: bool,
    /// A newer copy is on its way. Ask again shortly.
    refreshing: bool,
}
#[derive(Clone, Serialize)]
struct Item {
    id: String,
    title: String,
    author: String,
    reader: String,
    genres: String,
    series: String,
    description: String,
    seconds: u64,
    added: u64,
    url: String,
    progress: Option<f64>,
    finished: bool,
    last_played: u64,
}
#[derive(Deserialize)]
pub struct Options {
    #[serde(default)]
    refresh: bool,
}

fn names(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.to_string();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().or_else(|| v["name"].as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// "Narrated by: Santino Fontana" is Santino Fontana. People fill these in by hand.
fn credit(text: &str) -> &str {
    let low = text.to_ascii_lowercase();
    for lead in ["narrated by", "read by", "narrator", "performed by"] {
        if low.starts_with(lead) {
            return text[lead.len()..].trim_start_matches([' ', ':', '-']);
        }
    }
    text
}
/// A book's author, and who reads it when somebody wrote both in one line.
fn apart(author: &str) -> (&str, Option<&str>) {
    let low = author.to_ascii_lowercase();
    for lead in [
        " narrated by ",
        " (narrated by ",
        ", narrated by ",
        ", read by ",
    ] {
        if let Some(at) = low.find(lead) {
            return (
                author[..at].trim_end_matches([',', ' ', '-']),
                Some(author[at + lead.len()..].trim_matches([' ', ')', ':'])),
            );
        }
    }
    (author, None)
}
/// The title without what every audiobook is.
fn named(title: &str) -> &str {
    let low = title.to_ascii_lowercase();
    for tail in [
        "(unabridged)",
        "[unabridged]",
        "- unabridged",
        ": unabridged",
    ] {
        if low.trim_end().ends_with(tail) {
            let rest = title.trim_end();
            let rest = rest[..rest.len() - tail.len()].trim_end();
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    title
}
fn parse(item: &Value, base: &reqwest::Url) -> Option<Item> {
    if item["mediaType"] != "book" || item["isMissing"] == true || item["isInvalid"] == true {
        return None;
    }
    let media = &item["media"];
    let meta = &media["metadata"];
    let seconds = media["duration"].as_f64().unwrap_or_default().round() as u64;
    if seconds == 0
        && media["numAudioFiles"].as_u64().unwrap_or_default() == 0
        && media["audioFiles"].as_array().is_none_or(Vec::is_empty)
    {
        return None;
    }
    let id = item["id"].as_str().filter(|s| safe(s))?;
    let mut url = base.clone();
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push("item")
        .push(id);
    let field = |a: &str, b: &str| {
        let text = names(&meta[a]);
        if text.trim().is_empty() {
            names(&meta[b])
        } else {
            text
        }
    };
    let desc = meta["description"].as_str().unwrap_or_default();
    let description = scraper::Html::parse_fragment(desc)
        .root_element()
        .text()
        .collect::<Vec<_>>()
        .join(" ");
    let (author, written) = (
        field("authorName", "authors"),
        field("narratorName", "narrators"),
    );
    let (author, other) = apart(&author);
    let reader = match (credit(written.trim()), other) {
        ("", Some(other)) => other,
        (reader, _) => reader,
    };
    // "Narrated by: Santino Fontana Deep in the woods of Maine" begins with Maine.
    let description = description.trim();
    let description = match credit(description) {
        rest if rest.len() < description.len() && !reader.is_empty() => {
            rest.strip_prefix(reader).map_or(description, |r| {
                r.trim_start_matches([' ', '.', '-', ':', '\n'])
            })
        }
        _ => description,
    };
    let mut series = field("seriesName", "series");
    if meta["seriesName"].as_str().is_none()
        && let Some(n) = meta["series"][0]["sequence"].as_str()
    {
        series.push_str(&format!(" · Book {n}"));
    }
    Some(Item {
        id: id.to_owned(),
        title: named(
            meta["title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled"),
        )
        .into(),
        author: author.to_owned(),
        genres: names(&meta["genres"]),
        reader: reader.to_owned(),
        series,
        description: description.chars().take(6000).collect(),
        seconds,
        added: item["addedAt"].as_u64().unwrap_or_default(),
        url: url.to_string(),
        progress: None,
        finished: false,
        last_played: 0,
    })
}

async fn load() -> Result<Snapshot, &'static str> {
    let token = env("ABS_TOKEN");
    let library = env("ABS_LIBRARY_ID");
    if !safe(&library) || token.trim().is_empty() {
        return Err("Missing settings");
    }
    let base = clients::endpoint("ABS", "")?;
    let mut url = clients::endpoint("ABS", "/api/libraries")?;
    url.path_segments_mut()
        .map_err(|_| "Invalid base")?
        .push(&library)
        .push("items");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| "Client")?;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for page in 0u64.. {
        let body = clients::read(
            client
                .get(url.clone())
                .bearer_auth(&token)
                .query(&[("page", page), ("limit", 100)]),
        )
        .await?;
        let rows = body["results"]
            .as_array()
            .ok_or("Invalid library response")?;
        let before = seen.len();
        for row in rows {
            let id = row["id"].as_str().ok_or("Missing item id")?;
            if seen.insert(id.to_owned())
                && let Some(book) = parse(row, &base)
            {
                items.push(book);
            }
        }
        if body["total"]
            .as_u64()
            .map_or(rows.len() < 100, |n| seen.len() as u64 >= n)
        {
            break;
        }
        if seen.len() == before {
            return Err("Incomplete library response");
        }
    }
    let me = clients::read(
        client
            .get(clients::endpoint("ABS", "/api/me")?)
            .bearer_auth(&token),
    )
    .await
    .ok();
    let progress = me.as_ref().and_then(|m| m["mediaProgress"].as_array());
    if let Some(entries) = progress {
        let by_id: HashMap<_, _> = entries
            .iter()
            .filter_map(|v| Some((v["libraryItemId"].as_str()?, v)))
            .collect();
        for book in &mut items {
            if let Some(entry) = by_id.get(book.id.as_str()) {
                book.finished = entry["isFinished"] == true;
                if entry["hideFromContinueListening"] != true {
                    book.progress = entry["progress"]
                        .as_f64()
                        .filter(|v| (0.0..=1.0).contains(v));
                }
                book.last_played = entry["lastUpdate"].as_u64().unwrap_or_default();
            }
        }
    }
    items.sort_by_key(|b| std::cmp::Reverse(b.added));
    Ok(Snapshot {
        items,
        synced: now(),
        stale: false,
        refreshing: false,
        progress_available: progress.is_some(),
    })
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub async fn books(
    Extension(cache): Extension<Cache>,
    Query(opts): Query<Options>,
) -> Result<Json<Snapshot>, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    if env("ABS_URL").is_empty() || env("ABS_LIBRARY_ID").is_empty() || env("ABS_TOKEN").is_empty()
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    // Nobody waits for Audiobookshelf when there is something to show already.
    let known = cache.0.snapshot.read().await.clone();
    if !opts.refresh
        && let Some(mut s) = known
    {
        if s.stale || now().saturating_sub(s.synced) >= 300 {
            // Already being fetched, or tried moments ago, when the lock or the clock says so.
            let resting = cache.0.refresh.try_lock().is_ok_and(|last| rested(&last));
            if !resting {
                s.refreshing = true;
                tokio::spawn(async move { cache.reload().await });
            }
        }
        return Ok(Json(s));
    }
    cache
        .reload()
        .await
        .map(Json)
        .ok_or(StatusCode::BAD_GATEWAY)
}
fn rested(last: &Option<Instant>) -> bool {
    last.is_some_and(|time| time.elapsed() < Duration::from_secs(10))
}

impl Cache {
    /// The people this house listens to most, by how many of their books are here.
    pub(crate) async fn authors(&self) -> Vec<String> {
        let known = self.0.snapshot.read().await;
        let mut count: HashMap<&str, usize> = HashMap::new();
        for book in known.iter().flat_map(|s| &s.items) {
            // Two people wrote it, and the first one is on the cover.
            let first = book.author.split(',').next().unwrap_or("").trim();
            if first.len() > 3 && !first.to_lowercase().starts_with("unknown") {
                *count.entry(first).or_default() += 1;
            }
        }
        let mut all: Vec<_> = count.into_iter().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        all.into_iter()
            .take(16)
            .map(|(a, _)| a.to_owned())
            .collect()
    }
    pub(super) async fn has(&self, title: &str, author: &str) -> bool {
        let words = super::soul::words;
        self.0
            .snapshot
            .read()
            .await
            .iter()
            .flat_map(|s| &s.items)
            .any(|b| words(&b.title) == words(title) && words(&b.author).contains(&words(author)))
    }
    /// The newest copy. A second request during a fetch shares its result.
    async fn reload(&self) -> Option<Snapshot> {
        let mut last = self.0.refresh.lock().await;
        if rested(&last) {
            return self.0.snapshot.read().await.clone();
        }
        let result = tokio::time::timeout(Duration::from_secs(90), load()).await;
        *last = Some(Instant::now());
        let mut stored = self.0.snapshot.write().await;
        if let Ok(Ok(snapshot)) = result {
            *stored = Some(snapshot);
        } else if let Some(previous) = stored.as_mut() {
            previous.stale = true;
        }
        stored.clone()
    }
    /// Reads the library at startup, so the first visit finds it ready.
    pub fn warm(&self) {
        if crate::acquisition::enabled()
            && ["ABS_URL", "ABS_LIBRARY_ID", "ABS_TOKEN"]
                .iter()
                .all(|k| !env(k).is_empty())
        {
            let cache = self.clone();
            tokio::spawn(async move { cache.reload().await });
        }
    }
}

pub async fn cover(
    Extension(cache): Extension<Cache>,
    Path(id): Path<String>,
) -> Result<impl axum::response::IntoResponse, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    if !cache
        .0
        .snapshot
        .read()
        .await
        .as_ref()
        .is_some_and(|s| s.items.iter().any(|i| i.id == id))
    {
        return Err(StatusCode::NOT_FOUND);
    }
    artwork(&id).await
}

#[cfg(test)]
mod names_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn names_people_filled_in_by_hand() {
        assert_eq!(credit("Narrated by: Santino Fontana"), "Santino Fontana");
        assert_eq!(credit("Ray Porter"), "Ray Porter");
        assert_eq!(
            apart("Andy Weir narrated by Ray Porter"),
            ("Andy Weir", Some("Ray Porter"))
        );
        assert_eq!(apart("Percival Everett"), ("Percival Everett", None));
        assert_eq!(named("James (Unabridged)"), "James");
        assert_eq!(named("(Unabridged)"), "(Unabridged)");
        let base = reqwest::Url::parse("http://abs.test/").unwrap();
        let book = json!({"id":"b1","mediaType":"book","media":{"duration":9.0,"metadata":{"title":"The Institute","authorName":"Stephen King",
            "narratorName":"Narrated by: Santino Fontana","description":"<p>Narrated by: Santino Fontana</p> Deep in the woods of Maine"}}});
        let item = parse(&book, &base).unwrap();
        assert_eq!(item.reader, "Santino Fontana");
        assert_eq!(item.description, "Deep in the woods of Maine");
    }
}
