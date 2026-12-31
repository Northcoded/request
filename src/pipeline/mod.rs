mod bay;
mod clients;
pub(crate) mod cloud;
pub mod collection;
mod convert;
mod fallback;
pub(crate) mod librivox;
mod media;
pub mod offline;
mod patience;
pub mod soul;
pub mod waits;
use axum::{Extension, Json, extract::Query, http::StatusCode};
use clients::Clients;
pub(crate) use clients::test_qbit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::task::JoinHandle;

type Result<T> = std::result::Result<T, &'static str>;
const DB: &str = "Queue storage unavailable";
fn env(k: &str) -> String {
    std::env::var(format!("REQUEST_{k}")).unwrap_or_default()
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Track {
    path: String,
    bytes: i64,
    sha256: String,
    #[serde(default)]
    remote: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    key: String,
    title: String,
    engine: String,
    rights: String,
    tracks: Vec<Track>,
    #[serde(default)]
    priority: u8,
    #[serde(default)]
    hash: String,
    #[serde(default)]
    peer: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    asin: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    audiobookbay: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    narrator: String,
    #[serde(default, skip_serializing_if = "is_false")]
    merge_m4b: bool,
}
fn is_false(v: &bool) -> bool {
    !*v
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 150
        && !s.starts_with('.')
        && !s.contains(['/', '\\'])
        && !s.chars().any(char::is_control)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit())
}
impl Source {
    fn destination(&self) -> String {
        if (self.key.starts_with("soul:")
            || self.key.starts_with("bay:")
            || self.engine == "librivox")
            && safe(&self.author)
            && safe(&self.title)
        {
            return format!("{}/{}", self.author, self.title);
        }
        format!("{} [{}]", self.title, self.key.replace('/', "-"))
    }
    fn valid(&self) -> bool {
        crate::acquisition::identity(&self.key).is_some()
            && self
                .key
                .strip_prefix("asin:")
                .is_none_or(|a| a.eq_ignore_ascii_case(&self.asin))
            && (self.asin.is_empty()
                || self.asin.len() == 10 && self.asin.bytes().all(|c| c.is_ascii_alphanumeric()))
            && (self.audiobookbay.is_empty()
                || (self.engine == "qbittorrent"
                    && crate::audiobookbay::canonical(&self.audiobookbay).is_some()))
            && (!self.merge_m4b
                || (self.tracks.len() > 1 && self.tracks.iter().all(|t| t.path.ends_with(".mp3"))))
            && [&self.author, &self.narrator]
                .iter()
                .all(|t| t.len() <= 300 && !t.chars().any(char::is_control))
            && safe(&self.title)
            && !self.rights.trim().is_empty()
            && match self.engine.as_str() {
                "local" | "audiobook-dl" => true,
                "qbittorrent" => hex(&self.hash, 40),
                "slskd" => safe(&self.peer),
                _ => false,
            }
            && (1..=500).contains(&self.tracks.len())
            && self.tracks.iter().all(|t| {
                (1..=10_000_000_000).contains(&t.bytes)
                    && hex(&t.sha256, 64)
                    && t.path.split('/').all(safe)
                    && matches!(
                        t.path.rsplit('.').next(),
                        Some("m4b" | "mp3" | "flac" | "m4a" | "ogg" | "opus")
                    )
                    && (self.engine != "slskd" || t.remote.split(['/', '\\']).all(safe))
            })
            && self.size() <= 20_000_000_000
            && self
                .tracks
                .iter()
                .map(|t| &t.path)
                .collect::<std::collections::HashSet<_>>()
                .len()
                == self.tracks.len()
    }
    fn size(&self) -> i64 {
        self.tracks.iter().map(|t| t.bytes).sum()
    }
    fn rank(&self) -> (u8, bool, bool) {
        (
            self.priority,
            matches!(self.engine.as_str(), "local" | "audiobook-dl"),
            self.tracks.iter().all(|t| t.path.ends_with(".m4b")),
        )
    }
    fn fingerprint(&self) -> String {
        format!("{:x}", Sha256::digest(serde_json::to_vec(self).unwrap()))
    }
}
#[derive(Default)]
pub struct Catalog {
    entries: std::sync::RwLock<Arc<Vec<Source>>>,
    enabled: std::sync::atomic::AtomicBool,
}
// Why downloads are unavailable. Names settings, never their values.
static PROBLEM: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);
pub(crate) fn problem() -> Option<String> {
    PROBLEM.read().ok()?.clone()
}
fn set_problem(reason: Option<String>) {
    if problem() != reason {
        match &reason {
            Some(why) => eprintln!("Downloads are off: {why}. Retrying every 30 seconds."),
            None => eprintln!("Downloads are available again."),
        }
    }
    if let Ok(mut slot) = PROBLEM.write() {
        *slot = reason;
    }
}
fn load_sources() -> Result<Vec<Source>> {
    let mut sources = Vec::new();
    if !env("SOURCES").is_empty() {
        let bytes =
            std::fs::read(env("SOURCES")).map_err(|_| "Cannot read the REQUEST_SOURCES file")?;
        sources = serde_json::from_slice::<Vec<Source>>(&bytes)
            .map_err(|_| "REQUEST_SOURCES is not a valid source list")?;
    }
    if !env("EXPORT_INDEX").is_empty() {
        let mut files = std::fs::read_dir(env("EXPORT_INDEX"))
            .map_err(|_| "Cannot read the REQUEST_EXPORT_INDEX folder")?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|_| "Invalid directory entry")?;
        files.sort_by_key(|f| f.file_name());
        for file in files {
            if file.path().extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let meta = file.metadata().map_err(|_| "Missing export record")?;
            if !meta.is_file() || meta.len() > 1_000_000 {
                return Err("Invalid export record");
            }
            let s: Source = serde_json::from_slice(
                &std::fs::read(file.path()).map_err(|_| "Unreadable export")?,
            )
            .map_err(|_| "Invalid export JSON")?;
            if s.engine != "audiobook-dl" {
                return Err("Expected audiobook-dl export");
            }
            sources.push(s);
        }
    } else if sources.is_empty()
        && !crate::audiobookbay::direct_configured()
        && !soul::configured()
        && !librivox::configured()
    {
        return Err(
            "No download source is set up. Set REQUEST_SOURCES or enable a download client",
        );
    }
    if !sources.iter().all(Source::valid) {
        return Err("Invalid approved source");
    }
    let mut listings = std::collections::HashSet::new();
    for source in &sources {
        if let Some(url) = crate::audiobookbay::canonical(&source.audiobookbay)
            && !listings.insert(url)
        {
            return Err("Duplicate AudiobookBay listing");
        }
    }
    sources.sort_by_key(|s| std::cmp::Reverse(s.rank()));
    Ok(sources)
}

impl Catalog {
    pub(crate) fn match_release(
        &self,
        hit: &crate::discovery::Hit,
    ) -> Option<(String, String, String)> {
        let snapshot = self.snapshot();
        let mut candidates = snapshot.iter().filter(|s| {
            if !s.audiobookbay.is_empty() && !crate::audiobookbay::enabled() {
                return false;
            }
            if !hit.key.is_empty() {
                return hit.key == s.key
                    || (!s.asin.is_empty()
                        && hit.key == format!("asin:{}", s.asin.to_uppercase()));
            }
            match s.engine.as_str() {
                "qbittorrent" => !hit.hash.is_empty() && s.hash.eq_ignore_ascii_case(&hit.hash),
                "slskd" => {
                    !hit.peer.is_empty()
                        && s.peer == hit.peer
                        && s.tracks
                            .iter()
                            .any(|t| t.remote == hit.remote && Some(t.bytes as u64) == hit.bytes)
                }
                _ => false,
            }
        });
        let s = candidates.next()?;
        if candidates.any(|other| other.key != s.key) {
            return None;
        }
        Some((s.key.clone(), s.title.clone(), s.fingerprint()))
    }
    pub(crate) fn select_release(&self, id: &str) -> Option<(String, String, String)> {
        self.snapshot()
            .iter()
            .find(|s| {
                (s.audiobookbay.is_empty() || crate::audiobookbay::enabled())
                    && s.fingerprint() == id
            })
            .map(|s| (s.key.clone(), s.title.clone(), s.fingerprint()))
    }
    pub fn bay_entries(&self) -> Vec<crate::audiobookbay::Approved> {
        if !crate::audiobookbay::enabled() || !crate::acquisition::enabled() {
            return vec![];
        }
        self.snapshot()
            .iter()
            .filter_map(|s| {
                let url = crate::audiobookbay::canonical(&s.audiobookbay)?;
                Some(crate::audiobookbay::Approved {
                    url,
                    key: s.key.clone(),
                    title: s.title.clone(),
                    bytes: s.size(),
                    tracks: s.tracks.len(),
                    fingerprint: s.fingerprint(),
                })
            })
            .collect()
    }
    fn snapshot(&self) -> Arc<Vec<Source>> {
        self.entries
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn has(&self, engine: &str) -> bool {
        self.snapshot().iter().any(|s| s.engine == engine)
    }
}
#[derive(Deserialize)]
pub struct Search {
    key: Option<String>,
    q: Option<String>,
}
fn matches_query(title: &str, q: &str) -> bool {
    let title = title.to_lowercase();
    q.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .all(|token| title.contains(token))
}
pub async fn search(
    Extension(c): Extension<Arc<Catalog>>,
    Query(query): Query<Search>,
) -> std::result::Result<Json<serde_json::Value>, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let q = query.q.unwrap_or_default().to_lowercase();
    let hits:Vec<_>=c.snapshot().iter().filter(|s|query.key.as_ref().is_none_or(|k|*k==s.key)&&matches_query(&s.title,&q)).take(100).map(|s|serde_json::json!({"key":s.key,"title":s.title,"engine":s.engine,"priority":s.priority,"tracks":s.tracks.len(),"bytes":s.size(),"m4b":s.rank().2})).collect();
    Ok(Json(
        serde_json::json!({"enabled":c.enabled.load(std::sync::atomic::Ordering::Relaxed),"results":hits}),
    ))
}
const LIGHT: &str = "j.state<>'verifying' AND NOT (j.state='transferring' AND coalesce(j.client_state,'')='copying')";
const COPYING: &str = "j.state='transferring' AND coalesce(j.client_state,'')='copying'";
const HEAVY: &str = "j.state='verifying'";
struct Worker {
    _lock: std::fs::File,
    db: SqlitePool,
    catalog: Arc<Catalog>,
    clients: Clients,
    inbox: PathBuf,
    stage: PathBuf,
    library: PathBuf,
}
pub type Stop = tokio::sync::watch::Receiver<bool>;

/// A bad download setting never stops the rest of the app. Keep trying, because
/// a folder can be mounted after the container starts.
pub async fn start(db: SqlitePool, mut stop: Stop) -> (Arc<Catalog>, Option<JoinHandle<()>>) {
    let catalog = Arc::<Catalog>::default();
    if env("ENABLE_ACQUISITION") != "true" || !crate::acquisition::enabled() {
        return (catalog, None);
    }
    let mut worker = Worker::launch(&db, &catalog).await;
    set_problem(worker.as_ref().err().cloned());
    let shared = catalog.clone();
    let task = tokio::spawn(async move {
        let worker = loop {
            match worker {
                Ok(ready) => break Arc::new(ready),
                Err(_) => {
                    tokio::select! {
                        _ = stop.wait_for(|v| *v) => return,
                        _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                    }
                    worker = Worker::launch(&db, &shared).await;
                    set_problem(worker.as_ref().err().cloned());
                }
            }
        };
        // Hashing and conversion can take hours. They get their own lane so
        // progress, pause and cancel keep working for every other download.
        let heavy = worker.clone();
        let mut heavy_stop = stop.clone();
        let checks = tokio::spawn(async move {
            // Safe to drop midway. An unfinished import stays in private staging
            // and starts over. Dropping also ends a running conversion.
            tokio::select! {
                _ = heavy_stop.wait_for(|v| *v) => {}
                _ = heavy.run(HEAVY) => {}
            }
        });
        // Finish the current pass. A client command must not be cut off before
        // its result is saved.
        // Copying from TorBox takes its own lane for the same reason.
        let copier = worker.clone();
        let mut copy_stop = stop.clone();
        let copies = tokio::spawn(async move {
            // Safe to drop midway. The next start continues from the bytes on disk.
            tokio::select! {
                _ = copy_stop.wait_for(|v| *v) => {}
                _ = copier.run(COPYING) => {}
            }
        });
        while !*stop.borrow() {
            worker.pass(LIGHT).await;
            tokio::select! {
                _ = stop.wait_for(|v| *v) => break,
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
        }
        let _ = checks.await;
        let _ = copies.await;
    });
    (catalog, Some(task))
}

#[derive(sqlx::FromRow)]
struct Job {
    transport: Option<String>,
    managed: bool,
    one_click: bool,
    command: Option<String>,
    book_author: Option<String>,
    title: String,
    id: i64,
    key: String,
    state: String,
    fingerprint: Option<String>,
    sent: bool,
    peer_position: Option<i64>,
    waits: i64,
    source: Option<String>,
}
impl Worker {
    async fn launch(db: &SqlitePool, catalog: &Arc<Catalog>) -> std::result::Result<Self, String> {
        let entries = load_sources()?;
        let root = |name: &str| -> std::result::Result<PathBuf, String> {
            let path = PathBuf::from(env(name));
            if path.as_os_str().is_empty() {
                return Err(format!("REQUEST_{name} is not set"));
            }
            if !path.is_dir() {
                return Err(format!(
                    "The REQUEST_{name} folder is missing or unreadable"
                ));
            }
            if !path.is_absolute() || path.canonicalize().ok().as_ref() != Some(&path) {
                return Err(format!(
                    "REQUEST_{name} must be a full path without symlinks"
                ));
            }
            Ok(path)
        };
        let names = ["INBOX", "STAGING_DIR", "IMPORT_DIR"];
        let [inbox, stage, library] = [root(names[0])?, root(names[1])?, root(names[2])?];
        use std::os::unix::fs::MetadataExt;
        let roots = [&inbox, &stage, &library];
        for (i, k) in [(0, 1), (0, 2), (1, 2)] {
            if roots[i].starts_with(roots[k]) || roots[k].starts_with(roots[i]) {
                return Err(format!(
                    "REQUEST_{} and REQUEST_{} must be separate folders",
                    names[i], names[k]
                ));
            }
        }
        if stage.metadata().map_err(|_| "Cannot read staging")?.dev()
            != library.metadata().map_err(|_| "Cannot read library")?.dev()
        {
            return Err(
                "REQUEST_STAGING_DIR and REQUEST_IMPORT_DIR must be on the same filesystem".into(),
            );
        }
        let export = !env("EXPORT_INDEX").is_empty();
        if export {
            let index = root("EXPORT_INDEX")?;
            for (path, name) in roots.iter().zip(names) {
                if index.starts_with(path) || path.starts_with(&index) {
                    return Err(format!(
                        "REQUEST_EXPORT_INDEX and REQUEST_{name} must be separate folders"
                    ));
                }
            }
        }
        let clients = Clients::new()?;
        let lock = std::fs::File::open(&stage).map_err(|_| "Cannot open REQUEST_STAGING_DIR")?;
        lock.try_lock()
            .map_err(|_| "Another Request instance is using REQUEST_STAGING_DIR")?;
        // A crash between stopping an old transfer and committing its replacement
        // must never submit both. Ask for an explicit restart instead.
        sqlx::query("UPDATE acquisition_jobs SET state='failed',error='Source switch interrupted. Check the download client before restarting.' WHERE state='searching' AND managed=1 AND sent=1").execute(db).await.map_err(|_|DB)?;
        *catalog.entries.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(entries);
        catalog
            .enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if export {
            let shared = catalog.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    match tokio::task::spawn_blocking(load_sources).await {
                        Ok(Ok(entries)) => {
                            *shared.entries.write().unwrap_or_else(|e| e.into_inner()) =
                                Arc::new(entries)
                        }
                        _ => eprintln!("Invalid export update, retaining last valid catalog"),
                    }
                }
            });
        }
        Ok(Worker {
            _lock: lock,
            db: db.clone(),
            catalog: catalog.clone(),
            clients,
            inbox,
            stage,
            library,
        })
    }
    async fn pass(&self, lane: &str) {
        if let Err(reason) = self.tick(lane).await {
            eprintln!("Acquisition paused: {reason}")
        }
    }
    async fn run(&self, lane: &str) {
        loop {
            self.pass(lane).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    async fn tick(&self, lane: &str) -> Result<()> {
        let jobs=sqlx::query_as::<_,Job>(&format!("SELECT j.transport,j.managed,j.one_click,j.command,r.book_author,r.title,j.id, CASE WHEN j.transfer_key IS NOT NULL THEN j.transfer_key WHEN r.provider='librivox' THEN 'librivox:'||r.external_id ELSE r.external_id END AS key,j.state,j.fingerprint,j.sent,j.peer_position,j.waits,j.source FROM acquisition_jobs j JOIN media_requests r ON j.request_id=r.id WHERE j.state NOT IN ('failed','cancelled','completed') AND (j.paused=0 OR j.transport IS NOT NULL OR j.command IS NOT NULL) AND j.next_poll<=unixepoch() AND {lane} ORDER BY j.next_poll,j.id LIMIT 8")).fetch_all(&self.db).await.map_err(|_|DB)?;
        let mut shelf = None;
        for j in jobs {
            if let Some(cmd) = j.transport.as_deref() {
                let outcome = self
                    .clients
                    .stop_transfer(&self.db, &j, cmd == "resume")
                    .await;
                let error = outcome.err().map(|why| format!("Could not {cmd}. {why}"));
                sqlx::query("UPDATE acquisition_jobs SET progress_at=unixepoch(),transport=NULL,paused=CASE WHEN ? THEN ? ELSE paused END,error=?,speed=NULL,updated_at=unixepoch(),next_poll=unixepoch()+3 WHERE id=?")
                    .bind(error.is_none()).bind(cmd=="pause").bind(error).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                continue;
            }
            if let Some(cmd) = j.command.as_deref() {
                let restart = cmd == "restart";
                match self.clients.stop_transfer(&self.db, &j, restart).await {
                    Ok(sent) => {
                        sqlx::query("UPDATE acquisition_jobs SET progress_at=unixepoch(),state=?,removed=?,paused=0,command=NULL,sent=?,managed=?,bytes_done=0,speed=NULL,peer_position=NULL,failures=0,error=NULL,next_poll=unixepoch()+2,updated_at=unixepoch() WHERE id=?").bind(if restart{"queued"}else{"cancelled"}).bind(!restart).bind(sent).bind(sent).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                    }
                    Err(reason) => {
                        sqlx::query("UPDATE acquisition_jobs SET paused=0,command=NULL,state='failed',error=?,updated_at=unixepoch() WHERE id=?").bind(format!("Could not {cmd}. {reason}")).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                    }
                }
                continue;
            }
            let mut result = self.step(&j, &mut shelf).await;
            if result.is_ok() && j.waits > 0 {
                patience::resume(&self.db, j.id).await?;
            }
            if j.managed
                && matches!(j.state.as_str(), "queued" | "transferring")
                && result.as_ref().err().is_none_or(|e| cloud::hopeless(e))
            {
                let stalled=sqlx::query_scalar::<_,bool>("SELECT state='transferring' AND paused=0 AND transport IS NULL AND command IS NULL AND coalesce(client_state,'') NOT IN ('checking','moving','allocating','stopped') AND coalesce(progress_at,unixepoch())<=unixepoch()-900 FROM acquisition_jobs WHERE id=?").bind(j.id).fetch_one(&self.db).await.map_err(|_|DB)?;
                if stalled && result.is_ok() {
                    result =
                        Err("No progress for 15 minutes. Restart or search for another recording.");
                }
                if let Err(reason) = result
                    && self.recover_peer(&j, reason).await?
                {
                    continue;
                }
                if stalled && result != Err("Transfer failed") {
                    sqlx::query(
                        "UPDATE acquisition_jobs SET error=? WHERE id=? AND state='transferring'",
                    )
                    .bind(result.err())
                    .bind(j.id)
                    .execute(&self.db)
                    .await
                    .map_err(|_| DB)?;
                    continue;
                }
            }
            if let Err(reason) = result {
                if reason == DB {
                    return Err(DB);
                }
                if !j.key.starts_with("bay:")
                    && !j.key.starts_with("soul:")
                    && self.fallback(&j, reason).await?
                {
                    continue;
                }
                // A database hiccup says nothing about the download. Try again.
                if reason == DB {
                    return Err(DB);
                }
                if let Some(window) = patience::window(reason) {
                    patience::wait(&self.db, &j, reason, window).await?;
                    continue;
                }
                sqlx::query("UPDATE acquisition_jobs SET failures=failures+1,error=?,speed=NULL,state=CASE WHEN failures>=3 OR ? THEN 'failed' ELSE state END,next_poll=unixepoch()+5*(1<<failures),updated_at=unixepoch() WHERE id=? AND state=? AND command IS NULL AND transport IS NULL")
 .bind(reason).bind(j.state=="verifying"||cloud::hopeless(reason)||matches!(reason, "Source changed"|clients::LOGIN_DENIED|clients::LOGIN_BLOCKED|clients::LOGIN_COOKIE)).bind(j.id).bind(j.state).execute(&self.db).await.map_err(|_|DB)?;
            }
        }
        Ok(())
    }
    async fn advance(&self, id: i64, state: &str) -> Result<()> {
        sqlx::query("UPDATE acquisition_jobs SET state=?,updated_at=unixepoch(),next_poll=unixepoch(),speed=NULL,error=NULL,failures=0 WHERE id=? AND state!='cancelled'").bind(state).bind(id).execute(&self.db).await.map_err(|_|DB)?;
        Ok(())
    }
    async fn step(&self, j: &Job, shelf: &mut Option<Result<clients::Shelf>>) -> Result<()> {
        if j.key.starts_with("bay:") {
            return self.bay_step(j).await;
        }
        let id = j.id;
        let entries = self.catalog.snapshot();
        // A source someone approved for this recording goes first.
        let ours = j.source.as_deref() == Some(librivox::NAME)
            || librivox::configured()
                && j.key.starts_with("librivox:")
                && j.fingerprint.as_ref().is_none_or(|f| f.starts_with("lv:"))
                && !entries.iter().any(|s| s.key == j.key);
        if ours {
            return self.librivox_step(j).await;
        }
        let mut selection = if j.key.starts_with("soul:") {
            let mut s = soul::load(&self.db, j).await?;
            if let Some(a) = &j.book_author {
                s.author = a.clone();
                s.title = j.title.clone();
            }
            Some(s)
        } else {
            None
        };
        if j.state == "verifying"
            && let Some(book) = selection.as_mut()
        {
            let inbox = PathBuf::from(env("SLSKD_INBOX"));
            for t in &mut book.tracks {
                t.sha256 = tokio::task::block_in_place(|| {
                    media::hash_file(&inbox.join(&t.path), None, t.bytes)
                })?;
            }
        }
        let source = selection.as_ref().or_else(|| {
            entries.iter().find(|s| {
                s.key == j.key && j.fingerprint.as_ref().is_none_or(|f| *f == s.fingerprint())
            })
        });
        if source.is_some_and(|s| !s.audiobookbay.is_empty() && !crate::audiobookbay::enabled())
            && !j.sent
            && matches!(j.state.as_str(), "requested" | "queued" | "searching")
        {
            return Err("AudiobookBay disabled");
        }
        if j.state == "requested" || j.state == "searching" {
            if let Some(s) = source {
                if shelf.is_none() {
                    *shelf = Some(self.clients.shelf().await);
                }
                let index = shelf.as_ref().unwrap().as_ref().map_err(|e| *e)?;
                if let Some(item) = index.owned(s)? {
                    sqlx::query("UPDATE acquisition_jobs SET source='Audiobookshelf',item_id=?,state='completed',error=NULL,updated_at=unixepoch() WHERE id=? AND state IN ('requested','searching')")
                      .bind(item).bind(id).execute(&self.db).await.map_err(|_|DB)?;
                    return Ok(());
                }
                sqlx::query("UPDATE acquisition_jobs SET source=?,fingerprint=?,state='queued',error=NULL,failures=0,bytes_total=?,updated_at=unixepoch(),next_poll=unixepoch() WHERE id=? AND state IN ('requested','searching')").bind(&s.engine).bind(j.fingerprint.clone().unwrap_or_else(||s.fingerprint())).bind(s.size()).bind(id).execute(&self.db).await.map_err(|_|DB)?;
            } else if j.fingerprint.is_some() {
                return Err("Source changed");
            } else {
                sqlx::query("UPDATE acquisition_jobs SET next_poll=unixepoch()+15 WHERE id=?")
                    .bind(id)
                    .execute(&self.db)
                    .await
                    .map_err(|_| DB)?;
            }
            return Ok(());
        }
        let s = source.ok_or("Source changed")?;
        let dest = s.destination();
        let final_dir = self.library.join(&dest);
        match j.state.as_str() {
            "queued" | "transferring" => {
                if final_dir.symlink_metadata().is_ok() {
                    self.advance(id, "verifying").await?;
                    return Ok(());
                }
                let mut progress = self.clients.poll(s, &self.db, j).await?;
                // slskd keeps history after its files are cleaned up. Old history
                // must not stand in for a new download of a deleted book.
                if j.key.starts_with("soul:")
                    && !j.sent
                    && matches!(progress, Some((_, _, true)))
                    && !soul::on_disk(s)
                {
                    progress = None;
                }
                if progress.is_none() && !j.sent {
                    let changed=sqlx::query("UPDATE acquisition_jobs SET sent=1 WHERE id=? AND sent=0 AND state='queued' AND command IS NULL AND transport IS NULL").bind(id).execute(&self.db).await.map_err(|_|DB)?;
                    if changed.rows_affected() == 1 {
                        self.clients.submit(s).await?;
                        sqlx::query("UPDATE acquisition_jobs SET managed=1 WHERE id=?")
                            .bind(id)
                            .execute(&self.db)
                            .await
                            .map_err(|_| DB)?;
                    }
                    return Ok(());
                }
                let (done, speed, complete) =
                    progress.ok_or("Waiting for client acknowledgement")?;
                sqlx::query("UPDATE acquisition_jobs SET state=?,bytes_done=?,speed=?,sent=1,error=NULL,failures=0,updated_at=unixepoch(),next_poll=unixepoch()+2 WHERE id=? AND command IS NULL AND transport IS NULL AND state IN ('queued','transferring')").bind(if complete{"verifying"}else{"transferring"}).bind(done).bind(speed).bind(id).execute(&self.db).await.map_err(|_|DB)?;
            }
            "verifying" => {
                if j.key.starts_with("soul:") {
                    self.publish_from(s, id, &final_dir, &PathBuf::from(env("SLSKD_INBOX")))
                        .await?;
                } else {
                    self.publish(s, id, &final_dir).await?;
                }
                self.advance(id, "importing").await?;
            }
            "importing" => {
                let item = self.clients.scan(&dest, patience::rescan(j)).await?;
                sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id=?,error=NULL,updated_at=unixepoch() WHERE id=?").bind(item).bind(id).execute(&self.db).await.map_err(|_|DB)?;
            }
            _ => return Err("Unsupported job state"),
        }
        Ok(())
    }
}

/// True only when Audiobookshelf clearly reports the item missing or removed.
pub(crate) async fn item_deleted(item: &str) -> bool {
    if !safe(item) || env("ABS_TOKEN").is_empty() {
        return false;
    }
    let Ok(mut url) = clients::endpoint("ABS", "/api/items") else {
        return false;
    };
    if url
        .path_segments_mut()
        .map(|mut p| {
            p.push(item);
        })
        .is_err()
    {
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()
    else {
        return false;
    };
    match client.get(url).bearer_auth(env("ABS_TOKEN")).send().await {
        Ok(r) if r.status() == StatusCode::NOT_FOUND => true,
        Ok(r) if r.status() == StatusCode::OK => r
            .json::<serde_json::Value>()
            .await
            .is_ok_and(|v| v["isMissing"] == true),
        _ => false,
    }
}

pub async fn open(
    axum::extract::State(db): axum::extract::State<SqlitePool>,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> std::result::Result<axum::response::Redirect, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let item:String=sqlx::query_scalar("SELECT item_id FROM acquisition_jobs WHERE id=? AND state='completed' AND item_id IS NOT NULL").bind(id).fetch_optional(&db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?.ok_or(StatusCode::NOT_FOUND)?;
    let mut base =
        reqwest::Url::parse(&env("ABS_URL")).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if !matches!(base.scheme(), "http" | "https")
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    base.path_segments_mut()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .pop_if_empty()
        .push("item")
        .push(&item);
    Ok(axum::response::Redirect::temporary(base.as_str()))
}

/// Only fetch artwork for confirmed imports. The browser never supplies an ABS path or token.
pub async fn cover(
    axum::extract::State(db): axum::extract::State<SqlitePool>,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> std::result::Result<impl axum::response::IntoResponse, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let item: String = sqlx::query_scalar(
        "SELECT item_id FROM acquisition_jobs WHERE id=? AND removed=0 AND state='completed' AND item_id IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(&db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .filter(|s: &String| safe(s))
    .ok_or(StatusCode::NOT_FOUND)?;
    artwork(&item).await
}

/// The household's own cover, from the last copy when there is one. It is checked again once a day.
async fn artwork(item: &str) -> std::result::Result<axum::response::Response, StatusCode> {
    let name = format!("abs-{item}");
    let cache = "private, max-age=900, stale-while-revalidate=604800";
    if let Some((bytes, age)) = crate::covers::kept(&name).await {
        if age > Duration::from_secs(86400) {
            let item = item.to_owned();
            tokio::spawn(async move {
                if let Ok(new) = fetch_artwork(&item).await {
                    crate::covers::keep(&name, &new).await;
                }
            });
        }
        return Ok(crate::covers::picture(bytes, cache));
    }
    let bytes = fetch_artwork(item).await?;
    crate::covers::keep(&name, &bytes).await;
    Ok(crate::covers::picture(bytes, cache))
}
async fn fetch_artwork(item: &str) -> std::result::Result<Vec<u8>, StatusCode> {
    let mut url =
        clients::endpoint("ABS", "/api/items").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    url.path_segments_mut()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .push(item)
        .push("cover");
    let token = env("ABS_TOKEN");
    if token.trim().is_empty() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)?
        .get(url)
        .query(&[("width", "480")])
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if response.status() != StatusCode::OK {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    {
        if bytes.len() + chunk.len() > 4_000_000 {
            return Err(StatusCode::BAD_GATEWAY);
        }
        bytes.extend_from_slice(&chunk);
    }
    crate::covers::kind(&bytes)
        .map(|_| bytes)
        .ok_or(StatusCode::BAD_GATEWAY)
}
