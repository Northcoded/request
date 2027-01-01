//! Something a person picked from the Internet Archive, put in the movies or the TV library. It is
//! either one small .strm file with its archive.org address, or a copy of the video itself, checked
//! against the Archive's own checksum. Removing it takes back that one file and nothing else.
use super::*;
use std::os::unix::fs::MetadataExt;
use tokio::{io::AsyncWriteExt, sync::Notify};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pick {
    item: String,
    /// One film. Empty when these are episodes.
    #[serde(default)]
    file: String,
    title: String,
    year: Option<i64>,
    /// The film or show it is, when it was found on that page. Jellyfin then knows its poster.
    tmdb: Option<i64>,
    /// Copy the video, instead of streaming it from the Archive.
    #[serde(default)]
    copy: bool,
    #[serde(default)]
    episodes: Vec<Episode>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Episode {
    file: String,
    season: u32,
    number: u32,
}
#[derive(sqlx::FromRow, Clone)]
struct Row {
    id: i64,
    item: String,
    file: String,
    title: String,
    year: Option<i64>,
    tmdb: Option<i64>,
    url: String,
    path: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    copy: bool,
    bytes: Option<i64>,
    done: i64,
    sha1: Option<String>,
    stamp: Option<String>,
    state: String,
    why: Option<String>,
    tries: i64,
}
const ALL: &str = "SELECT id,item,file,title,year,tmdb,url,path,season,number,copy,bytes,done,sha1,stamp,state,why,tries FROM archive_saves";
/// Unfinished copies wait here. Jellyfin skips folders that start with a dot.
pub(super) const STAGE: &str = ".request-archive";
/// Left free on the disk, whatever else happens.
const SPARE: u64 = 2_000_000_000;
const MOST: usize = 300;
static WAKE: Notify = Notify::const_new();
/// Folders are made and emptied by one save at a time.
pub(super) static HANDS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

impl Row {
    fn shown(&self) -> Value {
        json!({"id":self.id,"item":self.item,"file":self.file,"title":self.title,"year":self.year,"tmdb":self.tmdb,
            "season":self.season,"number":self.number,"copy":self.copy,"bytes":self.bytes,"done":self.done,
            "state":self.state,"why":self.why})
    }
    fn library(&self) -> Library {
        if self.season.is_some() {
            Library::Shows
        } else {
            Library::Movies
        }
    }
    /// The folders it goes in, from the library down, and its name without an ending.
    fn place(&self) -> Result<(Vec<String>, String), StatusCode> {
        let name = safe_name(self.title.trim()).ok_or(StatusCode::BAD_REQUEST)?;
        let year = self.year.map(|y| format!(" ({y})")).unwrap_or_default();
        let known = self
            .tmdb
            .map(|t| format!(" [tmdbid-{t}]"))
            .unwrap_or_default();
        Ok(match (self.season, self.number) {
            (Some(s), Some(n)) => (
                vec![format!("{name}{year}{known}"), format!("Season {s:02}")],
                format!("{name} S{s:02}E{n:02}"),
            ),
            _ => (
                vec![format!("{name}{year}{known}")],
                format!("{name}{year}"),
            ),
        })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Library {
    Movies,
    Shows,
}
impl Library {
    fn root(self) -> Result<PathBuf, StatusCode> {
        root(match self {
            Self::Movies => "REQUEST_STREAM_MOVIES_DIR",
            Self::Shows => "REQUEST_STREAM_SHOWS_DIR",
        })
    }
    fn jellyfin(self) -> Result<Jellyfin, StatusCode> {
        match self {
            Self::Movies => Jellyfin::movies(),
            Self::Shows => seasons::jellyfin(),
        }
    }
    fn ready(self) -> bool {
        enabled() && self.root().is_ok() && self.jellyfin().is_ok()
    }
}
async fn one(db: &SqlitePool, id: i64) -> Result<Option<Row>, StatusCode> {
    sqlx::query_as(&format!("{ALL} WHERE id=?"))
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|_| DB)
}

/// What was saved, and whether saving works on this server.
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "{ALL} WHERE path IS NOT NULL OR copy=1 ORDER BY id DESC LIMIT 2000"
    ))
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(
        json!({"ready":Library::Movies.ready(),"shows":Library::Shows.ready(),
        "items":rows.iter().map(Row::shown).collect::<Vec<_>>()}),
    ))
}

/// Makes the folders a file goes in, and gives the last one.
fn folders(library: &Path, row: &Row, names: &[String]) -> Result<PathBuf, StatusCode> {
    if row.season.is_none() {
        // A film gets a folder of its own, so nothing that is there already can be touched.
        let first = library.join(names.concat());
        if fs::create_dir(&first).is_ok() {
            return Ok(first);
        }
        let second = library.join(format!("{} [Archive-{}]", names.concat(), row.id));
        return fs::create_dir(&second)
            .map(|()| second)
            .map_err(|_| StatusCode::CONFLICT);
    }
    // Seasons share the show's folder. One that is there already counts, but never a link.
    let mut at = library.to_path_buf();
    for name in names {
        at.push(name);
        seasons::folder(&at)?;
    }
    Ok(at)
}
/// Takes away folders that are empty now, up to the library itself.
pub(super) fn tidy(library: &Path, folder: &Path) {
    let mut at = folder;
    while at != library && at.starts_with(library) && fs::remove_dir(at).is_ok() {
        let Some(up) = at.parent() else { break };
        at = up;
    }
}
fn write(full: &Path, url: &str) -> Result<(), StatusCode> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(full)
        .map_err(|_| StatusCode::CONFLICT)?;
    file.write_all(format!("{url}\n").as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| {
            let _ = fs::remove_file(full);
            DB
        })
}
async fn forget(db: &SqlitePool, id: i64) {
    let _ = sqlx::query("DELETE FROM archive_saves WHERE id=?")
        .bind(id)
        .execute(db)
        .await;
}

pub(crate) async fn save(
    State(db): State<SqlitePool>,
    Json(pick): Json<Pick>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    guard()?;
    let show = !pick.episodes.is_empty();
    let numbered = pick
        .episodes
        .iter()
        .all(|e| e.season <= 100 && (1..=999).contains(&e.number));
    let mut places = std::collections::HashSet::new();
    if safe_name(pick.title.trim()).is_none()
        || pick.year.is_some_and(|y| !(1880..=2100).contains(&y))
        || pick.tmdb.is_some_and(|t| t <= 0)
        || show != pick.file.is_empty()
        || pick.episodes.len() > MOST
        || !numbered
        || !pick
            .episodes
            .iter()
            .all(|e| places.insert((e.season, e.number)))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let library = if show {
        Library::Shows
    } else {
        Library::Movies
    };
    let top = library.root()?;
    let jellyfin = library.jellyfin()?;
    // Addresses come from the Archive's own list, never from whoever asks.
    let mut wanted = Vec::new();
    for (file, place) in if show {
        pick.episodes
            .iter()
            .map(|e| (&e.file, Some((e.season, e.number))))
            .collect::<Vec<_>>()
    } else {
        vec![(&pick.file, None)]
    } {
        if file.len() > 400 {
            return Err(StatusCode::BAD_REQUEST);
        }
        let found = crate::archive::picked(&pick.item, file, false).await?;
        if pick.copy && (found.bytes.is_none() || found.sha1.is_none()) {
            // Without a checksum nobody can say whether the copy is right.
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        wanted.push((file.clone(), place, found));
    }
    let _hands = HANDS.lock().await;
    let (mut saved, mut fresh, mut clash) = (Vec::new(), false, false);
    for (file, place, found) in wanted {
        let known: Option<Row> = sqlx::query_as(&format!("{ALL} WHERE item=? AND file=?"))
            .bind(&pick.item)
            .bind(&file)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?;
        if let Some(row) = known {
            if row.path.is_some() || row.copy {
                saved.push(row);
                continue;
            }
            // Left behind by a save that never finished.
            forget(&db, row.id).await;
        }
        let id = sqlx::query("INSERT INTO archive_saves(item,file,title,year,tmdb,url,season,number,copy,bytes,sha1,state) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&pick.item)
            .bind(&file)
            .bind(pick.title.trim())
            .bind(pick.year)
            .bind(pick.tmdb)
            .bind(&found.url)
            .bind(place.map(|p| p.0))
            .bind(place.map(|p| p.1))
            .bind(pick.copy)
            .bind(found.bytes)
            .bind(&found.sha1)
            .bind(if pick.copy { "copying" } else { "ready" })
            .execute(&db)
            .await
            .map_err(|_| DB)?
            .last_insert_rowid();
        let mut row = one(&db, id).await?.ok_or(DB)?;
        fresh = true;
        if !pick.copy {
            let (names, stem) = row.place()?;
            let full = folders(&top, &row, &names).and_then(|folder| {
                let full = folder.join(format!("{stem}.strm"));
                write(&full, &row.url).inspect_err(|_| tidy(&top, &folder))?;
                Ok(full)
            });
            let full = match full {
                Ok(full) => full,
                Err(why) => {
                    forget(&db, id).await;
                    // Something else holds that episode already. The others can still be saved.
                    if show && why == StatusCode::CONFLICT {
                        clash = true;
                        continue;
                    }
                    return Err(why);
                }
            };
            let full = full.to_string_lossy().to_string();
            sqlx::query("UPDATE archive_saves SET path=?,due=unixepoch()+7*86400 WHERE id=?")
                .bind(&full)
                .bind(id)
                .execute(&db)
                .await
                .map_err(|_| DB)?;
            row.path = Some(full);
        }
        saved.push(row);
    }
    if saved.is_empty() && clash {
        return Err(StatusCode::CONFLICT);
    }
    if pick.copy {
        WAKE.notify_one();
    }
    let told = !fresh || pick.copy || jellyfin.refresh().await.is_ok();
    Ok((
        if fresh {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(json!({"items":saved.iter().map(Row::shown).collect::<Vec<_>>(),"told":told})),
    ))
}

/// Episodes can be put in the TV library.
pub(crate) fn shows() -> bool {
    Library::Shows.ready()
}
/// One chapter of a serial, as an episode of its only season.
pub(crate) async fn chapter(
    db: &SqlitePool,
    title: &str,
    year: i64,
    item: &str,
    file: &str,
    number: u32,
) -> Result<(), StatusCode> {
    let file = crate::archive::nearest(item, file).await?;
    let pick = Pick {
        item: item.into(),
        file: String::new(),
        title: title.into(),
        year: Some(year),
        tmdb: None,
        copy: false,
        episodes: vec![Episode {
            file,
            season: 1,
            number,
        }],
    };
    save(State(db.clone()), Json(pick)).await.map(|_| ())
}
pub(super) fn stamp(meta: &fs::Metadata) -> String {
    format!("{}:{}.{}", meta.len(), meta.mtime(), meta.mtime_nsec())
}
fn part(top: &Path, id: i64) -> PathBuf {
    top.join(STAGE).join(format!("{id}.part"))
}
/// Whether the file is still the one Request put there.
fn untouched(row: &Row, top: &Path, path: &Path) -> bool {
    let Some(folder) = path.parent() else {
        return false;
    };
    path.starts_with(top)
        && folder != top
        && folder.canonicalize().ok().as_deref() == Some(folder)
        && path.symlink_metadata().is_ok_and(|m| {
            m.is_file()
                && if row.copy {
                    row.stamp.as_deref() == Some(&stamp(&m))
                } else {
                    m.len() < 4096 && fs::read_to_string(path).is_ok_and(|t| t.trim() == row.url)
                }
        })
}
pub(crate) async fn remove(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let _hands = HANDS.lock().await;
    let row = one(&db, id).await?.ok_or(StatusCode::NOT_FOUND)?;
    let top = row.library().root()?;
    if let Some(path) = row.path.as_deref().map(PathBuf::from)
        && path.symlink_metadata().is_ok()
    {
        if !untouched(&row, &top, &path) {
            return Err(StatusCode::CONFLICT);
        }
        fs::remove_file(&path).map_err(|_| DB)?;
        if let Some(folder) = path.parent() {
            tidy(&top, folder);
        }
    }
    sqlx::query("DELETE FROM archive_saves WHERE id=?")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    // The worker sees that its row is gone and stops.
    let _ = fs::remove_file(part(&top, id));
    if row.path.is_some()
        && let Ok(jellyfin) = row.library().jellyfin()
    {
        let _ = jellyfin.refresh().await;
    }
    Ok(StatusCode::NO_CONTENT)
}
/// Tries a copy that failed once more.
pub(crate) async fn again(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let found = sqlx::query("UPDATE archive_saves SET state='copying',why=NULL,tries=0,due=0 WHERE id=? AND copy=1 AND state!='ready'")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    if found.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    WAKE.notify_one();
    Ok(StatusCode::ACCEPTED)
}

// ---- Copying ----

/// Why a copy stopped.
enum Halt {
    /// Removed by a person, or the app is closing.
    Gone,
    /// The connection broke halfway, so it goes on right away.
    Cut,
    /// Worth another try later.
    Later(&'static str),
    /// Trying again won't help until something changes.
    Never(&'static str),
}
pub(super) const QUIET: &str = "archive.org isn’t answering.";
pub(super) const DISK: &str = "The disk can’t be written to.";
const FULL: Halt = Halt::Never(DISK);

pub(super) fn free(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the name is a valid C string, and the struct is read only when the call filled it.
    unsafe {
        (libc::statvfs(name.as_ptr(), found.as_mut_ptr()) == 0).then(|| {
            let f = found.assume_init();
            f.f_bavail * f.f_frsize
        })
    }
}
/// Copies one file from the Archive to where nobody looks yet, and checks it. Nothing stays of one
/// that isn't right.
pub(super) async fn bring(
    url: &str,
    bytes: u64,
    sum: &str,
    held: &Path,
) -> Result<(), &'static str> {
    let stage = held.parent().ok_or(DISK)?;
    seasons::folder(stage).map_err(|_| DISK)?;
    if free(stage).is_some_and(|f| f < bytes + SPARE) {
        return Err("There isn’t enough free space.");
    }
    let copied = async {
        let mut answer = crate::archive::stream(url, 0, bytes)
            .await
            .map_err(|_| QUIET)?;
        let mut out = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(held)
            .await
            .map_err(|_| DISK)?;
        let mut have = 0u64;
        while let Some(chunk) = answer.chunk().await.map_err(|_| QUIET)? {
            have += chunk.len() as u64;
            if have > bytes {
                return Err(QUIET);
            }
            out.write_all(&chunk).await.map_err(|_| DISK)?;
        }
        out.sync_all().await.map_err(|_| DISK)?;
        let check = held.to_owned();
        let real = tokio::task::spawn_blocking(move || sha1(&check)).await;
        if have != bytes || !real.is_ok_and(|s| s.is_ok_and(|s| s.eq_ignore_ascii_case(sum))) {
            return Err("A copy didn’t match the Archive’s checksum.");
        }
        Ok(())
    }
    .await;
    if copied.is_err() {
        let _ = fs::remove_file(held);
    }
    copied
}
pub(super) fn sha1(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = File::open(path)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    let mut buf = vec![0; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    Ok(hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
/// Copies one file, from where it was left. Nothing appears in the library before all of it is right.
async fn copy(db: &SqlitePool, row: &Row, stop: &crate::pipeline::Stop) -> Result<(), Halt> {
    let (Some(bytes), Some(wanted)) = (row.bytes.map(|b| b as u64), row.sha1.as_deref()) else {
        return Err(Halt::Never("The Archive lists no checksum for this file."));
    };
    let top = row
        .library()
        .root()
        .map_err(|_| Halt::Later("The library folder isn’t there."))?;
    // Moved into place just before a restart.
    if let Some(path) = row.path.as_deref().map(PathBuf::from)
        && path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == bytes)
    {
        return settle(db, row, &path).await;
    }
    let stage = top.join(STAGE);
    seasons::folder(&stage).map_err(|_| FULL)?;
    let held = part(&top, row.id);
    let mut have = match held.symlink_metadata() {
        Ok(m) if m.is_file() => m.len(),
        Ok(_) => return Err(FULL),
        Err(_) => 0,
    };
    if have > bytes {
        fs::remove_file(&held).map_err(|_| FULL)?;
        have = 0;
    }
    if free(&stage).is_some_and(|f| f < bytes - have + SPARE) {
        return Err(Halt::Never("There isn’t enough free space."));
    }
    let start = have;
    let mark = async |have: u64, moved: bool| {
        sqlx::query("UPDATE archive_saves SET done=?,why=NULL,tries=CASE WHEN ? THEN 0 ELSE tries END WHERE id=? AND state='copying'")
            .bind(have as i64)
            .bind(moved)
            .bind(row.id)
            .execute(db)
            .await
            .is_ok_and(|r| r.rows_affected() > 0)
    };
    if have < bytes {
        let quiet = Halt::Later(QUIET);
        let Ok(mut answer) = crate::archive::stream(&row.url, have, bytes).await else {
            return Err(quiet);
        };
        let mut out = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&held)
            .await
            .map_err(|_| FULL)?;
        let mut told = Instant::now();
        let mut end = Ok(());
        loop {
            if *stop.borrow() {
                end = Err(Halt::Gone);
                break;
            }
            match answer.chunk().await {
                Ok(Some(chunk)) if have + chunk.len() as u64 <= bytes => {
                    if out.write_all(&chunk).await.is_err() {
                        end = Err(FULL);
                        break;
                    }
                    have += chunk.len() as u64;
                }
                Ok(None) if have == bytes => break,
                Ok(_) | Err(_) => {
                    end = Err(if have > start && row.tries < 6 {
                        Halt::Cut
                    } else {
                        quiet
                    });
                    break;
                }
            }
            if told.elapsed() > Duration::from_secs(2) {
                told = Instant::now();
                if !mark(have, have - start > 5_000_000).await {
                    end = Err(Halt::Gone);
                    break;
                }
            }
        }
        if out.flush().await.is_err() || out.sync_all().await.is_err() {
            end = Err(FULL);
        }
        if !mark(have, have - start > 5_000_000).await {
            // Removed meanwhile, so what was copied goes too.
            let _ = fs::remove_file(&held);
            return Err(Halt::Gone);
        }
        end?;
    }
    let check = held.clone();
    let found = tokio::task::spawn_blocking(move || sha1(&check)).await;
    if !found.is_ok_and(|f| f.is_ok_and(|f| f.eq_ignore_ascii_case(wanted))) {
        let _ = fs::remove_file(&held);
        let _ = mark(0, false).await;
        return Err(Halt::Later("The copy didn’t match the Archive’s checksum."));
    }
    let path = {
        let _hands = HANDS.lock().await;
        let (names, stem) = row.place().map_err(|_| FULL)?;
        let end = row
            .file
            .rsplit_once('.')
            .map_or("mp4", |(_, e)| e)
            .to_ascii_lowercase();
        let folder = folders(&top, row, &names).map_err(|_| FULL)?;
        let path = folder.join(format!("{stem}.{end}"));
        // An episode can be there already in another format, and Jellyfin would show both.
        let taken = fs::read_dir(&folder).map_err(|_| FULL)?.flatten().any(|f| {
            Path::new(&f.file_name())
                .file_stem()
                .is_some_and(|s| s.to_string_lossy() == stem)
        });
        if taken {
            tidy(&top, &folder);
            return Err(Halt::Never("Jellyfin’s folder already has this one."));
        }
        // The place comes first, so a restart in between finds the file again.
        let mine = sqlx::query("UPDATE archive_saves SET path=? WHERE id=? AND state='copying'")
            .bind(path.to_string_lossy().to_string())
            .bind(row.id)
            .execute(db)
            .await
            .map_err(|_| FULL)?;
        if mine.rows_affected() == 0 {
            tidy(&top, &folder);
            let _ = fs::remove_file(&held);
            return Err(Halt::Gone);
        }
        fs::rename(&held, &path).map_err(|_| FULL)?;
        let _ = File::open(&folder).and_then(|f| f.sync_all());
        path
    };
    settle(db, row, &path).await
}
async fn settle(db: &SqlitePool, row: &Row, path: &Path) -> Result<(), Halt> {
    let meta = path.symlink_metadata().map_err(|_| FULL)?;
    sqlx::query("UPDATE archive_saves SET state='ready',why=NULL,stamp=?,done=? WHERE id=?")
        .bind(stamp(&meta))
        .bind(meta.len() as i64)
        .bind(row.id)
        .execute(db)
        .await
        .map_err(|_| FULL)?;
    if let Ok(jellyfin) = row.library().jellyfin() {
        let _ = jellyfin.refresh().await;
    }
    Ok(())
}
async fn stopped(db: &SqlitePool, row: &Row, halt: Halt) {
    let (state, why, wait) = match halt {
        Halt::Gone => return,
        Halt::Cut => ("copying", QUIET, 3),
        Halt::Never(why) => ("failed", why, 0),
        Halt::Later(why) => {
            let mut said = ("copying", why, 60i64 << row.tries.min(8));
            // After a few tries, see whether the file is still listed the way it was.
            if row.tries >= 2 {
                match crate::archive::picked(&row.item, &row.file, true).await {
                    Err(StatusCode::NOT_FOUND) => {
                        said = ("failed", "The Archive took this down.", 0)
                    }
                    Ok(f) if f.sha1 != row.sha1 => {
                        said = (
                            "failed",
                            "The Archive changed this file. Remove it and save it again.",
                            0,
                        )
                    }
                    _ if row.tries >= 14 => said = ("failed", why, 0),
                    _ => {}
                }
            }
            said
        }
    };
    let _ = sqlx::query("UPDATE archive_saves SET state=?,why=?,tries=tries+1,due=unixepoch()+? WHERE id=? AND state='copying'")
        .bind(state)
        .bind(why)
        .bind(wait)
        .bind(row.id)
        .execute(db)
        .await;
}
/// Once a week, whether something that streams from the Archive is still there.
async fn recheck(db: &SqlitePool) {
    let row: Option<Row> = sqlx::query_as(&format!(
        "{ALL} WHERE copy=0 AND path IS NOT NULL AND due<=unixepoch() ORDER BY due LIMIT 1"
    ))
    .fetch_optional(db)
    .await
    .unwrap_or(None);
    let Some(row) = row else { return };
    let (why, days) = match crate::archive::picked(&row.item, &row.file, true).await {
        Ok(_) => (None, 7),
        Err(StatusCode::NOT_FOUND) => (Some("The Archive took this down."), 7),
        // No answer says nothing either way.
        Err(_) => (row.why.as_deref(), 1),
    };
    let _ = sqlx::query("UPDATE archive_saves SET why=?,due=unixepoch()+? WHERE id=?")
        .bind(why)
        .bind(days * 86400)
        .bind(row.id)
        .execute(db)
        .await;
}
/// Drops unfinished copies that nothing refers to any more.
async fn sweep(db: &SqlitePool) {
    for library in [Library::Movies, Library::Shows] {
        let Ok(top) = library.root() else { continue };
        let Ok(files) = fs::read_dir(top.join(STAGE)) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let id = name
                .to_str()
                .and_then(|n| n.strip_suffix(".part")?.parse::<i64>().ok());
            if let Some(id) = id
                && matches!(one(db, id).await, Ok(None))
            {
                let _ = fs::remove_file(file.path());
            }
        }
    }
}
/// One copy at a time, for as long as the app runs.
pub(crate) async fn work(db: SqlitePool, mut stop: crate::pipeline::Stop) {
    if guard().is_err() || crate::archive::guard().is_err() {
        return;
    }
    sweep(&db).await;
    while !*stop.borrow() {
        let next: Option<Row> = sqlx::query_as(&format!(
            "{ALL} WHERE state='copying' AND due<=unixepoch() ORDER BY tries,id LIMIT 1"
        ))
        .fetch_optional(&db)
        .await
        .unwrap_or(None);
        if let Some(row) = next {
            let Err(halt) = copy(&db, &row, &stop).await else {
                continue;
            };
            let rest = matches!(halt, Halt::Later(QUIET));
            stopped(&db, &row, halt).await;
            if rest {
                // The others would meet the same silence.
                tokio::select! {
                    _ = WAKE.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                    _ = stop.changed() => {}
                }
            }
            continue;
        }
        recheck(&db).await;
        tokio::select! {
            _ = WAKE.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            _ = stop.changed() => {}
        }
    }
}
