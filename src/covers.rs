//! Persistent artwork shared by the book, movie and TV shelves.
use axum::{
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use reqwest::Url;
use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex, OnceLock},
    time::{Duration, SystemTime},
};
use tokio::sync::Semaphore;

const LARGEST: usize = 4_000_000;
const LIMIT: u64 = 5 * 1024 * 1024 * 1024;
const MOST: usize = 120_000;

#[derive(Default)]
struct Usage {
    bytes: u64,
    files: usize,
    scanning: bool,
}
static USAGE: LazyLock<Mutex<Usage>> = LazyLock::new(Default::default);

impl Usage {
    fn charge(&mut self, bytes: u64, files: usize) -> bool {
        self.bytes = self.bytes.saturating_add(bytes);
        self.files = self.files.saturating_add(files);
        if self.scanning || (self.bytes <= LIMIT && self.files <= MOST) {
            return false;
        }
        // Count writes made during the scan separately. Overwrites can cause
        // an early recount but never require another stat on the write path.
        *self = Self {
            scanning: true,
            ..Default::default()
        };
        true
    }
}

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// Open Library is a charity's server. Ask it for a few pictures at a time.
static TURNS: Semaphore = Semaphore::const_new(5);
static HTTP: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Request/0.1 (https://github.com/Northcoded/request)")
        .build()
        .ok()
});

pub fn start(data: &std::path::Path) {
    let folder = data.join("covers");
    if let Err(why) = std::fs::create_dir_all(&folder) {
        eprintln!("Covers can't be kept: {why}. They load from their source each time.");
        return;
    }
    let _ = FOLDER.set(folder);
    USAGE.lock().unwrap_or_else(|e| e.into_inner()).scanning = true;
    tokio::task::spawn_blocking(tidy);
}

fn tidy() {
    let result = FOLDER
        .get()
        .and_then(|folder| trim(folder, LIMIT, MOST).ok());
    let mut usage = USAGE.lock().unwrap_or_else(|e| e.into_inner());
    usage.scanning = false;
    // Leave room before retrying an unreadable directory.
    let (bytes, files) = result.unwrap_or((LIMIT - LIMIT / 10, MOST - MOST / 10));
    usage.bytes = usage.bytes.saturating_add(bytes);
    usage.files = usage.files.saturating_add(files);
}

fn trim(folder: &std::path::Path, limit: u64, most: usize) -> std::io::Result<(u64, usize)> {
    let mut used = 0u64;
    let mut files = Vec::new();
    for f in std::fs::read_dir(folder)?.flatten() {
        let path = f.path();
        if path.extension().is_some() {
            continue;
        }
        let Ok(m) = f.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        used = used.saturating_add(m.len());
        files.push((m.modified()?, path, m.len()));
    }
    let mut count = files.len();
    if used > limit || count > most {
        // Reclaim a batch to avoid scanning again on the very next write.
        let target = if used > limit {
            limit - limit / 10
        } else {
            limit
        };
        let max = if count > most { most - most / 10 } else { most };
        files.sort_unstable();
        for (modified, path, len) in files {
            if used <= target && count <= max {
                break;
            }
            // A concurrent refresh may have replaced the file since enumeration.
            if std::fs::symlink_metadata(&path)
                .is_ok_and(|m| m.is_file() && m.modified().ok() == Some(modified) && m.len() == len)
                && std::fs::remove_file(path).is_ok()
            {
                used -= len;
                count -= 1;
            }
        }
    }
    Ok((used, count))
}

/// The kind of picture, judged by its first bytes and never by what a server says.
pub fn kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn place(name: &str) -> Option<PathBuf> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (!name.is_empty() && name.len() <= 120 && name.bytes().all(plain))
        .then(|| FOLDER.get().map(|f| f.join(name)))
        .flatten()
}
/// A kept picture and its age.
pub async fn kept(name: &str) -> Option<(Vec<u8>, Duration)> {
    let path = place(name)?;
    let bytes = tokio::fs::read(&path).await.ok()?;
    kind(&bytes)?;
    let changed = tokio::fs::metadata(&path).await.ok()?.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(changed)
        .unwrap_or_default();
    Some((bytes, age))
}
pub async fn keep(name: &str, bytes: &[u8]) {
    let Some(path) = place(name) else { return };
    // Written beside it first, so a half-written picture is never served.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = path.with_extension(format!("part{n}"));
    if tokio::fs::write(&part, bytes).await.is_err()
        || tokio::fs::rename(&part, &path).await.is_err()
    {
        let _ = tokio::fs::remove_file(&part).await;
    } else if USAGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .charge(bytes.len() as u64, 1)
    {
        tokio::task::spawn_blocking(tidy);
    }
}

/// Open Library hands covers over from the Internet Archive. Nowhere else is followed.
fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| {
            h == "covers.openlibrary.org" || h == "archive.org" || h.ends_with(".archive.org")
        })
}
async fn download(kind_of: &str, id: &str) -> Result<Vec<u8>, StatusCode> {
    let bad = StatusCode::BAD_GATEWAY;
    let http = HTTP.as_ref().ok_or(bad)?;
    let mut url = Url::parse(&format!(
        "https://covers.openlibrary.org/b/{kind_of}/{id}-L.jpg?default=false"
    ))
    .map_err(|_| bad)?;
    for _ in 0..5 {
        if !allowed(&url) {
            return Err(bad);
        }
        let mut answer = http.get(url.clone()).send().await.map_err(|_| bad)?;
        if answer.status().is_redirection() {
            let to = answer
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or(bad)?;
            url = url.join(to).map_err(|_| bad)?;
            continue;
        }
        if answer.status() == StatusCode::NOT_FOUND {
            return Err(StatusCode::NOT_FOUND);
        }
        if answer.status() != StatusCode::OK {
            return Err(bad);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = answer.chunk().await.map_err(|_| bad)? {
            if bytes.len() + chunk.len() > LARGEST {
                return Err(bad);
            }
            bytes.extend_from_slice(&chunk);
        }
        return kind(&bytes).map(|_| bytes).ok_or(bad);
    }
    Err(bad)
}
fn valid(kind_of: &str, id: &str) -> bool {
    let digits = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    digits
        && match kind_of {
            "id" => id.len() <= 12 && !id.starts_with('0'),
            "isbn" => id.len() == 13,
            _ => false,
        }
}
async fn obtain(kind_of: &str, id: &str) -> Result<Vec<u8>, StatusCode> {
    let name = format!("ol-{kind_of}-{id}");
    if let Some((bytes, _)) = kept(&name).await {
        return Ok(bytes);
    }
    let _turn = TURNS
        .acquire()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    // Someone else may have fetched it during the wait.
    if let Some((bytes, _)) = kept(&name).await {
        return Ok(bytes);
    }
    let bytes = download(kind_of, id).await?;
    keep(&name, &bytes).await;
    Ok(bytes)
}

pub async fn cover(Path((kind_of, id)): Path<(String, String)>) -> Response {
    if !valid(&kind_of, &id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match obtain(&kind_of, &id).await {
        // A numbered cover never changes.
        Ok(bytes) => picture(bytes, "private, max-age=31536000, immutable"),
        Err(StatusCode::NOT_FOUND) => (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, "private, max-age=86400")],
        )
            .into_response(),
        Err(status) => status.into_response(),
    }
}
pub fn picture(bytes: Vec<u8>, cache: &'static str) -> Response {
    let Some(mime) = kind(&bytes) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, cache),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response()
}

/// Has a shelf's covers ready before anyone opens it. One at a time, behind whoever is waiting for one.
pub fn ahead(ids: Vec<i64>) {
    tokio::spawn(async move {
        let mut failed = 0;
        for id in ids {
            let id = id.to_string();
            if valid("id", &id) && obtain("id", &id).await == Err(StatusCode::BAD_GATEWAY) {
                failed += 1;
                // Leave a struggling server alone.
                if failed == 3 {
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn cleanup_is_batched_and_never_overlaps() {
        let mut u = Usage::default();
        assert!(!u.charge(LIMIT, 50_000));
        assert!(u.charge(1, 1));
        assert!(!u.charge(50, 1));
        assert_eq!((u.bytes, u.files), (50, 1));
        assert!(Usage::default().charge(1, MOST + 1));
    }

    #[test]
    fn trims_oldest_images_and_skips_pending_writes() {
        let dir = std::env::temp_dir().join(format!("request-art-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for i in 0..11 {
            let f = std::fs::File::create(dir.join(i.to_string())).unwrap();
            f.set_len(10).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(i))
                .unwrap();
        }
        std::fs::write(dir.join("image.part1"), [0; 120]).unwrap();
        assert_eq!(trim(&dir, 100, 20).unwrap(), (90, 9));
        assert!(!dir.join("1").exists());
        assert!(dir.join("2").exists());
        assert_eq!(trim(&dir, 100, 5).unwrap(), (50, 5));
        assert!(dir.join("image.part1").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::*;
    #[test]
    fn follows_only_the_archive() {
        for (url, ok) in [
            ("https://covers.openlibrary.org/b/id/1-L.jpg", true),
            ("https://archive.org/download/a/b.jpg", true),
            ("https://ia800505.us.archive.org/view.php?a=1", true),
            ("http://archive.org/a", false),
            ("https://archive.org:8443/a", false),
            ("https://user@archive.org/a", false),
            ("https://evilarchive.org/a", false),
            ("https://archive.org.example.com/a", false),
            ("https://127.0.0.1/a", false),
        ] {
            assert_eq!(allowed(&Url::parse(url).unwrap()), ok, "{url}");
        }
    }
    #[test]
    fn takes_only_plain_numbers() {
        assert!(valid("id", "42") && valid("isbn", "9780593135204"));
        for (k, i) in [
            ("id", "0"),
            ("id", ""),
            ("id", "../1"),
            ("isbn", "42"),
            ("olid", "1"),
        ] {
            assert!(!valid(k, i), "{k}/{i}");
        }
    }
}

// TMDB image paths are content identifiers. Never accept arbitrary URLs or redirects.
fn art_key(size: &str, file: &str) -> Option<String> {
    // The picture of something at the Internet Archive, which a 3D shelf can't use from another site.
    if size == "tape" {
        let id = file.strip_suffix(".jpg")?;
        return ((1..=120).contains(&id.len())
            && !id.starts_with('.')
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
        .then(|| format!("tape-{}", id.replace('.', "-_-")));
    }
    if !matches!(
        size,
        "w185" | "w342" | "w500" | "w300" | "w780" | "w1280" | "original"
    ) {
        return None;
    }
    let (id, ext) = file.rsplit_once('.')?;
    if !(1..=80).contains(&id.len())
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || !matches!(ext, "jpg" | "png" | "webp")
    {
        return None;
    }
    Some(format!("tmdb-{size}-{id}-{ext}"))
}

pub async fn art(Path((size, file)): Path<(String, String)>) -> Response {
    use axum::response::Redirect;
    static SLOTS: Semaphore = Semaphore::const_new(8);
    static LOCKS: [tokio::sync::Mutex<()>; 64] = [const { tokio::sync::Mutex::const_new(()) }; 64];
    let Some(key) = art_key(&size, &file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let url = match file.strip_suffix(".jpg") {
        Some(id) if size == "tape" => format!("https://archive.org/services/img/{id}"),
        _ => format!("https://image.tmdb.org/t/p/{size}/{file}"),
    };
    let bucket = key
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize))
        % LOCKS.len();
    let _lock = LOCKS[bucket].lock().await;
    let cached = kept(&key).await;
    const CACHE: &str = "private, max-age=86400";
    if cached
        .as_ref()
        .is_some_and(|(_, age)| age.as_secs() < 30 * 86400)
    {
        return picture(cached.unwrap().0, CACHE);
    }
    let fetch = async {
        let _slot = SLOTS.acquire().await.ok()?;
        let mut reply = HTTP
            .as_ref()?
            .get(&url)
            .timeout(Duration::from_secs(6))
            .send()
            .await
            .ok()?;
        if reply.status() != StatusCode::OK
            || reply
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|h| h.to_str().ok())
                .is_some_and(|v| {
                    v.split(',')
                        .any(|d| d.trim().eq_ignore_ascii_case("no-store"))
                })
            || reply.content_length().is_some_and(|n| n > LARGEST as u64)
        {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = reply.chunk().await.ok()? {
            if bytes.len() + chunk.len() > LARGEST {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        kind(&bytes)?;
        Some(bytes)
    };
    if let Some(bytes) = fetch.await {
        keep(&key, &bytes).await;
        picture(bytes, CACHE)
    } else if let Some((bytes, _)) = cached {
        picture(bytes, "private, max-age=300")
    } else {
        Redirect::temporary(&url).into_response()
    }
}

#[test]
fn artwork_paths_are_fixed_and_size_specific() {
    assert_ne!(art_key("w342", "cover.jpg"), art_key("w500", "cover.jpg"));
    assert!(art_key("tape", "snick-10.02_93.jpg").is_some());
    assert!(art_key("tape", "../x.jpg").is_none() && art_key("tape", "a b.jpg").is_none());
    assert!(art_key("w500", "../cover.jpg").is_none());
    assert!(art_key("evil", "cover.jpg").is_none());
    assert!(art_key("w500", "a.svg").is_none());
}
