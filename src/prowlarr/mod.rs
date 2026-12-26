//! Prowlarr search. Every indexer gets its own request, because Prowlarr's combined search
//! waits for the slowest one and reports a failed indexer as an empty list.
pub(crate) mod api;
pub(crate) mod score;
pub(crate) mod season;
pub(crate) mod torrent;

use reqwest::{Client, StatusCode, Url};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

pub(crate) const MOVIES: u32 = 2000;
pub(crate) const TV: u32 = 5000;
pub(crate) const AUDIOBOOKS: u32 = 3030;
const EACH: Duration = Duration::from_secs(20);
pub(crate) const OVERALL: Duration = Duration::from_secs(45);
const KEEP: Duration = Duration::from_secs(600);
const KEEP_INDEXERS: Duration = Duration::from_secs(60);
const MAX_RESULTS: usize = 6_000_000;
const MAX_TORRENT: usize = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trouble {
    NotSet,
    BadAddress,
    Unreachable,
    Slow,
    KeyRefused,
    Redirected,
    Resting,
    Unavailable,
    Unexpected,
}
impl Trouble {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::NotSet => "Prowlarr isn't set up. Add its address and API key.",
            Self::BadAddress => "The Prowlarr address isn't valid. Use its base address only.",
            Self::Unreachable => "Prowlarr can't be reached. Check that it's running.",
            Self::Slow => "Prowlarr didn't answer in time.",
            Self::KeyRefused => "Prowlarr refused the API key.",
            Self::Redirected => "Prowlarr redirected the request. Use its direct address.",
            Self::Resting => "A rate limit was reached. Try again later.",
            Self::Unavailable => "The indexer is unavailable in Prowlarr.",
            Self::Unexpected => "Prowlarr sent an unexpected answer.",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Indexer {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) torrent: bool,
    pub(crate) redirect: bool,
    /// Private trackers repack torrents, so TorBox rarely has them, and count every file fetched.
    pub(crate) private: bool,
    searchable: bool,
    movie: HashSet<String>,
    tv: HashSet<String>,
    categories: HashSet<u32>,
    /// When Prowlarr plans to try a failing indexer again.
    pub(crate) paused: Option<String>,
}
impl Indexer {
    fn read(row: &Value) -> Option<Self> {
        let params = |key: &str| {
            row["capabilities"][key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| Some(v.as_str()?.to_ascii_lowercase()))
                .collect()
        };
        let mut categories = HashSet::new();
        for top in row["capabilities"]["categories"]
            .as_array()
            .into_iter()
            .flatten()
        {
            for c in
                std::iter::once(top).chain(top["subCategories"].as_array().into_iter().flatten())
            {
                categories.extend(c["id"].as_u64().and_then(|n| u32::try_from(n).ok()));
            }
        }
        // Only these fields are kept. "fields" holds indexer passwords and cookies.
        Some(Self {
            id: u32::try_from(row["id"].as_u64()?).ok().filter(|n| *n > 0)?,
            name: short(row["name"].as_str()?, 80),
            enabled: row["enable"] == true,
            torrent: row["protocol"] == "torrent",
            redirect: row["redirect"] == true,
            private: row["protocol"] == "torrent"
                && matches!(row["privacy"].as_str(), Some("private" | "semiPrivate")),
            searchable: row["supportsSearch"] != false,
            movie: params("movieSearchParams"),
            tv: params("tvSearchParams"),
            categories,
            paused: None,
        })
    }
    pub(crate) fn covers(&self, category: u32) -> bool {
        let family = category / 1000;
        self.categories.is_empty()
            || self.categories.iter().any(|c| {
                *c == category
                    || (*c == family * 1000)
                    || (category.is_multiple_of(1000) && c / 1000 == family)
            })
    }
    pub(crate) fn by_id(&self) -> bool {
        self.movie.contains("tmdbid") || self.movie.contains("imdbid")
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) indexer: String,
    pub(crate) indexer_id: u32,
    pub(crate) title: String,
    pub(crate) torrent: bool,
    pub(crate) size: u64,
    pub(crate) seeders: u64,
    /// Usenet has no seeders. Downloads are the nearest sign that a release works.
    pub(crate) grabs: u64,
    pub(crate) tmdb: u64,
    pub(crate) imdb: u64,
    pub(crate) hash: Option<String>,
    /// Matched through an ID search rather than its title alone.
    pub(crate) by_id: bool,
    pub(crate) private: bool,
    /// Where TorBox can ask who shares it. Always empty for a private tracker.
    pub(crate) trackers: Vec<String>,
    links: Vec<Download>,
}
impl Release {
    pub(crate) fn rank(&self, wanted: &score::Wanted) -> Option<score::Rank> {
        let popular = if self.torrent {
            self.seeders
        } else {
            self.grabs
        };
        score::rank(
            wanted,
            &self.title,
            self.size,
            popular,
            self.tmdb,
            self.imdb,
        )
    }
    pub(crate) fn rank_season(&self, wanted: &season::Season) -> Option<score::Rank> {
        let popular = if self.torrent {
            self.seeders
        } else {
            self.grabs
        };
        season::rank(wanted, &self.title, self.size, popular)
    }
    pub(crate) fn download(&self) -> Option<(&str, &str)> {
        self.links
            .first()
            .map(|l| (l.link.as_str(), l.file.as_str()))
    }
}
/// The opaque parts of a Prowlarr download link. The API key in the original is dropped.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Download {
    link: String,
    file: String,
}

#[derive(Clone, Debug)]
pub(crate) enum Search {
    Movie(score::Wanted),
    Season(season::Season),
    Audiobook(String),
}
impl Search {
    pub(crate) fn category(&self) -> u32 {
        match self {
            Self::Movie(_) => MOVIES,
            Self::Season(_) => TV,
            Self::Audiobook(_) => AUDIOBOOKS,
        }
    }
    /// Best query first. Prowlarr silently skips an indexer when a query carries an ID or a
    /// `{Year:}` it does not support, so each query only uses what this indexer lists.
    fn plan(&self, indexer: &Indexer) -> Vec<(&'static str, String, bool)> {
        match self {
            Self::Movie(m) => {
                let mut plan = Vec::new();
                match (m.tmdb, m.imdb) {
                    (Some(id), _) if indexer.movie.contains("tmdbid") => {
                        plan.push(("movie", format!("{{TmdbId:{id}}}"), true));
                    }
                    (_, Some(id)) if indexer.movie.contains("imdbid") => {
                        plan.push(("movie", format!("{{ImdbId:tt{id:07}}}"), true));
                    }
                    _ => (),
                }
                let text = score::words(&m.title).join(" ");
                plan.push(("search", format!("{text} {}", m.year), false));
                plan
            }
            Self::Season(s) => {
                let mut plan = Vec::new();
                let text = score::words(s.titles.first().map_or("", |t| t)).join(" ");
                if let Some(n) = s.single {
                    return vec![("search", format!("{text} S{:02}E{n:02}", s.season), false)];
                }
                if let Some(id) = s
                    .tvdb
                    .filter(|_| indexer.tv.contains("tvdbid") && indexer.tv.contains("season"))
                {
                    plan.push((
                        "tvsearch",
                        format!("{{TvdbId:{id}}}{{Season:{}}}", s.season),
                        true,
                    ));
                }
                plan.push(("search", format!("{text} S{:02}", s.season), false));
                plan.push(("search", format!("{text} complete"), false));
                plan
            }
            Self::Audiobook(text) => vec![("search", plain(text), false)],
        }
    }
    pub(crate) fn wants(&self, r: &Release) -> bool {
        match self {
            Self::Movie(m) => r.rank(m).is_some(),
            Self::Season(s) => r.rank_season(s).is_some(),
            Self::Audiobook(_) => score::audiobook(&r.title, r.size),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) found: usize,
    pub(crate) trouble: Option<Trouble>,
}
impl Report {
    pub(crate) fn note(&self) -> Option<String> {
        let what = match self.trouble? {
            Trouble::Slow => "didn't answer in time",
            Trouble::Resting => "is resting after a rate limit",
            Trouble::Unavailable => "is failing in Prowlarr",
            Trouble::Unreachable => "couldn't be reached",
            _ => "couldn't be searched",
        };
        Some(format!("{} {what}.", self.name))
    }
}
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// Wanted releases only, one per info hash.
    pub(crate) releases: Vec<Release>,
    pub(crate) reports: Vec<Report>,
}
impl Found {
    pub(crate) fn notes(&self) -> Vec<String> {
        self.reports.iter().filter_map(Report::note).collect()
    }
}

type Timed<T> = (Instant, T);
type Query = (u32, &'static str, String, u32);
#[derive(Default)]
struct Shared {
    indexers: Option<Timed<Vec<Indexer>>>,
    results: HashMap<Query, Timed<Vec<Release>>>,
    torrents: HashMap<(u32, Download), Timed<torrent::Torrent>>,
    resting: HashMap<u32, Instant>,
    turns: HashMap<u32, Arc<tokio::sync::Mutex<()>>>,
}
static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Default::default);
fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn short(raw: &str, max: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}
/// Braces are Prowlarr's query syntax and must never come from typed text.
fn plain(raw: &str) -> String {
    short(&raw.replace(['{', '}'], " "), 200)
}

#[derive(Clone)]
pub(crate) struct Prowlarr {
    http: Client,
    base: Url,
    key: reqwest::header::HeaderValue,
    /// Usenet indexers only help movies and TV when TorBox can download from them.
    usenet: bool,
}

struct Reply {
    status: StatusCode,
    location: Option<String>,
    body: Vec<u8>,
}

impl Prowlarr {
    pub(crate) fn new() -> Result<Self, Trouble> {
        let read = |name: &str| std::env::var(name).unwrap_or_default().trim().to_owned();
        let (address, key) = (
            read("REQUEST_PROWLARR_URL"),
            read("REQUEST_PROWLARR_API_KEY"),
        );
        if address.is_empty() || key.is_empty() {
            return Err(Trouble::NotSet);
        }
        let mut key =
            reqwest::header::HeaderValue::from_str(&key).map_err(|_| Trouble::KeyRefused)?;
        key.set_sensitive(true);
        Ok(Self {
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(5))
                .timeout(EACH)
                .build()
                .map_err(|_| Trouble::Unexpected)?,
            base: address_of(&address)?,
            key,
            usenet: crate::debrid::usenet::available(),
        })
    }

    /// One retry, and only when the connection itself failed. A timed-out search is still
    /// running inside Prowlarr, so repeating it would query the indexer twice.
    async fn get(
        &self,
        path: &str,
        query: &[(&str, String)],
        max: usize,
    ) -> Result<Reply, Trouble> {
        let url = self.base.join(path).map_err(|_| Trouble::BadAddress)?;
        let mut again = true;
        loop {
            let sent = self
                .http
                .get(url.clone())
                .header("X-Api-Key", self.key.clone())
                .query(query)
                .send()
                .await;
            let mut response = match sent {
                Ok(r) => r,
                Err(e) if e.is_timeout() && !e.is_connect() => return Err(Trouble::Slow),
                Err(_) if again => {
                    again = false;
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    continue;
                }
                Err(_) => return Err(Trouble::Unreachable),
            };
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let wait = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS {
                return Err(self.rested(path, query, wait));
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(Trouble::KeyRefused);
            }
            let mut body = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) if body.len() + chunk.len() <= max => {
                        body.extend_from_slice(&chunk);
                    }
                    Ok(Some(_)) => return Err(Trouble::Unexpected),
                    Ok(None) => break,
                    Err(e) if e.is_timeout() => return Err(Trouble::Slow),
                    Err(_) => return Err(Trouble::Unreachable),
                }
            }
            return Ok(Reply {
                status,
                location,
                body,
            });
        }
    }
    fn rested(&self, path: &str, query: &[(&str, String)], wait: Option<u64>) -> Trouble {
        let id = query
            .iter()
            .find(|(k, _)| *k == "indexerIds")
            .and_then(|(_, v)| v.parse().ok())
            .or_else(|| path.split('/').next()?.parse().ok());
        if let Some(id) = id {
            let wait = Duration::from_secs(wait.unwrap_or(300).clamp(30, 6 * 3600));
            shared().resting.insert(id, Instant::now() + wait);
        }
        Trouble::Resting
    }
    async fn json(&self, path: &str, query: &[(&str, String)]) -> Result<Value, Trouble> {
        let reply = self.get(path, query, MAX_RESULTS).await?;
        match reply.status {
            s if s.is_success() => {
                serde_json::from_slice(&reply.body).map_err(|_| Trouble::Unexpected)
            }
            s if s.is_redirection() => Err(Trouble::Redirected),
            // Prowlarr answers 400 when every chosen indexer is paused.
            StatusCode::BAD_REQUEST => Err(Trouble::Unavailable),
            _ => Err(Trouble::Unexpected),
        }
    }

    async fn paused(&self) -> Result<HashMap<u64, String>, Trouble> {
        let rows = self.json("api/v1/indexerstatus", &[]).await?;
        Ok(rows
            .as_array()
            .ok_or(Trouble::Unexpected)?
            .iter()
            .filter_map(|r| {
                Some((
                    r["indexerId"].as_u64()?,
                    short(r["disabledTill"].as_str()?, 40),
                ))
            })
            .collect())
    }
    pub(crate) async fn indexers(&self, fresh: bool) -> Result<Vec<Indexer>, Trouble> {
        if !fresh
            && let Some((at, rows)) = &shared().indexers
            && at.elapsed() < KEEP_INDEXERS
        {
            return Ok(rows.clone());
        }
        let (rows, paused) = tokio::try_join!(self.json("api/v1/indexer", &[]), self.paused())?;
        let mut rows: Vec<_> = rows
            .as_array()
            .ok_or(Trouble::Unexpected)?
            .iter()
            .filter_map(Indexer::read)
            .collect();
        for row in &mut rows {
            row.paused = paused.get(&u64::from(row.id)).cloned();
        }
        shared().indexers = Some((Instant::now(), rows.clone()));
        Ok(rows)
    }

    /// Searches `only` these indexers, or all enabled ones, and never waits past `budget`.
    pub(crate) async fn search(
        &self,
        search: Search,
        only: Option<&[u32]>,
        budget: Duration,
    ) -> Result<Found, Trouble> {
        let deadline = tokio::time::Instant::now() + budget;
        let category = search.category();
        let indexers = tokio::time::timeout_at(deadline, self.indexers(false))
            .await
            .map_err(|_| Trouble::Slow)??;
        let mut found = Found::default();
        let mut running = HashMap::new();
        let mut tasks = tokio::task::JoinSet::new();
        for indexer in indexers {
            if only.is_some_and(|ids| !ids.contains(&indexer.id))
                || !indexer.enabled
                || !indexer.searchable
                || !indexer.covers(category)
                || (category != AUDIOBOOKS && !indexer.torrent && !self.usenet)
            {
                continue;
            }
            if indexer.paused.is_some() {
                found.reports.push(Report {
                    id: indexer.id,
                    name: indexer.name,
                    found: 0,
                    trouble: Some(Trouble::Unavailable),
                });
                continue;
            }
            running.insert(indexer.id, indexer.name.clone());
            let (client, search) = (self.clone(), search.clone());
            tasks.spawn(async move {
                let result = client.one(&indexer, &search).await;
                (indexer.id, result)
            });
        }
        let mut all = Vec::new();
        while let Ok(Some(done)) = tokio::time::timeout_at(deadline, tasks.join_next()).await {
            let Ok((id, (rows, trouble))) = done else {
                continue;
            };
            if let Some(name) = running.remove(&id) {
                found.reports.push(Report {
                    id,
                    name,
                    found: rows.len(),
                    trouble,
                });
            }
            all.extend(rows);
        }
        tasks.abort_all();
        found
            .reports
            .extend(running.into_iter().map(|(id, name)| Report {
                id,
                name,
                found: 0,
                trouble: Some(Trouble::Slow),
            }));
        // An empty answer may be a failure Prowlarr swallowed, so ask what it paused since.
        if found
            .reports
            .iter()
            .any(|r| r.found == 0 && r.trouble.is_none())
            && let Ok(Ok(paused)) =
                tokio::time::timeout(Duration::from_secs(3), self.paused()).await
        {
            for r in &mut found.reports {
                if r.found == 0 && r.trouble.is_none() && paused.contains_key(&u64::from(r.id)) {
                    r.trouble = Some(Trouble::Unavailable);
                    let mut shared = shared();
                    shared.results.retain(|q, _| q.0 != r.id);
                    shared.indexers = None;
                }
            }
        }
        // When Prowlarr itself is down, say that instead of blaming each indexer.
        for whole in [Trouble::Unreachable, Trouble::KeyRefused] {
            let mut tried = found
                .reports
                .iter()
                .filter(|r| !matches!(r.trouble, Some(Trouble::Unavailable | Trouble::Resting)))
                .peekable();
            if tried.peek().is_some() && tried.all(|r| r.trouble == Some(whole)) {
                shared().indexers = None;
                return Err(whole);
            }
        }
        found.reports.sort_by(|a, b| a.name.cmp(&b.name));
        found.releases = distinct(all);
        Ok(found)
    }

    async fn one(&self, indexer: &Indexer, search: &Search) -> (Vec<Release>, Option<Trouble>) {
        let turn = shared().turns.entry(indexer.id).or_default().clone();
        let _turn = turn.lock().await;
        for (kind, query, by_id) in search.plan(indexer) {
            match self
                .ask(indexer, kind, query, by_id, search.category())
                .await
            {
                Ok(mut rows) => {
                    rows.retain(|r| search.wants(r));
                    if !rows.is_empty() {
                        return (rows, None);
                    }
                }
                Err(trouble) => return (vec![], Some(trouble)),
            }
        }
        (vec![], None)
    }
    async fn ask(
        &self,
        indexer: &Indexer,
        kind: &'static str,
        query: String,
        by_id: bool,
        category: u32,
    ) -> Result<Vec<Release>, Trouble> {
        let cached = (indexer.id, kind, query.clone(), category);
        {
            let mut shared = shared();
            shared.results.retain(|_, (at, _)| at.elapsed() < KEEP);
            if let Some((_, rows)) = shared.results.get(&cached) {
                return Ok(rows.clone());
            }
            if shared
                .resting
                .get(&indexer.id)
                .is_some_and(|t| *t > Instant::now())
            {
                return Err(Trouble::Resting);
            }
        }
        let data = self
            .json(
                "api/v1/search",
                &[
                    ("query", query),
                    ("type", kind.into()),
                    ("categories", category.to_string()),
                    ("indexerIds", indexer.id.to_string()),
                    ("limit", "100".into()),
                ],
            )
            .await?;
        let rows: Vec<_> = data
            .as_array()
            .ok_or(Trouble::Unexpected)?
            .iter()
            .take(500)
            .filter(|r| r["indexerId"] == indexer.id)
            .filter_map(|r| self.release(r, indexer, by_id))
            .collect();
        let mut shared = shared();
        if shared.results.len() >= 200 {
            shared.results.clear();
        }
        shared
            .results
            .insert(cached, (Instant::now(), rows.clone()));
        Ok(rows)
    }

    fn release(&self, row: &Value, indexer: &Indexer, by_id: bool) -> Option<Release> {
        let title = short(row["title"].as_str()?, 400);
        let urls = ["magnetUrl", "downloadUrl", "guid"].map(|k| row[k].as_str().unwrap_or(""));
        let torrent = row["protocol"] == "torrent";
        let hash = row["infoHash"]
            .as_str()
            .and_then(torrent::info_hash)
            .or_else(|| urls.iter().find_map(|u| torrent::magnet(u)))
            .filter(|_| torrent);
        (!title.is_empty()).then(|| Release {
            indexer: indexer.name.clone(),
            indexer_id: indexer.id,
            torrent,
            title,
            size: row["size"].as_u64().unwrap_or(0),
            seeders: row["seeders"].as_u64().unwrap_or(0),
            grabs: row["grabs"].as_u64().unwrap_or(0),
            tmdb: row["tmdbId"].as_u64().unwrap_or(0),
            imdb: row["imdbId"].as_u64().unwrap_or(0),
            hash,
            by_id,
            private: indexer.private,
            trackers: if indexer.private {
                vec![]
            } else {
                urls.iter()
                    .map(|u| torrent::trackers(u))
                    .find(|t| !t.is_empty())
                    .unwrap_or_default()
            },
            // The guid is usually an outside web page, so it never becomes a download.
            links: urls[..2]
                .iter()
                .filter_map(|u| download_link(&self.base, indexer.id, u))
                .collect(),
        })
    }

    /// One file through Prowlarr's download link: its bytes, or the address it points to.
    pub(crate) async fn download(
        &self,
        indexer: u32,
        link: String,
        file: String,
        max: usize,
    ) -> Result<(Vec<u8>, Option<String>), Trouble> {
        let turn = shared().turns.entry(indexer).or_default().clone();
        let _turn = turn.lock().await;
        if shared()
            .resting
            .get(&indexer)
            .is_some_and(|t| *t > Instant::now())
        {
            return Err(Trouble::Resting);
        }
        let query = [("link", link), ("file", file)];
        let reply = self
            .get(&format!("{indexer}/download"), &query, max)
            .await?;
        if reply.status.is_redirection() {
            return Ok((vec![], Some(reply.location.ok_or(Trouble::Unexpected)?)));
        }
        if !reply.status.is_success() {
            return Err(Trouble::Unavailable);
        }
        Ok((reply.body, None))
    }

    /// Finds a missing hash through Prowlarr's own download link. The request always goes to
    /// the configured address, and a redirect is only ever read, never followed.
    pub(crate) async fn resolve(&self, r: &Release) -> Option<torrent::Torrent> {
        if r.private {
            return None;
        }
        let turn = shared().turns.entry(r.indexer_id).or_default().clone();
        let _turn = turn.lock().await;
        for link in &r.links {
            let cached = (r.indexer_id, link.clone());
            {
                let mut shared = shared();
                shared.torrents.retain(|_, (at, _)| at.elapsed() < KEEP);
                if let Some((_, t)) = shared.torrents.get(&cached) {
                    return Some(t.clone());
                }
                if shared
                    .resting
                    .get(&r.indexer_id)
                    .is_some_and(|t| *t > Instant::now())
                {
                    return None;
                }
            }
            let query = [("link", link.link.clone()), ("file", link.file.clone())];
            let reply = self
                .get(&format!("{}/download", r.indexer_id), &query, MAX_TORRENT)
                .await
                .ok()?;
            let found = if reply.status.is_redirection() {
                reply.location.as_deref().and_then(|link| {
                    Some(torrent::Torrent {
                        hash: torrent::magnet(link)?,
                        files: vec![],
                        trackers: torrent::trackers(link),
                    })
                })
            } else if reply.status.is_success() {
                torrent::parse(&reply.body)
            } else {
                None
            };
            if let Some(t) = found {
                shared()
                    .torrents
                    .insert(cached, (Instant::now(), t.clone()));
                return Some(t);
            }
        }
        None
    }
}

/// A fixed address chosen by whoever runs Request, so a private host name over HTTP is fine.
fn address_of(raw: &str) -> Result<Url, Trouble> {
    let mut url = Url::parse(raw).map_err(|_| Trouble::BadAddress)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Trouble::BadAddress);
    }
    // Keep a URL base such as /prowlarr when joining paths.
    let path = format!("{}/", url.path().trim_end_matches('/'));
    url.set_path(&path);
    Ok(url)
}

fn download_link(base: &Url, indexer: u32, raw: &str) -> Option<Download> {
    let url = Url::parse(raw).ok()?;
    let expected = format!("{}{indexer}/download", base.path());
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str() != base.host_str()
        || url.path() != expected
    {
        return None;
    }
    let get = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .filter(|v| !v.is_empty())
    };
    Some(Download {
        link: get("link")?,
        file: get("file")?,
    })
}

/// One entry per info hash, keeping the best-seeded copy and any ID match.
fn distinct(rows: Vec<Release>) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    for r in rows {
        match out.iter_mut().find(|o| {
            (r.hash.is_some() && o.hash == r.hash)
                || (!r.torrent && !o.torrent && o.title == r.title && o.size == r.size)
        }) {
            Some(old) => {
                let by_id = old.by_id || r.by_id;
                if (r.seeders, r.grabs) > (old.seeders, old.grabs) {
                    *old = r;
                }
                old.by_id = by_id;
            }
            None => out.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn indexer(params: &[&str]) -> Indexer {
        Indexer::read(
            &json!({"id":3,"name":"One","enable":true,"protocol":"torrent",
            "fields":[{"name":"password","value":"hidden"}],
            "capabilities":{"movieSearchParams":params,"tvSearchParams":params,
                "categories":[{"id":2000,"subCategories":[{"id":2040}]},{"id":3000,"subCategories":[{"id":3010}]}]}}),
        )
        .unwrap()
    }
    #[test]
    fn asks_only_what_an_indexer_supports() {
        let movie = Search::Movie(score::Wanted {
            title: "It's Late".into(),
            year: 2024,
            tmdb: Some(9),
            imdb: Some(42),
            ..Default::default()
        });
        let text = ("search", "its late 2024".to_owned(), false);
        let plan = |p: &[&str]| movie.plan(&indexer(p));
        assert_eq!(
            plan(&["q", "imdbId", "tmdbId"]),
            [("movie", "{TmdbId:9}".into(), true), text.clone()]
        );
        assert_eq!(
            plan(&["q", "imdbId"]),
            [("movie", "{ImdbId:tt0000042}".into(), true), text.clone()]
        );
        assert_eq!(plan(&["q"]), [text]);
        let tv = Search::Season(season::Season {
            titles: vec!["Show".into()],
            season: 2,
            tvdb: Some(5),
            ..Default::default()
        });
        assert_eq!(
            tv.plan(&indexer(&["tvdbId", "season"]))[0].1,
            "{TvdbId:5}{Season:2}"
        );
        assert_eq!(
            tv.plan(&indexer(&["q"]))[0].1,
            "Show S02".to_lowercase().replace("s02", "S02")
        );
        let typed = Search::Audiobook("a {TmdbId:1} b".into());
        assert!(!typed.plan(&indexer(&[]))[0].1.contains('{'));
    }
    #[test]
    fn categories_and_secrets() {
        let one = indexer(&[]);
        assert!(one.covers(MOVIES) && !one.covers(TV));
        assert!(!format!("{one:?}").contains("hidden"));
    }
    #[test]
    fn only_prowlarrs_own_links() {
        for (base, link, ok) in [
            (
                "http://p:9696",
                "http://p:9696/3/download?apikey=k&link=L&file=F",
                true,
            ),
            (
                "http://p:9696/sub",
                "http://p:9696/sub/3/download?link=L&file=F",
                true,
            ),
            (
                "http://p:9696",
                "http://other:9696/3/download?link=L&file=F",
                false,
            ),
            (
                "http://p:9696",
                "http://p:9696/4/download?link=L&file=F",
                false,
            ),
            (
                "http://p:9696",
                "http://p:9696/api/v1/system/shutdown?link=L&file=F",
                false,
            ),
            (
                "http://p:9696",
                "http://p@other/3/download?link=L&file=F",
                false,
            ),
            ("http://p:9696", "file:///3/download?link=L&file=F", false),
        ] {
            let found = download_link(&address_of(base).unwrap(), 3, link);
            assert_eq!(found.is_some(), ok, "{link}");
            assert!(!format!("{found:?}").contains("apikey"));
        }
    }
    #[test]
    fn addresses() {
        assert_eq!(address_of("http://p:9696").unwrap().path(), "/");
        assert_eq!(address_of("https://x/p").unwrap().path(), "/p/");
        for bad in ["p:9696", "ftp://p", "http://u:p@h", "http://h/?a=1", ""] {
            assert!(address_of(bad).is_err(), "{bad}");
        }
    }
}
