//! The read-only approvals directory can authorize copies, never deletion paths.
use super::*;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    source: Source,
    expires: Option<i64>,
    kind: String,
}
#[derive(sqlx::FromRow)]
struct Backup {
    id: i64,
    token: String,
    tracks: String,
    expires: Option<i64>,
}
#[derive(Serialize, sqlx::FromRow)]
pub struct Summary {
    id: i64,
    title: String,
    token: String,
    expires: Option<i64>,
    checked: Option<i64>,
    bytes: i64,
    state: String,
    error: Option<String>,
}
pub async fn status(
    axum::extract::State(db): axum::extract::State<SqlitePool>,
) -> std::result::Result<Json<serde_json::Value>, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let rows:Vec<Summary>=sqlx::query_as("SELECT id,token,title,expires,checked,bytes,state,error FROM offline_backups ORDER BY state='expired',expires IS NULL,expires,id DESC").fetch_all(&db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        serde_json::json!({"enabled":enabled(),"records":rows}),
    ))
}
struct Store {
    db: SqlitePool,
    dir: PathBuf,
    lock: fs::File,
}
fn enabled() -> bool {
    env("ENABLE_OFFLINE") == "true"
}
pub async fn start(db: SqlitePool, data: &Path) -> Result<()> {
    let dir = data
        .canonicalize()
        .map_err(|_| "Invalid data directory")?
        .join("offline");
    if !enabled() && !dir.try_exists().unwrap_or(true) {
        return Ok(());
    }
    if !dir.exists() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| "Cannot create private offline store")?
    }
    if dir.canonicalize().ok().as_ref() != Some(&dir) {
        return Err("Unsafe offline store");
    }
    let lock = fs::File::open(&dir).map_err(|_| "Cannot open offline store")?;
    lock.try_lock()
        .map_err(|_| "Offline store already running")?;
    let store = Arc::new(Store { db, dir, lock });
    store.expire().await?;
    let cleanup = store.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if let Err(e) = cleanup.expire().await {
                eprintln!("Offline expiry: {e}")
            }
        }
    });
    tokio::spawn(async move {
        let mut last = None;
        loop {
            // Saved copies are still checked and expired while a folder is missing.
            let (inputs, problem) = match inputs(&store.dir) {
                Ok(found) => (found, None),
                Err(why) => (None, Some(why)),
            };
            if problem != last
                && let Some(why) = &problem
            {
                eprintln!("Offline copies paused: {why}")
            }
            last = problem;
            if let Some((_, index)) = &inputs
                && let Err(e) = store.enroll(index).await
            {
                eprintln!("Offline approval: {e}")
            }
            if let Err(e) = store
                .verify_due(inputs.as_ref().map(|(p, _)| p.as_path()))
                .await
            {
                eprintln!("Offline verification: {e}")
            }
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });
    Ok(())
}
fn inputs(store: &Path) -> std::result::Result<Option<(PathBuf, PathBuf)>, String> {
    if !enabled() {
        return Ok(None);
    }
    let root = |name: &str| {
        let p = PathBuf::from(env(name));
        if !p.is_absolute() || !p.is_dir() || p.canonicalize().ok().as_ref() != Some(&p) {
            return Err(format!(
                "REQUEST_{name} must be an existing folder, as a full path without symlinks"
            ));
        }
        Ok(p)
    };
    let inbox = root("OFFLINE_INBOX")?;
    let index = root("OFFLINE_INDEX")?;
    for (a, b) in [
        (index.as_path(), inbox.as_path()),
        (&index, store),
        (&inbox, store),
    ] {
        if a.starts_with(b) || b.starts_with(a) {
            return Err(
                "REQUEST_OFFLINE_INBOX, REQUEST_OFFLINE_INDEX and the data folder must be separate"
                    .into(),
            );
        }
    }
    Ok(Some((inbox, index)))
}
impl Backup {
    fn files(&self, root: &Path) -> Result<Vec<(Track, PathBuf)>> {
        if !hex(&self.token, 32) {
            return Err("Invalid backup token");
        }
        let tracks: Vec<Track> = serde_json::from_str(&self.tracks).map_err(|_| DB)?;
        tracks
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let ext = t.path.rsplit('.').next().ok_or(DB)?;
                if !matches!(ext, "mp3" | "m4b" | "flac" | "m4a" | "ogg" | "opus") {
                    return Err(DB);
                }
                let p = root.join(format!("{}-{:04}.{ext}", self.token, i + 1));
                Ok((t, p))
            })
            .collect()
    }
    fn due(&self) -> bool {
        self.expires.is_some_and(|t| t <= now())
    }
}
impl Store {
    fn check_root(&self) -> Result<()> {
        let changed = "Offline storage changed. Restore the original private directory.";
        let current = self.dir.symlink_metadata().map_err(|_| changed)?;
        let locked = self.lock.metadata().map_err(|_| changed)?;
        if !current.is_dir() || current.ino() != locked.ino() || current.dev() != locked.dev() {
            return Err(changed);
        }
        Ok(())
    }
    async fn enroll(&self, index: &Path) -> Result<()> {
        for entry in fs::read_dir(index)
            .map_err(|_| "Cannot list approvals")?
            .flatten()
        {
            if entry.path().extension().is_none_or(|e| e != "json")
                || !entry
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 1_000_000)
            {
                continue;
            }
            let Ok(raw) = fs::read(entry.path()) else {
                continue;
            };
            let Ok(a) = serde_json::from_slice::<Approval>(&raw) else {
                eprintln!("Malformed offline approval");
                continue;
            };
            let s = a.source;
            if !s.valid()
                || s.engine != "local"
                || !matches!(
                    (a.kind.as_str(), a.expires),
                    ("owned", None) | ("loan", Some(1..))
                )
            {
                eprintln!("Invalid offline approval");
                continue;
            }
            if a.expires.is_some_and(|t| t <= now()) {
                continue;
            }
            let approval = format!("{}-{}", s.fingerprint(), a.expires.unwrap_or(0));
            sqlx::query("INSERT INTO offline_backups(approval,title,tracks,bytes,expires) VALUES(?,?,?,?,?) ON CONFLICT(approval) DO NOTHING")
 .bind(approval).bind(&s.title).bind(serde_json::to_string(&s.tracks).map_err(|_|DB)?).bind(s.size()).bind(a.expires).execute(&self.db).await.map_err(|_|DB)?;
        }
        Ok(())
    }
    async fn expire(&self) -> Result<()> {
        let records=sqlx::query_as::<_,Backup>("SELECT id,token,tracks,expires FROM offline_backups WHERE expires<=unixepoch() AND state!='expired'").fetch_all(&self.db).await.map_err(|_|DB)?;
        for b in records {
            self.check_root()?;
            let mut failed = false;
            for path in b
                .files(&self.dir)?
                .into_iter()
                .flat_map(|(_, p)| [p.with_extension("partial"), p])
            {
                match path.symlink_metadata() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                    Ok(m) if m.is_file() && m.nlink() == 1 => {
                        if fs::remove_file(path).is_err() {
                            failed = true
                        }
                    }
                    _ => failed = true,
                }
            }
            if self.lock.sync_all().is_err() {
                failed = true
            }
            sqlx::query("UPDATE offline_backups SET state=?,error=? WHERE id=?")
                .bind(if failed { "cleanup pending" } else { "expired" })
                .bind(failed.then_some("Check offline file type and permissions"))
                .bind(b.id)
                .execute(&self.db)
                .await
                .map_err(|_| DB)?;
        }
        Ok(())
    }
    async fn verify_due(&self, inbox: Option<&Path>) -> Result<()> {
        let jobs=sqlx::query_as::<_,Backup>("SELECT id,token,tracks,expires FROM offline_backups WHERE next_check<=unixepoch() AND (expires IS NULL OR expires>unixepoch()) AND state NOT IN ('expired','cleanup pending') ORDER BY next_check,id LIMIT 16").fetch_all(&self.db).await.map_err(|_|DB)?;
        for b in jobs {
            let result = self.verify(&b, inbox).await;
            let valid = result.is_ok();
            sqlx::query("UPDATE offline_backups SET state=?,error=?,checked=unixepoch(),next_check=unixepoch()+? WHERE id=? AND (expires IS NULL OR expires>unixepoch())")
 .bind(if valid{"verified"}else{"failed"}).bind(result.err()).bind(if valid{86400}else{300}).bind(b.id).execute(&self.db).await.map_err(|_|DB)?;
        }
        Ok(())
    }
    async fn verify(&self, b: &Backup, inbox: Option<&Path>) -> Result<()> {
        for (track, path) in b.files(&self.dir)? {
            self.check_root()?;
            if b.due() {
                return Err("Expired");
            }
            if !path.try_exists().map_err(|_| "Cannot inspect backup")? {
                let src = inbox.ok_or("Offline input disabled")?.join(&track.path);
                if src.canonicalize().ok().as_ref() != Some(&src) {
                    return Err("Source unavailable or unsafe");
                }
                let part = path.with_extension("partial");
                if let Ok(meta) = part.symlink_metadata() {
                    if !meta.is_file() || meta.nlink() != 1 {
                        return Err("Unsafe staging entry");
                    }
                    fs::remove_file(&part).map_err(|_| "Cannot reset interrupted copy")?;
                }
                let result = async {
                    tokio::task::block_in_place(|| media::copy_file(&src, Some(&part), &track))?;
                    if b.due() {
                        return Err("Expired");
                    }
                    media::probe(&part).await?;
                    if b.due() {
                        return Err("Expired");
                    }
                    self.check_root()?;
                    media::publish_dir(&part, &path)
                }
                .await;
                if result.is_err()
                    && self.check_root().is_ok()
                    && part
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.nlink() == 1)
                {
                    let _ = fs::remove_file(&part);
                }
                result?;
            }
            tokio::task::block_in_place(|| media::copy_file(&path, None, &track))?;
            media::probe(&path).await?;
        }
        self.lock.sync_all().map_err(|_| "Cannot sync backup")?;
        Ok(())
    }
}
