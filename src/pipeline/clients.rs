use super::*;
use reqwest::{Client, RequestBuilder, Url};
use serde_json::{Value, json};
use tokio::sync::Mutex;

pub(super) const NETWORK: &str = "Client connection failed";
pub(super) const REJECTED: &str = "Service rejected request";
pub(super) const INDEXING: &str = "Awaiting Audiobookshelf indexing";
const INVALID: &str = "Unexpected client response";
pub(super) const LOGIN_DENIED: &str = "qBittorrent rejected the Web UI username or password. Check QBIT_USERNAME and QBIT_PASSWORD in Arcane.";
pub(super) const LOGIN_BLOCKED: &str = "qBittorrent blocked login. Wait for the Web UI lockout to expire and check its access settings.";
pub(super) const LOGIN_COOKIE: &str =
    "qBittorrent returned no usable session. Check QBIT_URL and any reverse proxy.";
fn session_cookie(headers: &reqwest::header::HeaderMap) -> Result<String> {
    let cookies: Vec<_> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|header| {
            let pair = header.to_str().ok()?.split(';').next()?.trim();
            let (key, value) = pair.split_once('=')?;
            if key.is_empty()
                || value.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            {
                return None;
            }
            Some((key, pair))
        })
        .collect();
    let known: Vec<_> = cookies
        .iter()
        .filter(|(key, _)| {
            *key == "SID"
                || key
                    .strip_prefix("QBT_SID_")
                    .is_some_and(|p| p.parse::<u16>().is_ok())
        })
        .collect();
    match known.as_slice() {
        [(_, pair)] => Ok((*pair).to_string()),
        [] if cookies.len() == 1 => Ok(cookies[0].1.to_string()),
        _ => Err(LOGIN_COOKIE),
    }
}
#[derive(Default)]
struct Session {
    cookie: Option<String>,
    rejected: Option<(std::time::Instant, &'static str)>,
}
// One configured Web UI per process. The Settings probe shares the worker's
// session and cooldown so it cannot create a separate retry loop.
static SESSION: std::sync::LazyLock<Mutex<Session>> = std::sync::LazyLock::new(Default::default);
pub(super) struct Clients {
    http: Client,
}
pub(super) fn endpoint(service: &str, path: &str) -> Result<Url> {
    let base = env(&format!("{service}_URL"));
    let url = Url::parse(base.trim_end_matches('/')).map_err(|_| "Missing service URL")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Invalid service URL");
    }
    Url::parse(&format!("{}{path}", base.trim_end_matches('/'))).map_err(|_| INVALID)
}
async fn send(req: RequestBuilder) -> Result<reqwest::Response> {
    let r = req.send().await.map_err(|_| NETWORK)?;
    if !r.status().is_success() {
        return Err(REJECTED);
    }
    Ok(r)
}
pub(super) async fn read(req: RequestBuilder) -> Result<Value> {
    let r = send(req).await?;
    decode(r).await
}
async fn decode(mut r: reqwest::Response) -> Result<Value> {
    let mut data = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| NETWORK)? {
        if data.len() + chunk.len() > 8_000_000 {
            return Err(INVALID);
        }
        data.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&data).map_err(|_| INVALID)
}
impl Clients {
    pub(super) fn new() -> Result<Self> {
        endpoint("ABS", "").map_err(|_| "REQUEST_ABS_URL is missing or not a valid address")?;
        if env("ABS_TOKEN").is_empty() {
            return Err("REQUEST_ABS_TOKEN is not set");
        }
        if !safe(&env("ABS_LIBRARY_ID")) {
            return Err("REQUEST_ABS_LIBRARY_ID is missing or not a valid ID");
        }
        Self::client()
    }
    fn client() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| NETWORK)?,
        })
    }
    pub(super) async fn qb_api(&self, action: &str) -> Result<RequestBuilder> {
        let mut sid = SESSION.lock().await;
        let origin = endpoint("QBIT", "")?.origin().ascii_serialization();
        if let Some((since, reason)) = sid.rejected
            && since.elapsed() < Duration::from_secs(60)
        {
            return Err(reason);
        }
        if sid.cookie.is_none() {
            let username = env("QBIT_USERNAME");
            let password = env("QBIT_PASSWORD");
            if username.is_empty() || password.is_empty() {
                return Err(LOGIN_DENIED);
            }
            let mut r = self
                .http
                .post(endpoint("QBIT", "/api/v2/auth/login")?)
                .header("Origin", &origin)
                .header(
                    "Referer",
                    format!("{}/", endpoint("QBIT", "")?.as_str().trim_end_matches('/')),
                )
                .form(&[("username", username), ("password", password)])
                .send()
                .await
                .map_err(|_| NETWORK)?;
            let outcome = match r.status().as_u16() {
                401 => Err(LOGIN_DENIED),
                403 => Err(LOGIN_BLOCKED),
                204 => session_cookie(r.headers()),
                200 => {
                    let mut body = Vec::new();
                    while let Some(chunk) = r.chunk().await.map_err(|_| NETWORK)? {
                        if body.len() + chunk.len() > 256 {
                            break;
                        }
                        body.extend_from_slice(&chunk);
                    }
                    match body.trim_ascii() {
                        b"Ok." => session_cookie(r.headers()),
                        b"Fails." => Err(LOGIN_DENIED),
                        _ => Err(LOGIN_COOKIE),
                    }
                }
                500..=599 => return Err(NETWORK),
                _ => Err(LOGIN_COOKIE),
            };
            match outcome {
                Ok(cookie) => {
                    sid.cookie = Some(cookie);
                    sid.rejected = None;
                }
                Err(reason) => {
                    sid.rejected = Some((std::time::Instant::now(), reason));
                    return Err(reason);
                }
            }
        }
        let url = if action == "version" {
            endpoint("QBIT", "/api/v2/app/version")?
        } else {
            endpoint("QBIT", &format!("/api/v2/torrents/{action}"))?
        };
        let req = if matches!(
            action,
            "add" | "delete" | "stop" | "pause" | "start" | "resume"
        ) {
            self.http.post(url)
        } else {
            self.http.get(url)
        };
        Ok(req
            .header("Origin", origin)
            .header("Cookie", sid.cookie.as_ref().unwrap()))
    }
    pub(super) async fn qb_data(&self, action: &str, hash: &str) -> Result<Value> {
        let key = if action == "files" { "hash" } else { "hashes" };
        // Only repeat safe reads. Never replay a submission or removal.
        for attempt in 0..2 {
            let r = self
                .qb_api(action)
                .await?
                .query(&[(key, hash)])
                .send()
                .await
                .map_err(|_| NETWORK)?;
            if matches!(r.status().as_u16(), 401 | 403) {
                SESSION.lock().await.cookie = None;
                if attempt == 0 {
                    continue;
                }
                return Err(LOGIN_BLOCKED);
            }
            if !r.status().is_success() {
                return Err(REJECTED);
            }
            return decode(r).await;
        }
        Err(LOGIN_BLOCKED)
    }
    fn soul(&self, s: &Source, post: bool) -> Result<RequestBuilder> {
        let mut u = endpoint("SLSKD", "/api/v0/transfers/downloads")?;
        u.path_segments_mut().map_err(|_| INVALID)?.push(&s.peer);
        Ok(if post {
            self.http.post(u)
        } else {
            self.http.get(u)
        }
        .header("X-API-Key", env("SLSKD_API_KEY")))
    }
    pub(super) async fn submit(&self, s: &Source) -> Result<()> {
        match s.engine.as_str() {
            "qbittorrent" => {
                let form = reqwest::multipart::Form::new()
                    .text("urls", format!("magnet:?xt=urn:btih:{}", s.hash));
                let r = send(self.qb_api("add").await?.multipart(form)).await?;
                if r.text().await.map_err(|_| NETWORK)?.trim() != "Ok." {
                    return Err("Torrent submission rejected");
                }
            }
            "slskd" => {
                let files: Vec<_> = s
                    .tracks
                    .iter()
                    .map(|t| json!({"filename":t.remote,"size":t.bytes}))
                    .collect();
                send(self.soul(s, true)?.json(&files)).await?;
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
    async fn update_position(
        &self,
        db: &SqlitePool,
        job: i64,
        s: &Source,
        transfer: &str,
    ) -> Result<()> {
        let claimed=sqlx::query("UPDATE acquisition_jobs SET position_checked=unixepoch() WHERE id=? AND position_checked<=unixepoch()-60").bind(job).execute(db).await.map_err(|_|DB)?;
        if claimed.rows_affected() == 0 {
            return Ok(());
        }
        let mut url = endpoint("SLSKD", "/api/v0/transfers/downloads")?;
        url.path_segments_mut()
            .map_err(|_| INVALID)?
            .extend([&s.peer, transfer, "position"]);
        let request = self
            .http
            .get(url)
            .timeout(Duration::from_secs(2))
            .header("X-API-Key", env("SLSKD_API_KEY"));
        let place = read(request)
            .await
            .ok()
            .and_then(|v| v.as_i64().or_else(|| v["placeInQueue"].as_i64()))
            .filter(|n| *n >= 0);
        sqlx::query("UPDATE acquisition_jobs SET peer_position=? WHERE id=?")
            .bind(place)
            .bind(job)
            .execute(db)
            .await
            .map_err(|_| DB)?;
        Ok(())
    }
    pub(super) async fn poll(
        &self,
        s: &Source,
        db: &SqlitePool,
        job: &Job,
    ) -> Result<Option<(i64, Option<i64>, bool)>> {
        match s.engine.as_str() {
            "local" | "audiobook-dl" => Ok(Some((s.size(), None, true))),
            "qbittorrent" => {
                let data = self.qb_data("info", &s.hash).await?;
                let Some(t) = data.as_array().ok_or(INVALID)?.iter().find(|v| {
                    v["hash"]
                        .as_str()
                        .is_some_and(|h| h.eq_ignore_ascii_case(&s.hash))
                }) else {
                    return Ok(None);
                };
                let state = t["state"].as_str().ok_or(INVALID)?;
                if matches!(state, "error" | "missingFiles") {
                    return Err("Transfer failed");
                }
                let size = t["size"].as_i64().ok_or(INVALID)?;
                if size == 0 && state == "metaDL" {
                    return Ok(Some((0, None, false)));
                }
                if size != s.size() {
                    return Err("Torrent size differs from approved files");
                }
                let left = t["amount_left"]
                    .as_i64()
                    .filter(|v| (0..=size).contains(v))
                    .ok_or(INVALID)?;
                let complete = left == 0
                    && t["progress"].as_f64() == Some(1.)
                    && !state.starts_with("checking")
                    && state != "moving";
                Ok(Some((size - left, t["dlspeed"].as_i64(), complete)))
            }
            "slskd" => {
                let response = self.soul(s, false)?.send().await.map_err(|_| NETWORK)?;
                if response.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                if !response.status().is_success() {
                    return Err("slskd rejected transfer lookup");
                }
                let data = decode(response).await?;
                let dirs = data["directories"]
                    .as_array()
                    .or_else(|| data.as_array())
                    .ok_or(INVALID)?;
                let files: Vec<_> = dirs
                    .iter()
                    .flat_map(|d| {
                        d["files"]
                            .as_array()
                            .map(Vec::as_slice)
                            .unwrap_or_else(|| std::slice::from_ref(d))
                    })
                    .collect();
                let (mut done, mut speed, mut complete, mut found) = (0, Some(0i64), true, false);
                let mut waiting = None;
                let mut missing = false;
                let mut active = false;
                for track in &s.tracks {
                    let Some(f) = files
                        .iter()
                        .rev()
                        .find(|f| f["filename"] == track.remote && f["size"] == track.bytes)
                    else {
                        missing = true;
                        complete = false;
                        continue;
                    };
                    found = true;
                    let state = f["state"].as_str().ok_or(INVALID)?;
                    if ["Errored", "Cancelled", "Rejected", "TimedOut", "Aborted"]
                        .iter()
                        .any(|x| state.contains(x))
                    {
                        return Err("Transfer failed");
                    }
                    if state.contains("Queued") && waiting.is_none() {
                        waiting = f["id"].as_str().filter(|id| {
                            id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                        });
                    }
                    active |= state.contains("InProgress");
                    let n = f["bytesTransferred"]
                        .as_i64()
                        .filter(|v| (0..=track.bytes).contains(v))
                        .ok_or(INVALID)?;
                    done += n;
                    complete &= state.contains("Succeeded") && n == track.bytes;
                    if state.contains("InProgress") {
                        speed =
                            speed.and_then(|v| v.checked_add(f["averageSpeed"].as_f64()? as i64));
                    }
                }
                if found && missing && !job.sent {
                    return Err(
                        "Partial slskd history. Review this folder in slskd before retrying",
                    );
                }
                if let Some(id) = waiting.filter(|_| !active && !complete) {
                    self.update_position(db, job.id, s, id).await?;
                } else if job.peer_position.is_some() {
                    sqlx::query("UPDATE acquisition_jobs SET peer_position=NULL,position_checked=0 WHERE id=?").bind(job.id).execute(db).await.map_err(|_|DB)?;
                }
                Ok(found.then_some((done, speed, complete)))
            }
            _ => Err(INVALID),
        }
    }
    pub(super) async fn scan(&self, dest: &str, trigger: bool) -> Result<String> {
        let mut url = endpoint("ABS", "/api/libraries")?;
        url.path_segments_mut()
            .map_err(|_| INVALID)?
            .push(&env("ABS_LIBRARY_ID"));
        let token = env("ABS_TOKEN");
        if trigger {
            send(self.http.post(format!("{url}/scan")).bearer_auth(&token)).await?;
        }
        self.shelf().await?.exact(dest)
    }
    pub(super) async fn shelf(&self) -> Result<Shelf> {
        let mut url = endpoint("ABS", "/api/libraries")?;
        url.path_segments_mut()
            .map_err(|_| INVALID)?
            .push(&env("ABS_LIBRARY_ID"));
        let token = env("ABS_TOKEN");
        let mut shelf = Shelf::default();
        for page in 0..100 {
            let body = read(
                self.http
                    .get(format!("{url}/items"))
                    .bearer_auth(&token)
                    .query(&[("limit", 100), ("page", page)]),
            )
            .await?;
            let items = body["results"].as_array().ok_or(INVALID)?;
            for item in items {
                if item["isMissing"] == true
                    || item["isInvalid"] == true
                    || item["mediaType"] != "book"
                {
                    continue;
                }
                let media = &item["media"];
                if media["numAudioFiles"].as_u64().unwrap_or(0) == 0
                    && media["audioFiles"].as_array().is_none_or(Vec::is_empty)
                {
                    continue;
                }
                let id = item["id"].as_str().filter(|id| safe(id)).ok_or(INVALID)?;
                if let Some((title, author)) = crate::library::audio_metadata(item) {
                    shelf
                        .books
                        .entry(crate::library::identity(title, &author))
                        .or_default()
                        .push(id.to_owned());
                }
                if let Some(name) = item["path"]
                    .as_str()
                    .and_then(|p| Path::new(p).file_name())
                    .and_then(|n| n.to_str())
                {
                    if let Some(author) = item["path"]
                        .as_str()
                        .and_then(|p| Path::new(p).parent()?.file_name()?.to_str())
                    {
                        shelf
                            .folders
                            .entry(format!("{author}/{name}"))
                            .or_default()
                            .push(id.to_owned());
                    }
                    shelf
                        .folders
                        .entry(name.to_owned())
                        .or_default()
                        .push(id.to_owned());
                }
                if let Some(asin) = media["metadata"]["asin"].as_str() {
                    shelf
                        .asins
                        .entry(asin.to_ascii_uppercase())
                        .or_default()
                        .push(id.to_owned());
                }
            }
            if body["total"].as_u64().map_or(items.len() < 100, |total| {
                page * 100 + items.len() as u64 >= total
            }) {
                return Ok(shelf);
            }
        }
        Err("Audiobookshelf library exceeds lookup limit")
    }
}
#[derive(Default)]
pub(super) struct Shelf {
    books: std::collections::HashMap<String, Vec<String>>,
    folders: std::collections::HashMap<String, Vec<String>>,
    asins: std::collections::HashMap<String, Vec<String>>,
}
impl Shelf {
    fn exact(&self, dest: &str) -> Result<String> {
        match self.folders.get(dest).map(Vec::as_slice) {
            Some([id]) => Ok(id.clone()),
            Some(_) => Err("Multiple library matches"),
            None => Err(INDEXING),
        }
    }
    pub(super) fn owned(&self, source: &Source) -> Result<Option<String>> {
        let named = source.key.starts_with("soul:") || source.key.starts_with("bay:");
        self.holds(source, named)
    }
    /// `any`: another recording of the same book counts too.
    pub(super) fn holds(&self, source: &Source, any: bool) -> Result<Option<String>> {
        let mut ids = std::collections::HashSet::new();
        if any && !source.author.is_empty() {
            ids.extend(
                self.books
                    .get(&crate::library::identity(&source.title, &source.author))
                    .into_iter()
                    .flatten(),
            );
        }
        if !source.asin.is_empty() {
            ids.extend(
                self.asins
                    .get(&source.asin.to_ascii_uppercase())
                    .into_iter()
                    .flatten(),
            );
        }
        ids.extend(
            self.folders
                .get(&source.destination())
                .into_iter()
                .flatten(),
        );
        if ids.len() > 1 {
            return Err("Multiple library matches");
        }
        Ok(ids.into_iter().next().cloned())
    }
}

impl Clients {
    pub(super) async fn stop_transfer(
        &self,
        db: &SqlitePool,
        j: &Job,
        restart: bool,
    ) -> Result<bool> {
        if !j.sent {
            return Ok(false);
        }
        if !j.managed {
            return Err("Transfer ownership unknown. Manage it in the download client.");
        }
        if j.source.as_deref() == Some(librivox::NAME) {
            return librivox::stop(j);
        }
        if j.key.starts_with("bay:") {
            let hash = j
                .fingerprint
                .as_deref()
                .and_then(|v| v.strip_prefix("bt:").or_else(|| v.strip_prefix("nz:")))
                .filter(|v| hex(v, 40))
                .ok_or(INVALID)?;
            if j.key != format!("bay:{:x}", Sha256::digest(hash.as_bytes())) {
                return Err(INVALID);
            }
            if j.source.as_deref() == Some(cloud::NAME) {
                return cloud::stop(db, j, j.fingerprint.as_deref().ok_or(INVALID)?).await;
            }
            let data = self.qb_data("info", hash).await?;
            if let Some(t) = data
                .as_array()
                .ok_or(INVALID)?
                .iter()
                .find(|v| v["hash"] == hash)
            {
                if t["save_path"].as_str().is_none_or(|p| {
                    p.trim_end_matches('/') != env("QBIT_SAVE_PATH").trim_end_matches('/')
                }) {
                    return Err("Torrent moved. Manage it in qBittorrent.");
                }
                if let Some(cmd) = j.transport.as_deref() {
                    let (modern, legacy) = if cmd == "pause" {
                        ("stop", "pause")
                    } else {
                        ("start", "resume")
                    };
                    let response = self
                        .qb_api(modern)
                        .await?
                        .form(&[("hashes", hash)])
                        .send()
                        .await
                        .map_err(|_| NETWORK)?;
                    if response.status() == reqwest::StatusCode::NOT_FOUND {
                        send(self.qb_api(legacy).await?.form(&[("hashes", hash)])).await?;
                    } else if !response.status().is_success() {
                        return Err("qBittorrent rejected the command");
                    }
                    return Ok(true);
                }
                let mut purge = false;
                let mut mixed = false;
                if !restart
                    && j.command.as_deref() == Some("remove")
                    && t["progress"].as_f64().is_some_and(|p| p < 1.0)
                {
                    let stop = self
                        .qb_api("stop")
                        .await?
                        .form(&[("hashes", hash)])
                        .send()
                        .await
                        .map_err(|_| NETWORK)?;
                    if stop.status() == reqwest::StatusCode::NOT_FOUND {
                        send(self.qb_api("pause").await?.form(&[("hashes", hash)])).await?;
                    } else if !stop.status().is_success() {
                        return Err("Could not stop qBittorrent");
                    }
                    let paused = self.qb_data("info", hash).await?;
                    if !paused.as_array().ok_or(INVALID)?.iter().any(|v| {
                        v["hash"] == hash
                            && matches!(v["state"].as_str(), Some("stoppedDL" | "pausedDL"))
                    }) {
                        return Err("Check the stopped torrent before cleanup");
                    }
                    let data = self.qb_data("files", hash).await?;
                    let files = data.as_array().ok_or(INVALID)?;
                    purge = !files.is_empty()
                        && files.iter().all(|f| {
                            f["progress"]
                                .as_f64()
                                .is_some_and(|p| (0.0..1.0).contains(&p))
                        });
                    mixed = !purge
                        && files
                            .iter()
                            .any(|f| f["progress"].as_f64().is_some_and(|p| p < 1.0));
                }
                send(self.qb_api("delete").await?.form(&[
                    ("hashes", hash),
                    ("deleteFiles", if purge { "true" } else { "false" }),
                ]))
                .await?;
                if mixed {
                    return Err(
                        "Torrent stopped. Partial files kept with completed files to prevent data loss.",
                    );
                }
            }
            if j.transport.is_some() {
                return Err("Torrent no longer exists in qBittorrent");
            }
            return Ok(false);
        }
        let mut s = soul::load(db, j).await?;
        let response = self.soul(&s, false)?.send().await.map_err(|_| NETWORK)?;
        if !response.status().is_success() {
            return Err("Could not confirm the slskd transfer. Check slskd.");
        }
        let data = decode(response).await?;
        let files: Vec<_> = data["directories"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .flat_map(|d| d["files"].as_array().into_iter().flatten())
            .collect();
        let pause = j.transport.as_deref() == Some("pause");
        let mut cleanup_failed = false;
        let mut finished = std::collections::HashSet::new();
        for t in &s.tracks {
            let mut hits = files
                .iter()
                .filter(|f| f["filename"] == t.remote && f["size"] == t.bytes);
            let Some(f) = hits.next() else { continue };
            if hits.next().is_some() {
                return Err("Multiple slskd transfers match. Check slskd.");
            }
            if f["state"].as_str().ok_or(INVALID)?.contains("Succeeded") {
                finished.insert(t.remote.clone());
                continue;
            }
            let id = f["id"]
                .as_str()
                .filter(|s| s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
                .ok_or(INVALID)?;
            let mut url = endpoint("SLSKD", "/api/v0/transfers/downloads")?;
            url.path_segments_mut()
                .map_err(|_| INVALID)?
                .extend([&s.peer, id]);
            send(
                self.http
                    .delete(url)
                    .header("X-API-Key", env("SLSKD_API_KEY"))
                    .query(&[("remove", if pause { "false" } else { "true" })]),
            )
            .await?;
            if !restart
                && !pause
                && j.command.as_deref() == Some("remove")
                && f["bytesTransferred"]
                    .as_i64()
                    .is_some_and(|n| n > 0 && n < t.bytes)
            {
                use base64::{Engine, engine::general_purpose::STANDARD};
                let partial = format!("{}/{}", s.peer, t.remote.replace('\\', "/"));
                if !partial.split('/').all(safe) {
                    return Err("Unsafe partial file name");
                }
                let mut url = endpoint("SLSKD", "/api/v0/files/incomplete/files")?;
                url.path_segments_mut()
                    .map_err(|_| INVALID)?
                    .push(&STANDARD.encode(partial));
                let result = self
                    .http
                    .delete(url)
                    .header("X-API-Key", env("SLSKD_API_KEY"))
                    .send()
                    .await;
                cleanup_failed |=
                    !result.is_ok_and(|r| r.status() == reqwest::StatusCode::NO_CONTENT);
            }
        }
        if cleanup_failed {
            return Err("Transfer stopped. Could not verify partial file cleanup in slskd.");
        }
        if restart {
            s.tracks.retain(|t| !finished.contains(&t.remote));
            if !s.tracks.is_empty() {
                self.submit(&s).await?
            }
        }
        Ok(restart)
    }
}

pub(crate) async fn test_qbit() -> Result<()> {
    let client = Clients::client()?;
    for attempt in 0..2 {
        let mut r = client
            .qb_api("version")
            .await?
            .send()
            .await
            .map_err(|_| NETWORK)?;
        if matches!(r.status().as_u16(), 401 | 403) {
            SESSION.lock().await.cookie = None;
            if attempt == 0 {
                continue;
            }
            return Err(LOGIN_BLOCKED);
        }
        if !r.status().is_success() {
            return Err("Check QBIT_URL. The Web UI version endpoint was unavailable.");
        }
        let mut value = Vec::new();
        while let Some(chunk) = r.chunk().await.map_err(|_| NETWORK)? {
            if value.len() + chunk.len() > 128 {
                return Err(LOGIN_COOKIE);
            }
            value.extend_from_slice(&chunk);
        }
        let text = std::str::from_utf8(&value)
            .map_err(|_| INVALID)?
            .trim()
            .trim_start_matches('v');
        if text
            .split('.')
            .take(2)
            .filter(|v| v.parse::<u16>().is_ok())
            .count()
            == 2
        {
            return Ok(());
        }
        return Err(LOGIN_COOKIE);
    }
    Err(LOGIN_BLOCKED)
}

#[test]
fn recognizes_session_formats_without_cookie_attributes() {
    use reqwest::header::{HeaderMap, HeaderValue, SET_COOKIE};
    for value in ["SID=legacy", "QBT_SID_8080=modern", "custom_name=abc=="] {
        let mut h = HeaderMap::new();
        h.append(
            SET_COOKIE,
            HeaderValue::from_str(&format!("{value}; Path=/; HttpOnly")).unwrap(),
        );
        assert_eq!(session_cookie(&h).unwrap(), value);
        h.append(SET_COOKIE, HeaderValue::from_static("proxy=abc"));
        if value.starts_with("custom") {
            assert!(session_cookie(&h).is_err())
        } else {
            assert_eq!(session_cookie(&h).unwrap(), value)
        }
    }
}
