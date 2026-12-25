//! Audiobooks through TorBox. TorBox fetches the torrent, then only audio files are copied
//! into private staging. Names inside the torrent never become paths here.
//! LibriVox recordings are copied and imported the same way.
use super::*;
use crate::debrid::{self, Kind, TorBox, audio::OWNED, usenet};
use serde_json::Value;
use std::time::Instant;
use tokio::io::AsyncWriteExt;

pub(super) const NAME: &str = "TorBox";
pub(super) const BUSY: &str = "TorBox is busy";
pub(super) const DOWN: &str = "TorBox isn’t responding";
pub(super) const ACK: &str = "Awaiting TorBox acknowledgement";
const REFUSED: &str = "TorBox refused this request. Check the key and plan.";
const POST: &str = "The Usenet indexer couldn’t supply this recording";
const SPACE: &str = "Request couldn’t write to staging. Check free space and permissions.";
const BAD: &str = "Unexpected TorBox file list";
const EMPTY: &str = "No supported audio in torrent";
const GAPS: &str = "Possible sample or missing chapters. Check the torrent file list.";
const LIMIT: i64 = 20_000_000_000;
/// One turn of copying. Short enough that Pause and Remove act quickly.
const TURN: Duration = Duration::from_secs(8);
const LIST: &str = "files.json";

pub(crate) fn enabled() -> bool {
    env("ENABLE_TORBOX_AUDIOBOOKS") == "true" && debrid::configured()
}

/// Another recording may work, so a saved backup is worth trying.
pub(super) fn hopeless(reason: &str) -> bool {
    matches!(
        reason,
        "Transfer failed" | EMPTY | GAPS | POST | librivox::GAPS
    )
}

fn reason(status: StatusCode) -> &'static str {
    match status {
        StatusCode::TOO_MANY_REQUESTS => BUSY,
        StatusCode::FAILED_DEPENDENCY | StatusCode::UNPROCESSABLE_ENTITY => REFUSED,
        _ => DOWN,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub(super) struct Part {
    #[serde(default)]
    pub(super) id: i64,
    pub(super) bytes: i64,
    pub(super) ext: String,
    /// Where it is at archive.org, and what it must add up to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) sha1: String,
}
/// Where the files of a recording are read from.
pub(super) enum Origin<'a> {
    TorBox(&'a TorBox, Kind, i64),
    Archive,
}
impl Origin<'_> {
    async fn read(&self, part: &Part, have: i64) -> Result<reqwest::Response> {
        match self {
            Self::TorBox(client, kind, id) => client
                .read_file(*kind, *id, part.id, have as u64, part.bytes as u64)
                .await
                .map_err(reason),
            Self::Archive => librivox::read(part, have as u64).await,
        }
    }
    fn down(&self) -> &'static str {
        match self {
            Self::TorBox(..) => DOWN,
            Self::Archive => librivox::DOWN,
        }
    }
}
impl Part {
    pub(super) fn file(&self, n: usize) -> String {
        format!("{:04}.{}", n + 1, self.ext)
    }
}

/// Picks audio in listening order. Everything else in the torrent stays at TorBox.
fn parts(files: &Value, complete: bool) -> Result<Vec<Part>> {
    let rows = files.as_array().filter(|a| a.len() <= 5000).ok_or(BAD)?;
    let mut tracks = Vec::new();
    let mut ids = std::collections::HashMap::new();
    let mut total = 0;
    for f in rows {
        let name = f["name"].as_str().ok_or(BAD)?;
        let ext = name
            .rsplit_once('.')
            .map(|p| p.1.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "m4b" | "mp3" | "m4a" | "flac" | "ogg" | "opus"
        ) {
            continue;
        }
        let bytes = f["size"]
            .as_i64()
            .filter(|n| (1..=10_000_000_000).contains(n))
            .ok_or(BAD)?;
        let id = f["id"].as_i64().filter(|n| *n >= 0).ok_or(BAD)?;
        total += bytes;
        if total > LIMIT || tracks.len() >= 500 {
            return Err("Recording exceeds import limits");
        }
        if ids.insert(name.to_owned(), (id, ext)).is_some() {
            return Err(BAD);
        }
        tracks.push(Track {
            path: name.into(),
            bytes,
            sha256: String::new(),
            remote: String::new(),
        });
    }
    if tracks.is_empty() {
        return Err(EMPTY);
    }
    bay::sort_tracks(&mut tracks);
    if complete
        && !soul::complete_set(
            &tracks
                .iter()
                .map(|t| t.path.rsplit('/').next().unwrap_or_default().to_owned())
                .collect::<Vec<_>>(),
        )
    {
        return Err(GAPS);
    }
    tracks
        .into_iter()
        .map(|t| {
            let (id, ext) = ids.remove(&t.path).ok_or(BAD)?;
            Ok(Part {
                id,
                bytes: t.bytes,
                ext,
                ..Default::default()
            })
        })
        .collect()
}

fn folder(stage: &Path, job: i64) -> PathBuf {
    stage.join(format!("torbox-{job}"))
}
pub(super) fn load(dir: &Path) -> Option<Vec<Part>> {
    serde_json::from_slice(&std::fs::read(dir.join(LIST)).ok()?).ok()
}
/// Starts an empty private folder that knows what belongs in it.
pub(super) fn prepare(dir: &Path, list: &[Part]) -> Result<()> {
    clear(dir)?;
    std::fs::create_dir(dir).map_err(|_| SPACE)?;
    let raw = serde_json::to_vec(list).map_err(|_| BAD)?;
    let part = dir.join("0000.part");
    std::fs::write(&part, raw)
        .and_then(|()| std::fs::rename(&part, dir.join(LIST)))
        .map_err(|_| SPACE)
}
/// Removes only Request's own numbered files, never an unknown one.
pub(super) fn clear(dir: &Path) -> Result<()> {
    let Ok(meta) = dir.symlink_metadata() else {
        return Ok(());
    };
    if !meta.is_dir() {
        return Err("Unsafe staging directory");
    }
    for entry in std::fs::read_dir(dir).map_err(|_| SPACE)? {
        let entry = entry.map_err(|_| SPACE)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = name == LIST
            || name
                .split_once('.')
                .is_some_and(|(n, _)| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()));
        if !ours || !entry.file_type().map_err(|_| SPACE)?.is_file() {
            return Err("Unknown staging content");
        }
        std::fs::remove_file(entry.path()).map_err(|_| SPACE)?;
    }
    std::fs::remove_dir(dir).map_err(|_| SPACE)
}

#[derive(sqlx::FromRow)]
struct Held {
    id: i64,
    media_type: String,
    state: String,
    remote_id: Option<i64>,
    rights: String,
    age: i64,
}
async fn held(db: &SqlitePool, fp: &str) -> Result<Option<Held>> {
    sqlx::query_as(
        "SELECT id,media_type,state,remote_id,rights,unixepoch()-updated_at AS age
         FROM debrid_transfers WHERE fingerprint=?",
    )
    .bind(fp)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)
}
async fn hold(
    db: &SqlitePool,
    j: &Job,
    fp: &str,
    state: &str,
    remote: Option<i64>,
    rights: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO debrid_transfers(transport,title,media_type,fingerprint,rights,state,remote_id)
         VALUES(?,?,'audiobook',?,?,?,?) ON CONFLICT(fingerprint) DO UPDATE SET
         title=excluded.title,media_type='audiobook',rights=excluded.rights,state=excluded.state,
         remote_id=excluded.remote_id,error=NULL,updated_at=unixepoch()",
    )
    .bind(Kind::of(fp).label())
    .bind(&j.title)
    .bind(fp)
    .bind(rights)
    .bind(state)
    .bind(remote)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    Ok(())
}
async fn set_sent(db: &SqlitePool, id: i64, sent: bool, managed: bool) -> Result<()> {
    sqlx::query("UPDATE acquisition_jobs SET sent=?,managed=? WHERE id=?")
        .bind(sent)
        .bind(managed)
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    Ok(())
}

/// Drops the remote item when Request added it, and any partial copy.
pub(super) async fn stop(db: &SqlitePool, j: &Job, fp: &str) -> Result<bool> {
    // Pausing only stops the copy. TorBox carries on, so resuming is quick.
    if j.transport.is_some() {
        return Ok(true);
    }
    let kind = Kind::of(fp);
    if let Some(h) = held(db, fp).await?
        && h.media_type == "audiobook"
        && h.rights == OWNED
        && !matches!(h.state.as_str(), "deleted" | "failed")
    {
        let client = TorBox::new().map_err(reason)?;
        let remote = match h.remote_id {
            Some(id) => Some(id),
            None if kind == Kind::Torrent => client.find(&fp[3..]).await.map_err(reason)?,
            None => None,
        };
        if let Some(id) = remote {
            client.forget(kind, id).await.map_err(reason)?;
        }
        sqlx::query(
            "UPDATE debrid_transfers SET state='deleted',updated_at=unixepoch() WHERE id=?",
        )
        .bind(h.id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    }
    clear(&folder(Path::new(&env("STAGING_DIR")), j.id))?;
    Ok(false)
}

impl Worker {
    pub(super) async fn cloud_step(&self, j: &Job, fp: &str) -> Result<()> {
        if !enabled() {
            return Err("TorBox audiobooks are turned off");
        }
        let dir = folder(&self.stage, j.id);
        let client = TorBox::new().map_err(reason)?;
        if !j.sent {
            return self.cloud_submit(j, fp, &client).await;
        }
        let row = held(&self.db, fp).await?.ok_or(ACK)?;
        let kind = Kind::of(fp);
        let Some(remote) = row.remote_id else {
            // The answer to the submission was lost. Look for it rather than send it again.
            // Usenet items carry no hash Request knows, so those wait and then move on.
            if kind == Kind::Usenet {
                return Err(ACK);
            }
            let id = client.find(&fp[3..]).await.map_err(reason)?.ok_or(ACK)?;
            return hold(&self.db, j, fp, "queued", Some(id), &row.rights).await;
        };
        if let Some(list) = load(&dir) {
            return self
                .copy(j, &Origin::TorBox(&client, kind, remote), &dir, &list)
                .await;
        }
        let info = match client.watch(kind, remote).await {
            Ok(info) => info,
            Err(StatusCode::NOT_FOUND) if row.age > 600 => {
                hold(&self.db, j, fp, "deleted", None, OWNED).await?;
                return set_sent(&self.db, j.id, false, false).await;
            }
            Err(StatusCode::NOT_FOUND) => return Err(ACK),
            Err(e) => return Err(reason(e)),
        };
        if info.failed {
            return Err("Transfer failed");
        }
        if !info.ready {
            sqlx::query("UPDATE acquisition_jobs SET state='transferring',client_state=?,seed_count=?,bytes_total=?,bytes_done=?,speed=?,failures=0,error=NULL,next_poll=unixepoch()+5,updated_at=unixepoch() WHERE id=? AND command IS NULL AND transport IS NULL")
                .bind(info.phase).bind(info.seeds).bind(info.size).bind(info.done).bind(info.speed)
                .bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
            return Ok(());
        }
        let list = parts(&info.files, j.book_author.is_some())?;
        prepare(&dir, &list)?;
        sqlx::query("UPDATE debrid_transfers SET state='ready',updated_at=unixepoch() WHERE id=?")
            .bind(row.id)
            .execute(&self.db)
            .await
            .map_err(|_| DB)?;
        // The copying lane takes over from here.
        sqlx::query("UPDATE acquisition_jobs SET state='transferring',client_state='copying',seed_count=NULL,bytes_total=?,bytes_done=0,speed=NULL,progress_at=unixepoch(),failures=0,error=NULL,next_poll=unixepoch(),updated_at=unixepoch() WHERE id=? AND command IS NULL AND transport IS NULL")
            .bind(list.iter().map(|p| p.bytes).sum::<i64>())
            .bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
        Ok(())
    }

    async fn cloud_submit(&self, j: &Job, fp: &str, client: &TorBox) -> Result<()> {
        let before = held(&self.db, fp).await?;
        if before.as_ref().is_some_and(|h| {
            h.media_type != "audiobook" && !matches!(h.state.as_str(), "deleted" | "failed")
        }) {
            return Err("This torrent already belongs to another request");
        }
        // Fetch the NZB before claiming, so a failed fetch can simply be tried again.
        let nzb = if Kind::of(fp) == Kind::Usenet {
            Some(
                usenet::fetch(&self.db, &fp[3..])
                    .await
                    .map_err(|e| match e {
                        usenet::Trouble::Limited => BUSY,
                        _ => POST,
                    })?,
            )
        } else {
            None
        };
        let known = match (&nzb, &before) {
            // An earlier copy of the same post that Request still tracks.
            (Some(_), Some(h)) if !matches!(h.state.as_str(), "deleted" | "failed") => h.remote_id,
            (Some(_), _) => None,
            (None, _) => client.find(&fp[3..]).await.map_err(reason)?,
        };
        let claimed = sqlx::query("UPDATE acquisition_jobs SET sent=1,managed=1,client_state='queued' WHERE id=? AND state='queued' AND sent=0 AND command IS NULL")
            .bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
        if claimed.rows_affected() == 0 {
            return Ok(());
        }
        if let Some(id) = known {
            // Something the person added to TorBox stays theirs. Request will not delete it.
            let ours = before.is_some_and(|h| {
                h.rights == OWNED && !matches!(h.state.as_str(), "deleted" | "failed")
            });
            let rights = if ours { OWNED } else { debrid::movies::CLOUD };
            return hold(&self.db, j, fp, "queued", Some(id), rights).await;
        }
        hold(&self.db, j, fp, "submitting", None, OWNED).await?;
        let added = match &nzb {
            Some(nzb) => client.add_nzb(nzb).await,
            None => client.add_audio(&fp[3..]).await,
        };
        match added {
            Ok(id) => hold(&self.db, j, fp, "queued", Some(id), OWNED).await,
            Err(
                e @ (StatusCode::TOO_MANY_REQUESTS
                | StatusCode::FAILED_DEPENDENCY
                | StatusCode::UNPROCESSABLE_ENTITY),
            ) => {
                // A clear no, so nothing was added.
                hold(&self.db, j, fp, "failed", None, OWNED).await?;
                set_sent(&self.db, j.id, false, false).await?;
                Err(reason(e))
            }
            Err(_) => {
                hold(&self.db, j, fp, "uncertain", None, OWNED).await?;
                Err(ACK)
            }
        }
    }

    /// Copies for one turn, then records progress. Restarts and pauses resume mid-file.
    pub(super) async fn copy(
        &self,
        j: &Job,
        origin: &Origin<'_>,
        dir: &Path,
        list: &[Part],
    ) -> Result<()> {
        let started = Instant::now();
        let (mut fresh, mut finished) = (0i64, 0i64);
        let mut trouble = None;
        for (n, part) in list.iter().enumerate() {
            let path = dir.join(part.file(n));
            let have = match path.symlink_metadata() {
                Ok(m) if m.is_file() => m.len() as i64,
                Ok(_) => return Err("Unsafe staging directory"),
                Err(_) => 0,
            };
            if have > part.bytes {
                std::fs::remove_file(&path).map_err(|_| SPACE)?;
                return Err(origin.down());
            }
            finished += have;
            if have == part.bytes || trouble.is_some() || started.elapsed() >= TURN {
                continue;
            }
            match fetch(origin, part, &path, have, started).await {
                Ok(n) => {
                    fresh += n;
                    finished += n;
                }
                Err((n, why)) => {
                    fresh += n;
                    finished += n;
                    trouble = Some(why);
                }
            }
        }
        let total: i64 = list.iter().map(|p| p.bytes).sum();
        let done = finished == total;
        let speed = (fresh as f64 / started.elapsed().as_secs_f64().max(0.1)) as i64;
        sqlx::query("UPDATE acquisition_jobs SET state=?,client_state=?,seed_count=NULL,bytes_total=?,bytes_done=?,speed=?,next_poll=unixepoch(),updated_at=unixepoch() WHERE id=? AND command IS NULL AND transport IS NULL")
            .bind(if done { "verifying" } else { "transferring" })
            .bind((!done).then_some("copying"))
            .bind(total).bind(finished).bind((!done).then_some(speed))
            .bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
        // Any progress is worth another turn before calling the connection bad.
        match trouble {
            Some(why) if fresh == 0 || why == SPACE => Err(why),
            _ => Ok(()),
        }
    }

    pub(super) async fn cloud_import(&self, s: &mut Source, id: i64) -> Result<()> {
        self.import_copy(s, id, &folder(&self.stage, id)).await
    }
    /// Checks and imports the copied files, then clears the private copy.
    pub(super) async fn import_copy(&self, s: &mut Source, id: i64, dir: &Path) -> Result<()> {
        let dest = self.library.join(s.destination());
        let Some(list) = load(dir) else {
            return Err("The copied files are missing. Restart this download.");
        };
        s.tracks.clear();
        for (n, part) in list.iter().enumerate() {
            let name = part.file(n);
            let sha256 = tokio::task::block_in_place(|| {
                if !part.sha1.is_empty() {
                    intact(&dir.join(&name), &part.sha1)?;
                }
                media::hash_file(&dir.join(&name), None, part.bytes)
            })?;
            s.tracks.push(Track {
                path: name,
                bytes: part.bytes,
                sha256,
                remote: String::new(),
            });
        }
        self.publish_from(s, id, &dest, dir).await?;
        self.advance(id, "importing").await?;
        if clear(dir).is_err() {
            eprintln!("A finished copy could not be cleared from staging.");
        }
        Ok(())
    }
}

/// Whether a file adds up to what its source says it should.
fn intact(path: &Path, sha1: &str) -> Result<()> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|_| SPACE)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    let mut buf = [0; 65536];
    loop {
        match file.read(&mut buf).map_err(|_| SPACE)? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    let found: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if found.eq_ignore_ascii_case(sha1) {
        Ok(())
    } else {
        Err("Checksum mismatch")
    }
}

/// Appends to one file until it is complete or the turn ends. Returns the new bytes either way.
async fn fetch(
    origin: &Origin<'_>,
    part: &Part,
    path: &Path,
    have: i64,
    started: Instant,
) -> std::result::Result<i64, (i64, &'static str)> {
    let mut response = origin.read(part, have).await.map_err(|why| (0, why))?;
    let mut out = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await
        .map_err(|_| (0, SPACE))?;
    let mut fresh = 0i64;
    let mut end = Ok(());
    while started.elapsed() < TURN {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if have + fresh + chunk.len() as i64 > part.bytes {
                    end = Err("The source sent more data than expected");
                    break;
                }
                if out.write_all(&chunk).await.is_err() {
                    end = Err(SPACE);
                    break;
                }
                fresh += chunk.len() as i64;
            }
            Ok(None) => {
                if have + fresh < part.bytes {
                    end = Err(origin.down());
                }
                break;
            }
            Err(_) => {
                end = Err(origin.down());
                break;
            }
        }
    }
    if out.flush().await.is_err() || out.sync_all().await.is_err() {
        return Err((0, SPACE));
    }
    end.map(|()| fresh).map_err(|why| (fresh, why))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_audio_in_order_and_no_remote_names() {
        let file = |id: i64, name: &str| json!({"id":id,"name":name,"size":200});
        let list = parts(
            &json!([
                file(4, "Book/10.mp3"),
                file(5, "Book/2.MP3"),
                file(6, "Book/setup.exe"),
                file(7, "../../etc/cover.jpg")
            ]),
            false,
        )
        .unwrap();
        assert_eq!(list.iter().map(|p| p.id).collect::<Vec<_>>(), [5, 4]);
        assert_eq!(list[0].file(0), "0001.mp3");
        let odd = parts(&json!([file(1, "../../x/a.mp3")]), false).unwrap();
        assert_eq!(odd[0].file(0), "0001.mp3");
        for bad in [
            json!([file(1, "a.zip"), file(2, "b.exe")]),
            json!([file(1, "a.mp3"), file(2, "a.mp3")]),
            json!([{"id":1,"name":"a.mp3","size":-5}]),
            json!([{"id":1,"name":"a.mp3","size":99_000_000_000_i64}]),
            json!(null),
        ] {
            assert!(parts(&bad, false).is_err(), "{bad}");
        }
    }
    #[test]
    fn clearing_never_touches_unknown_files() {
        let dir = std::env::temp_dir().join(format!("request-cloud-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("0001.mp3"), "x").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(clear(&dir).is_err() && dir.join("notes.txt").exists());
        std::fs::remove_file(dir.join("notes.txt")).unwrap();
        clear(&dir).unwrap();
        assert!(!dir.exists());
    }
}
