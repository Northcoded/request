//! One click for operator-approved movie sources. No free-form URLs or hashes from clients.
use super::*;
use crate::{
    prowlarr::{
        self, Prowlarr, Release,
        score::{self, Quality, Rank, Wanted},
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

#[derive(Deserialize)]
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
}

/// An answer the person can act on. `next` says another release is ready to try.
pub(crate) struct Refusal {
    status: StatusCode,
    message: Option<String>,
    next: Option<Value>,
    /// The published copy itself is the problem, so offer to replace it.
    replaceable: bool,
}
impl From<StatusCode> for Refusal {
    fn from(status: StatusCode) -> Self {
        Self {
            status,
            message: None,
            next: None,
            replaceable: false,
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
        next: None,
        replaceable: false,
    }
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
}
const COLUMNS: &str = "hash,name,source,quality,size,seeders,matched,checked,remote_id,via";
impl Shelf<'_> {
    async fn first(&self, state: &str) -> Result<Option<Choice>, StatusCode> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM movie_choices WHERE title_key=? AND release_year=? AND state=?
             AND (state!='ready' OR updated_at>unixepoch()-86400) ORDER BY position,id LIMIT 1"
        ))
        .bind(&self.key)
        .bind(self.year)
        .bind(state)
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

    /// The single full-length video in a file list, or None when it is unsafe or unclear.
    fn choose(&self, files: &Value) -> Option<(Quality, i64, u64)> {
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
        let wanted = self.wanted();
        let mut matches = files.iter().filter_map(|f| {
            let name = f["name"].as_str()?;
            let id = f["id"].as_i64().filter(|id| *id >= 0)?;
            let size = f["size"].as_u64().filter(|n| *n >= 10_000_000)?;
            if !stream::movie_filename_matches(name, &self.title, self.year) {
                return None;
            }
            Some((score::file_quality(&wanted, name)?, id, size))
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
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
        movie: &Movie,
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
                if let (Some((quality, file, size)), Some(hash), Some(id)) = (
                    movie.choose(&item["files"]),
                    item["hash"].as_str().and_then(info_hash),
                    item["id"].as_i64().filter(|n| *n > 0),
                ) && !avoid.contains(&hash)
                {
                    let name = item["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|f| f["id"] == file)
                        .and_then(|f| f["name"].as_str()?.rsplit('/').next())
                        .unwrap_or("");
                    choices.push((
                        quality,
                        Choice {
                            hash,
                            name: prowlarr::short(name, 300),
                            source: "Your TorBox library".into(),
                            quality: quality.label().into(),
                            size: size as i64,
                            seeders: None,
                            matched: "Title and year".into(),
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
        wanted: &Wanted,
        avoid: &HashSet<String>,
    ) -> Result<(Vec<Choice>, Vec<String>), Refusal> {
        let ids = approved_indexers()?;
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
            .search(
                prowlarr::Search::Movie(wanted.clone()),
                Some(&ids),
                prowlarr::OVERALL,
            )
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
            let Some(rank) = r.rank(wanted) else {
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
            if !c.files.is_empty() && !holds_movie(wanted, &c.files) {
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
                    matched: if c.release.by_id {
                        "Movie ID, title and year"
                    } else {
                        "Title and year"
                    }
                    .into(),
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
                    matched: if r.by_id {
                        "Movie ID, title and year"
                    } else {
                        "Title and year"
                    }
                    .into(),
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

fn approval(year: i64) -> String {
    format!("Household-approved movie indexers ({year})")
}

/// Records a choice as a transfer, reusing the row of an earlier failed or deleted attempt.
async fn start(
    db: &SqlitePool,
    movie: &Movie,
    client: &TorBox,
    choice: &Choice,
) -> Result<i64, StatusCode> {
    let kind = choice.kind();
    let fingerprint = format!("{}{}", kind.prefix(), choice.hash);
    let owned: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id,state,media_type FROM debrid_transfers WHERE fingerprint=?")
            .bind(&fingerprint)
            .fetch_optional(db)
            .await
            .map_err(|_| DB)?;
    let spent = match &owned {
        Some((_, _, kind)) if kind != "movie" => return Err(StatusCode::CONFLICT),
        Some((id, state, _)) if state != "failed" && state != "deleted" => return Ok(*id),
        Some((id, ..)) => Some(*id),
        None => None,
    };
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
    let approval = approval(movie.year);
    let (rights, state) = match choice.remote_id {
        Some(_) => (CLOUD, "ready"),
        None => (approval.as_str(), "submitting"),
    };
    let id = if let Some(id) = spent {
        let row = sqlx::query(
            "UPDATE debrid_transfers SET title=?,rights=?,state=?,remote_id=?,error=NULL,
             updated_at=unixepoch() WHERE id=? AND state IN ('failed','deleted')",
        )
        .bind(&movie.title)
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
             VALUES(?,?,'movie',?,?,?,?) ON CONFLICT(fingerprint) DO NOTHING",
        )
        .bind(kind.label())
        .bind(&movie.title)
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

async fn owner(db: &SqlitePool, hash: &str) -> Result<Option<i64>, StatusCode> {
    sqlx::query_scalar(
        "SELECT id FROM debrid_transfers WHERE fingerprint IN ('bt:'||?1,'nz:'||?1)
         AND media_type='movie' AND state NOT IN ('deleted','failed')",
    )
    .bind(hash)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)
}

/// Finds and saves ranked releases: the TorBox library first, then the approved indexers.
async fn stock(
    movie: &Movie,
    client: &TorBox,
    shelf: &Shelf<'_>,
    current: Option<String>,
) -> Result<Vec<String>, Refusal> {
    let mut avoid = shelf.avoid().await?;
    avoid.extend(current);
    let mut notes = Vec::new();
    let mut choices = client.cloud_matches(movie, &avoid).await?;
    if choices.is_empty() {
        let mut wanted = movie.wanted();
        if let Some(id) = movie.tmdb {
            (wanted.imdb, wanted.minutes) = crate::cinema::movie_facts(id).await;
        }
        (choices, notes) = client.indexed(shelf.db, &wanted, &avoid).await?;
    }
    shelf.fill(&choices).await?;
    Ok(notes)
}
fn nothing(movie: &Movie, notes: &[String]) -> Refusal {
    let mut message = if movie.next {
        "No other suitable copy is ready."
    } else {
        "No copy is ready to play."
    }
    .to_owned();
    for note in notes {
        message.push(' ');
        message.push_str(note);
    }
    refuse(StatusCode::NOT_FOUND, message)
}

/// Returns the transfer to follow, starting one only for a new request or an explicit next.
async fn claim(
    db: &SqlitePool,
    movie: &Movie,
    client: &TorBox,
    shelf: &Shelf<'_>,
) -> Result<(i64, Vec<String>), Refusal> {
    // A pending submission owns its source across polls, restarts and retries.
    if !movie.next {
        if let Some(used) = shelf.first("used").await?
            && let Some(id) = owner(db, &used.hash).await?
        {
            return Ok((id, vec![]));
        }
        // Transfers started before choices were recorded.
        let pending: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM debrid_transfers WHERE media_type='movie' AND title=? AND rights=?
             AND state NOT IN ('deleted','failed') AND substr(fingerprint,4) NOT IN
             (SELECT hash FROM movie_choices WHERE title_key=? AND release_year=?)
             ORDER BY id DESC LIMIT 1",
        )
        .bind(&movie.title)
        .bind(approval(movie.year))
        .bind(&shelf.key)
        .bind(movie.year)
        .fetch_optional(db)
        .await
        .map_err(|_| DB)?;
        if let Some(id) = pending {
            return Ok((id, vec![]));
        }
    }
    if movie.poll {
        return Err(StatusCode::CONFLICT.into());
    }
    let mut notes = Vec::new();
    if !movie.next {
        notes = stock(movie, client, shelf, None).await?;
    }
    let choice = shelf.first("ready").await?;
    let Some(choice) = choice else {
        return Err(nothing(movie, &notes));
    };
    shelf.take(&choice.hash).await?;
    match start(db, movie, client, &choice).await {
        Ok(id) => Ok((id, notes)),
        // Nothing was learned about this release, so keep it for the next attempt.
        Err(StatusCode::TOO_MANY_REQUESTS) => {
            shelf.mark(&choice.hash, "ready").await?;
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
            let state = owner(db, &choice.hash).await?;
            if status == StatusCode::FAILED_DEPENDENCY && choice.kind() == Kind::Usenet {
                // The plan does not include Usenet, so the other posts would fail as well.
                sqlx::query("DELETE FROM movie_choices WHERE via='usenet' AND state='ready'")
                    .execute(db)
                    .await
                    .map_err(|_| DB)?;
            }
            // An uncertain submission may have reached TorBox. Never repeat it automatically.
            if state.is_none() {
                shelf.mark(&choice.hash, "failed").await?;
            }
            Err(shelf
                .offer(refuse(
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

/// Replaces the copy a person called bad. It stays in place until another one is known.
async fn replace(
    db: &SqlitePool,
    movie: &Movie,
    client: &TorBox,
    shelf: &Shelf<'_>,
    published: Option<i64>,
) -> Result<Vec<String>, Refusal> {
    let mut old: Option<(i64, String)> = None;
    if let Some(id) = published {
        old = sqlx::query_as(
            "SELECT t.id,substr(t.fingerprint,4) FROM stream_movies s
             JOIN debrid_transfers t ON t.id=s.transfer_id WHERE s.id=?",
        )
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|_| DB)?;
    } else if let Some(used) = shelf.first("used").await?
        && let Some(id) = owner(db, &used.hash).await?
    {
        old = Some((id, used.hash));
    }
    let mut notes = Vec::new();
    if shelf.first("ready").await?.is_none() {
        let current = old.as_ref().map(|o| o.1.clone());
        notes = stock(movie, client, shelf, current).await?;
        if shelf.first("ready").await?.is_none() {
            return Err(nothing(movie, &notes));
        }
    }
    if let Some(id) = published {
        stream::remove(State(db.clone()), Path(id)).await?;
    }
    if let Some((id, hash)) = old {
        // A copy that only left TorBox may come back later. One that was bad may not.
        let gone = matches!(
            super::inspect(State(db.clone()), Path(id)).await,
            Err(StatusCode::NOT_FOUND)
        );
        if gone {
            forget(db, id).await?;
        }
        sqlx::query(
            "INSERT INTO movie_choices(title_key,release_year,position,hash,name,source,quality,
             matched,state) VALUES(?,?,0,?,'','','','',?)
             ON CONFLICT(title_key,release_year,hash)
             DO UPDATE SET state=excluded.state,updated_at=unixepoch()",
        )
        .bind(&shelf.key)
        .bind(shelf.year)
        .bind(hash)
        .bind(if gone { "failed" } else { "rejected" })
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
    let (row, problem) = stream::look(db, id).await?;
    if let Some(problem) = problem {
        let refusal = refuse(StatusCode::CONFLICT, problem.message());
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
        let message = if status == StatusCode::TOO_MANY_REQUESTS {
            "TorBox is limiting requests. Wait a few minutes, then check again."
        } else {
            "It's in Jellyfin, but TorBox isn't sending this file. Check again, or try another copy."
        };
        return Err(shelf.offer(replaceable(refuse(status, message))).await);
    }
    Ok(ready(item, stream::probe(item).await)?)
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
    }
    if !notes.is_empty() {
        value["notes"] = json!(notes);
    }
    Json(value)
}

pub(crate) async fn request(
    State(db): State<SqlitePool>,
    Json(mut movie): Json<Movie>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if !(1900..=2100).contains(&movie.year)
        || !valid_text(&movie.title, 160)
        || (movie.poll && movie.next)
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let original = movie.title.clone();
    movie.title = stream::safe_name(&original).ok_or(REVIEW)?;
    let key = stream::movie_key(&movie.title);
    if key.len() < 3 {
        return Err(REVIEW.into());
    }
    let shelf = Shelf {
        db: &db,
        key: key.clone(),
        year: movie.year,
    };
    let lock = CLAIM.try_lock().map_err(|_| StatusCode::LOCKED)?;
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM stream_movies WHERE title_key=? AND release_year=?
         AND state NOT IN ('removed','failed') ORDER BY id DESC LIMIT 1",
    )
    .bind(&key)
    .bind(movie.year)
    .fetch_optional(&db)
    .await
    .map_err(|_| DB)?;
    if let Some(id) = existing
        && !movie.next
    {
        drop(lock);
        let answer = verify(&db, id, &shelf).await?;
        return Ok(explain(&shelf, answer, &[]).await);
    }
    stream::preflight()?;
    // Once Request is working on a copy, Jellyfin may still list the one being replaced.
    let ours = match shelf.first("used").await? {
        Some(used) => owner(&db, &used.hash).await?.is_some(),
        None => false,
    };
    if existing.is_none() && !ours {
        let Json(library) = crate::cinema::library(axum::extract::Query(crate::cinema::Search {
            q: original,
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
    let client = TorBox::new()?;
    let mut notes = Vec::new();
    if movie.next {
        notes = replace(&db, &movie, &client, &shelf, existing).await?;
    }
    let (id, more) = claim(&db, &movie, &client, &shelf).await?;
    notes.extend(more);
    let info = match super::inspect(State(db.clone()), Path(id)).await {
        Ok(Json(info)) => info,
        Err(StatusCode::NOT_FOUND) => {
            forget(&db, id).await?;
            return Err(shelf
                .offer(refuse(
                    StatusCode::NOT_FOUND,
                    "This copy is no longer in TorBox. Check again to add one.",
                ))
                .await);
        }
        Err(status) => {
            return Err(shelf
                .offer(refuse(status, "TorBox can't show this copy right now."))
                .await);
        }
    };
    match info["transfer"]["state"].as_str() {
        Some("transferring") => {
            return Ok(explain(
                &shelf,
                Json(json!({"state":"waiting","progress":info["progress"].as_f64()})),
                &notes,
            )
            .await);
        }
        Some("ready") => (),
        _ => {
            if let Some(used) = shelf.first("used").await? {
                shelf.mark(&used.hash, "failed").await?;
            }
            return Err(shelf
                .offer(refuse(
                    StatusCode::CONFLICT,
                    "TorBox couldn't prepare this copy.",
                ))
                .await);
        }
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
        if let Some(used) = shelf.first("used").await? {
            shelf.mark(&used.hash, "rejected").await?;
        }
        return Err(shelf
            .offer(refuse(
                REVIEW,
                "This copy was refused. It doesn't hold one safe, full-length video.",
            ))
            .await);
    };
    let (_, Json(row)) = stream::create(
        State(db.clone()),
        Json(stream::PublishMovie {
            transfer_id: id,
            file_id: file,
            title: movie.title,
            year: movie.year,
            authorized: true,
            checked: hidden.is_some(),
        }),
    )
    .await?;
    drop(lock);
    let answer = verify(&db, row["id"].as_i64().ok_or(DB)?, &shelf).await?;
    Ok(explain(&shelf, answer, &notes).await)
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
