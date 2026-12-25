//! One click for operator-approved movie and TV sources. No free-form URLs or hashes from clients.
pub(crate) mod asks;
pub(crate) mod done;
pub(crate) mod finale;
pub(crate) mod follow;
pub(crate) mod keep;
pub(crate) mod lost;
pub(crate) mod quality;
pub(crate) mod shows;
pub(crate) mod watched;
use super::*;
use crate::{
    prowlarr::{
        self, Prowlarr, Release,
        score::{self, Quality, Rank, Wanted},
        season::{self, Season},
    },
    stream,
};
use axum::response::{IntoResponse, Response};
use std::{
    collections::{HashMap, HashSet},
    env,
};

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const OFF: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const NZB_GONE: StatusCode = StatusCode::NOT_FOUND;
const PLAN: &str = "TorBox refused Usenet. It needs the TorBox Pro plan.";
const REVIEW: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
pub(crate) const CLOUD: &str = "Existing TorBox library (read only)";
static CLAIM: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// One request changes things at a time. Two people asking at once simply take turns.
async fn turn() -> Result<tokio::sync::MutexGuard<'static, ()>, StatusCode> {
    tokio::time::timeout(Duration::from_secs(40), CLAIM.lock())
        .await
        .map_err(|_| StatusCode::LOCKED)
}

pub(crate) fn enabled() -> bool {
    configured()
        && stream::enabled()
        && env::var("REQUEST_ENABLE_CINEMA").as_deref() == Ok("true")
        && env::var("REQUEST_ENABLE_MOVIE_REQUESTS").as_deref() == Ok("true")
}

/// Indexers the household approved. Empty means movie search stays inside TorBox.
pub(crate) fn approved_indexers() -> Result<Vec<u32>, StatusCode> {
    approved("REQUEST_MOVIE_INDEXERS")
}
pub(crate) fn approved(setting: &str) -> Result<Vec<u32>, StatusCode> {
    let raw = env::var(setting).unwrap_or_default();
    if raw.trim().is_empty() {
        return Ok(vec![]);
    }
    let ids = raw
        .split(',')
        .map(|s| s.trim().parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| OFF)?;
    if ids.contains(&0) || ids.len() > 20 {
        return Err(OFF);
    }
    Ok(ids)
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Movie {
    title: String,
    year: i64,
    tmdb: Option<u64>,
    #[serde(default)]
    poll: bool,
    /// The person rejected the current copy and asked for the next one.
    #[serde(default)]
    next: bool,
    /// "2160p", "1080p" or "720p". Without it, what the household usually wants.
    #[serde(default)]
    quality: Option<String>,
    /// With `next`: swap a copy that works for one in this quality. Without such a copy, nothing
    /// changes.
    #[serde(default)]
    switch: bool,
}

/// What a release must turn out to be.
#[derive(Clone)]
enum Goal {
    Movie(Wanted),
    Season(Season),
}
impl Goal {
    fn rank(&self, r: &Release) -> Option<Rank> {
        match self {
            Self::Movie(w) => r.rank(w),
            Self::Season(s) => r.rank_season(s),
        }
    }
    fn search(&self) -> prowlarr::Search {
        match self {
            Self::Movie(w) => prowlarr::Search::Movie(w.clone()),
            Self::Season(s) => prowlarr::Search::Season(s.clone()),
        }
    }
    /// TV uses the movie indexers unless it has its own list.
    fn indexers(&self) -> Result<Vec<u32>, StatusCode> {
        if matches!(self, Self::Season(_)) {
            let own = approved("REQUEST_TV_INDEXERS")?;
            if !own.is_empty() {
                return Ok(own);
            }
        }
        approved_indexers()
    }
    fn matched(&self, by_id: bool) -> String {
        match (self, by_id) {
            (Self::Movie(_), true) => "Movie ID, title and year",
            (Self::Movie(_), false) => "Title and year",
            (Self::Season(_), true) => "Show ID, title and season",
            (Self::Season(_), false) => "Title and season",
        }
        .into()
    }
    /// Judges a file list. Some(false) is usable, but with an episode missing.
    fn holds(&self, files: &[(String, u64)]) -> Option<bool> {
        match self {
            Self::Movie(w) => holds_movie(w, files).then_some(true),
            Self::Season(s) => season::episodes(s, files).map(|(_, missing)| missing.is_empty()),
        }
    }
}
/// One request, whichever kind it is.
struct Ask {
    goal: Goal,
    title: String,
    media: &'static str,
    /// Recorded with the transfer. Also finds movie transfers from before choices were kept.
    rights: String,
    tmdb: Option<u64>,
    poll: bool,
    next: bool,
    /// The quality to look for first.
    want: Option<Quality>,
    /// Nothing but this quality will do, because the copy in Jellyfin works.
    only: Option<Quality>,
}
impl Ask {
    /// Whether Request already has a copy on the way.
    async fn working(&self, db: &SqlitePool, shelf: &Shelf<'_>) -> Result<bool, StatusCode> {
        Ok(match shelf.first("used").await? {
            Some(used) => owner(db, self.media, &used.hash).await?.is_some(),
            None => false,
        })
    }
}

/// An answer the person can act on. `next` says another release is ready to try.
#[derive(Default)]
pub(crate) struct Refusal {
    status: StatusCode,
    message: Option<String>,
    next: Option<Value>,
    /// The published copy itself is the problem, so offer to replace it.
    replaceable: bool,
    /// TorBox let this copy go and can't bring the same one back.
    gone: bool,
    /// This attempt is finished. Asking again would tell about the copy that was there before.
    over: bool,
    /// Nothing was wrong and nothing changed.
    unchanged: bool,
}
impl From<StatusCode> for Refusal {
    fn from(status: StatusCode) -> Self {
        Self {
            status,
            ..Default::default()
        }
    }
}
impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self.message {
            None => self.status.into_response(),
            Some(message) => (
                self.status,
                Json(json!({"message":message,"next":self.next,"replaceable":self.replaceable})),
            )
                .into_response(),
        }
    }
}
fn refuse(status: StatusCode, message: impl Into<String>) -> Refusal {
    Refusal {
        status,
        message: Some(message.into()),
        ..Default::default()
    }
}
/// What is in Jellyfin now: Request's own number for it, and the transfer behind it.
#[derive(Clone, Copy, Debug, sqlx::FromRow)]
struct Shown {
    id: i64,
    transfer: i64,
}

#[derive(Clone, Debug, sqlx::FromRow)]
struct Choice {
    hash: String,
    name: String,
    source: String,
    quality: String,
    size: i64,
    seeders: Option<i64>,
    matched: String,
    checked: bool,
    remote_id: Option<i64>,
    via: String,
}
impl Choice {
    fn show(&self) -> Value {
        json!({"name":self.name,"source":self.source,"quality":self.quality,"size":self.size,
            "seeders":self.seeders,"matched":self.matched,"cached":self.kind()==Kind::Torrent,
            "checked":self.checked,"via":self.via})
    }
    fn kind(&self) -> Kind {
        if self.via == "usenet" {
            Kind::Usenet
        } else {
            Kind::Torrent
        }
    }
}

/// The ranked releases for one title and year.
struct Shelf<'a> {
    db: &'a SqlitePool,
    key: String,
    year: i64,
    /// Offered before the others.
    want: Option<Quality>,
}
const COLUMNS: &str = "hash,name,source,quality,size,seeders,matched,checked,remote_id,via";
impl Shelf<'_> {
    async fn first(&self, state: &str) -> Result<Option<Choice>, StatusCode> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM movie_choices WHERE title_key=? AND release_year=? AND state=?
             AND (state!='ready' OR updated_at>unixepoch()-86400)
             ORDER BY quality!=?,position,id LIMIT 1"
        ))
        .bind(&self.key)
        .bind(self.year)
        .bind(state)
        .bind(self.want.map_or("", Quality::label))
        .fetch_optional(self.db)
        .await
        .map_err(|_| DB)
    }
    async fn mark(&self, hash: &str, state: &str) -> Result<(), StatusCode> {
        sqlx::query(
            "UPDATE movie_choices SET state=?,updated_at=unixepoch()
             WHERE title_key=? AND release_year=? AND hash=?",
        )
        .bind(state)
        .bind(&self.key)
        .bind(self.year)
        .bind(hash)
        .execute(self.db)
        .await
        .map_err(|_| DB)?;
        Ok(())
    }
    /// Only one release at a time is in use.
    async fn take(&self, hash: &str) -> Result<(), StatusCode> {
        sqlx::query(
            "UPDATE movie_choices SET state=CASE WHEN hash=? THEN 'used' ELSE 'failed' END,
             updated_at=unixepoch() WHERE title_key=? AND release_year=? AND (hash=? OR state='used')",
        )
        .bind(hash)
        .bind(&self.key)
        .bind(self.year)
        .bind(hash)
        .execute(self.db)
        .await
        .map_err(|_| DB)?;
        Ok(())
    }
    /// Whether another copy is on its way to take over from the one in Jellyfin.
    async fn moving(&self, media: &str, shown: Option<Shown>) -> Result<bool, StatusCode> {
        let (Some(shown), Some(used)) = (shown, self.first("used").await?) else {
            return Ok(false);
        };
        let id = owner(self.db, media, &used.hash).await?;
        Ok(id.is_some_and(|id| id != shown.transfer))
    }
    /// The new copy came to nothing. True when the one still in Jellyfin works and counts again.
    async fn stay(&self, shown: Option<Shown>) -> Result<bool, StatusCode> {
        let Some(shown) = shown else {
            return Ok(false);
        };
        let back = sqlx::query(
            "UPDATE movie_choices SET state='used',updated_at=unixepoch()
             WHERE title_key=? AND release_year=? AND hash=
             (SELECT substr(fingerprint,4) FROM debrid_transfers WHERE id=? AND state='ready')",
        )
        .bind(&self.key)
        .bind(self.year)
        .bind(shown.transfer)
        .execute(self.db)
        .await
        .map_err(|_| DB)?;
        Ok(back.rows_affected() == 1)
    }
    /// The best known copy in each quality, so a person can see what there is to choose from.
    async fn options(&self) -> Vec<Value> {
        let rows: Vec<(String, i64, String)> = sqlx::query_as(
            "SELECT quality,size,via FROM movie_choices WHERE title_key=? AND release_year=?
             AND (state='used' OR (state='ready' AND updated_at>unixepoch()-86400))
             ORDER BY state!='used',position,id",
        )
        .bind(&self.key)
        .bind(self.year)
        .fetch_all(self.db)
        .await
        .unwrap_or_default();
        Quality::CHOICES
            .iter()
            .filter_map(|q| rows.iter().find(|r| r.0 == q.label()))
            .map(|(quality, size, via)| json!({"quality":quality,"size":size,"via":via}))
            .collect()
    }
    /// Bad copies stay out. A release TorBox could not add gets another chance after a day.
    async fn avoid(&self) -> Result<HashSet<String>, StatusCode> {
        Ok(sqlx::query_scalar(
            "SELECT hash FROM movie_choices WHERE title_key=? AND release_year=?
             AND (state='rejected' OR (state='failed' AND updated_at>unixepoch()-86400))",
        )
        .bind(&self.key)
        .bind(self.year)
        .fetch_all(self.db)
        .await
        .map_err(|_| DB)?
        .into_iter()
        .collect())
    }
    async fn fill(&self, choices: &[Choice]) -> Result<(), StatusCode> {
        let mut tx = self.db.begin().await.map_err(|_| DB)?;
        sqlx::query(
            "DELETE FROM movie_choices WHERE title_key=? AND release_year=? AND state='ready'",
        )
        .bind(&self.key)
        .bind(self.year)
        .execute(&mut *tx)
        .await
        .map_err(|_| DB)?;
        for (n, c) in choices.iter().enumerate() {
            sqlx::query(
                "INSERT INTO movie_choices(title_key,release_year,position,hash,name,source,quality,
                 size,seeders,matched,checked,remote_id,via,state) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,'ready')
                 ON CONFLICT(title_key,release_year,hash) DO UPDATE SET position=excluded.position,
                 state='ready',remote_id=excluded.remote_id,updated_at=unixepoch()",
            )
            .bind(&self.key)
            .bind(self.year)
            .bind(n as i64)
            .bind(&c.hash)
            .bind(&c.name)
            .bind(&c.source)
            .bind(&c.quality)
            .bind(c.size)
            .bind(c.seeders)
            .bind(&c.matched)
            .bind(c.checked)
            .bind(c.remote_id)
            .bind(&c.via)
            .execute(&mut *tx)
            .await
            .map_err(|_| DB)?;
        }
        tx.commit().await.map_err(|_| DB)
    }
    /// Adds the next option to a refusal, so the page can offer it.
    async fn offer(&self, mut refusal: Refusal) -> Refusal {
        refusal.next = self.first("ready").await.ok().flatten().map(|c| c.show());
        refusal
    }
}

impl Movie {
    fn wanted(&self) -> Wanted {
        Wanted {
            title: self.title.clone(),
            year: self.year,
            tmdb: self.tmdb,
            ..Default::default()
        }
    }

    fn only_video(&self, files: &Value) -> Option<i64> {
        let rows = files.as_array()?;
        let at = score::sole_video(&self.wanted(), &listed(&json!({"files":files})))?;
        rows.get(at)?["id"].as_i64().filter(|id| *id >= 0)
    }

    fn choose(&self, files: &Value) -> Option<(Quality, i64, u64)> {
        choose(&self.wanted(), files)
    }
    fn ask(&self, want: Option<Quality>) -> Ask {
        Ask {
            goal: Goal::Movie(Wanted {
                quality: want,
                ..self.wanted()
            }),
            title: self.title.clone(),
            media: "movie",
            rights: format!("Household-approved movie indexers ({})", self.year),
            tmdb: self.tmdb,
            poll: self.poll,
            next: self.next,
            want,
            only: want.filter(|_| self.switch),
        }
    }
}
/// The single full-length video in a file list, or None when it is unsafe or unclear.
fn choose(wanted: &Wanted, files: &Value) -> Option<(Quality, i64, u64)> {
    let files = files.as_array()?;
    let names: Vec<_> = files
        .iter()
        .map(|f| {
            Some((
                f["name"].as_str()?.to_owned(),
                f["size"].as_u64().unwrap_or(0),
            ))
        })
        .collect::<Option<_>>()?;
    if score::unsafe_files(&names).is_some() {
        return None;
    }
    let mut matches = files.iter().filter_map(|f| {
        let name = f["name"].as_str()?;
        let id = f["id"].as_i64().filter(|id| *id >= 0)?;
        let size = f["size"].as_u64().filter(|n| *n >= 10_000_000)?;
        if !stream::movie_filename_matches(name, &wanted.title, wanted.year) {
            return None;
        }
        Some((score::file_quality(wanted, name)?, id, size))
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
/// Whether an item already in the TorBox account is what was asked for.
fn owned(goal: &Goal, item: &Value) -> Option<(bool, Quality, String, u64)> {
    match goal {
        Goal::Movie(wanted) => {
            let (quality, file, size) = choose(wanted, &item["files"])?;
            let name = item["files"]
                .as_array()?
                .iter()
                .find(|f| f["id"] == file)
                .and_then(|f| f["name"].as_str()?.rsplit('/').next())
                .unwrap_or("");
            Some((true, quality, name.to_owned(), size))
        }
        Goal::Season(wanted) => {
            let name = item["name"].as_str()?;
            let rank = season::rank(wanted, name, 0, 0)?;
            let files = listed(item);
            let (_, missing) = season::episodes(wanted, &files)?;
            let size = files.iter().map(|f| f.1).sum();
            Some((missing.is_empty(), rank.quality, name.to_owned(), size))
        }
    }
}

/// The parts of a TorBox cache entry needed to judge a release before adding it.
fn listed(entry: &Value) -> Vec<(String, u64)> {
    entry["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some((
                f["name"].as_str()?.to_owned(),
                f["size"].as_u64().unwrap_or(0),
            ))
        })
        .collect()
}
/// Whether a file list holds exactly one plausible copy of the movie. Small samples are fine.
fn holds_movie(wanted: &Wanted, files: &[(String, u64)]) -> bool {
    score::unsafe_files(files).is_none()
        && files
            .iter()
            .filter(|(name, size)| {
                *size >= 10_000_000
                    && stream::movie_filename_matches(name, &wanted.title, wanted.year)
                    && score::file_quality(wanted, name)
                        .is_some_and(|q| score::plausible_size(q, wanted.minutes, *size))
            })
            .count()
            == 1
}

struct Candidate {
    rank: Rank,
    hash: String,
    files: Vec<(String, u64)>,
    release: Release,
}

impl TorBox {
    pub(super) async fn query(
        &self,
        endpoint: &str,
        params: &[(&str, String)],
    ) -> Result<Value, StatusCode> {
        let res = self
            .http
            .get(self.endpoint(endpoint)?)
            .bearer_auth(&self.key)
            .query(params)
            .send()
            .await
            .map_err(|_| UPSTREAM)?;
        Self::decode_up_to(res, 6_000_000).await
    }

    async fn cloud_matches(
        &self,
        goal: &Goal,
        avoid: &HashSet<String>,
    ) -> Result<Vec<Choice>, StatusCode> {
        let mut choices = Vec::new();
        for page in 0..5 {
            let data = self
                .query(
                    "v1/api/torrents/mylist",
                    &[("limit", "50".into()), ("offset", (page * 50).to_string())],
                )
                .await?;
            let rows = data.as_array().ok_or(UPSTREAM)?;
            for item in rows {
                if item["download_present"] != true {
                    continue;
                }
                if let (Some((whole, quality, name, size)), Some(hash), Some(id)) = (
                    owned(goal, item),
                    item["hash"].as_str().and_then(info_hash),
                    item["id"].as_i64().filter(|n| *n > 0),
                ) && !avoid.contains(&hash)
                {
                    choices.push((
                        (whole, quality),
                        Choice {
                            hash,
                            name: prowlarr::short(&name, 300),
                            source: "Your TorBox library".into(),
                            quality: quality.label().into(),
                            size: size as i64,
                            seeders: None,
                            matched: goal.matched(false),
                            checked: true,
                            remote_id: Some(id),
                            via: "torrent".into(),
                        },
                    ));
                }
            }
            if rows.len() < 50 {
                break;
            }
        }
        choices.sort_by_key(|(quality, c)| (std::cmp::Reverse(*quality), c.remote_id));
        Ok(choices.into_iter().map(|(_, c)| c).collect())
    }

    /// Asks in batches, because TorBox documents about 100 hashes per request.
    pub(crate) async fn cached(
        &self,
        hashes: &[String],
        files: bool,
    ) -> Result<HashMap<String, Vec<(String, u64)>>, StatusCode> {
        let mut found = HashMap::new();
        for batch in hashes.chunks(100) {
            let data = self
                .query(
                    "v1/api/torrents/checkcached",
                    &[
                        ("hash", batch.join(",")),
                        ("format", "list".into()),
                        ("list_files", files.to_string()),
                    ],
                )
                .await?;
            // Nothing cached arrives as null or an empty list.
            for row in data.as_array().into_iter().flatten() {
                if let Some(hash) = row["hash"]
                    .as_str()
                    .or_else(|| row.as_str())
                    .and_then(info_hash)
                    && batch.contains(&hash)
                {
                    found.insert(hash, listed(row));
                }
            }
        }
        Ok(found)
    }

    /// Ranked, cached and inspected releases from the approved indexers, plus notes on trouble.
    async fn indexed(
        &self,
        db: &SqlitePool,
        goal: &Goal,
        avoid: &HashSet<String>,
    ) -> Result<(Vec<Choice>, Vec<String>), Refusal> {
        let ids = goal.indexers()?;
        if ids.is_empty() {
            let why = "Only your TorBox library was checked. Add approved indexers to MOVIE_INDEXERS to search more.";
            return Ok((vec![], vec![why.into()]));
        }
        let down = |t: prowlarr::Trouble| {
            refuse(
                if t == prowlarr::Trouble::NotSet || t == prowlarr::Trouble::BadAddress {
                    OFF
                } else {
                    UPSTREAM
                },
                t.message(),
            )
        };
        let client = Prowlarr::new().map_err(down)?;
        let found = client
            .search(goal.search(), Some(&ids), prowlarr::OVERALL)
            .await
            .map_err(down)?;
        let mut notes = found.notes();
        if super::usenet::enabled() && super::usenet::refused() {
            notes.push(PLAN.into());
        }
        let suitable = found.releases.len();
        let mut private = 0;
        let mut posts: Vec<(Rank, Release)> = Vec::new();
        let mut ready = Vec::new();
        let mut unnamed = Vec::new();
        for r in found.releases {
            let Some(rank) = goal.rank(&r) else {
                continue;
            };
            if !r.torrent {
                posts.push((rank, r));
                continue;
            }
            match r.hash.clone() {
                Some(hash) => ready.push(Candidate {
                    rank,
                    hash,
                    files: vec![],
                    release: r,
                }),
                None if r.private => private += 1,
                None => unnamed.push((rank, r)),
            }
        }
        ready.retain(|c| !avoid.contains(&c.hash));
        ready.sort_by(|a, b| b.rank.cmp(&a.rank));
        ready.truncate(200);
        let hashes: Vec<_> = ready.iter().map(|c| c.hash.clone()).collect();
        let hit = self.cached(&hashes, false).await?;
        ready.retain(|c| hit.contains_key(&c.hash));

        // Each .torrent can count toward an indexer's daily limit, so fetch only a few, and only
        // those that would beat what is already cached.
        unnamed.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some(best) = ready.first() {
            unnamed.retain(|(rank, _)| *rank > best.rank);
        }
        let mut tasks = tokio::task::JoinSet::new();
        for (rank, release) in unnamed.into_iter().take(5) {
            let client = client.clone();
            tasks.spawn(async move { (rank, client.resolve(&release).await, release) });
        }
        let limit = tokio::time::Instant::now() + Duration::from_secs(20);
        let mut opened: Vec<Candidate> = Vec::new();
        while let Ok(Some(done)) = tokio::time::timeout_at(limit, tasks.join_next()).await {
            if let Ok((rank, Some(torrent), release)) = done
                && !avoid.contains(&torrent.hash)
                && !hit.contains_key(&torrent.hash)
                && !opened.iter().any(|c| c.hash == torrent.hash)
                && (torrent.files.is_empty() || score::unsafe_files(&torrent.files).is_none())
            {
                opened.push(Candidate {
                    rank,
                    hash: torrent.hash,
                    files: torrent.files,
                    release,
                });
            }
        }
        tasks.abort_all();
        let hashes: Vec<_> = opened.iter().map(|c| c.hash.clone()).collect();
        let hit = self.cached(&hashes, false).await?;
        opened.retain(|c| hit.contains_key(&c.hash));
        ready.extend(opened);
        ready.sort_by(|a, b| b.rank.cmp(&a.rank));
        ready.truncate(10);

        // Look inside the best ones before adding anything to the account.
        let hashes: Vec<_> = ready.iter().map(|c| c.hash.clone()).collect();
        let mut contents = self.cached(&hashes, true).await?;
        let mut choices: Vec<(Rank, Choice)> = Vec::new();
        for mut c in ready {
            let listed = contents.remove(&c.hash).unwrap_or_default();
            if !listed.is_empty() {
                c.files = listed;
            }
            if c.files.is_empty() {
                // A movie can be checked after it is added. A season is too often incomplete.
                if matches!(goal, Goal::Season(_)) {
                    continue;
                }
            } else if let Some(whole) = goal.holds(&c.files) {
                c.rank.whole = whole;
            } else {
                continue;
            }
            choices.push((
                c.rank.clone(),
                Choice {
                    hash: c.hash,
                    name: c.release.title,
                    source: c.release.indexer,
                    quality: c.rank.quality.label().into(),
                    size: if c.release.size > 0 {
                        c.release.size
                    } else {
                        c.files.iter().map(|f| f.1).sum()
                    } as i64,
                    seeders: Some(c.release.seeders as i64),
                    matched: goal.matched(c.release.by_id),
                    checked: !c.files.is_empty(),
                    remote_id: None,
                    via: "torrent".into(),
                },
            ));
        }
        // Usenet does not depend on seeders, but TorBox may need a few minutes to download it.
        posts.sort_by(|a, b| b.0.cmp(&a.0));
        let mut kept = 0;
        for (rank, r) in posts {
            if kept == 8 {
                break;
            }
            if avoid.contains(&super::usenet::identity(&r)) {
                continue;
            }
            let Some(id) = super::usenet::remember(db, &r).await? else {
                continue;
            };
            kept += 1;
            choices.push((
                rank.clone(),
                Choice {
                    hash: id,
                    quality: rank.quality.label().into(),
                    size: r.size as i64,
                    seeders: None,
                    matched: goal.matched(r.by_id),
                    checked: false,
                    remote_id: None,
                    via: "usenet".into(),
                    name: r.title,
                    source: r.indexer,
                },
            ));
        }
        // Say which of these it was. "Nothing found" alone leaves nothing to act on.
        if choices.is_empty() {
            notes.insert(
                0,
                match suitable {
                    0 => "Your indexers have no matching release.".into(),
                    1 if private == 0 => "One release matched, but TorBox doesn't have it cached.".into(),
                    n if n == private => format!("{n} releases matched, but only on private trackers, which TorBox rarely has cached. Add a public or Usenet indexer."),
                    n => format!("{n} releases matched, but TorBox has no usable cached copy."),
                },
            );
        }
        // Better quality wins. At equal quality a cached torrent plays sooner. A torrent whose
        // contents stay unknown is a last resort.
        choices.sort_by(|(a, x), (b, y)| {
            let blind = |c: &Choice| c.kind() == Kind::Torrent && !c.checked;
            blind(x)
                .cmp(&blind(y))
                .then_with(|| b.level().cmp(&a.level()))
                .then((x.kind() == Kind::Usenet).cmp(&(y.kind() == Kind::Usenet)))
                .then(b.cmp(a))
        });
        Ok((choices.into_iter().map(|(_, c)| c).collect(), notes))
    }
}

/// Records a choice as a transfer, reusing the row of an earlier failed or deleted attempt.
async fn start(
    db: &SqlitePool,
    ask: &Ask,
    client: &TorBox,
    choice: &Choice,
) -> Result<i64, StatusCode> {
    let kind = choice.kind();
    let fingerprint = format!("{}{}", kind.prefix(), choice.hash);
    let owned: Option<(i64, String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT id,state,media_type,remote_id,rights FROM debrid_transfers WHERE fingerprint=?",
    )
    .bind(&fingerprint)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    let spent = match &owned {
        Some((_, _, kind, ..)) if kind != ask.media => return Err(StatusCode::CONFLICT),
        Some((id, state, ..)) if state != "failed" && state != "deleted" => return Ok(*id),
        Some((id, ..)) => Some(*id),
        None => None,
    };
    // An expired entry of Request's own can stay in the account without its files. It would stand
    // in the way of the same release. Usually there is none, and TorBox says so.
    if let Some((_, _, _, Some(remote), rights)) = &owned
        && kind == Kind::Torrent
        && choice.remote_id.is_none()
        && rights != CLOUD
    {
        let _ = client.remove(kind, *remote).await;
    }
    // Read the NZB before claiming anything, so a failed fetch leaves no trace.
    let nzb = match kind {
        Kind::Usenet => Some(super::usenet::fetch(db, &choice.hash).await.map_err(
            |e| match e {
                super::usenet::Trouble::Limited => StatusCode::TOO_MANY_REQUESTS,
                super::usenet::Trouble::Unreachable => NZB_GONE,
                super::usenet::Trouble::Bad => StatusCode::UNPROCESSABLE_ENTITY,
            },
        )?),
        Kind::Torrent => None,
    };
    let (rights, state) = match choice.remote_id {
        Some(_) => (CLOUD, "ready"),
        None => (ask.rights.as_str(), "submitting"),
    };
    let id = if let Some(id) = spent {
        let row = sqlx::query(
            "UPDATE debrid_transfers SET title=?,rights=?,state=?,remote_id=?,error=NULL,
             updated_at=unixepoch() WHERE id=? AND state IN ('failed','deleted')",
        )
        .bind(&ask.title)
        .bind(rights)
        .bind(state)
        .bind(choice.remote_id)
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
        if row.rows_affected() == 0 {
            return Err(StatusCode::CONFLICT);
        }
        id
    } else {
        let row = sqlx::query(
            "INSERT INTO debrid_transfers(transport,title,media_type,fingerprint,rights,state,remote_id)
             VALUES(?,?,?,?,?,?,?) ON CONFLICT(fingerprint) DO NOTHING",
        )
        .bind(kind.label())
        .bind(&ask.title)
        .bind(ask.media)
        .bind(&fingerprint)
        .bind(rights)
        .bind(state)
        .bind(choice.remote_id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
        if row.rows_affected() == 0 {
            return Err(StatusCode::CONFLICT);
        }
        row.last_insert_rowid()
    };
    if let Some(nzb) = nzb {
        super::settle(db, id, client.add_nzb(&nzb).await).await?;
    } else if choice.remote_id.is_none() {
        super::send(db, client, id, &choice.hash).await?;
    }
    Ok(id)
}

async fn owner(db: &SqlitePool, media: &str, hash: &str) -> Result<Option<i64>, StatusCode> {
    sqlx::query_scalar(
        "SELECT id FROM debrid_transfers WHERE fingerprint IN ('bt:'||?1,'nz:'||?1)
         AND media_type=?2 AND state NOT IN ('deleted','failed')",
    )
    .bind(hash)
    .bind(media)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)
}

/// Finds and saves ranked releases: the TorBox library first, then the approved indexers.
async fn stock(
    ask: &Ask,
    client: &TorBox,
    shelf: &Shelf<'_>,
    current: &[String],
) -> Result<Vec<String>, Refusal> {
    let mut avoid = shelf.avoid().await?;
    avoid.extend(current.iter().cloned());
    let mut notes = Vec::new();
    let mut choices = client.cloud_matches(&ask.goal, &avoid).await?;
    let wanted = |c: &Choice| ask.want.is_none_or(|q| c.quality == q.label());
    if !choices.iter().any(wanted) {
        let mut goal = ask.goal.clone();
        if let (Goal::Movie(wanted), Some(id)) = (&mut goal, ask.tmdb) {
            (wanted.imdb, wanted.minutes) = crate::cinema::movie_facts(id).await;
        }
        let found = match client.indexed(shelf.db, &goal, &avoid).await {
            // What is already in the account will do when the search can't be made.
            Err(refusal) if !choices.is_empty() => {
                notes.extend(refusal.message);
                vec![]
            }
            answer => {
                let (found, more) = answer?;
                notes = more;
                found
            }
        };
        let (mut first, rest): (Vec<_>, Vec<_>) = found.into_iter().partition(wanted);
        first.append(&mut choices);
        first.extend(rest);
        choices = first;
    }
    shelf.fill(&choices).await?;
    Ok(notes)
}
fn nothing(ask: &Ask, notes: &[String]) -> Refusal {
    if let Some(quality) = ask.only {
        let mut refusal = noted(
            format!("No {} copy is ready, so nothing changed.", quality.name()),
            notes,
        );
        refusal.unchanged = true;
        return refusal;
    }
    noted(
        if ask.next {
            "No other suitable copy is ready."
        } else {
            "No copy is ready to play."
        }
        .into(),
        notes,
    )
}
fn noted(mut message: String, notes: &[String]) -> Refusal {
    for note in notes {
        message.push(' ');
        message.push_str(note);
    }
    refuse(StatusCode::NOT_FOUND, message)
}

/// Returns the transfer to follow, starting one only for a new request or an explicit next.
async fn claim(
    db: &SqlitePool,
    ask: &Ask,
    client: &TorBox,
    shelf: &Shelf<'_>,
    shown: Option<Shown>,
) -> Result<(i64, Vec<String>), Refusal> {
    // A pending submission owns its source across polls, restarts and retries.
    if !ask.next {
        if let Some(used) = shelf.first("used").await?
            && let Some(id) = owner(db, ask.media, &used.hash).await?
        {
            return Ok((id, vec![]));
        }
        // Transfers started before choices were recorded. A recorded one belongs to its own title,
        // which may be another show with the same name.
        let pending: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM debrid_transfers WHERE media_type=? AND title=? AND rights=?
             AND state NOT IN ('deleted','failed') AND substr(fingerprint,4) NOT IN
             (SELECT hash FROM movie_choices)
             ORDER BY id DESC LIMIT 1",
        )
        .bind(ask.media)
        .bind(&ask.title)
        .bind(&ask.rights)
        .fetch_optional(db)
        .await
        .map_err(|_| DB)?;
        if let Some(id) = pending {
            return Ok((id, vec![]));
        }
    }
    if ask.poll {
        return Err(StatusCode::CONFLICT.into());
    }
    let mut notes = Vec::new();
    if !ask.next {
        notes = stock(ask, client, shelf, &[]).await?;
    }
    let choice = shelf.first("ready").await?;
    let Some(choice) = choice else {
        return Err(nothing(ask, &notes));
    };
    if let Some(want) = ask.want
        && choice.quality != want.label()
    {
        notes.push(match Quality::parse(&choice.quality) {
            Some(got) => format!(
                "No {} copy is ready, so this one is {}.",
                want.name(),
                got.name()
            ),
            None => format!(
                "No {} copy is ready. This is the best other one.",
                want.name()
            ),
        });
    }
    shelf.take(&choice.hash).await?;
    match start(db, ask, client, &choice).await {
        Ok(id) => Ok((id, notes)),
        // Nothing was learned about this release, so keep it for the next attempt.
        Err(StatusCode::TOO_MANY_REQUESTS) => {
            shelf.mark(&choice.hash, "ready").await?;
            shelf.stay(shown).await?;
            Err(refuse(
                StatusCode::TOO_MANY_REQUESTS,
                if choice.kind() == Kind::Usenet {
                    "TorBox or the indexer reached a limit. Wait a while, then check again."
                } else {
                    "TorBox is busy. Wait a few minutes, then check again."
                },
            ))
        }
        Err(status) => {
            let state = owner(db, ask.media, &choice.hash).await?;
            if status == StatusCode::FAILED_DEPENDENCY && choice.kind() == Kind::Usenet {
                // The plan does not include Usenet, so the other posts would fail as well.
                sqlx::query("DELETE FROM movie_choices WHERE via='usenet' AND state='ready'")
                    .execute(db)
                    .await
                    .map_err(|_| DB)?;
            }
            // An uncertain submission may have reached TorBox. Never repeat it automatically.
            let mut stays = false;
            if state.is_none() {
                shelf.mark(&choice.hash, "failed").await?;
                stays = shelf.stay(shown).await?;
            }
            Err(shelf
                .offer(ended(
                    stays,
                    status,
                    if status == NZB_GONE {
                        "The Usenet indexer couldn't supply this copy."
                    } else if status == StatusCode::FAILED_DEPENDENCY
                        && choice.kind() == Kind::Usenet
                    {
                        PLAN
                    } else if state.is_none() {
                        "TorBox couldn't add this copy."
                    } else {
                        "TorBox didn't confirm this copy."
                    },
                ))
                .await)
        }
    }
}

/// The attempt came to nothing. Says so when the copy in Jellyfin is still good.
fn ended(stays: bool, status: StatusCode, why: &str) -> Refusal {
    let mut refusal = refuse(
        status,
        if stays {
            format!("{why} The copy in Jellyfin stays.")
        } else {
            why.to_owned()
        },
    );
    refusal.over = stays;
    refusal
}

/// Makes room for another copy than the one a person called bad, switched from or lost. What is in
/// Jellyfin stays there until the new one is ready.
async fn replace(
    db: &SqlitePool,
    ask: &Ask,
    client: &TorBox,
    shelf: &Shelf<'_>,
    shown: Option<Shown>,
) -> Result<Vec<String>, Refusal> {
    let mut old: Option<(i64, String)> = None;
    if let Some(used) = shelf.first("used").await?
        && let Some(id) = owner(db, ask.media, &used.hash).await?
    {
        old = Some((id, used.hash));
    }
    let mut current: Vec<String> = old.iter().map(|o| o.1.clone()).collect();
    if let Some(shown) = shown {
        let copy: Option<(i64, String)> =
            sqlx::query_as("SELECT id,substr(fingerprint,4) FROM debrid_transfers WHERE id=?")
                .bind(shown.transfer)
                .fetch_optional(db)
                .await
                .map_err(|_| DB)?;
        current.extend(copy.iter().map(|c| c.1.clone()));
        old = old.or(copy);
    }
    let fits = |found: Option<Choice>| {
        found.is_some_and(|c| ask.only.is_none_or(|q| c.quality == q.label()))
    };
    let mut notes = Vec::new();
    if !fits(shelf.first("ready").await?) {
        notes = stock(ask, client, shelf, &current).await?;
        if !fits(shelf.first("ready").await?) {
            return Err(nothing(ask, &notes));
        }
    }
    if let Some((id, hash)) = old {
        // A copy that only left TorBox may come back later. One that was bad may not.
        let gone = matches!(
            super::inspect(State(db.clone()), Path(id)).await,
            Err(StatusCode::NOT_FOUND | StatusCode::GONE)
        );
        if gone {
            forget(db, id).await?;
        }
        let state = match (gone, ask.only) {
            (true, _) => "failed",
            // Nothing was wrong with it, so a person can go back to it.
            (false, Some(_)) => "ready",
            (false, None) => "rejected",
        };
        sqlx::query(
            "INSERT INTO movie_choices(title_key,release_year,position,hash,name,source,quality,
             matched,state) VALUES(?1,?2,0,?3,'','','','',CASE ?4 WHEN 'ready' THEN 'failed' ELSE ?4 END)
             ON CONFLICT(title_key,release_year,hash)
             DO UPDATE SET state=?4,updated_at=unixepoch()",
        )
        .bind(&shelf.key)
        .bind(shelf.year)
        .bind(hash)
        .bind(state)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    }
    Ok(notes)
}
/// The item is no longer in TorBox, so the same release may be added again.
async fn forget(db: &SqlitePool, id: i64) -> Result<(), StatusCode> {
    sqlx::query("UPDATE debrid_transfers SET state='deleted',updated_at=unixepoch() WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    Ok(())
}

fn ready(id: &str, verified: bool) -> Result<Json<Value>, StatusCode> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(UPSTREAM);
    }
    let base = stream::scoped_network_base("REQUEST_JELLYFIN_URL")?;
    Ok(Json(json!({"state":"available","verified":verified,
        "link":format!("{base}web/index.html#!/details?id={id}")})))
}

/// Checks the whole road: Jellyfin lists the movie and TorBox sends its bytes.
async fn verify(db: &SqlitePool, id: i64, shelf: &Shelf<'_>) -> Result<Json<Value>, Refusal> {
    let (mut row, mut problem) = stream::look(db, id).await?;
    let mut gone = false;
    if problem == Some(stream::Problem::TorBox) {
        match lost::revive(db, row["transfer_id"].as_i64().ok_or(DB)?).await {
            lost::Back::Here => (row, problem) = stream::look(db, id).await?,
            lost::Back::Gone => gone = true,
            lost::Back::Unsure => problem = Some(stream::Problem::Quiet),
        }
    }
    if let Some(problem) = problem {
        let mut refusal = refuse(StatusCode::CONFLICT, problem.message(false));
        refusal.gone = gone;
        // Only suggest another copy when this one is at fault.
        return Err(if problem == stream::Problem::TorBox {
            shelf.offer(replaceable(refusal)).await
        } else {
            refusal
        });
    }
    let Some(item) = row["jellyfin_item_id"].as_str() else {
        return Ok(Json(json!({"state":"scanning"})));
    };
    let (transfer, file): (i64, i64) =
        sqlx::query_as("SELECT transfer_id,file_id FROM stream_movies WHERE id=?")
            .bind(id)
            .fetch_one(db)
            .await
            .map_err(|_| DB)?;
    if let Err(status) = super::relay::reachable(db, transfer, file).await {
        return Err(shelf.offer(replaceable(unsent(status))).await);
    }
    Ok(ready(item, stream::probe(item).await)?)
}
fn unsent(status: StatusCode) -> Refusal {
    refuse(
        status,
        if status == StatusCode::TOO_MANY_REQUESTS {
            "TorBox is limiting requests. Wait a few minutes, then check again."
        } else {
            "It's in Jellyfin, but TorBox isn't sending this file. Check again, or try another copy."
        },
    )
}
/// Drops the copy that was being prepared. True when the one in Jellyfin works and counts again.
async fn drop_used(
    shelf: &Shelf<'_>,
    state: &str,
    shown: Option<Shown>,
) -> Result<bool, StatusCode> {
    if let Some(used) = shelf.first("used").await? {
        shelf.mark(&used.hash, state).await?;
    }
    shelf.stay(shown).await
}
/// The files are not what the release promised, so never offer it again.
async fn reject(shelf: &Shelf<'_>, shown: Option<Shown>, why: &str) -> Result<Refusal, StatusCode> {
    let stays = drop_used(shelf, "rejected", shown).await?;
    Ok(shelf.offer(ended(stays, REVIEW, why)).await)
}
fn replaceable(mut refusal: Refusal) -> Refusal {
    refusal.replaceable = true;
    refusal
}

/// Adds what was picked and whether another copy could replace it.
async fn explain(shelf: &Shelf<'_>, answer: Json<Value>, notes: &[String]) -> Json<Value> {
    let Json(mut value) = answer;
    if let Ok(Some(used)) = shelf.first("used").await {
        value["choice"] = used.show();
        value["replaceable"] = json!(true);
        value["options"] = json!(shelf.options().await);
    }
    if !notes.is_empty() {
        value["notes"] = json!(notes);
    }
    Json(value)
}

enum Step {
    Waiting(Json<Value>),
    Ready(i64, Value, Vec<String>),
}
/// Finds a copy, or follows the one already chosen, until TorBox holds its files.
async fn obtain(
    db: &SqlitePool,
    ask: &Ask,
    shelf: &Shelf<'_>,
    shown: Option<Shown>,
) -> Result<Step, Refusal> {
    let client = TorBox::new()?;
    let mut notes = Vec::new();
    if ask.next {
        notes = replace(db, ask, &client, shelf, shown).await?;
    }
    let (id, more) = claim(db, ask, &client, shelf, shown).await?;
    notes.extend(more);
    let info = match super::inspect(State(db.clone()), Path(id)).await {
        Ok(Json(info)) => info,
        Err(StatusCode::NOT_FOUND) => {
            forget(db, id).await?;
            // The same release may be added again, unless it was to take over from a good one.
            let stays = shown.is_some() && drop_used(shelf, "failed", shown).await?;
            let why = if stays {
                "TorBox no longer has the new copy."
            } else {
                "This copy is no longer in TorBox. Check again to add one."
            };
            return Err(shelf.offer(ended(stays, StatusCode::NOT_FOUND, why)).await);
        }
        Err(status) => {
            return Err(shelf
                .offer(refuse(status, "TorBox can't show this copy right now."))
                .await);
        }
    };
    match info["transfer"]["state"].as_str() {
        Some("transferring") => {
            return Ok(Step::Waiting(
                explain(
                    shelf,
                    Json(json!({"state":"waiting","progress":info["progress"].as_f64()})),
                    &notes,
                )
                .await,
            ));
        }
        Some("ready") => (),
        _ => {
            let stays = drop_used(shelf, "failed", shown).await?;
            return Err(shelf
                .offer(ended(
                    stays,
                    StatusCode::CONFLICT,
                    "TorBox couldn't prepare this copy.",
                ))
                .await);
        }
    }
    Ok(Step::Ready(id, info, notes))
}

pub(crate) async fn request(
    State(db): State<SqlitePool>,
    Json(mut movie): Json<Movie>,
) -> Result<Json<Value>, Refusal> {
    let answer = attempt(&db, &movie).await;
    // TorBox let it go for good, so look for another copy without being asked twice.
    if !movie.poll && !movie.next && matches!(&answer, Err(refusal) if refusal.gone) {
        movie.next = true;
        return attempt(&db, &movie).await;
    }
    answer
}
async fn attempt(db: &SqlitePool, movie: &Movie) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if !(1900..=2100).contains(&movie.year)
        || !valid_text(&movie.title, 160)
        || (movie.poll && movie.next)
        || (movie.switch && !(movie.next && movie.quality.is_some()))
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let chosen = quality::read(movie.quality.as_deref())?;
    let original = movie.title.clone();
    let movie = &Movie {
        title: stream::safe_name(&original).ok_or(REVIEW)?,
        ..movie.clone()
    };
    let key = stream::movie_key(&movie.title);
    if key.len() < 3 {
        return Err(REVIEW.into());
    }
    let mut shelf = Shelf {
        db,
        key: key.clone(),
        year: movie.year,
        want: chosen,
    };
    let lock = turn().await?;
    let shown: Option<Shown> = sqlx::query_as(
        "SELECT id,transfer_id AS transfer FROM stream_movies WHERE title_key=? AND release_year=?
         AND state NOT IN ('removed','failed') ORDER BY id DESC LIMIT 1",
    )
    .bind(&key)
    .bind(movie.year)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    let want = quality::wanted(db, chosen, "movie", shown).await;
    shelf.want = want;
    let tmdb = movie.tmdb.and_then(|n| i64::try_from(n).ok());
    if let Some(shown) = shown {
        // Titles from before these were kept.
        sqlx::query(
            "UPDATE stream_movies SET tmdb=coalesce(tmdb,?),name=coalesce(name,?) WHERE id=?",
        )
        .bind(tmdb)
        .bind(&original)
        .bind(shown.id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
        if !movie.next && !shelf.moving("movie", Some(shown)).await? {
            drop(lock);
            let answer = verify(db, shown.id, &shelf).await?;
            return Ok(explain(&shelf, answer, &[]).await);
        }
    }
    stream::preflight()?;
    // Once Request is working on a copy, Jellyfin may still list the one being replaced.
    let ask = movie.ask(want);
    if shown.is_none() && !ask.working(db, &shelf).await? {
        let Json(library) = crate::cinema::library(axum::extract::Query(crate::cinema::Search {
            q: original.clone(),
            page: 0,
            match_only: false,
        }))
        .await?;
        let items = library["items"].as_array().ok_or(UPSTREAM)?;
        for i in items.iter().filter(|i| i["kind"] == "movie") {
            let provider_id = i["tmdb"].as_str().and_then(|s| s.parse::<u64>().ok());
            let same_id = movie.tmdb.is_some() && movie.tmdb == provider_id;
            let same_title = i["year"] == movie.year
                && i["title"]
                    .as_str()
                    .is_some_and(|s| stream::movie_key(s) == key);
            if same_id || same_title {
                if !same_id && movie.tmdb.is_some() && i["tmdb"].is_string() {
                    return Err(REVIEW.into());
                }
                let item = i["id"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("jf:"))
                    .ok_or(UPSTREAM)?;
                return Ok(ready(item, stream::probe(item).await)?);
            }
        }
        if library["total"].as_u64().unwrap_or(0) > 100 {
            return Err(REVIEW.into());
        }
    }
    let (id, info, mut notes) = match obtain(db, &ask, &shelf, shown).await? {
        Step::Waiting(answer) => return Ok(answer),
        Step::Ready(id, info, notes) => (id, info, notes),
    };
    // Someone went back to the copy that never left.
    if let Some(shown) = shown
        && shown.transfer == id
    {
        drop(lock);
        let answer = verify(db, shown.id, &shelf).await?;
        return Ok(explain(&shelf, answer, &notes).await);
    }
    let named = movie.choose(&info["files"]).map(|(_, file, _)| file);
    let hidden = if named.is_none()
        && info["transfer"]["fingerprint"]
            .as_str()
            .is_some_and(|f| Kind::of(f) == Kind::Usenet)
    {
        movie.only_video(&info["files"])
    } else {
        None
    };
    let Some(file) = named.or(hidden) else {
        return Err(reject(
            &shelf,
            shown,
            "This copy was refused. It doesn't hold one safe, full-length video.",
        )
        .await?);
    };
    if let Some(shown) = shown {
        // The new file must be there before the old one goes.
        super::video_file_name(db, id, file).await?;
        stream::remove(State(db.clone()), Path(shown.id))
            .await
            .map_err(changed)?;
    }
    let (_, Json(row)) = stream::create(
        State(db.clone()),
        Json(stream::PublishMovie {
            transfer_id: id,
            file_id: file,
            title: movie.title.clone(),
            year: movie.year,
            authorized: true,
            checked: hidden.is_some(),
        }),
    )
    .await?;
    let new = row["id"].as_i64().ok_or(DB)?;
    notes.extend(adopt(db, "movie", shown, new, &original).await?);
    sqlx::query("UPDATE stream_movies SET tmdb=coalesce(?,tmdb) WHERE id=?")
        .bind(tmdb)
        .bind(new)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    drop(lock);
    let answer = verify(db, new, &shelf).await?;
    Ok(explain(&shelf, answer, &notes).await)
}
fn changed(status: StatusCode) -> Refusal {
    refuse(
        status,
        "The old copy couldn't be taken out. Its file in the streams folder isn't the one Request wrote.",
    )
}
/// One title Request has in Jellyfin.
#[derive(Clone, Debug, sqlx::FromRow)]
struct Title {
    /// "movie" or "season".
    kind: String,
    id: i64,
    name: String,
    /// Zero for a season.
    year: i64,
    tmdb: Option<i64>,
    season: Option<i64>,
    /// Where its choices are kept.
    shelf: String,
    shelf_year: i64,
    /// Its name in follows and asks.
    subject: String,
    transfer: i64,
    fingerprint: String,
    remote: Option<i64>,
    /// Its number in Jellyfin.
    item: Option<String>,
    /// Who asked for it.
    device: Option<String>,
    kept: bool,
    state: String,
    at: i64,
    quality: Option<String>,
    lost: bool,
    why: Option<String>,
}
impl Title {
    async fn all(db: &SqlitePool) -> Result<Vec<Self>, StatusCode> {
        sqlx::query_as("SELECT * FROM titles ORDER BY at DESC,id DESC")
            .fetch_all(db)
            .await
            .map_err(|_| DB)
    }
    async fn one(db: &SqlitePool, kind: &str, id: i64) -> Result<Self, StatusCode> {
        sqlx::query_as("SELECT * FROM titles WHERE kind=? AND id=?")
            .bind(kind)
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(|_| DB)?
            .ok_or(StatusCode::NOT_FOUND)
    }
    fn shown(&self) -> Shown {
        Shown {
            id: self.id,
            transfer: self.transfer,
        }
    }
    fn media(&self) -> &'static str {
        if self.kind == "movie" { "movie" } else { "tv" }
    }
    fn shelf<'a>(&self, db: &'a SqlitePool) -> Shelf<'a> {
        Shelf {
            db,
            key: self.shelf.clone(),
            year: self.shelf_year,
            want: None,
        }
    }
    /// What to ask for to get it once more, in the quality it had.
    fn body(&self) -> Value {
        let quality = self.quality.as_deref().and_then(Quality::parse);
        let quality = quality.map(Quality::label);
        match self.season {
            Some(season) => json!({"tmdb":self.tmdb,"season":season,"quality":quality}),
            None => {
                json!({"title":self.name,"year":self.year,"tmdb":self.tmdb,"quality":quality})
            }
        }
    }
    /// Another title played from the same files, such as a second season in one pack.
    async fn shares(&self, db: &SqlitePool, kept: bool) -> Result<bool, StatusCode> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM titles WHERE transfer=? AND NOT (kind=? AND id=?) AND kept>=?)",
        )
        .bind(self.transfer)
        .bind(&self.kind)
        .bind(self.id)
        .bind(kept)
        .fetch_one(db)
        .await
        .map_err(|_| DB)
    }
}
/// The table that holds one kind of title.
fn table(kind: &str) -> Result<&'static str, StatusCode> {
    match kind {
        "movie" => Ok("stream_movies"),
        "season" => Ok("stream_seasons"),
        _ => Err(StatusCode::NOT_FOUND),
    }
}
/// Hands what people decided about the old copy to the one that took its place.
async fn adopt(
    db: &SqlitePool,
    kind: &'static str,
    old: Option<Shown>,
    new: i64,
    name: &str,
) -> Result<Option<String>, StatusCode> {
    let table = table(kind)?;
    let failed = |_| DB;
    sqlx::query(&format!("UPDATE {table} SET name=? WHERE id=?"))
        .bind(name)
        .bind(new)
        .execute(db)
        .await
        .map_err(failed)?;
    let Some(old) = old else {
        return Ok(None);
    };
    let tmdb = if kind == "movie" { "tmdb," } else { "" };
    sqlx::query(&format!(
        "UPDATE {table} SET ({tmdb}device,kept)=(SELECT {tmdb}device,kept FROM {table} WHERE id=?) WHERE id=?"
    ))
    .bind(old.id)
    .bind(new)
    .execute(db)
    .await
    .map_err(failed)?;
    sqlx::query(&format!("UPDATE {table} SET kept=0 WHERE id=?"))
        .bind(old.id)
        .execute(db)
        .await
        .map_err(failed)?;
    lost::found(db, kind, old.id).await;
    watched::forget(db, kind, old.id).await;
    Ok(keep::moved(db, kind, old.transfer, new).await)
}
/// Gives up on a copy that never became ready. The one in Jellyfin counts again.
async fn abandon(db: &SqlitePool, subject: &str) {
    let title: Option<Title> = sqlx::query_as("SELECT * FROM titles WHERE subject=?")
        .bind(subject)
        .fetch_optional(db)
        .await
        .ok()
        .flatten();
    let Some(title) = title else {
        return;
    };
    let (shelf, shown) = (title.shelf(db), Some(title.shown()));
    if shelf.moving(title.media(), shown).await == Ok(true) {
        let _ = drop_used(&shelf, "failed", shown).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn film() -> Movie {
        Movie {
            title: "Test Story".into(),
            year: 2024,
            tmdb: None,
            poll: false,
            next: false,
            quality: None,
            switch: false,
        }
    }
    #[test]
    fn only_one_matching_feature() {
        let m = film();
        let file = json!({"id":0,"name":"folder/Test.Story.2024.1080p.mkv","size":500000000});
        assert_eq!(
            m.choose(&json!([file])),
            Some((Quality::Hd1080, 0, 500_000_000))
        );
        assert!(m.choose(&json!([file, file])).is_none());
        let exe = json!({"id":1,"name":"folder/codec.exe","size":5});
        assert!(m.choose(&json!([file, exe])).is_none());
        for name in [
            "Another.Test.Story.2024.mkv",
            "Test.Story.2.2024.mp4",
            "Test.Story.1990.mp4",
            "Test.Story.2024.Sample.mkv",
            "Test.Story.2024.S01E02.mkv",
        ] {
            assert!(score::file_quality(&m.wanted(), name).is_none());
        }
    }
    #[test]
    fn contents_are_checked_before_adding() {
        let wanted = film().wanted();
        let holds = |rows: &[(&str, u64)]| {
            holds_movie(
                &wanted,
                &rows
                    .iter()
                    .map(|(n, s)| (n.to_string(), *s))
                    .collect::<Vec<_>>(),
            )
        };
        let good = ("a/Test.Story.2024.1080p.mkv", 5_000_000_000);
        assert!(holds(&[good, ("a/Test.Story.2024.sample.mkv", 40_000_000)]));
        assert!(!holds(&[good, ("a/setup.exe", 1)]));
        assert!(!holds(&[("a/Test.Story.2024.1080p.mkv", 30_000_000)]));
        assert!(!holds(&[("a/Something.Else.mkv", 5_000_000_000)]));
    }
}
