// Search matches are ephemeral. Only an explicit selection pins the exact peer and files.
use super::*;
use crate::{acquisition, discovery};
use axum::extract::State;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, OnceLock},
    time::Instant,
};

pub fn enabled() -> bool {
    let root = PathBuf::from(env("SLSKD_INBOX"));
    acquisition::enabled()
        && env("ENABLE_ACQUISITION") == "true"
        && env("ENABLE_SLSKD_DOWNLOADS") == "true"
        && discovery::configured().contains(&"Soulseek")
        && root.is_absolute()
        && root.parent().is_some()
        && root.is_dir()
        && root.canonicalize().ok().as_ref() == Some(&root)
        && ["IMPORT_DIR", "STAGING_DIR", "INBOX"].iter().all(|k| {
            let other = PathBuf::from(env(k));
            !other.starts_with(&root) && !root.starts_with(other)
        })
}
#[derive(Deserialize)]
pub struct Search {
    q: String,
}
#[derive(Serialize)]
pub struct Folder {
    id: String,
    title: String,
    peer: String,
    files: Vec<String>,
    bytes: i64,
    free: Option<bool>,
    queue: Option<u64>,
    speed: Option<u64>,
    likely: bool,
    #[serde(skip)]
    score: i32,
    #[serde(skip)]
    manifest: String,
}
type Cache = HashMap<String, (Instant, String)>;
fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn groups(data: &Value, query: &str) -> Result<Vec<Folder>> {
    let mut folders = Vec::new();
    for peer in data.as_array().ok_or("Unexpected search response")? {
        let Some(user) = peer["username"].as_str().filter(|u| safe(u)) else {
            continue;
        };
        let mut dirs = BTreeMap::<&str, Vec<Track>>::new();
        for file in peer["files"].as_array().into_iter().flatten() {
            let Some(remote) = file["filename"].as_str() else {
                continue;
            };
            let Some((dir, name)) = remote.rsplit_once(['/', '\\']) else {
                continue;
            };
            let Some((_, ext)) = name.rsplit_once('.') else {
                continue;
            };
            if !matches!(
                ext.to_ascii_lowercase().as_str(),
                "m4b" | "m4a" | "mp3" | "flac" | "ogg" | "opus"
            ) {
                continue;
            }
            let folder = dir.rsplit(['/', '\\']).next().unwrap_or("");
            dirs.entry(dir).or_default().push(Track {
                path: format!("{folder}/{name}"),
                remote: remote.into(),
                bytes: file["size"].as_i64().unwrap_or_default(),
                sha256: String::new(),
            });
        }
        for (dir, mut tracks) in dirs {
            let mut seen = std::collections::HashSet::new();
            if tracks.len() > 500
                || tracks.iter().any(|t| {
                    t.remote.len() > 1024
                        || !t.remote.split(['/', '\\']).all(safe)
                        || !(1..=10_000_000_000).contains(&t.bytes)
                        || !seen.insert(t.path.to_lowercase())
                })
            {
                continue;
            }
            let bytes = tracks.iter().map(|t| t.bytes).sum::<i64>();
            if bytes > 20_000_000_000 {
                continue;
            }
            bay::sort_tracks(&mut tracks);
            let files: Vec<String> = tracks
                .iter()
                .map(|t| t.path.split_once('/').unwrap().1.to_owned())
                .collect();
            let folder = dir.rsplit(['/', '\\']).next().unwrap();
            let title = if files.len() == 1 {
                files[0].rsplit_once('.').unwrap().0
            } else {
                folder
            };
            if !safe(title) {
                continue;
            }
            let context = format!("{dir} {}", files[0]).to_lowercase();
            let book = [
                "audiobook",
                "audio book",
                "unabridged",
                "librivox",
                "chapter",
                "hörbuch",
                ".m4b",
                "narrated",
            ]
            .iter()
            .any(|s| context.contains(s));
            let music = [
                "remix",
                "dj edit",
                "soundtrack",
                "karaoke",
                "discography",
                "music\\",
                "music/",
            ]
            .iter()
            .any(|s| context.contains(s));
            let likely = book
                || (!music
                    && (bytes >= 80_000_000 && files.len() == 1
                        || files.len() >= 3 && bytes >= 150_000_000));
            let free = peer["hasFreeUploadSlot"].as_bool();
            let score = 100 * i32::from(likely)
                + 40 * i32::from(book)
                + 20 * i32::from(title.to_lowercase().contains(&query.to_lowercase()))
                + 10 * i32::from(free == Some(true))
                - 30 * i32::from(music);
            let mut s = Source {
                key: String::new(),
                title: title.into(),
                engine: "slskd".into(),
                rights: "User confirmed permission to download".into(),
                tracks,
                peer: user.into(),
                priority: 0,
                hash: String::new(),
                asin: String::new(),
                audiobookbay: String::new(),
                author: String::new(),
                narrator: String::new(),
                merge_m4b: false,
            };
            s.key = format!("soul:{}", s.fingerprint());
            let manifest = serde_json::to_string(&s).map_err(|_| DB)?;
            folders.push(Folder {
                id: s.key,
                title: s.title,
                peer: s.peer,
                files,
                bytes,
                free,
                queue: peer["queueLength"].as_u64(),
                speed: peer["uploadSpeed"].as_u64(),
                likely,
                score,
                manifest,
            });
        }
    }
    folders.sort_by_key(|f| {
        (
            std::cmp::Reverse(f.score),
            f.queue.unwrap_or(u64::MAX),
            std::cmp::Reverse(f.speed),
            std::cmp::Reverse(f.bytes),
        )
    });
    let mut seen = std::collections::HashSet::new();
    folders.retain(|f| seen.insert(f.id.clone()));
    folders.truncate(100);
    Ok(folders)
}
pub async fn search(
    Extension(engine): Extension<Arc<discovery::Engine>>,
    Query(input): Query<Search>,
) -> std::result::Result<Json<Vec<Folder>>, (StatusCode, &'static str)> {
    if !acquisition::enabled() || !discovery::configured().contains(&"Soulseek") {
        return Err((StatusCode::FORBIDDEN, "Configure slskd and the LAN queue"));
    }
    let q = input.q.trim();
    if !(2..=120).contains(&q.chars().count()) {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    let _slot = engine
        .slots
        .try_acquire()
        .map_err(|_| (StatusCode::TOO_MANY_REQUESTS, "Search busy. Retry shortly."))?;
    let data = tokio::time::timeout(
        Duration::from_secs(13),
        discovery::soul_search(&engine.client, q),
    )
    .await
    .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Soulseek search timed out"))?
    .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    let mut folders = groups(&data, q).map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    if enabled() {
        let mut recent = cache()
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, DB))?;
        recent.retain(|_, (time, _)| time.elapsed() < Duration::from_secs(1800));
        for f in &mut folders {
            recent.insert(
                f.id.clone(),
                (Instant::now(), std::mem::take(&mut f.manifest)),
            );
        }
        let mut size: usize = recent.values().map(|(_, m)| m.len()).sum();
        while recent.len() > 500 || size > 24_000_000 {
            let oldest = recent.iter().min_by_key(|(_, v)| v.0).unwrap().0.clone();
            size -= recent.remove(&oldest).unwrap().1.len();
        }
    }
    Ok(Json(folders))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    id: String,
    authorized: bool,
}
pub async fn select(
    State(db): State<SqlitePool>,
    Json(input): Json<Selection>,
) -> std::result::Result<Json<acquisition::Row>, StatusCode> {
    if !enabled() || !input.authorized {
        return Err(StatusCode::FORBIDDEN);
    }
    let manifest = cache()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .get(&input.id)
        .filter(|(time, _)| time.elapsed() < Duration::from_secs(1800))
        .map(|(_, m)| m.clone())
        .ok_or(StatusCode::CONFLICT)?;
    let source: Source = serde_json::from_str(&manifest).map_err(|_| StatusCode::CONFLICT)?;
    sqlx::query("INSERT OR IGNORE INTO soulseek_selections(source_id,manifest) VALUES (?,?)")
        .bind(&input.id)
        .bind(manifest)
        .execute(&db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    acquisition::insert_request(
        &db,
        acquisition::NewRequest {
            key: source.key,
            title: source.title,
        },
        Some((input.id, String::new())),
    )
    .await
}
pub(super) async fn load(db: &SqlitePool, j: &Job) -> Result<Source> {
    if !enabled() {
        return Err("Check Soulseek downloads and completed volume");
    }
    let manifest: String =
        sqlx::query_scalar("SELECT manifest FROM soulseek_selections WHERE source_id=?")
            .bind(&j.key)
            .fetch_one(db)
            .await
            .map_err(|_| "Missing Soulseek selection")?;
    let mut s: Source = serde_json::from_str(&manifest).map_err(|_| "Source changed")?;
    let key = std::mem::take(&mut s.key);
    if key != j.key
        || j.fingerprint.as_ref() != Some(&key)
        || key != format!("soul:{}", s.fingerprint())
    {
        return Err("Source changed");
    }
    s.key = key;
    Ok(s)
}
