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
    configured() && problem().is_none()
}
pub(super) fn configured() -> bool {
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
pub(super) fn on_disk(s: &Source) -> bool {
    let inbox = PathBuf::from(env("SLSKD_INBOX"));
    s.tracks.iter().all(|t| inbox.join(&t.path).is_file())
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
    directory: String,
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
            let single_m4b = files.len() == 1 && files[0].to_ascii_lowercase().ends_with(".m4b");
            let likely = complete_set(&files)
                && !music
                && (book
                    || bytes >= 80_000_000 && files.len() == 1
                    || files.len() >= 3 && bytes >= 150_000_000);
            let free = peer["hasFreeUploadSlot"].as_bool();
            let score = 100 * i32::from(likely)
                + 35 * i32::from(single_m4b && likely)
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
                directory: dir.into(),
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
    #[serde(skip)]
    book: Option<(String, String)>,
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
    acquisition::insert_book(
        &db,
        acquisition::NewRequest {
            key: source.key,
            title: source.title,
        },
        Some((input.id, String::new())),
        input.book,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Download {
    title: String,
    author: String,
    soul: bool,
    bay: bool,
    authorized: bool,
}
impl Download {
    /// From every source this server has. Whoever asked for it confirmed that they may.
    pub(super) fn of(title: &str, author: &str) -> Self {
        Self {
            title: title.into(),
            author: author.into(),
            soul: true,
            bay: true,
            authorized: true,
        }
    }
}

// A search response can be a subset of a folder. Reject visible holes and
// samples for automatic selection. Keep the raw folder available for review.
pub(super) fn complete_set(files: &[String]) -> bool {
    if files.is_empty() {
        return false;
    }
    let mut indices = Vec::new();
    for file in files {
        let stem = file.rsplit_once('.').map_or(file.as_str(), |v| v.0);
        let label = words(stem);
        let tokens: Vec<_> = label.split_whitespace().collect();
        if tokens.iter().any(|v| {
            matches!(
                *v,
                "remix"
                    | "karaoke"
                    | "soundtrack"
                    | "sample"
                    | "preview"
                    | "trailer"
                    | "excerpt"
                    | "incomplete"
                    | "instrumental"
                    | "samplepack"
                    | "acapella"
                    | "bootleg"
                    | "megamix"
                    | "ringtone"
                    | "abridged"
            )
        }) || [
            "dj edit",
            "radio edit",
            "club mix",
            "extended mix",
            "original mix",
            "music video",
        ]
        .iter()
        .any(|m| label.contains(m))
        {
            return false;
        }
        let explicit = tokens
            .iter()
            .position(|v| matches!(*v, "chapter" | "track" | "part" | "disc" | "cd"));
        let offset = explicit.map_or(0, |v| v + 1);
        // A single file labelled CD2, Part03 or Ch04 is only a fragment.
        if tokens.iter().any(|word| {
            ["cd", "disc", "disk", "part", "chapter", "ch", "track"]
                .iter()
                .any(|prefix| {
                    word.strip_prefix(prefix)
                        .is_some_and(|suffix| suffix.parse::<u16>().is_ok())
                })
        }) {
            if files.len() == 1 {
                return false;
            }
            if explicit.is_none()
                && tokens[0].parse::<usize>().is_err()
                && let Some(n) = tokens.iter().find_map(|t| {
                    ["chapter", "track", "part", "disc", "disk", "cd", "ch"]
                        .iter()
                        .find_map(|prefix| t.strip_prefix(prefix)?.parse::<usize>().ok())
                })
            {
                indices.push(n);
            }
        }
        if let Some(n) = tokens
            .get(offset)
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|v| *v <= 999)
        {
            if tokens.get(offset + 1) == Some(&"of")
                && tokens
                    .get(offset + 2)
                    .and_then(|v| v.parse::<usize>().ok())
                    .is_some_and(|count| count != files.len())
            {
                return false;
            }
            if files.len() > 1 || explicit.is_some() {
                indices.push(n);
            }
            if files.len() == 1 && explicit.is_some() {
                return false;
            }
        }
    }
    indices.sort_unstable();
    indices.is_empty() || (indices[0] <= 1 && indices.windows(2).all(|pair| pair[1] == pair[0] + 1))
}
#[test]
fn excludes_samples_and_gaps() {
    let check = |a: &[&str]| complete_set(&a.iter().map(|v| v.to_string()).collect::<Vec<_>>());
    assert!(check(&["02.mp3", "01.mp3"]));
    assert!(check(&["1984.m4b"]));
    assert!(!check(&["Chapter 1.mp3", "Chapter 3.mp3"]));
    assert!(!check(&["01 of 30.mp3", "02 of 30.mp3"]));
    assert!(!check(&["Dracula (Remix).m4b"]));
    assert!(!check(&["Part 1.mp3"]));
    assert!(!check(&["Dracula CD2.m4b"]));
    assert!(!check(&["Ch01.mp3", "Ch03.mp3"]));
    assert!(check(&["Ch02.mp3", "Ch01.mp3"]));
    assert!(!check(&["01.mp3", "02 (Radio Edit).mp3"]));
    assert!(matches_book(
        "Bram Stoker - Dracula [128 kbps]",
        "",
        "dracula",
        "bram stoker"
    ));
    assert!(!matches_book(
        "Dracula",
        "Abridged/Bram Stoker",
        "dracula",
        "bram stoker"
    ));
}
pub(super) fn words(value: &str) -> String {
    value
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// Require a full title phrase and the author. In particular "It" must not
// select "It Ends With Us", "Bit" or a collection by the same author.
pub(super) fn matches_book(label: &str, author_context: &str, title: &str, author: &str) -> bool {
    let name = format!(" {} ", words(label));
    let context = words(author_context);
    if context.split_whitespace().any(|t| {
        matches!(
            t,
            "abridged" | "incomplete" | "sampler" | "samples" | "excerpt" | "remixes"
        )
    }) {
        return false;
    }
    let writer = format!(" {author} ");
    let author_near_title = author_context.rsplit(['/', '\\']).take(2).any(|part| {
        let part = words(part);
        part == author || part == format!("{author} {title}") || part == format!("{title} {author}")
    });
    if !author_near_title && !name.contains(&writer) {
        return false;
    }
    let rest = name.replace(&writer, " ");
    let needle = format!(" {title} ");
    if !rest.contains(&needle) {
        return false;
    }
    let extra = rest.replacen(&needle, " ", 1);
    extra.split_whitespace().all(|token| {
        matches!(
            token,
            "by" | "unabridged"
                | "audiobook"
                | "audiobooks"
                | "m4b"
                | "mp3"
                | "m4a"
                | "flac"
                | "opus"
                | "ogg"
                | "english"
                | "audible"
                | "studios"
                | "kbps"
        ) || token
            .strip_suffix("kbps")
            .unwrap_or(token)
            .parse::<u16>()
            .is_ok_and(|rate| {
                matches!(
                    rate,
                    32 | 48 | 64 | 80 | 96 | 112 | 128 | 160 | 192 | 224 | 256 | 320
                ) && (token.ends_with("kbps") || extra.contains(&format!("{token} kbps")))
            })
            || (token.len() == 4
                && token
                    .parse::<u16>()
                    .is_ok_and(|year| (1800..=2100).contains(&year)))
    })
}

/// A clear title and author, already cleaned for matching.
struct Wish {
    title: String,
    author: String,
    query: String,
    book: Option<(String, String)>,
}
type Picked = std::result::Result<Option<Json<acquisition::Row>>, StatusCode>;

async fn folders(engine: &Arc<discovery::Engine>, wish: &Wish) -> Option<Vec<Folder>> {
    let mut terms = vec![wish.query.clone()];
    if wish.query.chars().count() <= 110 {
        terms.insert(0, format!("{} audiobook", wish.query))
    }
    let mut answered = None;
    for q in terms {
        let Ok(Json(folders)) = search(Extension(engine.clone()), Query(Search { q })).await else {
            continue;
        };
        let mut matches: Vec<_> = folders
            .into_iter()
            .filter(|f| f.likely && matches_book(&f.title, &f.directory, &wish.title, &wish.author))
            .collect();
        matches.sort_by_key(|f| {
            std::cmp::Reverse((
                f.files.len() == 1 && f.files[0].to_lowercase().ends_with(".m4b"),
                f.free == Some(true),
                f.score,
                std::cmp::Reverse(f.queue.unwrap_or(u64::MAX)),
                f.speed,
            ))
        });
        if !matches.is_empty() {
            return Some(matches);
        }
        answered = Some(vec![]);
    }
    answered
}
/// Saves folders from different people as backups for a one-click job.
async fn save_backups(
    db: &SqlitePool,
    job: i64,
    main: &str,
    spare: &[&Folder],
    first: i64,
) -> std::result::Result<(), StatusCode> {
    for (n, alt) in spare.iter().enumerate() {
        let manifest = cache()
            .lock()
            .ok()
            .and_then(|c| c.get(&alt.id).map(|(_, m)| m.clone()));
        if let Some(m) = manifest {
            sqlx::query(
                "INSERT OR IGNORE INTO soulseek_selections(source_id,manifest) VALUES (?,?)",
            )
            .bind(&alt.id)
            .bind(m)
            .execute(db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            sqlx::query("INSERT OR IGNORE INTO book_alternatives(job_id,priority,source_id,transfer_key) SELECT id,?,?,? FROM acquisition_jobs WHERE one_click=1 AND id=? AND fingerprint=? AND state IN ('requested','queued','transferring')")
                .bind(first + n as i64).bind(&alt.id).bind(&alt.id).bind(job).bind(main).execute(db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
        }
    }
    Ok(())
}
fn different_people<'a>(matches: &'a [Folder], skip: Option<&'a String>) -> Vec<&'a Folder> {
    let mut peers: std::collections::HashSet<&String> = skip.into_iter().collect();
    matches
        .iter()
        .filter(|a| peers.insert(&a.peer))
        .take(2)
        .collect()
}

async fn from_soulseek(
    db: &SqlitePool,
    engine: &Arc<discovery::Engine>,
    wish: &Wish,
    responded: &mut bool,
) -> Picked {
    let Some(matches) = folders(engine, wish).await else {
        return Ok(None);
    };
    *responded = true;
    let Some(f) = matches.first() else {
        return Ok(None);
    };
    let row = select(
        State(db.clone()),
        Json(Selection {
            id: f.id.clone(),
            authorized: true,
            book: wish.book.clone(),
        }),
    )
    .await?;
    if env("ENABLE_SOURCE_FALLBACK") == "true" {
        let spare = different_people(&matches[1..], Some(&f.peer));
        save_backups(db, row.0.job_id, &f.id, &spare, 0).await?;
    }
    Ok(Some(row))
}

async fn from_bay(db: &SqlitePool, wish: &Wish, responded: &mut bool) -> Picked {
    use crate::audiobookbay as bay;
    let Json(items) = bay::search(Query(bay::SearchQuery {
        q: wish.query.clone(),
    }))
    .await
    .map_err(|(status, _)| status)?;
    *responded = true;
    let mut candidates = items
        .into_iter()
        .filter(|i| {
            i.recording_candidate() && matches_book(&i.title, "", &wish.title, &wish.author)
        })
        .take(2);
    let Some(item) = candidates.next() else {
        return Ok(None);
    };
    let book = wish.book.clone();
    let row = bay::select(
        State(db.clone()),
        Json(bay::Select {
            url: item.url,
            authorized: true,
            book: book.clone(),
        }),
    )
    .await;
    if let Some(alt) = candidates.next() {
        match row {
            Err(StatusCode::BAD_GATEWAY | StatusCode::UNPROCESSABLE_ENTITY) => {
                return bay::select(
                    State(db.clone()),
                    Json(bay::Select {
                        url: alt.url,
                        authorized: true,
                        book,
                    }),
                )
                .await
                .map(Some);
            }
            Ok(ref job) if env("ENABLE_SOURCE_FALLBACK") == "true" => {
                if let Ok(Ok((key, hash))) =
                    tokio::time::timeout(Duration::from_secs(7), bay::resolve(&alt.url)).await
                {
                    let fp = format!("bt:{hash}");
                    sqlx::query("INSERT OR IGNORE INTO book_alternatives(job_id,priority,source_id,listing,transfer_key) SELECT id,0,?,?,? FROM acquisition_jobs WHERE one_click=1 AND id=? AND fingerprint LIKE 'bt:%' AND fingerprint<>? AND fallback_from IS NULL AND state IN ('requested','queued','transferring')")
                    .bind(&fp).bind(alt.url).bind(key).bind(job.0.job_id).bind(&fp).execute(db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
                }
            }
            _ => {}
        }
    }
    row.map(Some)
}

/// Approved Prowlarr indexers, for TorBox only. Copies TorBox already holds come first.
async fn from_prowlarr(db: &SqlitePool, wish: &Wish, responded: &mut bool) -> Picked {
    use crate::prowlarr::{Prowlarr, Search as Find};
    let ids = crate::debrid::movies::approved("REQUEST_AUDIOBOOK_INDEXERS")?;
    if ids.is_empty() {
        return Ok(None);
    }
    let client = Prowlarr::new().map_err(|_| StatusCode::BAD_GATEWAY)?;
    let found = client
        .search(
            Find::Audiobook(wish.query.clone()),
            Some(&ids),
            Duration::from_secs(30),
        )
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    *responded |= found.reports.iter().any(|r| r.trouble.is_none());
    let m4b = |title: &str| words(title).split(' ').any(|w| w == "m4b");
    let (mut torrents, mut posts): (Vec<_>, Vec<_>) = found
        .releases
        .into_iter()
        .filter(|r| {
            matches_book(&r.title, "", &wish.title, &wish.author)
                && !words(&r.title)
                    .split(' ')
                    .any(|w| matches!(w, "abridged" | "excerpt" | "incomplete" | "sample"))
        })
        .partition(|r| r.torrent);
    torrents.sort_by_key(|r| std::cmp::Reverse((m4b(&r.title), r.seeders)));
    torrents.truncate(5);
    let mut hashes = Vec::new();
    for r in &torrents {
        let hash = match &r.hash {
            Some(h) => Some(h.clone()),
            None => client.resolve(r).await.map(|t| t.hash),
        };
        if let Some(h) = hash.filter(|h| !hashes.contains(h)) {
            hashes.push(h);
        }
    }
    let held = if hashes.is_empty() {
        Default::default()
    } else {
        crate::debrid::TorBox::new()?
            .cached(&hashes, false)
            .await
            .unwrap_or_default()
    };
    // Ready now, then Usenet, which does not depend on anyone sharing, then other torrents.
    let (now, later): (Vec<_>, Vec<_>) = hashes.into_iter().partition(|h| held.contains_key(h));
    let mut picks: Vec<String> = now.iter().map(|h| format!("bt:{h}")).collect();
    if crate::debrid::usenet::available() {
        posts.sort_by_key(|r| std::cmp::Reverse((m4b(&r.title), r.grabs)));
        for r in posts.iter().take(2) {
            if let Some(id) = crate::debrid::usenet::remember(db, r).await? {
                picks.push(format!("nz:{id}"));
            }
        }
    }
    picks.extend(later.iter().map(|h| format!("bt:{h}")));
    let Some(first) = picks.first().cloned() else {
        return Ok(None);
    };
    let key = |fp: &str| format!("bay:{:x}", Sha256::digest(&fp.as_bytes()[3..]));
    let title = wish.book.as_ref().map(|b| b.0.clone()).unwrap_or_default();
    let row = acquisition::insert_book(
        db,
        acquisition::NewRequest {
            key: key(&first),
            title,
        },
        Some((first.clone(), String::new())),
        wish.book.clone(),
    )
    .await?;
    if env("ENABLE_SOURCE_FALLBACK") == "true"
        && let Some(next) = picks.get(1)
    {
        sqlx::query("INSERT OR IGNORE INTO book_alternatives(job_id,priority,source_id,transfer_key) SELECT id,0,?,? FROM acquisition_jobs WHERE one_click=1 AND id=? AND fingerprint=? AND state IN ('requested','queued','transferring')")
            .bind(next).bind(key(next)).bind(row.0.job_id).bind(&first).execute(db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    Ok(Some(row))
}

/// LibriVox's volunteers have read many books that are out of copyright. The last resort, because
/// most people would rather have the reading they know.
async fn from_librivox(db: &SqlitePool, wish: &Wish) -> Picked {
    let Some((title, author)) = &wish.book else {
        return Ok(None);
    };
    let found = librivox::find(title, author)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let Some(id) = found else {
        return Ok(None);
    };
    acquisition::insert_book(
        db,
        acquisition::NewRequest {
            key: format!("librivox:{id}"),
            title: title.clone(),
        },
        Some((format!("lv:{id}"), String::new())),
        wish.book.clone(),
    )
    .await
    .map(Some)
}

/// Looks for Soulseek backups after a TorBox job starts, without keeping the person waiting.
fn soulseek_backups(db: SqlitePool, engine: Arc<discovery::Engine>, wish: Wish, job: i64) {
    tokio::spawn(async move {
        let main: Option<String> =
            sqlx::query_scalar("SELECT fingerprint FROM acquisition_jobs WHERE id=?")
                .bind(job)
                .fetch_optional(&db)
                .await
                .ok()
                .flatten();
        if let Some(main) = main.filter(|f| f.starts_with("bt:") || f.starts_with("nz:"))
            && let Some(matches) = folders(&engine, &wish).await
        {
            // Another matching torrent keeps priority 0.
            let _ = save_backups(&db, job, &main, &different_people(&matches, None), 1).await;
        }
    });
}

pub async fn download(
    State(db): State<SqlitePool>,
    Extension(engine): Extension<Arc<discovery::Engine>>,
    Json(input): Json<Download>,
) -> std::result::Result<Json<acquisition::Row>, StatusCode> {
    fetch(db, engine, input).await
}
/// Asks every source for one book and takes the best recording. Not found means that all of them
/// answered and none has it.
pub(super) async fn fetch(
    db: SqlitePool,
    engine: Arc<discovery::Engine>,
    input: Download,
) -> std::result::Result<Json<acquisition::Row>, StatusCode> {
    let soul = input.soul && enabled();
    let torrent = input.bay && crate::audiobookbay::direct_enabled();
    let free = librivox::enabled();
    if !input.authorized || !(soul || torrent || free) {
        return Err(StatusCode::FORBIDDEN);
    }
    let title = words(&input.title);
    let author = words(&input.author);
    let query = format!("{author} {title}");
    if title.is_empty() || author.is_empty() || query.chars().count() > 120 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let clean = |s: &str| s.replace(['/', '\\'], " - ").trim().to_owned();
    let book = Some((clean(&input.title), clean(&input.author)));
    if !book.as_ref().is_some_and(|(t, a)| safe(t) && safe(a)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let wish = Wish {
        title,
        author,
        query,
        book,
    };
    let mut responded = false;
    let mut trouble = None;
    if torrent && cloud::enabled() {
        // TorBox first. A source that is down must not hide the ones after it.
        for prowlarr in [false, true] {
            let picked = if prowlarr {
                from_prowlarr(&db, &wish, &mut responded).await
            } else {
                from_bay(&db, &wish, &mut responded).await
            };
            if let Ok(Some(row)) = picked {
                if soul && env("ENABLE_SOURCE_FALLBACK") == "true" {
                    soulseek_backups(db, engine, wish, row.0.job_id);
                }
                return Ok(row);
            }
        }
        if soul {
            match from_soulseek(&db, &engine, &wish, &mut responded).await {
                Ok(Some(row)) => return Ok(row),
                Ok(None) => {}
                Err(why) => trouble = Some(why),
            }
        }
    } else {
        if soul {
            match from_soulseek(&db, &engine, &wish, &mut responded).await {
                Ok(Some(row)) => return Ok(row),
                Ok(None) => {}
                Err(why) => trouble = Some(why),
            }
        }
        if torrent && trouble.is_none() {
            match from_bay(&db, &wish, &mut responded).await {
                Ok(Some(row)) => return Ok(row),
                Ok(None) => {}
                Err(why) => trouble = Some(why),
            }
        }
    }
    if free {
        match from_librivox(&db, &wish).await {
            Ok(Some(row)) => return Ok(row),
            // What it lacks says nothing about the others.
            Ok(None) => responded |= !(soul || torrent),
            Err(StatusCode::BAD_GATEWAY) if soul || torrent => {}
            Err(why) => trouble = trouble.or(Some(why)),
        }
    }
    if let Some(why) = trouble {
        return Err(why);
    }
    Err(if responded {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_GATEWAY
    })
}

#[test]
fn short_book_titles_require_a_distinct_match() {
    for candidate in [
        "Stephen King - It (1986).m4b",
        "It - Stephen King",
        "Stephen King - IT [Unabridged]",
    ] {
        assert!(matches_book(candidate, "", "it", "stephen king"));
    }
    for candidate in [
        "Stephen King - Bit",
        "Stephen King - It Chapter 2",
        "It - Other Author",
        "Stephen King - It Ends With Us",
        "Stephen King - It collection",
    ] {
        assert!(!matches_book(candidate, "", "it", "stephen king"));
    }
    assert!(!matches_book(
        "It.m4b",
        "Stephen King/Other Author/It",
        "it",
        "stephen king"
    ));
    assert!(matches_book(
        "It",
        "Books/Stephen King/It",
        "it",
        "stephen king"
    ));
}
