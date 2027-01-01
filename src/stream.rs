//! Opt-in single-movie STRM proof of concept.
//! A path capability authorizes one previously approved Request-owned file.
//! Browser sessions are not required on the narrowly scoped /stream/:token route.
pub(crate) mod archived;
pub(crate) mod cinemania;
pub(crate) mod commentary;
pub(crate) mod drivein;
mod index;
pub(crate) mod seasons;
use axum::{
    Json,
    extract::{Path as RoutePath, State},
    http::StatusCode,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Url};
use ring::rand::SecureRandom;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::Write,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const BAD_UPSTREAM: StatusCode = StatusCode::BAD_GATEWAY;

pub(crate) fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_STREAM_POC").as_deref() == Ok("true")
}
fn guard() -> Result<(), StatusCode> {
    if enabled() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
pub(crate) fn is_capability_path(path: &str) -> bool {
    path.strip_prefix("/stream/").is_some_and(|token| {
        token.len() == 43
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}
fn token_hash(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}
fn new_token() -> Result<String, StatusCode> {
    let mut random = [0u8; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| DB)?;
    Ok(URL_SAFE_NO_PAD.encode(random))
}
pub(crate) fn safe_name(title: &str) -> Option<String> {
    if title.is_empty() || title.len() > 160 || title.starts_with('.') {
        return None;
    }
    let result: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '\'' | '&') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let result = result.trim_matches([' ', '.']).to_owned();
    (!result.is_empty() && result != "." && result != "..").then_some(result)
}
pub(crate) fn movie_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
pub(crate) fn movie_filename_matches(name: &str, title: &str, year: i64) -> bool {
    let normalized = movie_key(name);
    let wanted = movie_key(title);
    let name_lower = name.to_ascii_lowercase();
    wanted.len() >= 3
        && normalized.contains(&wanted)
        && name_lower.contains(&year.to_string())
        && [".mkv", ".mp4", ".m4v", ".avi", ".webm", ".ts"]
            .iter()
            .any(|ext| name_lower.ends_with(ext))
}
fn root(setting: &str) -> Result<PathBuf, StatusCode> {
    let raw = std::env::var(setting).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let path = PathBuf::from(raw);
    if !path.is_absolute() || !path.is_dir() || path.canonicalize().ok().as_ref() != Some(&path) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(path)
}
pub(crate) fn scoped_network_base(setting: &str) -> Result<Url, StatusCode> {
    let raw = std::env::var(setting).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let url = Url::parse(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let local = url
        .host_str()
        .and_then(|h| h.parse::<IpAddr>().ok())
        .is_some_and(|ip| match ip {
            IpAddr::V4(a) => a.is_private() || a.is_loopback(),
            IpAddr::V6(a) => a.is_unique_local() || a.is_loopback(),
        });
    if (url.scheme() != "https" && !(url.scheme() == "http" && local))
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(url)
}
fn playback_base() -> Result<Url, StatusCode> {
    scoped_network_base("REQUEST_STREAM_BASE_URL")
}
/// A folder as Jellyfin sees it.
fn mapped(setting: &str) -> Result<PathBuf, StatusCode> {
    let raw = std::env::var(setting).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let path = PathBuf::from(raw);
    if !path.is_absolute() || path == Path::new("/") {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(path)
}
pub(crate) fn preflight() -> Result<(), StatusCode> {
    playback_base()?;
    root("REQUEST_STREAM_MOVIES_DIR")?;
    Jellyfin::movies()?;
    Ok(())
}

pub(crate) async fn probe(id: &str) -> bool {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let Ok(jelly) = Jellyfin::movies() else {
        return false;
    };
    let Ok(url) = jelly.base.join(&format!("Videos/{id}/stream?static=true")) else {
        return false;
    };
    let Ok(mut response) = jelly
        .http
        .get(url)
        .header("Authorization", jelly.authorization)
        .header("Range", "bytes=0-4095")
        .send()
        .await
    else {
        return false;
    };
    if !matches!(
        response.status(),
        StatusCode::OK | StatusCode::PARTIAL_CONTENT
    ) {
        return false;
    }
    if !response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.starts_with("video/") || s.starts_with("application/octet-stream"))
    {
        return false;
    }
    matches!(response.chunk().await,Ok(Some(bytes)) if !bytes.is_empty())
}

/// The household can resume a paused title even if another viewer finished it.
pub(crate) fn position(people: &[Value], duration: Option<u64>) -> (&'static str, Option<f64>) {
    let mut best = 0f64;
    let mut paused = false;
    for p in people {
        let ticks = p["PlaybackPositionTicks"].as_u64().unwrap_or_default();
        let percent = p["PlayedPercentage"].as_f64().unwrap_or_default();
        if ticks > 0 || (p["Played"] != true && percent > 0. && percent < 100.) {
            paused = true;
            let fraction = match duration {
                Some(d) if d > 0 && ticks > 0 => ticks as f64 / d as f64,
                _ => percent / 100.,
            };
            if fraction < 1. {
                best = best.max(fraction)
            }
        }
    }
    if paused {
        ("resume", (best > 0.).then_some(best))
    } else if people.iter().any(|p| p["Played"] == true) {
        ("watched", None)
    } else if people.iter().any(|p| p["Played"] == false) {
        ("ready", None)
    } else {
        ("unknown", None)
    }
}

/// One item as Jellyfin knows it.
#[derive(Default)]
pub(crate) struct Known {
    /// Each person's progress.
    pub(crate) people: Vec<Value>,
    pub(crate) name: Option<String>,
    pub(crate) tmdb: Option<i64>,
}
/// Whether someone has this movie or season on right now, paused or not. No answer counts as no.
pub(crate) async fn on_screen(item: &str) -> bool {
    let plain = |v: &Value| v.as_str().map(|s| s.replace('-', "").to_lowercase());
    let Ok(sessions) = sessions().await else {
        return false;
    };
    let item = item.to_lowercase();
    sessions.as_array().into_iter().flatten().any(|s| {
        let on = &s["NowPlayingItem"];
        [&on["Id"], &on["SeasonId"]]
            .into_iter()
            .any(|id| plain(id).as_deref() == Some(&item))
    })
}
async fn sessions() -> Result<Value, StatusCode> {
    let jelly = Jellyfin::movies()?;
    let mut response = jelly
        .http
        .get(jelly.base.join("Sessions").map_err(|_| BAD_UPSTREAM)?)
        .header("Authorization", jelly.authorization.clone())
        .query(&[("activeWithinSeconds", "900")])
        .send()
        .await
        .map_err(|_| BAD_UPSTREAM)?;
    if !response.status().is_success() {
        return Err(BAD_UPSTREAM);
    }
    let mut raw = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| BAD_UPSTREAM)? {
        if raw.len() + chunk.len() > 4_000_000 {
            return Err(BAD_UPSTREAM);
        }
        raw.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&raw).map_err(|_| BAD_UPSTREAM)
}
/// What Jellyfin says about these items. An error if any answer is missing.
pub(crate) async fn watched(items: &[&str]) -> Result<HashMap<String, Known>, StatusCode> {
    history(items, false).await
}
pub(crate) async fn history(
    items: &[&str],
    episodes: bool,
) -> Result<HashMap<String, Known>, StatusCode> {
    read_history(
        items,
        if episodes {
            &["Episode"]
        } else {
            &["Movie", "Season"]
        },
    )
    .await
}
pub(crate) async fn read_history(
    items: &[&str],
    kinds: &[&str],
) -> Result<HashMap<String, Known>, StatusCode> {
    if items.is_empty() {
        return Ok(HashMap::new());
    }
    let jelly = Jellyfin::movies()?;
    let get = async |path: &str, query: &[(&str, &str)]| -> Result<Value, StatusCode> {
        let url = jelly.base.join(path).map_err(|_| BAD_UPSTREAM)?;
        let response = jelly
            .http
            .get(url)
            .header("Authorization", jelly.authorization.clone())
            .query(query)
            .send()
            .await
            .map_err(|_| BAD_UPSTREAM)?;
        if !response.status().is_success() {
            return Err(BAD_UPSTREAM);
        }
        response.json().await.map_err(|_| BAD_UPSTREAM)
    };
    let people = get("Users", &[]).await?;
    let mut found: HashMap<String, Known> = HashMap::new();
    for person in people.as_array().ok_or(BAD_UPSTREAM)? {
        let user = person["Id"].as_str().ok_or(BAD_UPSTREAM)?;
        for ids in items.chunks(50) {
            let answer = get(
                "Items",
                &[
                    ("userId", user),
                    ("ids", &ids.join(",")),
                    ("enableUserData", "true"),
                    ("fields", "ProviderIds"),
                ],
            )
            .await?;
            for item in answer["Items"].as_array().ok_or(BAD_UPSTREAM)? {
                // A season that Jellyfin listed only by its first episode can't be judged.
                if let (Some(id), Some(kind)) = (item["Id"].as_str(), item["Type"].as_str())
                    && kinds.contains(&kind)
                {
                    let known = found.entry(id.replace('-', "")).or_default();
                    known.people.push(item["UserData"].clone());
                    known.name = item["Name"].as_str().map(str::to_owned);
                    known.tmdb = item["ProviderIds"]["Tmdb"]
                        .as_str()
                        .and_then(|n| n.parse().ok());
                }
            }
        }
    }
    Ok(found)
}

struct Jellyfin {
    http: Client,
    base: Url,
    authorization: reqwest::header::HeaderValue,
    mapped_root: PathBuf,
}
impl Jellyfin {
    fn movies() -> Result<Self, StatusCode> {
        Self::new(mapped("REQUEST_JELLYFIN_MOVIES_PATH")?)
    }
    fn new(mapped_root: PathBuf) -> Result<Self, StatusCode> {
        Ok(Self {
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(12))
                .build()
                .map_err(|_| DB)?,
            base: scoped_network_base("REQUEST_JELLYFIN_URL")?,
            authorization: crate::jellyfin::authorization()?,
            mapped_root,
        })
    }
    async fn refresh(&self) -> Result<(), StatusCode> {
        let url = self
            .base
            .join("Library/Refresh")
            .map_err(|_| BAD_UPSTREAM)?;
        let response = self
            .http
            .post(url)
            .header("Authorization", self.authorization.clone())
            .send()
            .await
            .map_err(|_| BAD_UPSTREAM)?;
        if !response.status().is_success() {
            return Err(BAD_UPSTREAM);
        }
        // Something is about to change, so the page shouldn't open with the shelf from before.
        crate::known::drop(&crate::cinema::shelf_key(&self.base, 0)).await;
        Ok(())
    }
    /// One page of the library with file paths. New arrivals come first, so the usual answer is
    /// on the first page.
    async fn page(&self, kind: &str, page: usize, size: usize) -> Result<Vec<Value>, StatusCode> {
        let url = self.base.join("Items").map_err(|_| BAD_UPSTREAM)?;
        let response = self
            .http
            .get(url)
            .header("Authorization", self.authorization.clone())
            .query(&[
                ("Recursive", "true".to_owned()),
                ("IncludeItemTypes", kind.to_owned()),
                ("Fields", "Path,ProviderIds".to_owned()),
                ("SortBy", "DateCreated".to_owned()),
                ("SortOrder", "Descending".to_owned()),
                ("StartIndex", (page * size).to_string()),
                ("Limit", size.to_string()),
            ])
            .send()
            .await
            .map_err(|_| BAD_UPSTREAM)?;
        if !response.status().is_success() {
            return Err(BAD_UPSTREAM);
        }
        let mut data: Value = response.json().await.map_err(|_| BAD_UPSTREAM)?;
        match data["Items"].take() {
            Value::Array(items) => {
                index::remember(kind, page, &items);
                Ok(items)
            }
            _ => Err(BAD_UPSTREAM),
        }
    }
    async fn find(
        &self,
        local_path: &Path,
        root: &Path,
        tmdb: Option<i64>,
    ) -> Result<Option<String>, StatusCode> {
        let relative = local_path.strip_prefix(root).map_err(|_| DB)?;
        let expected = self
            .mapped_root
            .join(relative)
            .to_string_lossy()
            .to_string();
        let tail = format!("/{}", relative.to_string_lossy());
        let mut last = 100;
        for page in index::order("Movie", &tail, 100) {
            if page > last {
                return Ok(None);
            }
            let items = self.page("Movie", page, 100).await?;
            for item in &items {
                // The folder name holds Request's own number, so its end is enough even when
                // Jellyfin sees the folder somewhere else.
                if item["Path"]
                    .as_str()
                    .is_some_and(|p| p == expected || p.replace('\\', "/").ends_with(&tail))
                {
                    if let (Some(expected), Some(actual)) = (
                        tmdb,
                        item["ProviderIds"]["Tmdb"]
                            .as_str()
                            .and_then(|v| v.parse::<i64>().ok()),
                    ) && expected != actual
                    {
                        return Ok(None);
                    }
                    return item["Id"]
                        .as_str()
                        .map(ToOwned::to_owned)
                        .map(Some)
                        .ok_or(BAD_UPSTREAM);
                }
            }
            if items.len() < 100 {
                last = last.min(page);
            }
            if page == 0 && last == 0 {
                return Ok(None);
            }
        }
        if last < 100 {
            Ok(None)
        } else {
            Err(BAD_UPSTREAM)
        }
    }
}
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        // SAFETY: the pointer is a valid C string for the length of the call.
        .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK | libc::X_OK) } == 0)
}
type Checked = (&'static str, &'static str, String);
/// Jellyfin itself, then each streams folder on both sides.
pub(crate) async fn checks() -> Vec<Checked> {
    if !enabled() {
        let why = "Turned off. Set ENABLE_STREAM_POC to true.";
        return vec![("Jellyfin", "off", why.into())];
    }
    let folders = async {
        let client = Jellyfin::new(PathBuf::new())
            .map_err(|_| "Its address or API key is missing or isn't valid.")?;
        let url = client
            .base
            .join("Library/VirtualFolders")
            .map_err(|_| "Its address isn't valid.")?;
        let response = client
            .http
            .get(url)
            .header("Authorization", client.authorization.clone())
            .send()
            .await
            .map_err(
                |_| "Request can't reach Jellyfin. Check its address and that it's running.",
            )?;
        if matches!(response.status().as_u16(), 401 | 403) {
            return Err("Jellyfin refused the API key.");
        }
        if !response.status().is_success() {
            return Err("Jellyfin sent an unexpected answer.");
        }
        response
            .json::<Value>()
            .await
            .map_err(|_| "Jellyfin sent an unexpected answer.")
    }
    .await;
    let mut rows = vec![match &folders {
        Ok(_) => ("Jellyfin", "ok", "Connected.".into()),
        Err(why) => ("Jellyfin", "bad", (*why).into()),
    }];
    for (name, here, there, library) in [
        (
            "Movies folder",
            "REQUEST_STREAM_MOVIES_DIR",
            "REQUEST_JELLYFIN_MOVIES_PATH",
            "Movies",
        ),
        (
            "TV folder",
            "REQUEST_STREAM_SHOWS_DIR",
            "REQUEST_JELLYFIN_SHOWS_PATH",
            "Shows",
        ),
    ] {
        let (state, message) = folder_check(here, there, library, folders.as_ref().ok());
        rows.push((name, state, message));
    }
    rows
}
fn folder_check(
    here: &str,
    there: &str,
    library: &str,
    folders: Option<&Value>,
) -> (&'static str, String) {
    if !std::env::var(here).is_ok_and(|v| !v.trim().is_empty()) {
        return ("off", format!("Not set up. Add {here} and {there}."));
    }
    let Ok(local) = root(here) else {
        return (
            "bad",
            "The container can't see this folder. Check the volume line in Compose.".into(),
        );
    };
    if !writable(&local) {
        return (
            "bad",
            "Request can't write to this folder. Check who owns it on the server.".into(),
        );
    }
    let Ok(path) = mapped(there) else {
        return ("bad", format!("{there} is missing or isn't a full path."));
    };
    let Some(folders) = folders else {
        return ("bad", "Can't be checked until Jellyfin answers.".into());
    };
    let kind = if library == "Movies" {
        "movies"
    } else {
        "tvshows"
    };
    let within = |f: &Value| {
        f["Locations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|l| path.starts_with(l))
    };
    let libraries = folders.as_array().map(Vec::as_slice).unwrap_or(&[]);
    if libraries
        .iter()
        .any(|f| f["CollectionType"] == kind && within(f))
    {
        ("ok", format!("Ready, and in Jellyfin's {library} library."))
    } else {
        (
            "bad",
            format!(
                "Add {} to your {library} library in Jellyfin.",
                path.display()
            ),
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PublishMovie {
    pub(crate) transfer_id: i64,
    pub(crate) file_id: i64,
    pub(crate) title: String,
    pub(crate) year: i64,
    pub(crate) authorized: bool,
    /// Set only inside Request, when the release matched but its file name is hidden.
    #[serde(skip)]
    pub(crate) checked: bool,
}
type MovieRow = (i64, i64, String, i64, String, Option<String>);
async fn record(db: &SqlitePool, id: i64) -> Result<Value, StatusCode> {
    let value: Option<MovieRow> = sqlx::query_as(
        "SELECT id,transfer_id,title,release_year,state,jellyfin_item_id FROM stream_movies WHERE id=?"
    ).bind(id).fetch_optional(db).await.map_err(|_| DB)?;
    let (id, transfer_id, title, year, state, jellyfin_item_id) =
        value.ok_or(StatusCode::NOT_FOUND)?;
    Ok(
        json!({"id":id,"transfer_id":transfer_id,"title":title,"year":year,
        "state":state,"jellyfin_item_id":jellyfin_item_id}),
    )
}
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    guard()?;
    let rows: Vec<MovieRow> = sqlx::query_as(
        "SELECT id,transfer_id,title,release_year,state,jellyfin_item_id FROM stream_movies
         WHERE state != 'removed' ORDER BY id DESC LIMIT 50",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, _, title, year, state, _)| {
                json!({"id":id,"title":title,"year":year,"state":state})
            })
            .collect(),
    ))
}
pub(crate) async fn create(
    State(db): State<SqlitePool>,
    Json(input): Json<PublishMovie>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    guard()?;
    if !input.authorized {
        return Err(StatusCode::FORBIDDEN);
    }
    if input.transfer_id <= 0 || input.file_id < 0 || !(1900..=2100).contains(&input.year) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let name = safe_name(&input.title).ok_or(StatusCode::BAD_REQUEST)?;
    if name != input.title {
        return Err(StatusCode::BAD_REQUEST);
    }
    let files_root = root("REQUEST_STREAM_MOVIES_DIR")?;
    let base = playback_base()?;
    let jellyfin = Jellyfin::movies()?;
    let movie_key = movie_key(&input.title);
    let filename = crate::debrid::video_file_name(&db, input.transfer_id, input.file_id).await?;
    if !input.checked && !movie_filename_matches(&filename, &input.title, input.year) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let token = new_token()?;
    let hash = token_hash(&token);
    let result = sqlx::query(
        "INSERT INTO stream_movies(transfer_id,file_id,title,title_key,release_year,token_hash,state)
         VALUES(?,?,?,?,?,?,'preparing')"
    ).bind(input.transfer_id).bind(input.file_id)
        .bind(&input.title).bind(movie_key).bind(input.year).bind(hash)
        .execute(&db).await;
    let id = match result {
        Ok(value) => value.last_insert_rowid(),
        Err(sqlx::Error::Database(ref err)) if err.is_unique_violation() => {
            return Err(StatusCode::CONFLICT);
        }
        Err(_) => return Err(DB),
    };
    // An isolated directory prevents ever overwriting an existing user's media.
    let folder = files_root.join(format!("{} ({}) [Request-{}]", name, input.year, id));
    let full = folder.join(format!("{} ({}).strm", name, input.year));
    let url = base
        .join(&format!("stream/{token}"))
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let saved = (|| -> Result<(), StatusCode> {
        fs::create_dir(&folder).map_err(|_| StatusCode::CONFLICT)?;
        if folder
            .symlink_metadata()
            .map_err(|_| DB)?
            .file_type()
            .is_symlink()
        {
            return Err(StatusCode::CONFLICT);
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&full)
            .map_err(|_| StatusCode::CONFLICT)?;
        file.write_all(format!("{url}\n").as_bytes())
            .map_err(|_| DB)?;
        file.sync_all().map_err(|_| DB)?;
        File::open(&folder)
            .and_then(|f| f.sync_all())
            .map_err(|_| DB)?;
        Ok(())
    })();
    if let Err(status) = saved {
        sqlx::query("UPDATE stream_movies SET state='failed' WHERE id=?")
            .bind(id)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
        return Err(status);
    }
    sqlx::query("UPDATE stream_movies SET file_path=?,updated_at=unixepoch() WHERE id=?")
        .bind(full.to_string_lossy().to_string())
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    // A scan can be asynchronous; 'available' requires a later exact path match.
    scanned((false, id));
    if jellyfin.refresh().await.is_err() {
        sqlx::query("UPDATE stream_movies SET state='repairing' WHERE id=?")
            .bind(id)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
    }
    Ok((StatusCode::CREATED, Json(record(&db, id).await?)))
}
/// Whether it is a season, and its number.
type Scan = (bool, i64);
/// When Request last asked Jellyfin to scan for each title.
static SCANS: LazyLock<Mutex<HashMap<Scan, Instant>>> = LazyLock::new(Default::default);
fn scans() -> std::sync::MutexGuard<'static, HashMap<Scan, Instant>> {
    SCANS.lock().unwrap_or_else(|e| e.into_inner())
}
fn scanned(id: Scan) {
    let mut scans = scans();
    scans.retain(|_, at| at.elapsed() < Duration::from_secs(3600));
    scans.insert(id, Instant::now());
}

/// Jellyfin does not list it yet. Asks for another scan when the last one is old or was before a
/// restart, and calls it a problem after four minutes.
async fn waiting(jellyfin: &Jellyfin, id: Scan) -> Option<Problem> {
    let age = scans().get(&id).map(Instant::elapsed);
    if age.is_none_or(|a| a > Duration::from_secs(600)) {
        if jellyfin.refresh().await.is_err() {
            return Some(Problem::Jellyfin);
        }
        scanned(id);
        return None;
    }
    (age > Some(Duration::from_secs(240))).then_some(Problem::NotListed)
}
/// The file still holds the token Request put there.
fn owns(path: &Path, hash: Option<&str>) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let token = text.trim().rsplit('/').next().unwrap_or("");
    text.len() <= 1024
        && is_capability_path(&format!("/stream/{token}"))
        && Some(token_hash(token).as_str()) == hash
}

/// Why a published title is not playable yet, in words for the person waiting.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Problem {
    /// Jellyfin works, but does not list the movie.
    NotListed,
    /// Jellyfin did not answer or refused.
    Jellyfin,
    /// Request's own file for Jellyfin is gone or was changed.
    File,
    /// TorBox does not hold the file any more.
    TorBox,
    /// TorBox did not answer, which says nothing about the file.
    Quiet,
    Bytes(StatusCode),
}
impl Problem {
    pub(crate) fn message(&self, show: bool) -> String {
        let (what, library, path) = if show {
            ("season", "Shows", "REQUEST_JELLYFIN_SHOWS_PATH")
        } else {
            ("movie", "Movies", "REQUEST_JELLYFIN_MOVIES_PATH")
        };
        match self {
            Self::NotListed => format!(
                "Jellyfin hasn't added this {what}. In Jellyfin, check that the {library} library includes {}, then scan it.",
                std::env::var(path).unwrap_or_default()
            ),
            Self::Jellyfin => "Jellyfin didn't answer Request. Check that it's running and that its API key still works.".into(),
            Self::File => "Request's file for Jellyfin is missing or can't be read. Check the streams folder.".into(),
            Self::TorBox => "TorBox no longer has this copy.".into(),
            Self::Bytes(_) => "TorBox did not return a playable byte range.".into(),
            Self::Quiet => "TorBox didn't answer Request. Check again shortly.".into(),
        }
    }
}

pub(crate) async fn status(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<Json<Value>, StatusCode> {
    Ok(Json(look(&db, id).await?.0))
}
/// The current record, and the problem when it is not available or still being scanned.
pub(crate) async fn look(db: &SqlitePool, id: i64) -> Result<(Value, Option<Problem>), StatusCode> {
    guard()?;
    inspect(db, id, false).await
}
pub(crate) async fn inspect(
    db: &SqlitePool,
    id: i64,
    sync: bool,
) -> Result<(Value, Option<Problem>), StatusCode> {
    let entry = record(db, id).await?;
    if entry["state"] == "removed" {
        return Err(StatusCode::GONE);
    }
    let (file_path, file_id, tmdb, hash): (String, i64, Option<i64>, Option<String>) =
        sqlx::query_as("SELECT file_path,file_id,tmdb,token_hash FROM stream_movies WHERE id=?")
            .bind(id)
            .fetch_one(db)
            .await
            .map_err(|_| DB)?;
    if entry["state"] == "failed" || file_path.is_empty() {
        return Ok((entry, Some(Problem::File)));
    }
    let local = PathBuf::from(file_path);
    let movies = root("REQUEST_STREAM_MOVIES_DIR")?;
    let intact = local.parent().and_then(Path::parent) == Some(movies.as_path())
        && local
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
        && local
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .as_deref()
            == local.parent()
        && owns(&local, hash.as_deref());
    let mut item = None;
    let problem = if !intact {
        Some(Problem::File)
    } else {
        let jellyfin = Jellyfin::movies()?;
        match jellyfin.find(&local, &movies, tmdb).await {
            Ok(Some(found)) => {
                let transfer = entry["transfer_id"].as_i64().ok_or(DB)?;
                item = Some(found);
                if sync {
                    None
                } else {
                    match crate::debrid::video_file_name(db, transfer, file_id).await {
                        Ok(_) => crate::debrid::relay::reachable(db, transfer, file_id)
                            .await
                            .err()
                            .map(Problem::Bytes),
                        Err(
                            StatusCode::NOT_FOUND
                            | StatusCode::CONFLICT
                            | StatusCode::UNPROCESSABLE_ENTITY,
                        ) => Some(Problem::TorBox),
                        Err(_) => Some(Problem::Quiet),
                    }
                }
            }
            Ok(None) => waiting(&jellyfin, (false, id)).await,
            Err(_) => Some(Problem::Jellyfin),
        }
    };
    if sync && problem == Some(Problem::Jellyfin) {
        return Err(BAD_UPSTREAM);
    }
    let next = match (&problem, &item) {
        (Some(_), _) => "repairing",
        (None, Some(_)) => "available",
        (None, None) => "preparing",
    };
    sqlx::query("UPDATE stream_movies SET state=?,jellyfin_item_id=?,updated_at=unixepoch() WHERE id=? AND state NOT IN ('removed','failed') AND transfer_id=? AND (NOT ? OR state='available')")
        .bind(next).bind(item).bind(id).bind(entry["transfer_id"].as_i64().ok_or(DB)?).bind(sync)
        .execute(db).await.map_err(|_| DB)?;
    Ok((record(db, id).await?, problem))
}
pub(crate) async fn refresh(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let entry = record(&db, id).await?;
    if entry["state"] == "removed" {
        return Err(StatusCode::GONE);
    }
    if entry["state"] == "failed" {
        return Err(StatusCode::CONFLICT);
    }
    root("REQUEST_STREAM_MOVIES_DIR")?;
    Jellyfin::movies()?.refresh().await?;
    scanned((false, id));
    status(State(db), RoutePath(id)).await
}
pub(crate) async fn playback(
    State(db): State<SqlitePool>,
    RoutePath(token): RoutePath<String>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, StatusCode> {
    guard()?;
    if !is_capability_path(&format!("/stream/{token}")) {
        return Err(StatusCode::NOT_FOUND);
    }
    let hash = token_hash(&token);
    let (kind, id, transfer, file) = playing(&db, &hash).await?.ok_or(StatusCode::NOT_FOUND)?;
    let mut answer =
        crate::debrid::relay::serve(&db, (transfer, file), &method, &headers, Some((&kind, id)))
            .await;
    // TorBox may have let the file go since. Often it can be had back while the player waits.
    if matches!(answer, Err(StatusCode::NOT_FOUND | StatusCode::CONFLICT))
        && crate::debrid::movies::lost::played(&db, &kind, id, transfer).await
        && let Some((_, _, transfer, file)) = playing(&db, &hash).await?
    {
        answer = crate::debrid::relay::serve(
            &db,
            (transfer, file),
            &method,
            &headers,
            Some((&kind, id)),
        )
        .await;
    }
    // A new signed link was refused too. A different encode cannot safely
    // continue the current byte range, so replace it for the next playback.
    if matches!(answer, Err(StatusCode::GONE)) {
        crate::debrid::movies::lost::failed_source(&db, &kind, id, transfer).await;
        return Err(StatusCode::BAD_GATEWAY);
    }
    match answer {
        Ok(answer) => Ok(answer),
        Err(error) => {
            eprintln!(
                "Jellyfin asked for title {id}, but TorBox didn't supply it (HTTP {}).",
                error.as_u16()
            );
            Err(
                if error == StatusCode::NOT_FOUND || error == StatusCode::CONFLICT {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    error
                },
            )
        }
    }
}
/// What a playback token stands for: the kind of title, its number, the transfer and the file.
async fn playing(
    db: &SqlitePool,
    hash: &str,
) -> Result<Option<(String, i64, i64, i64)>, StatusCode> {
    sqlx::query_as(
        "SELECT 'movie',id,transfer_id,file_id FROM stream_movies
         WHERE token_hash=?1 AND state IN ('preparing','available','repairing')
         UNION ALL SELECT 'season',s.id,s.transfer_id,e.file_id FROM stream_episodes e
         JOIN stream_seasons s ON s.id=e.season_id
         WHERE e.token_hash=?1 AND s.state IN ('preparing','available','repairing')",
    )
    .bind(hash)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)
}
pub(crate) async fn remove(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let entry = record(&db, id).await?;
    if entry["state"] == "removed" {
        return Ok(StatusCode::NO_CONTENT);
    }
    let data: (String, String) =
        sqlx::query_as("SELECT file_path,token_hash FROM stream_movies WHERE id=?")
            .bind(id)
            .fetch_one(&db)
            .await
            .map_err(|_| DB)?;
    let (file_path, hash) = data;
    if file_path.is_empty() {
        return Err(StatusCode::CONFLICT);
    }
    let dir = root("REQUEST_STREAM_MOVIES_DIR")?;
    let path = PathBuf::from(file_path);
    // Someone may have cleaned up by hand. Then only the record is left to close.
    if path.symlink_metadata().is_ok() {
        let parent = path.parent().ok_or(StatusCode::CONFLICT)?;
        let parent_meta = parent
            .symlink_metadata()
            .map_err(|_| StatusCode::CONFLICT)?;
        let file_meta = path.symlink_metadata().map_err(|_| StatusCode::CONFLICT)?;
        if parent.parent() != Some(dir.as_path())
            || !parent_meta.is_dir()
            || parent_meta.file_type().is_symlink()
            || parent.canonicalize().ok().as_deref() != Some(parent)
            || !file_meta.is_file()
            || file_meta.file_type().is_symlink()
        {
            return Err(StatusCode::CONFLICT);
        }
        if !owns(&path, Some(&hash)) {
            return Err(StatusCode::CONFLICT);
        }
        fs::remove_file(&path).map_err(|_| DB)?;
        // Only remove our own, newly created empty directory. Never touch siblings.
        let _ = fs::remove_dir(parent);
    }
    sqlx::query("UPDATE stream_movies SET state='removed',token_hash=NULL,jellyfin_item_id=NULL,updated_at=unixepoch() WHERE id=?")
        .bind(id).execute(&db).await.map_err(|_| DB)?;
    // A failed scan does not undo the safe removal.
    if let Ok(jellyfin) = Jellyfin::movies() {
        let _ = jellyfin.refresh().await;
    }
    Ok(StatusCode::NO_CONTENT)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_scope_and_names() {
        assert!(!is_capability_path("/stream/abc"));
        assert!(!is_capability_path("/stream/"));
        assert!(is_capability_path(&format!("/stream/{}", "a".repeat(43))));
        assert_eq!(safe_name("../movie"), None);
        assert_eq!(safe_name("A/B"), Some("A_B".into()));
    }
    #[test]
    fn explicit_movie_match() {
        assert!(movie_filename_matches(
            "Project.Hail.Mary.2026.1080p.mkv",
            "Project Hail Mary",
            2026
        ));
        assert!(!movie_filename_matches(
            "Wrong.Movie.2026.mkv",
            "Project Hail Mary",
            2026
        ));
        assert!(!movie_filename_matches(
            "Project.Hail.Mary.2027.mkv",
            "Project Hail Mary",
            2026
        ));
        assert!(!movie_filename_matches(
            "Project.Hail.Mary.2026.txt",
            "Project Hail Mary",
            2026
        ));
    }
}
