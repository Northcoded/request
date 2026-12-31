use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct Provider {
    id: &'static str,
    name: &'static str,
    discovery: bool,
    acquisition: bool,
}

pub async fn providers(
    axum::Extension(c): axum::Extension<std::sync::Arc<crate::pipeline::Catalog>>,
) -> Json<Vec<Provider>> {
    let mut providers = vec![
        Provider {
            id: "audiobook-dl",
            name: "audiobook-dl exports",
            discovery: c.has("audiobook-dl"),
            acquisition: c.has("audiobook-dl"),
        },
        Provider {
            id: "openlibrary",
            name: "Open Library",
            discovery: true,
            acquisition: false,
        },
        Provider {
            id: "librivox",
            name: "LibriVox",
            discovery: true,
            acquisition: crate::pipeline::librivox::enabled(),
        },
        Provider {
            id: "audiobookbay",
            name: "AudiobookBay",
            discovery: crate::audiobookbay::enabled(),
            acquisition: !c.bay_entries().is_empty(),
        },
        Provider {
            id: "internet_archive",
            name: "Internet Archive",
            discovery: false,
            acquisition: false,
        },
        Provider {
            id: "local",
            name: "Personal library",
            discovery: c.has("local"),
            acquisition: c.has("local"),
        },
        Provider {
            id: "torbox",
            name: "TorBox remote transfers (experimental)",
            discovery: false,
            acquisition: crate::debrid::configured(),
        },
        Provider {
            id: "qbittorrent",
            name: "qBittorrent",
            discovery: c.has("qbittorrent"),
            acquisition: c.has("qbittorrent"),
        },
        Provider {
            id: "slskd",
            name: "slskd",
            discovery: c.has("slskd"),
            acquisition: c.has("slskd"),
        },
        Provider {
            id: "audiobookshelf",
            name: "Audiobookshelf",
            discovery: false,
            acquisition: false,
        },
    ];
    if enabled() {
        for name in crate::discovery::configured() {
            if name == "Soulseek" {
                if let Some(item) = providers.iter_mut().find(|p| p.id == "slskd") {
                    item.discovery = true
                }
                continue;
            }
            let id = match name {
                "Audible CA" => "audible",
                "Google Books" => "google",
                "Hardcover" => "hardcover",
                "Audnexus" => "audnexus",
                "Torznab" => "torznab",
                "Newznab" => "newznab",
                "Prowlarr" => "prowlarr",
                _ => continue,
            };
            providers.push(Provider {
                id,
                name,
                discovery: true,
                acquisition: false,
            });
        }
    }
    if crate::audiobookbay::direct_enabled() {
        providers.push(Provider {
            id: "bay-download",
            name: "AudiobookBay selection",
            discovery: true,
            acquisition: true,
        });
    }
    if crate::pipeline::cloud::enabled() {
        providers.push(Provider {
            id: "bay-torbox",
            name: "TorBox audiobooks",
            discovery: false,
            acquisition: true,
        });
    }
    if crate::pipeline::soul::enabled() {
        providers.push(Provider {
            id: "soul-download",
            name: "Soulseek selection",
            discovery: true,
            acquisition: true,
        });
    }
    Json(providers)
}

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
};
use serde::Deserialize;
use sqlx::SqlitePool;

type Api<T> = Result<Json<T>, StatusCode>;
fn internal(_: sqlx::Error) -> StatusCode {
    StatusCode::INTERNAL_SERVER_ERROR
}
pub fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_LAN_QUEUE").as_deref() == Ok("true")
}
fn guard() -> Result<(), StatusCode> {
    if enabled() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
#[derive(Deserialize)]
pub struct NewRequest {
    pub(crate) key: String,
    pub(crate) title: String,
}

pub(crate) fn identity(key: &str) -> Option<(&'static str, &str)> {
    for prefix in ["asin:", "google:", "hardcover:"] {
        if let Some(id) = key.strip_prefix(prefix) {
            if id.is_empty()
                || id.len() > 80
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return None;
            }
            if prefix == "asin:"
                && (id.len() != 10 || !id.bytes().all(|b| b.is_ascii_alphanumeric()))
            {
                return None;
            }
            return Some((
                match prefix {
                    "asin:" => "audible",
                    "google:" => "google",
                    _ => "hardcover",
                },
                key,
            ));
        }
    }
    let (provider, id) = if let Some(work) = key.strip_prefix("/works/OL") {
        ("openlibrary", work.strip_suffix('W')?)
    } else {
        ("librivox", key.strip_prefix("librivox:")?)
    };
    if id.is_empty()
        || id.len() > 16
        || id.starts_with('0')
        || !id.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((provider, if provider == "openlibrary" { key } else { id }))
}

#[derive(Serialize, sqlx::FromRow, Debug)]
pub struct Row {
    paused: bool,
    managed: bool,
    command: Option<String>,
    book_author: Option<String>,
    source: Option<String>,
    bytes_done: Option<i64>,
    bytes_total: Option<i64>,
    speed: Option<i64>,
    peer_position: Option<i64>,
    progress_at: Option<i64>,
    client_state: Option<String>,
    seed_count: Option<i64>,
    recovery_lookup: Option<i64>,
    alternatives: i64,
    one_click: bool,
    error: Option<String>,
    item_id: Option<String>,
    fallback_from: Option<i64>,
    listing: Option<String>,
    id: i64,
    request_id: i64,
    pub(crate) job_id: i64,
    title: String,
    provider: String,
    external_id: String,
    state: String,
    attempt: i64,
    updated_at: i64,
}
const ROWS: &str = "SELECT j.paused,j.managed,coalesce(j.command,j.transport) AS command,r.book_author,r.id,r.id AS request_id,j.id AS job_id,r.title,r.provider,r.external_id,j.state,j.attempt,j.updated_at,j.source,j.bytes_done,j.bytes_total,j.speed,j.peer_position,j.progress_at,j.client_state,j.seed_count,j.recovery_lookup,j.one_click,(SELECT count(*) FROM book_alternatives a WHERE a.job_id=j.id) AS alternatives,j.error,j.item_id,j.fallback_from,j.listing FROM acquisition_jobs j JOIN media_requests r ON r.id=j.request_id";

pub async fn create(State(db): State<SqlitePool>, Json(input): Json<NewRequest>) -> Api<Row> {
    guard()?;
    enqueue(&db, input).await
}
async fn enqueue(db: &SqlitePool, input: NewRequest) -> Api<Row> {
    insert_request(db, input, None).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListingRequest {
    url: String,
}
pub async fn download_listing(
    State(db): State<SqlitePool>,
    axum::Extension(c): axum::Extension<std::sync::Arc<crate::pipeline::Catalog>>,
    Json(request): Json<ListingRequest>,
) -> Api<Row> {
    guard()?;
    let url = crate::audiobookbay::canonical(&request.url).ok_or(StatusCode::BAD_REQUEST)?;
    let entry = c
        .bay_entries()
        .into_iter()
        .find(|s| s.url == url)
        .ok_or(StatusCode::FORBIDDEN)?;
    insert_request(
        &db,
        NewRequest {
            key: entry.key,
            title: entry.title,
        },
        Some((entry.fingerprint, url)),
    )
    .await
}
pub(crate) async fn insert_request(
    db: &SqlitePool,
    input: NewRequest,
    pin: Option<(String, String)>,
) -> Api<Row> {
    insert_book(db, input, pin, None).await
}
pub(crate) async fn insert_book(
    db: &SqlitePool,
    input: NewRequest,
    pin: Option<(String, String)>,
    book: Option<(String, String)>,
) -> Api<Row> {
    let (provider, key) = if input.key.starts_with("bay:")
        && pin
            .as_ref()
            .is_some_and(|(fp, _)| fp.starts_with("bt:") || fp.starts_with("nz:"))
    {
        ("audiobookbay", input.key.as_str())
    } else if input.key.starts_with("soul:") && pin.as_ref().is_some_and(|(fp, _)| fp == &input.key)
    {
        ("slskd", input.key.as_str())
    } else {
        identity(&input.key).ok_or(StatusCode::BAD_REQUEST)?
    };
    let (book_title, author) = book.unzip();
    let title = book_title.as_deref().unwrap_or(&input.title).trim();
    if title.is_empty() || title.len() > 500 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let identity = author.as_ref().map(|a| crate::library::identity(title, a));
    release_deleted(db, provider, key, identity.as_deref()).await?;
    let mut tx = db.begin().await.map_err(internal)?;
    // Serialize concurrent selections before looking for an active copy on another peer.
    sqlx::query("INSERT INTO media_requests(provider,external_id,title,book_author,book_identity) VALUES (?,?,?,?,?) ON CONFLICT(provider,external_id) DO NOTHING")
 .bind(provider).bind(key).bind(title).bind(&author).bind(&identity).execute(&mut *tx).await.map_err(internal)?;
    if let Some((fp,_))=&pin && (provider=="slskd" || provider=="audiobookbay")
        && let Some(existing)=sqlx::query_as::<_,Row>(&format!("{ROWS} WHERE j.fingerprint=? AND j.state NOT IN ('failed','cancelled','completed') LIMIT 1")).bind(fp).fetch_optional(&mut *tx).await.map_err(internal)?{
        return Ok(Json(existing));
    }
    if let Some(identity) = identity {
        let rows=sqlx::query_as::<_,Row>(&format!("{ROWS} WHERE r.book_author IS NOT NULL AND (r.book_identity=? OR r.book_identity IS NULL) AND j.state NOT IN ('failed','cancelled') AND j.gone=0 ORDER BY j.id DESC"))
            .bind(&identity).fetch_all(&mut *tx).await.map_err(internal)?;
        if let Some(existing) = rows.into_iter().find(|r| {
            crate::library::identity(&r.title, r.book_author.as_deref().unwrap_or_default())
                == identity
        }) {
            tx.rollback().await.map_err(internal)?;
            sqlx::query("UPDATE acquisition_jobs SET removed=0 WHERE id=?")
                .bind(existing.job_id)
                .execute(db)
                .await
                .map_err(internal)?;
            return Ok(Json(existing));
        }
    }
    let id: i64 =
        sqlx::query_scalar("SELECT id FROM media_requests WHERE provider=? AND external_id=?")
            .bind(provider)
            .bind(key)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    sqlx::query("INSERT INTO acquisition_jobs(request_id,attempt,fingerprint,listing,manual_selection,one_click)
 SELECT ?,(SELECT count(*) FROM acquisition_jobs WHERE request_id=?),?,?,?,?
 WHERE NOT EXISTS (SELECT 1 FROM acquisition_jobs WHERE request_id=? AND state NOT IN ('cancelled','failed') AND gone=0)")
 .bind(id).bind(id).bind(pin.as_ref().map(|p|&p.0)).bind(pin.as_ref().map(|p|&p.1).filter(|u|!u.is_empty())).bind(pin.is_some()).bind(author.is_some()).bind(id).execute(&mut *tx).await.map_err(internal)?;
    sqlx::query(
        "UPDATE acquisition_jobs SET removed=0 WHERE request_id=? AND state='completed' AND gone=0",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let row = sqlx::query_as::<_, Row>(&format!("{ROWS} WHERE r.id=? ORDER BY j.id DESC LIMIT 1"))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if let Some((fingerprint, _)) = pin
        && sqlx::query_scalar::<_, Option<String>>(
            "SELECT fingerprint FROM acquisition_jobs WHERE id=?",
        )
        .bind(row.job_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?
        .as_ref()
            != Some(&fingerprint)
        && row.state != "completed"
    {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(internal)?;
    Ok(Json(row))
}

/// A finished book blocks new copies only while Audiobookshelf still has it.
/// Keep the block when the library cannot give a clear answer.
async fn release_deleted(
    db: &SqlitePool,
    provider: &str,
    key: &str,
    identity: Option<&str>,
) -> Result<(), StatusCode> {
    let finished: Vec<(i64, String, String, Option<String>, bool)> = sqlx::query_as("SELECT j.id,j.item_id,r.title,r.book_author,r.provider=? AND r.external_id=? FROM acquisition_jobs j JOIN media_requests r ON r.id=j.request_id WHERE j.state='completed' AND j.gone=0 AND j.item_id IS NOT NULL")
        .bind(provider).bind(key).fetch_all(db).await.map_err(internal)?;
    for (id, item, title, author, same) in finished {
        let matching = same
            || author
                .is_some_and(|a| Some(crate::library::identity(&title, &a).as_str()) == identity);
        if matching && crate::pipeline::item_deleted(&item).await {
            sqlx::query("UPDATE acquisition_jobs SET gone=1,removed=1 WHERE id=?")
                .bind(id)
                .execute(db)
                .await
                .map_err(internal)?;
        }
    }
    Ok(())
}

const RETRY:&str="INSERT INTO acquisition_jobs(request_id,attempt,fingerprint,listing,manual_selection,transfer_key)
 SELECT request_id,(SELECT count(*) FROM acquisition_jobs WHERE request_id=j.request_id),CASE WHEN manual_selection THEN fingerprint END,listing,manual_selection,transfer_key
 FROM acquisition_jobs j WHERE id=? AND (state IN ('cancelled','failed') OR state='completed' AND gone=1)
 AND id=(SELECT max(id) FROM acquisition_jobs WHERE request_id=j.request_id)
 AND NOT EXISTS(SELECT 1 FROM acquisition_jobs WHERE request_id=j.request_id AND state='completed' AND gone=0)";
const CANCEL: &str = "UPDATE acquisition_jobs SET state='cancelled',updated_at=unixepoch() WHERE id=? AND state='requested'";
async fn change(db: &SqlitePool, sql: &str, id: i64) -> StatusCode {
    match sqlx::query(sql).bind(id).execute(db).await {
        Ok(result) if result.rows_affected() == 1 => StatusCode::NO_CONTENT,
        Ok(_) => StatusCode::CONFLICT,
        Err(e) => internal(e),
    }
}
pub async fn retry(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let target: Option<(String, String)> = sqlx::query_as("SELECT r.provider,r.external_id FROM media_requests r JOIN acquisition_jobs j ON j.request_id=r.id WHERE j.id=?")
        .bind(id).fetch_optional(&db).await.map_err(internal)?;
    if let Some((provider, key)) = target {
        release_deleted(&db, &provider, &key, None).await?;
    }
    Ok(change(&db, RETRY, id).await)
}
pub async fn cancel_job(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    Ok(change(&db, CANCEL, id).await)
}
pub async fn cancel(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    Ok(change(&db,"UPDATE acquisition_jobs SET state='cancelled',updated_at=unixepoch() WHERE request_id=? AND state='requested'",id).await)
}

#[derive(Deserialize, Default)]
pub struct Page {
    before: Option<i64>,
    after: Option<i64>,
}
async fn rows(
    conn: &mut sqlx::SqliteConnection,
    page: Page,
    latest: bool,
) -> Result<Vec<Row>, StatusCode> {
    let filter = if latest {
        "AND j.id=(SELECT max(id) FROM acquisition_jobs WHERE request_id=r.id)"
    } else {
        ""
    };
    sqlx::query_as(&format!(
        "{ROWS} WHERE j.removed=0 AND j.id<? {filter} ORDER BY j.id DESC LIMIT 100"
    ))
    .bind(page.before.unwrap_or(i64::MAX))
    .fetch_all(conn)
    .await
    .map_err(internal)
}
pub async fn list(State(db): State<SqlitePool>, Query(page): Query<Page>) -> Api<Vec<Row>> {
    guard()?;
    let mut conn = db.acquire().await.map_err(internal)?;
    Ok(Json(rows(&mut conn, page, true).await?))
}
pub async fn activity(State(db): State<SqlitePool>, Query(page): Query<Page>) -> Api<Vec<Row>> {
    guard()?;
    let mut conn = db.acquire().await.map_err(internal)?;
    Ok(Json(rows(&mut conn, page, false).await?))
}

#[derive(Serialize)]
pub struct Snapshot {
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
    cursor: i64,
    counts: std::collections::BTreeMap<String, i64>,
    requests: Vec<Row>,
}
pub async fn snapshot(State(db): State<SqlitePool>) -> Api<Snapshot> {
    if !enabled() {
        return Ok(Json(Snapshot {
            enabled: false,
            problem: None,
            cursor: 0,
            counts: Default::default(),
            requests: vec![],
        }));
    }
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
    let cursor = sqlx::query_scalar("SELECT coalesce(max(id),0) FROM acquisition_events")
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    let counts=sqlx::query_as::<_,(String,i64)>("SELECT state,count(*) FROM acquisition_jobs j WHERE removed=0 AND id=(SELECT max(id) FROM acquisition_jobs WHERE request_id=j.request_id) GROUP BY state").fetch_all(&mut *tx).await.map_err(internal)?.into_iter().collect();
    let requests = rows(&mut tx, Page::default(), true).await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(Snapshot {
        enabled: true,
        problem: crate::pipeline::problem(),
        cursor,
        counts,
        requests,
    }))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Change {
    id: i64,
    job_id: i64,
    request_id: i64,
    state: String,
    created_at: i64,
}
const EVENTS: &str = "SELECT e.id,e.job_id,j.request_id,e.state,e.created_at FROM acquisition_events e JOIN acquisition_jobs j ON j.id=e.job_id";
pub async fn history(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
    Query(page): Query<Page>,
) -> Api<Vec<Change>> {
    guard()?;
    Ok(Json(
        sqlx::query_as(&format!(
            "{EVENTS} WHERE e.job_id=? AND e.id<? ORDER BY e.id DESC LIMIT 100"
        ))
        .bind(id)
        .bind(page.before.unwrap_or(i64::MAX))
        .fetch_all(&db)
        .await
        .map_err(internal)?,
    ))
}
async fn replay(db: &SqlitePool, cursor: i64) -> Result<Vec<Change>, sqlx::Error> {
    sqlx::query_as(&format!("{EVENTS} WHERE e.id>? ORDER BY e.id LIMIT 100"))
        .bind(cursor)
        .fetch_all(db)
        .await
}
pub async fn events(
    State(db): State<SqlitePool>,
    Query(page): Query<Page>,
    axum::Extension(auth): axum::Extension<crate::auth::Auth>,
    axum::Extension(person): axum::Extension<Option<crate::auth::Person>>,
    headers: HeaderMap,
) -> Result<
    Sse<impl futures_core::Stream<Item = Result<Event, std::convert::Infallible>>>,
    StatusCode,
> {
    guard()?;
    let mut cursor = match headers.get("last-event-id") {
        Some(value) => value
            .to_str()
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .ok_or(StatusCode::BAD_REQUEST)?,
        None => page.after.unwrap_or(0),
    };
    if cursor < 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let stream = async_stream::stream! {
    let mut checked=std::time::Instant::now();
    while let Ok(batch)=replay(&db,cursor).await{
    if checked.elapsed().as_secs()>=10{
    if !auth.active(&person).await{return;}
    checked=std::time::Instant::now();
    }
    let wait=batch.len()<100;
    for change in batch{
    cursor=change.id;
    let Ok(event)=Event::default().event("queue").id(cursor.to_string()).json_data(change) else{return};
    yield Ok(event);
    }
    if wait{tokio::time::sleep(std::time::Duration::from_secs(1)).await;}
    }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn book() -> NewRequest {
        NewRequest {
            key: "librivox:42".into(),
            title: "Example".into(),
        }
    }
    #[test]
    fn recording_and_work_ids() {
        assert_eq!(
            identity("/works/OL42W"),
            Some(("openlibrary", "/works/OL42W"))
        );
        assert_eq!(identity("librivox:42"), Some(("librivox", "42")));
        for key in [
            "librivox:",
            "librivox:042",
            "librivox:../42",
            "/works/OL42M",
            "https://example.org",
        ] {
            assert!(identity(key).is_none())
        }
    }
    #[tokio::test]
    async fn book_dedupes_across_peers_and_torrents() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let mut ids = vec![];
        for (key, fp, author) in [
            ("soul:first", "soul:first", "Stephen King"),
            ("bay:second", "bt:second", "stephen   king"),
            ("soul:third", "soul:third", "Other Author"),
        ] {
            let row = insert_book(
                &db,
                NewRequest {
                    key: key.into(),
                    title: "It".into(),
                },
                Some((fp.into(), String::new())),
                Some(("It".into(), author.into())),
            )
            .await
            .unwrap()
            .0;
            ids.push(row.job_id);
        }
        assert_eq!(ids[0], ids[1]);
        assert_ne!(ids[0], ids[2]);
    }
    #[tokio::test]
    async fn retry_preserves_release_selection() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let id = insert_request(&db, book(), Some(("chosen".into(), String::new())))
            .await
            .unwrap()
            .0
            .job_id;
        assert_eq!(change(&db, CANCEL, id).await, StatusCode::NO_CONTENT);
        assert_eq!(change(&db, RETRY, id).await, StatusCode::NO_CONTENT);
        let pinned: String =
            sqlx::query_scalar("SELECT fingerprint FROM acquisition_jobs ORDER BY id DESC LIMIT 1")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(pinned, "chosen");
    }
    #[tokio::test]
    async fn only_a_deleted_book_can_be_requested_again() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let first = enqueue(&db, book()).await.unwrap().0.job_id;
        sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id='x'")
            .execute(&db)
            .await
            .unwrap();
        // No Audiobookshelf address here, so there is no proof of deletion.
        assert_eq!(enqueue(&db, book()).await.unwrap().0.job_id, first);
        assert_eq!(change(&db, RETRY, first).await, StatusCode::CONFLICT);
        sqlx::query("UPDATE acquisition_jobs SET gone=1")
            .execute(&db)
            .await
            .unwrap();
        assert_eq!(change(&db, RETRY, first).await, StatusCode::NO_CONTENT);
        let next = enqueue(&db, book()).await.unwrap().0;
        assert_eq!((next.state.as_str(), next.attempt), ("requested", 1));
        assert_ne!(next.job_id, first);
    }
    #[tokio::test]
    async fn preserves_attempts_and_replays_only_missed_events() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let first = enqueue(&db, book()).await.unwrap().0;
        let duplicate = enqueue(&db, book()).await.unwrap().0;
        assert_eq!(first.job_id, duplicate.job_id);
        assert!(
            sqlx::query("INSERT INTO acquisition_jobs(request_id) VALUES (?)")
                .bind(first.id)
                .execute(&db)
                .await
                .is_err()
        );
        let initial = replay(&db, 0).await.unwrap();
        assert_eq!(initial.len(), 1);
        assert_eq!(change(&db, RETRY, first.job_id).await, StatusCode::CONFLICT);
        assert_eq!(
            change(&db, CANCEL, first.job_id).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            change(&db, RETRY, first.job_id).await,
            StatusCode::NO_CONTENT
        );
        for action in [RETRY, CANCEL] {
            assert_eq!(
                change(&db, action, first.job_id).await,
                StatusCode::CONFLICT
            )
        }
        let missed = replay(&db, initial[0].id).await.unwrap();
        assert_eq!(missed.len(), 2);
        assert_eq!(missed[0].state, "cancelled");
        assert_eq!(missed[1].state, "requested");
        let next = enqueue(&db, book()).await.unwrap().0;
        assert_eq!(next.job_id, missed[1].job_id);
        assert_eq!(next.attempt, 1);
        assert_eq!(next.id, first.id);
        assert!(replay(&db, missed[1].id).await.unwrap().is_empty());
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClearHistory {
    ids: Vec<i64>,
}

// History dismissal never issues a client command or changes an attempt's state.
// Recheck at write time in case another device restarted a transfer.
pub async fn clear_history(
    State(db): State<SqlitePool>,
    Json(input): Json<ClearHistory>,
) -> Api<Vec<i64>> {
    guard()?;
    if input.ids.is_empty() || input.ids.len() > 1000 || input.ids.iter().any(|id| *id <= 0) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let ids = serde_json::to_string(&input.ids).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cleared = sqlx::query_scalar::<_, i64>(
        "UPDATE acquisition_jobs SET removed=1
         WHERE removed=0 AND state IN ('failed','cancelled','completed')
           AND command IS NULL AND transport IS NULL
           AND id IN (SELECT value FROM json_each(?))
         RETURNING id",
    )
    .bind(ids)
    .fetch_all(&db)
    .await
    .map_err(internal)?;
    Ok(Json(cleared))
}

pub async fn manage(
    State(db): State<SqlitePool>,
    Path((id, action)): Path<(i64, String)>,
    Json(_): Json<serde_json::Value>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    if matches!(action.as_str(), "pause" | "resume") {
        let changed=sqlx::query("UPDATE acquisition_jobs SET transport=?,next_poll=0 WHERE id=? AND state='transferring' AND managed=1 AND removed=0 AND paused=? AND transport IS NULL AND command IS NULL AND (source='LibriVox' OR request_id IN (SELECT id FROM media_requests WHERE provider IN ('slskd','audiobookbay')))")
            .bind(&action).bind(id).bind(action=="resume").execute(&db).await.map_err(internal)?;
        return Ok(if changed.rows_affected() == 1 {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::CONFLICT
        });
    }
    if !matches!(action.as_str(), "remove" | "restart") {
        return Err(StatusCode::BAD_REQUEST);
    }
    // A failed transfer can still have partial files in its client. Only the
    // latest attempt owns that transfer. Older attempts are history only.
    let failed=sqlx::query("UPDATE acquisition_jobs SET state='queued',command=?,next_poll=0
        WHERE id=? AND state='failed' AND managed=1 AND removed=0 AND command IS NULL
        AND COALESCE(error,'') NOT LIKE 'Could not remove.%'
        AND id=(SELECT max(newer.id) FROM acquisition_jobs newer WHERE newer.request_id=acquisition_jobs.request_id)
        AND (source='LibriVox' OR request_id IN (SELECT id FROM media_requests WHERE provider IN ('slskd','audiobookbay')))")
        .bind(&action).bind(id).execute(&db).await.map_err(internal)?;
    if failed.rows_affected() == 1 {
        return Ok(StatusCode::NO_CONTENT);
    }
    if action == "remove" {
        let result=sqlx::query("UPDATE acquisition_jobs SET removed=1,state=CASE WHEN state='requested' THEN 'cancelled' ELSE state END WHERE id=? AND command IS NULL AND state IN ('requested','completed','cancelled','failed')").bind(id).execute(&db).await.map_err(internal)?;
        if result.rows_affected() == 1 {
            return Ok(StatusCode::NO_CONTENT);
        }
    }
    let result=sqlx::query("UPDATE acquisition_jobs SET command=?, next_poll=0 WHERE id=? AND command IS NULL AND transport IS NULL AND removed=0 AND state IN ('queued','transferring') AND (managed=1 OR sent=0) AND (source='LibriVox' OR request_id IN (SELECT id FROM media_requests WHERE provider IN ('slskd','audiobookbay')))").bind(action).bind(id).execute(&db).await.map_err(internal)?;
    Ok(if result.rows_affected() == 1 {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::CONFLICT
    })
}
