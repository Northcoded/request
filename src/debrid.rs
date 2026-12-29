//! Remote TorBox transfers. Do not persist credentials or expiring CDN URLs.
//! Jellyfin's unauthenticated STRM resolver requires a separate security review.
pub(crate) mod audio;
pub(crate) mod movies;
pub(crate) mod relay;
pub(crate) mod usenet;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{net::IpAddr, time::Duration};

const API: &str = "https://api.torbox.app/";
const UPSTREAM: StatusCode = StatusCode::BAD_GATEWAY;

pub(crate) fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_TORBOX").as_deref() == Ok("true")
}
pub(crate) fn configured() -> bool {
    enabled() && std::env::var("REQUEST_TORBOX_API_KEY").is_ok_and(|s| !s.trim().is_empty())
}
fn guard() -> Result<(), StatusCode> {
    if enabled() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
fn valid_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
fn info_hash(s: &str) -> Option<String> {
    (s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}
fn api_url() -> Result<Url, StatusCode> {
    let raw = std::env::var("REQUEST_TORBOX_API_URL").unwrap_or_else(|_| API.into());
    let url = Url::parse(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if raw != API {
        let bind = std::env::var("REQUEST_BIND").unwrap_or_default();
        let loopback =
            bind.starts_with("127.0.0.1:") && std::env::var("REQUEST_AUTH").as_deref() == Ok("off");
        let local = url
            .host_str()
            .is_some_and(|h| h.parse::<IpAddr>().ok().is_some_and(|ip| ip.is_loopback()));
        if !loopback || !local || url.scheme() != "http" || url.path() != "/" {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    }
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(url)
}
/// Which TorBox service holds an item. Both work the same way under different names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Torrent,
    Usenet,
}
impl Kind {
    /// Fingerprints start with "bt:" for torrents and "nz:" for Usenet.
    pub(crate) fn of(fingerprint: &str) -> Self {
        if fingerprint.starts_with("nz:") {
            Self::Usenet
        } else {
            Self::Torrent
        }
    }
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            Self::Torrent => "bt:",
            Self::Usenet => "nz:",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Torrent => "torrent",
            Self::Usenet => "usenet",
        }
    }
    fn path(self, action: &str) -> String {
        match (self, action) {
            (Self::Torrent, "control") => "v1/api/torrents/controltorrent".into(),
            (Self::Usenet, "control") => "v1/api/usenet/controlusenetdownload".into(),
            (Self::Torrent, _) => format!("v1/api/torrents/{action}"),
            (Self::Usenet, _) => format!("v1/api/usenet/{action}"),
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Torrent => "torrent_id",
            Self::Usenet => "usenet_id",
        }
    }
}
/// Every download slot of the plan is taken. TorBox may still take it later.
const CROWDED: StatusCode = StatusCode::INSUFFICIENT_STORAGE;
/// Whether that is what TorBox's answer means. It can also line the download up by itself.
fn crowded(status: StatusCode, answer: &Value) -> bool {
    let said = |code: &str| answer["error"] == code;
    (status == StatusCode::TOO_MANY_REQUESTS && said("ACTIVE_LIMIT"))
        || (status == StatusCode::BAD_REQUEST
            && said("DIFF_ISSUE")
            && answer["detail"]
                .as_str()
                .is_some_and(|d| d.to_lowercase().contains("queued")))
        || (status.is_success()
            && answer["data"]["queued_id"].is_i64()
            && !answer["data"]["torrent_id"].is_i64())
}

#[derive(Clone)]
pub(crate) struct TorBox {
    http: Client,
    base: Url,
    key: String,
}
impl TorBox {
    pub(crate) fn new() -> Result<Self, StatusCode> {
        guard()?;
        let key =
            std::env::var("REQUEST_TORBOX_API_KEY").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        if key.is_empty() || key.len() > 1024 {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        Ok(Self {
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .build()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
            base: api_url()?,
            key,
        })
    }
    fn endpoint(&self, path: &str) -> Result<Url, StatusCode> {
        self.base.join(path).map_err(|_| UPSTREAM)
    }
    async fn decode(response: reqwest::Response) -> Result<Value, StatusCode> {
        Self::decode_up_to(response, 1_000_000).await
    }
    async fn decode_up_to(response: reqwest::Response, max: usize) -> Result<Value, StatusCode> {
        let (status, bytes) = Self::read(response, max).await?;
        Self::judge(status, &bytes)
    }
    async fn read(
        mut response: reqwest::Response,
        max: usize,
    ) -> Result<(StatusCode, Vec<u8>), StatusCode> {
        let status = response.status();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| UPSTREAM)? {
            if bytes.len().saturating_add(chunk.len()) > max {
                return Err(UPSTREAM);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok((status, bytes))
    }
    fn judge(status: StatusCode, bytes: &[u8]) -> Result<Value, StatusCode> {
        // Never reflect provider detail: error text can echo user-controlled URLs.
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        if status == reqwest::StatusCode::FORBIDDEN {
            return Err(StatusCode::FAILED_DEPENDENCY);
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(StatusCode::NOT_FOUND);
        }
        if status.is_server_error() {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        if !status.is_success() {
            return Err(UPSTREAM);
        }
        let value: Value = serde_json::from_slice(bytes).map_err(|_| UPSTREAM)?;
        if value["success"] != true {
            return Err(UPSTREAM);
        }
        Ok(value["data"].clone())
    }
    /// The trackers only help TorBox find people who share it. A cached copy needs none.
    async fn submit(
        &self,
        hash: &str,
        trackers: &[&str],
        cached_only: bool,
    ) -> Result<i64, StatusCode> {
        let magnet = Url::parse_with_params(
            &format!("magnet:?xt=urn:btih:{hash}"),
            trackers.iter().map(|t| ("tr", *t)),
        )
        .map_err(|_| StatusCode::BAD_REQUEST)?;
        let form = reqwest::multipart::Form::new()
            .text("magnet", magnet.as_str().trim_end_matches('&').to_owned())
            .text("seed", "3")
            .text("add_only_if_cached", cached_only.to_string())
            .text("details", "true");
        let response = self
            .http
            .post(self.endpoint("v1/api/torrents/createtorrent")?)
            .bearer_auth(&self.key)
            .multipart(form)
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        let (status, bytes) = Self::read(response, 1_000_000).await?;
        if crowded(status, &serde_json::from_slice(&bytes).unwrap_or_default()) {
            return Err(CROWDED);
        }
        // A clear refusal, such as "not cached", means nothing was added.
        let refused = matches!(status.as_u16(), 400 | 409 | 422);
        let data = Self::judge(status, &bytes).map_err(|e| {
            if refused {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                e
            }
        })?;
        data["torrent_id"]
            .as_i64()
            .or_else(|| data["details"]["id"].as_i64())
            .filter(|id| *id > 0)
            .ok_or(UPSTREAM)
    }
    async fn item(&self, kind: Kind, id: i64) -> Result<Value, StatusCode> {
        let response = self
            .http
            .get(self.endpoint(&kind.path("mylist"))?)
            .bearer_auth(&self.key)
            .query(&[("id", id.to_string()), ("bypass_cache", "true".into())])
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        let item = Self::decode(response).await?;
        if item.is_null() {
            return Err(StatusCode::NOT_FOUND);
        }
        if item["id"].as_i64() != Some(id) {
            return Err(UPSTREAM);
        }
        Ok(item)
    }
    async fn file_link(&self, kind: Kind, id: i64, file: i64) -> Result<String, StatusCode> {
        let response = self
            .http
            .get(self.endpoint(&kind.path("requestdl"))?)
            // Only requestdl uses query authentication. Never log this request URL.
            .query(&[("token", &self.key)])
            .query(&[(kind.id(), id), ("file_id", file)])
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        let data = Self::decode(response).await?;
        // This link holds the account key. Use it on the server only and never log or return it.
        let raw = data.as_str().ok_or(UPSTREAM)?;
        let url = Url::parse(raw).map_err(|_| UPSTREAM)?;
        if (!audio::fixture(&url)
            && (url.scheme() != "https"
                || url.host_str().is_some_and(|h| h.parse::<IpAddr>().is_ok())))
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(UPSTREAM);
        }
        Ok(raw.into())
    }
    async fn remove(&self, kind: Kind, id: i64) -> Result<(), StatusCode> {
        let response = self
            .http
            .post(self.endpoint(&kind.path("control"))?)
            .bearer_auth(&self.key)
            .json(&json!({kind.id():id,"operation":"delete"}))
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        Self::decode(response).await?;
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewTransfer {
    title: String,
    media_type: String,
    hash: String,
    rights: String,
    authorized: bool,
}
type TransferRow = (
    i64,
    String,
    String,
    String,
    String,
    Option<i64>,
    Option<String>,
);
/// Where an item stands at TorBox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    Here,
    Coming,
    Failed,
    /// It was there, and TorBox has let it go. The entry can stay in the list without its files.
    Gone,
}
fn held(item: &Value) -> Held {
    let files = item["files"].as_array().is_some_and(|f| !f.is_empty());
    let state = item["download_state"].as_str().unwrap_or("").to_lowercase();
    if item["download_present"] == true && files {
        Held::Here
    } else if state.starts_with("failed") || state.starts_with("error") {
        Held::Failed
    } else if state.contains("expired") || state.contains("missing") {
        Held::Gone
    } else {
        Held::Coming
    }
}
/// The item behind a transfer, when TorBox holds its files.
async fn present(db: &SqlitePool, row: &Value) -> Result<Value, StatusCode> {
    let remote = row["remote_id"]
        .as_i64()
        .filter(|_| row["state"] == "ready" || row["state"] == "transferring")
        .ok_or(StatusCode::CONFLICT)?;
    let item = TorBox::new()?.item(kind_of(row), remote).await?;
    if held(&item) != Held::Here {
        return Err(StatusCode::NOT_FOUND);
    }
    // Something looked at it in a bad moment before.
    if row["state"] != "ready" {
        sqlx::query("UPDATE debrid_transfers SET state='ready',updated_at=unixepoch() WHERE id=? AND state='transferring'")
            .bind(row["id"].as_i64())
            .execute(db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    Ok(item)
}
fn kind_of(row: &Value) -> Kind {
    Kind::of(row["fingerprint"].as_str().unwrap_or(""))
}
async fn transfer(db: &SqlitePool, id: i64) -> Result<Value, StatusCode> {
    let row: Option<TransferRow> =
        sqlx::query_as("SELECT id,title,media_type,fingerprint,state,remote_id,error FROM debrid_transfers WHERE id=?")
        .bind(id).fetch_optional(db).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let (id, title, media_type, fingerprint, state, remote_id, error) =
        row.ok_or(StatusCode::NOT_FOUND)?;
    Ok(
        json!({"id":id,"title":title,"media_type":media_type,"fingerprint":fingerprint,
        "state":state,"remote_id":remote_id,"error":error}),
    )
}
pub(crate) async fn capabilities() -> Json<Value> {
    Json(
        json!({"provider":"torbox","enabled":enabled(),"configured":configured(),
        "torrents":configured(),"usenet":usenet::enabled(),"playback":false,
        "movie_requests":movies::enabled(),"show_requests":movies::shows::enabled(), "stream_poc":configured() && crate::stream::enabled(),
        "ages":crate::mdblist::configured(),"pictures":crate::lettering::configured()}),
    )
}
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    guard()?;
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM debrid_transfers ORDER BY id DESC LIMIT 100")
            .fetch_all(&db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut result = Vec::with_capacity(ids.len());
    for id in ids {
        result.push(transfer(&db, id).await?);
    }
    Ok(Json(result))
}
/// Submits an already claimed row once and records what happened.
async fn send(db: &SqlitePool, client: &TorBox, id: i64, hash: &str) -> Result<(), StatusCode> {
    settle(db, id, client.submit(hash, &[], true).await).await
}
async fn settle(
    db: &SqlitePool,
    id: i64,
    answer: Result<i64, StatusCode>,
) -> Result<(), StatusCode> {
    match answer {
        Ok(remote) => {
            sqlx::query("UPDATE debrid_transfers SET state='queued',remote_id=?,updated_at=unixepoch() WHERE id=?")
                .bind(remote).bind(id).execute(db).await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
        Err(status) => {
            let state = if status == StatusCode::GATEWAY_TIMEOUT
                || status == StatusCode::SERVICE_UNAVAILABLE
                || status == UPSTREAM
            {
                "uncertain"
            } else {
                "failed"
            };
            sqlx::query(
                "UPDATE debrid_transfers SET state=?,error=?,updated_at=unixepoch() WHERE id=?",
            )
            .bind(state)
            .bind(status.as_str())
            .bind(id)
            .execute(db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            return Err(status);
        }
    }
    Ok(())
}
pub(crate) async fn create(
    State(db): State<SqlitePool>,
    Json(input): Json<NewTransfer>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    guard()?;
    if !input.authorized {
        return Err(StatusCode::FORBIDDEN);
    }
    let hash = info_hash(&input.hash).ok_or(StatusCode::BAD_REQUEST)?;
    if !valid_text(&input.title, 300)
        || !valid_text(&input.rights, 500)
        || !matches!(input.media_type.as_str(), "audiobook" | "movie" | "tv")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let client = TorBox::new()?;
    let fingerprint = format!("bt:{hash}");
    // Claim first. If submission times out, never send the magnet twice.
    let inserted = sqlx::query(
        "INSERT INTO debrid_transfers(title,media_type,fingerprint,rights,state)
         VALUES(?,?,?,?,'submitting') ON CONFLICT(fingerprint) DO NOTHING",
    )
    .bind(&input.title)
    .bind(&input.media_type)
    .bind(&fingerprint)
    .bind(&input.rights)
    .execute(&db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if inserted.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    let id = inserted.last_insert_rowid();
    send(&db, &client, id, &hash).await?;
    Ok((StatusCode::CREATED, Json(transfer(&db, id).await?)))
}
pub(crate) async fn inspect(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let row = transfer(&db, id).await?;
    if row["state"] == "deleted" {
        return Err(StatusCode::GONE);
    }
    let remote = row["remote_id"].as_i64().ok_or(StatusCode::CONFLICT)?;
    let item = TorBox::new()?.item(kind_of(&row), remote).await?;
    let files: Vec<Value> = item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            Some(
                json!({"id":file["id"].as_i64()?, "name":file["name"].as_str()?,
                "size":file["size"].as_u64()?}),
            )
        })
        .collect();
    let state = match held(&item) {
        Held::Here if !files.is_empty() => "ready",
        Held::Failed => "failed",
        Held::Gone => return Err(StatusCode::NOT_FOUND),
        // What was complete before does not start arriving again.
        Held::Coming if row["state"] == "ready" => return Err(StatusCode::NOT_FOUND),
        _ => "transferring",
    };
    let progress = item["progress"]
        .as_f64()
        .filter(|p| (0.0..=1.0).contains(p));
    // How long it has stood still. Standing in line at TorBox doesn't count.
    let phase = audio::phase(&item);
    let still: Option<i64> = sqlx::query_scalar(
        "UPDATE debrid_transfers SET state=?1,updated_at=unixepoch(),
         moved_at=CASE WHEN moved_at IS NULL OR ?2 OR ?3>coalesce(progress,0) THEN unixepoch() ELSE moved_at END,
         progress=max(coalesce(progress,0),coalesce(?3,0))
         WHERE id=?4 AND state!='deleted' RETURNING unixepoch()-moved_at",
    )
    .bind(state)
    .bind(phase == "queued")
    .bind(progress)
    .bind(id)
    .fetch_optional(&db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let eta = item["eta"]
        .as_f64()
        .filter(|n| (1.0..86_400.0).contains(n))
        .filter(|_| item["download_speed"].as_f64().unwrap_or(0.) > 0.)
        .map(|n| n as i64);
    Ok(Json(json!({"transfer":transfer(&db,id).await?,
        "provider_state":item["download_state"],"progress":item["progress"],"files":files,
        "phase":phase,"still":still.unwrap_or(0),"eta":eta})))
}
/// Streams the file to a signed-in person. TorBox's own link would reveal the account key.
pub(crate) async fn resolve(
    State(db): State<SqlitePool>,
    Path(file): Path<(i64, i64)>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, StatusCode> {
    relay::serve(&db, file, &method, &headers, None)
        .await
        .map_err(|e| if e == StatusCode::GONE { UPSTREAM } else { e })
}
pub(crate) async fn delete(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let row = transfer(&db, id).await?;
    if row["state"] == "deleted" {
        return Ok(StatusCode::NO_CONTENT);
    }
    if row["state"] == "submitting" || row["state"] == "uncertain" {
        return Err(StatusCode::CONFLICT);
    }
    let remote = row["remote_id"].as_i64().ok_or(StatusCode::CONFLICT)?;
    let rights: String = sqlx::query_scalar("SELECT rights FROM debrid_transfers WHERE id=?")
        .bind(id)
        .fetch_one(&db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if rights == movies::CLOUD {
        return Err(StatusCode::FORBIDDEN);
    }
    TorBox::new()?.remove(kind_of(&row), remote).await?;
    sqlx::query("UPDATE debrid_transfers SET state='deleted',updated_at=unixepoch() WHERE id=?")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}
/// Whether TorBox answers and accepts the key.
pub(crate) async fn reachable() -> Result<(), StatusCode> {
    TorBox::new()?
        .query("v1/api/torrents/mylist", &[("limit", "1".into())])
        .await
        .map(|_| ())
}
/// Whether TorBox still has every one of these files.
pub(crate) async fn holds(
    db: &SqlitePool,
    id: i64,
    files: &std::collections::HashSet<i64>,
) -> Result<bool, StatusCode> {
    let row = transfer(db, id).await?;
    match present(db, &row).await {
        Ok(item) => Ok(files.is_subset(&numbers(&item))),
        Err(StatusCode::NOT_FOUND | StatusCode::CONFLICT) => Ok(false),
        Err(status) => Err(status),
    }
}
/// The numbers TorBox gave the files of one item.
fn numbers(item: &Value) -> std::collections::HashSet<i64> {
    item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["id"].as_i64())
        .collect()
}
/// Validate a manually selected movie file against a ready, Request-owned TorBox item.
/// This POC deliberately does not guess between multiple similarly named video files.
pub(crate) async fn video_file_name(
    db: &SqlitePool,
    transfer_id: i64,
    file_id: i64,
) -> Result<String, StatusCode> {
    if file_id < 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let row = transfer(db, transfer_id).await?;
    if row["media_type"] != "movie" {
        return Err(StatusCode::CONFLICT);
    }
    let item = present(db, &row).await?;
    let entries = item["files"].as_array().ok_or(UPSTREAM)?;
    let file = entries
        .iter()
        .find(|f| f["id"].as_i64() == Some(file_id))
        .ok_or(StatusCode::NOT_FOUND)?;
    let name = file["name"].as_str().ok_or(UPSTREAM)?;
    if name.len() > 500
        || name.chars().any(char::is_control)
        || file["size"].as_u64().is_none_or(|size| size < 10_000_000)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_info_hashes() {
        assert_eq!(info_hash(&"A".repeat(40)), Some("a".repeat(40)));
        assert_eq!(info_hash(&"A".repeat(39)), None);
        assert_eq!(info_hash(&"Z".repeat(40)), None);
    }
    #[test]
    fn tells_gone_from_coming() {
        let file = json!([{"id":0,"name":"a.mkv","size":1}]);
        let at = |present: bool, state: &str, files: &Value| {
            held(&json!({"download_present":present,"download_state":state,"files":files}))
        };
        assert_eq!(at(true, "cached", &file), Held::Here);
        assert_eq!(at(true, "cached", &Value::Null), Held::Coming);
        assert_eq!(at(false, "downloading", &Value::Null), Held::Coming);
        assert_eq!(at(false, "metaDL", &Value::Null), Held::Coming);
        for gone in ["expired", "missing", "Reported Missing", "missingFiles"] {
            assert_eq!(at(false, gone, &file), Held::Gone, "{gone}");
        }
        assert_eq!(at(false, "failed (encrypted)", &file), Held::Failed);
        // Older answers without a state.
        assert_eq!(
            held(&json!({"download_present":true,"files":file})),
            Held::Here
        );
    }
    #[test]
    fn tells_a_full_queue_from_a_refusal() {
        let limit = json!({"success":false,"error":"ACTIVE_LIMIT"});
        assert!(crowded(StatusCode::TOO_MANY_REQUESTS, &limit));
        let rate = json!({"success":false,"error":"RATE_LIMIT_EXCEEDED"});
        assert!(!crowded(StatusCode::TOO_MANY_REQUESTS, &rate));
        let line = json!({"success":true,"data":{"queued_id":4,"hash":"x"}});
        assert!(crowded(StatusCode::OK, &line));
        assert!(!crowded(
            StatusCode::OK,
            &json!({"success":true,"data":{"torrent_id":4}})
        ));
        let twice =
            json!({"success":false,"error":"DIFF_ISSUE","detail":"Download already queued."});
        assert!(crowded(StatusCode::BAD_REQUEST, &twice));
    }
    #[test]
    fn metadata_is_bounded() {
        assert!(!valid_text("new\nline", 300));
        assert!(!valid_text("", 300));
        assert!(valid_text("Owned recording", 300));
    }
}
