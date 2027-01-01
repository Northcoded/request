//! A commentary from the Internet Archive as a second audio track of a film in Jellyfin. It is one
//! audio file beside the film, which Jellyfin lists by name. The film itself is never touched.
use super::{
    archived::{DISK, HANDS, STAGE, bring, stamp},
    *,
};
use crate::{archive, push, push::To};
use axum::http::HeaderMap;
use std::process::Stdio;
use tokio::sync::Notify;

static WAKE: Notify = Notify::const_new();
/// Nobody starts a commentary later into the film than this, or the film into the commentary.
const FAR: f64 = 3600.0;

#[derive(sqlx::FromRow)]
struct Row {
    tmdb: i64,
    item: String,
    film: String,
    who: String,
    lag: f64,
    state: String,
    why: Option<String>,
    path: Option<String>,
    stamp: Option<String>,
    device: Option<String>,
    tries: i64,
}
const ALL: &str =
    "SELECT tmdb,item,film,who,lag,state,why,path,stamp,device,tries FROM commentaries";

fn ready() -> bool {
    enabled() && root("REQUEST_STREAM_MOVIES_DIR").is_ok() && Jellyfin::movies().is_ok()
}
/// Where the film is on this side, when Request can put something beside it.
fn local(jelly: &Jellyfin, path: &str) -> Option<PathBuf> {
    let top = root("REQUEST_STREAM_MOVIES_DIR").ok()?;
    let path = path.replace('\\', "/");
    let path = Path::new(&path);
    let inside = match path.strip_prefix(&jelly.mapped_root) {
        Ok(rest) => top.join(rest),
        // Jellyfin can see the same folder somewhere else. Its own folder and its name are enough.
        Err(_) => top
            .join(path.parent()?.file_name()?)
            .join(path.file_name()?),
    };
    if inside
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let real = inside.canonicalize().ok()?;
    (real.starts_with(top.canonicalize().ok()?)
        && inside.symlink_metadata().ok()?.is_file()
        && writable(inside.parent()?))
    .then_some(inside)
}
async fn rows(db: &SqlitePool, tmdb: i64) -> Result<Vec<Row>, StatusCode> {
    sqlx::query_as(&format!("{ALL} WHERE tmdb=?"))
        .bind(tmdb)
        .fetch_all(db)
        .await
        .map_err(|_| DB)
}
/// What is known about a film's commentaries, and whether its Jellyfin copy can have one.
pub(crate) async fn list(
    State(db): State<SqlitePool>,
    RoutePath(tmdb): RoutePath<i64>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let place = if !ready() {
        "off"
    } else {
        let jelly = Jellyfin::movies()?;
        match jelly.held(tmdb).await {
            Ok(Some(film)) => match film["Path"].as_str().and_then(|p| local(&jelly, p)) {
                Some(_) => "here",
                None => "elsewhere",
            },
            Ok(None) => "missing",
            Err(_) => "quiet",
        }
    };
    Ok(Json(
        json!({"film":place,"tracks":rows(&db, tmdb).await?.iter().map(|r| json!({"item":r.item,"lag":r.lag,"state":r.state,"why":r.why})).collect::<Vec<_>>()}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wish {
    item: String,
    film: String,
    who: String,
    lag: f64,
    /// Put it in Jellyfin, or there again with this timing.
    #[serde(default)]
    jellyfin: bool,
}
pub(crate) async fn set(
    State(db): State<SqlitePool>,
    RoutePath(tmdb): RoutePath<i64>,
    headers: HeaderMap,
    Json(wish): Json<Wish>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    archive::guard()?;
    let who = safe_name(wish.who.trim().trim_end_matches('.')).ok_or(StatusCode::BAD_REQUEST)?;
    if tmdb <= 0
        || !archive::valid(&wish.item)
        || safe_name(&wish.film).is_none()
        || !wish.lag.is_finite()
        || wish.lag.abs() > FAR
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if wish.jellyfin && !ready() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    sqlx::query("INSERT INTO commentaries(tmdb,item,film,who,lag,state,device) VALUES(?1,?2,?3,?4,?5,CASE WHEN ?6 THEN 'copying' ELSE 'timed' END,?7)
        ON CONFLICT(tmdb,item) DO UPDATE SET lag=excluded.lag,device=excluded.device,tries=0,due=0,
        why=CASE WHEN ?6 THEN NULL ELSE why END,state=CASE WHEN ?6 THEN 'copying' ELSE state END")
        .bind(tmdb)
        .bind(&wish.item)
        .bind(wish.film.trim())
        .bind(who.chars().take(90).collect::<String>())
        .bind((wish.lag * 10.0).round() / 10.0)
        .bind(wish.jellyfin)
        .bind(push::device(&headers))
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    WAKE.notify_one();
    Ok(StatusCode::ACCEPTED)
}
/// Takes back the file Request made, unless somebody changed it.
fn take_back(row: &Row) -> Result<(), StatusCode> {
    let (Some(path), Some(known)) = (&row.path, &row.stamp) else {
        return Ok(());
    };
    let path = PathBuf::from(path);
    let top = root("REQUEST_STREAM_MOVIES_DIR")?;
    if path.starts_with(&top)
        && path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && stamp(&m) == *known)
    {
        fs::remove_file(&path).map_err(|_| DB)?;
    }
    Ok(())
}
fn kept(top: &Path, item: &str) -> PathBuf {
    top.join(STAGE).join(format!("commentary-{item}"))
}
pub(crate) async fn remove(
    State(db): State<SqlitePool>,
    RoutePath((tmdb, item)): RoutePath<(i64, String)>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let _hands = HANDS.lock().await;
    let row = rows(&db, tmdb)
        .await?
        .into_iter()
        .find(|r| r.item == item)
        .ok_or(StatusCode::NOT_FOUND)?;
    take_back(&row)?;
    // The timing stays, so it doesn't have to be found again.
    sqlx::query("UPDATE commentaries SET state='timed',why=NULL,path=NULL,stamp=NULL WHERE tmdb=? AND item=?")
        .bind(tmdb)
        .bind(&item)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    if let Ok(top) = root("REQUEST_STREAM_MOVIES_DIR")
        && archive::valid(&item)
    {
        let _ = fs::remove_file(kept(&top, &item));
    }
    if let Ok(jelly) = Jellyfin::movies()
        && let Ok(Some(film)) = jelly.held(tmdb).await
    {
        let _ = rescan(&jelly, &film).await;
    }
    Ok(StatusCode::NO_CONTENT)
}
async fn rescan(jelly: &Jellyfin, film: &Value) -> Result<(), StatusCode> {
    let id = film["Id"].as_str().ok_or(BAD_UPSTREAM)?;
    jelly
        .say(
            reqwest::Method::POST,
            &format!("Items/{id}/Refresh"),
            &[
                ("metadataRefreshMode", "Default"),
                ("imageRefreshMode", "None"),
            ],
            None,
        )
        .await
        .map(|_| ())
}
/// Lines the voices up with the film. The film's own sound goes under them, lower while somebody
/// talks. A streamed film would have to be fetched whole for that, so there the voices are alone.
async fn mix(voices: &Path, film: &Path, lag: f64, to: &Path) -> Result<(), &'static str> {
    let streamed = film
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("strm"));
    let shift = if lag >= 0.0 {
        format!("adelay={}:all=1", (lag * 1000.0).round() as i64)
    } else {
        format!("atrim=start={},asetpts=PTS-STARTPTS", -lag)
    };
    let under = async |with_film: bool| {
        let mut cmd = tokio::process::Command::new("ffmpeg");
        cmd.kill_on_drop(true)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "-nostdin",
                "-y",
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(voices);
        let voice = format!("[0:a:0]{shift},aformat=sample_rates=48000:channel_layouts=stereo");
        if with_film {
            cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
                .arg(film);
            cmd.args(["-filter_complex", &format!("{voice},asplit[v][key];[1:a:0]aformat=sample_rates=48000:channel_layouts=stereo,volume=0.5[f];[f][key]sidechaincompress=threshold=0.03:ratio=8:attack=40:release=900[low];[low][v]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.95[out]")]);
        } else {
            cmd.args(["-filter_complex", &format!("{voice}[out]")]);
        }
        cmd.args([
            "-map",
            "[out]",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .arg(to);
        matches!(
            tokio::time::timeout(Duration::from_secs(3 * 3600), cmd.status()).await,
            Ok(Ok(s)) if s.success()
        )
    };
    // A silent film has nothing to put under it.
    if !streamed && under(true).await || under(false).await {
        return Ok(());
    }
    let _ = fs::remove_file(to);
    Err("The recording couldn’t be read.")
}
enum Halt {
    /// It may work later.
    Wait(&'static str),
    Stop(&'static str),
}
async fn place(db: &SqlitePool, row: &Row) -> Result<(), Halt> {
    let top = root("REQUEST_STREAM_MOVIES_DIR").map_err(|_| Halt::Wait(DISK))?;
    let jelly = Jellyfin::movies().map_err(|_| Halt::Wait("Jellyfin isn’t set up."))?;
    let film = jelly
        .held(row.tmdb)
        .await
        .map_err(|_| Halt::Wait("Jellyfin isn’t answering."))?
        .ok_or(Halt::Stop("The film isn’t in Jellyfin."))?;
    let beside = film["Path"]
        .as_str()
        .and_then(|p| local(&jelly, p))
        .ok_or(Halt::Stop("Request can’t write to this film’s folder."))?;
    let source = kept(&top, &row.item);
    let track = archive::commentary::track(&row.item)
        .await
        .map_err(|_| Halt::Wait(super::archived::QUIET))?;
    if !source
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == track.bytes)
    {
        let _ = fs::remove_file(&source);
        bring(&track.url, track.bytes, &track.sha1, &source)
            .await
            .map_err(Halt::Wait)?;
    }
    let made = top
        .join(STAGE)
        .join(format!("commentary-{}.made", row.tmdb));
    mix(&source, &beside, row.lag, &made)
        .await
        .map_err(Halt::Stop)?;
    let _hands = HANDS.lock().await;
    let name = beside
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(Halt::Stop(DISK))?;
    // Jellyfin shows what stands between the film's name and the ending. A dot would cut it short.
    let label = match row.who.as_str() {
        "Commentary" => "Commentary".to_owned(),
        who => format!("Commentary - {}", who.replace('.', "")),
    };
    let to = beside.with_file_name(format!("{name}.{label}.m4a"));
    let now = rows(db, row.tmdb)
        .await
        .map_err(|_| Halt::Wait(DISK))?
        .into_iter()
        .find(|r| r.item == row.item);
    // Taken back or lined up again meanwhile.
    let current = now.is_some_and(|r| r.state == "copying" && r.lag == row.lag);
    if !current {
        let _ = fs::remove_file(&made);
        return Ok(());
    }
    take_back(row).map_err(|_| Halt::Wait(DISK))?;
    if to.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&made);
        return Err(Halt::Stop("There is a commentary with that name already."));
    }
    fs::rename(&made, &to).map_err(|_| Halt::Wait(DISK))?;
    let known = to
        .symlink_metadata()
        .map(|m| stamp(&m))
        .map_err(|_| Halt::Wait(DISK))?;
    sqlx::query("UPDATE commentaries SET state='listing',why=NULL,path=?,stamp=?,tries=0,due=unixepoch()+3 WHERE tmdb=? AND item=?")
        .bind(to.to_string_lossy().to_string())
        .bind(known)
        .bind(row.tmdb)
        .bind(&row.item)
        .execute(db)
        .await
        .map_err(|_| Halt::Wait(DISK))?;
    let _ = rescan(&jelly, &film).await;
    Ok(())
}
/// Whether Jellyfin offers it now.
async fn listed(row: &Row) -> Result<bool, StatusCode> {
    let jelly = Jellyfin::movies()?;
    let film = jelly.held(row.tmdb).await?.ok_or(StatusCode::NOT_FOUND)?;
    let id = film["Id"].as_str().ok_or(BAD_UPSTREAM)?;
    let whole = jelly
        .say(
            reqwest::Method::GET,
            "Items",
            &[("ids", id), ("fields", "MediaStreams")],
            None,
        )
        .await?;
    let name = row
        .path
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        .map(|n| n.to_string_lossy().to_string())
        .ok_or(DB)?;
    Ok(whole["Items"][0]["MediaStreams"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| {
            s["Type"] == "Audio"
                && s["Path"]
                    .as_str()
                    .is_some_and(|p| p.replace('\\', "/").ends_with(&name))
        }))
}
async fn step(db: &SqlitePool) -> bool {
    let row: Option<Row> = sqlx::query_as(&format!(
        "{ALL} WHERE state IN ('copying','listing') AND due<=unixepoch() ORDER BY due LIMIT 1"
    ))
    .fetch_optional(db)
    .await
    .unwrap_or(None);
    let Some(row) = row else { return false };
    let put = async |state: &str, why: Option<&str>, wait: i64| {
        let _ = sqlx::query("UPDATE commentaries SET state=?,why=?,due=unixepoch()+?,tries=tries+1 WHERE tmdb=? AND item=? AND state=? AND lag=?")
            .bind(state)
            .bind(why)
            .bind(wait)
            .bind(row.tmdb)
            .bind(&row.item)
            .bind(&row.state)
            .bind(row.lag)
            .execute(db)
            .await;
    };
    if row.state == "copying" {
        match place(db, &row).await {
            Ok(()) => {}
            Err(Halt::Wait(why)) if row.tries < 6 => {
                put("copying", Some(why), 20 << row.tries).await
            }
            Err(Halt::Wait(why) | Halt::Stop(why)) => put("failed", Some(why), 0).await,
        }
        return true;
    }
    match listed(&row).await {
        Ok(true) => {
            put("ready", None, 0).await;
            push::post(
                db,
                To::Asker(row.device.as_deref()),
                json!({"title":row.film,"body":"The commentary is in Jellyfin. Pick it under Audio.","tag":format!("commentary-{}", row.tmdb),"url":format!("/movie/{}", row.tmdb)}),
            );
        }
        _ if row.tries < 30 => put("listing", None, 4 + row.tries * 2).await,
        _ => {
            put(
                "failed",
                Some("Jellyfin hasn’t listed it. Scan the library there."),
                0,
            )
            .await
        }
    }
    true
}
/// A film that was deleted doesn't need its commentary, and a folder with only that looks broken.
async fn sweep(db: &SqlitePool) {
    let all: Vec<Row> = sqlx::query_as(&format!("{ALL} WHERE state='ready' AND path IS NOT NULL"))
        .fetch_all(db)
        .await
        .unwrap_or_default();
    let Ok(top) = root("REQUEST_STREAM_MOVIES_DIR") else {
        return;
    };
    for row in all {
        let Some(path) = row.path.as_deref().map(PathBuf::from) else {
            continue;
        };
        let Some(folder) = path.parent() else {
            continue;
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let Some((film, _)) = name.split_once(".Commentary") else {
            continue;
        };
        let Ok(files) = fs::read_dir(folder) else {
            continue;
        };
        let left = files.flatten().any(|f| {
            let other = f.file_name().to_string_lossy().to_lowercase();
            other.starts_with(&film.to_lowercase())
                && [
                    ".mkv", ".mp4", ".strm", ".avi", ".m4v", ".ts", ".webm", ".mov", ".iso", ".wmv",
                ]
                .iter()
                .any(|e| other.ends_with(e))
        });
        if !left && take_back(&row).is_ok() {
            let _hands = HANDS.lock().await;
            super::archived::tidy(&top, folder);
            let _ = fs::remove_file(kept(&top, &row.item));
            let _ = sqlx::query("UPDATE commentaries SET state='timed',path=NULL,stamp=NULL WHERE tmdb=? AND item=?")
                .bind(row.tmdb)
                .bind(&row.item)
                .execute(db)
                .await;
        }
    }
}
pub(crate) async fn work(db: SqlitePool, mut stop: crate::pipeline::Stop) {
    if guard().is_err() || archive::guard().is_err() {
        return;
    }
    let mut looked = std::time::Instant::now();
    while !*stop.borrow() {
        if looked.elapsed() > Duration::from_secs(600) {
            looked = std::time::Instant::now();
            sweep(&db).await;
        }
        // Stopping doesn't wait for two hours of sound. What was half made is made again.
        tokio::select! {
            busy = step(&db) => if busy { continue },
            _ = stop.changed() => continue,
        }
        tokio::select! {
            _ = WAKE.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(4)) => {}
            _ = stop.changed() => {}
        }
    }
}
