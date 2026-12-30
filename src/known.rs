//! What other services said about titles, remembered in a database of its own.
//!
//! An answer is shown for as long as it is kept, also once it is past its time. Request then asks
//! again behind it, and the page takes over whatever changed. If the service is down, the last
//! answer simply stays. The file holds nothing that can't be asked again, so it isn't part of a
//! backup and may be deleted at any time.
use axum::{
    Json,
    extract::FromRequestParts,
    http::{HeaderValue, StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use serde_json::Value;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::{
    collections::HashMap,
    convert::Infallible,
    future::Future,
    path::Path,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) const HOUR: Duration = Duration::from_secs(3600);
pub(crate) const DAY: Duration = Duration::from_secs(86_400);
/// Raise this when what an older version kept would no longer fit the page. It starts over then.
const SHAPE: i64 = 1;
/// Answers on disk, a few kilobytes each.
const MOST: i64 = 20_000;
/// Answers in memory, in bytes.
const NEARBY: usize = 32_000_000;
/// How long to be content with an old answer after a service couldn't be asked.
const BREATH: i64 = 120;

/// How long an answer is news, and how long it may be shown at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub(crate) fresh: Duration,
    pub(crate) shown: Duration,
}
impl Span {
    /// TMDB allows six months.
    pub(crate) const fn of(fresh: Duration) -> Self {
        Self {
            fresh,
            shown: Duration::from_secs(180 * 86_400),
        }
    }
    /// For a service that wants its answers gone sooner.
    pub(crate) const fn within(fresh: Duration, shown: Duration) -> Self {
        Self { fresh, shown }
    }
}

pub(crate) struct Answer {
    pub(crate) value: Value,
    /// Past its time. A newer one is on its way, for a page that asks again with `x-newest`.
    pub(crate) old: bool,
}
impl IntoResponse for Answer {
    fn into_response(self) -> Response {
        let mut response = Json(self.value).into_response();
        if self.old {
            response
                .headers_mut()
                .insert("x-old", HeaderValue::from_static("1"));
        }
        response
    }
}
/// Whether the page would rather wait for the newest answer than have the old one now.
#[derive(Clone, Copy)]
pub struct Newest(pub(crate) bool);
impl<S: Send + Sync> FromRequestParts<S> for Newest {
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self(parts.headers.contains_key("x-newest")))
    }
}

#[derive(Clone)]
struct Row {
    text: Arc<str>,
    fresh: i64,
    gone: i64,
}
impl Row {
    fn value(&self) -> Option<Value> {
        serde_json::from_str(&self.text).ok()
    }
}
#[derive(Default)]
struct Near {
    rows: HashMap<String, Row>,
    bytes: usize,
}
impl Near {
    fn put(&mut self, key: &str, row: Row) {
        if self.bytes + row.text.len() > NEARBY {
            // Everything is still on disk.
            *self = Self::default();
        }
        self.bytes += row.text.len();
        if let Some(before) = self.rows.insert(key.to_owned(), row) {
            self.bytes -= before.text.len();
        }
    }
    fn take(&mut self, key: &str) {
        if let Some(row) = self.rows.remove(key) {
            self.bytes -= row.text.len();
        }
    }
}
static NEAR: LazyLock<Mutex<Near>> = LazyLock::new(Default::default);
static FAR: OnceLock<SqlitePool> = OnceLock::new();
/// Changes with every version of the app. What an older one kept is still shown, and asked again,
/// so something new it says about titles arrives without waiting for a month.
static BUILD: LazyLock<i64> = LazyLock::new(|| {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
});

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub(crate) async fn start(data: &Path) {
    let file = data.join("known.db");
    let db = match open(&file).await {
        Ok(db) => db,
        // It can all be asked again, so a damaged file is replaced instead of repaired.
        Err(_) => {
            for end in ["", "-wal", "-shm"] {
                let _ = tokio::fs::remove_file(format!("{}{end}", file.display())).await;
            }
            match open(&file).await {
                Ok(db) => db,
                Err(why) => {
                    eprintln!("Titles are only remembered until the next restart: {why}");
                    return;
                }
            }
        }
    };
    crate::local::start(&db).await;
    let _ = FAR.set(db);
}
async fn open(file: &Path) -> Result<SqlitePool, sqlx::Error> {
    let db = SqlitePoolOptions::new()
        .max_connections(2)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(file)
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Normal),
        )
        .await?;
    let shape: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&db)
        .await?;
    if shape != SHAPE {
        sqlx::query("DROP TABLE IF EXISTS answers")
            .execute(&db)
            .await?;
        sqlx::query(&format!("PRAGMA user_version={SHAPE}"))
            .execute(&db)
            .await?;
    }
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS answers(key TEXT PRIMARY KEY NOT NULL,value TEXT NOT NULL,
         build INTEGER NOT NULL,fresh INTEGER NOT NULL,gone INTEGER NOT NULL)",
    )
    .execute(&db)
    .await?;
    tidy(&db).await?;
    Ok(db)
}
async fn tidy(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM answers WHERE gone<=unixepoch()")
        .execute(db)
        .await?;
    sqlx::query(
        "DELETE FROM answers WHERE rowid IN(SELECT rowid FROM answers ORDER BY rowid DESC LIMIT -1 OFFSET ?)",
    )
    .bind(MOST)
    .execute(db)
    .await?;
    Ok(())
}

async fn find(key: &str) -> Option<Row> {
    let near = locked(&NEAR).rows.get(key).cloned();
    if let Some(row) = near {
        return (row.gone > now()).then_some(row);
    }
    let (text, build, fresh, gone): (String, i64, i64, i64) =
        sqlx::query_as("SELECT value,build,fresh,gone FROM answers WHERE key=? AND gone>?")
            .bind(key)
            .bind(now())
            .fetch_optional(FAR.get()?)
            .await
            .ok()??;
    let row = Row {
        text: text.into(),
        fresh: if build == *BUILD { fresh } else { 0 },
        gone,
    };
    locked(&NEAR).put(key, row.clone());
    Some(row)
}
/// Keeps an answer, in memory at once and on disk in a moment.
pub(crate) fn put(key: &str, value: &Value, span: Span) {
    let Ok(text) = serde_json::to_string(value) else {
        return;
    };
    let at = now();
    let end = |time: Duration| at + time.as_secs() as i64;
    let row = Row {
        text: text.into(),
        fresh: end(span.fresh.min(span.shown)),
        gone: end(span.shown),
    };
    crate::local::remember(key, value, row.gone);
    locked(&NEAR).put(key, row.clone());
    let Some(db) = FAR.get() else {
        return;
    };
    let key = key.to_owned();
    tokio::spawn(async move {
        static WRITES: AtomicU32 = AtomicU32::new(1);
        let _ = sqlx::query(
            "INSERT OR REPLACE INTO answers(key,value,build,fresh,gone) VALUES(?,?,?,?,?)",
        )
        .bind(key)
        .bind(&*row.text)
        .bind(*BUILD)
        .bind(row.fresh)
        .bind(row.gone)
        .execute(db)
        .await;
        if WRITES.fetch_add(1, Relaxed).is_multiple_of(500) {
            let _ = tidy(db).await;
        }
    });
}
/// An answer that still counts as new.
pub(crate) async fn fresh(key: &str) -> Option<Value> {
    find(key).await.filter(|r| r.fresh > now())?.value()
}
/// Whatever is kept, also past its time.
pub(crate) async fn kept(key: &str) -> Option<Value> {
    find(key).await?.value()
}
/// Makes the next question a real one. The old answer stays, in case nobody answers.
pub(crate) async fn doubt(key: &str) {
    if let Some(row) = find(key).await {
        locked(&NEAR).put(key, Row { fresh: 0, ..row });
    }
}
pub(crate) async fn drop(key: &str) {
    locked(&NEAR).take(key);
    if let Some(db) = FAR.get() {
        let _ = sqlx::query("DELETE FROM answers WHERE key=?")
            .bind(key)
            .execute(db)
            .await;
    }
}

/// Two people opening the same title make one question.
fn turn(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    type Turns = HashMap<String, Arc<tokio::sync::Mutex<()>>>;
    static TURNS: LazyLock<Mutex<Turns>> = LazyLock::new(Default::default);
    let mut turns = locked(&TURNS);
    turns.retain(|_, one| Arc::strong_count(one) > 1);
    turns.entry(key.to_owned()).or_default().clone()
}
async fn renew<F>(key: String, ask: impl FnOnce() -> F) -> Result<Value, StatusCode>
where
    F: Future<Output = Result<(Value, Span), StatusCode>>,
{
    let turn = turn(&key);
    let _mine = turn.lock().await;
    // Someone else asked in the meantime.
    if let Some(found) = fresh(&key).await {
        return Ok(found);
    }
    match ask().await {
        Ok((value, span)) => {
            put(&key, &value, span);
            Ok(value)
        }
        Err(why) => {
            if let Some(row) = find(&key).await {
                let fresh = now() + BREATH;
                locked(&NEAR).put(&key, Row { fresh, ..row });
            }
            Err(why)
        }
    }
}
/// The answer to `key`: what is kept, or else what `ask` finds out. An answer past its time is
/// given right away while a new one is fetched, unless `newest` says to wait for that.
pub(crate) async fn tell<F>(
    key: &str,
    newest: bool,
    ask: impl FnOnce() -> F + Send + 'static,
) -> Result<Answer, StatusCode>
where
    F: Future<Output = Result<(Value, Span), StatusCode>> + Send + 'static,
{
    let known = find(key)
        .await
        .and_then(|row| Some((row.value()?, row.fresh > now())));
    let sure = |value| Answer { value, old: false };
    match known {
        Some((value, true)) => Ok(sure(value)),
        Some((value, false)) if newest => Ok(sure(renew(key.into(), ask).await.unwrap_or(value))),
        Some((value, false)) => {
            tokio::spawn(renew(key.to_owned(), ask));
            Ok(Answer { value, old: true })
        }
        None => renew(key.into(), ask).await.map(sure),
    }
}

// ---- In memory only: what a restart may forget, such as a service that wants to be left alone. ----
type Notes = HashMap<String, (Instant, Duration, Value)>;
static NOTES: LazyLock<Mutex<Notes>> = LazyLock::new(Default::default);
pub(crate) fn recall(key: &str) -> Option<Value> {
    let notes = locked(&NOTES);
    let (at, keep, value) = notes.get(key)?;
    (at.elapsed() < *keep).then(|| value.clone())
}
pub(crate) fn forget(key: &str) {
    locked(&NOTES).remove(key);
}
pub(crate) fn keep(key: String, value: &Value, time: Duration) {
    let mut notes = locked(&NOTES);
    if notes.len() >= 200 {
        notes.retain(|_, (at, keep, _)| at.elapsed() < *keep);
        if notes.len() >= 200 {
            notes.clear();
        }
    }
    notes.insert(key, (Instant::now(), time, value.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn old_answers_come_first_and_new_ones_follow() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let ask = |answer: Result<u64, StatusCode>, fresh: Duration| {
            move || async move {
                ASKED.fetch_add(1, Relaxed);
                tokio::time::sleep(Duration::from_millis(30)).await;
                answer.map(|n| (json!(n), Span::of(fresh)))
            }
        };
        let key = "test/order";
        // Both wait for the same question.
        let (a, b) = tokio::join!(
            tell(key, false, ask(Ok(1), Duration::ZERO)),
            tell(key, false, ask(Ok(1), Duration::ZERO))
        );
        assert_eq!((a.unwrap().value, b.unwrap().value), (json!(1), json!(1)));
        let before = ASKED.load(Relaxed);
        // It is past its time already. It still comes at once, and the next one brings the new one.
        let first = tell(key, false, ask(Ok(2), HOUR)).await.unwrap();
        assert_eq!((first.value, first.old), (json!(1), true));
        tokio::task::yield_now().await;
        let next = tell(key, true, ask(Ok(3), HOUR)).await.unwrap();
        assert_eq!((next.value, next.old), (json!(2), false));
        assert_eq!(ASKED.load(Relaxed), before + 1);
        // Nobody answers. The old one stays, and isn't doubted again right away.
        doubt(key).await;
        let down = tell(key, true, ask(Err(StatusCode::BAD_GATEWAY), HOUR)).await;
        assert_eq!(down.unwrap().value, json!(2));
        let calm = tell(key, false, ask(Ok(9), HOUR)).await.unwrap();
        assert_eq!((calm.value, calm.old), (json!(2), false));
        // Nothing kept and nobody there is an error.
        let none = tell("test/none", false, ask(Err(StatusCode::BAD_GATEWAY), HOUR)).await;
        assert_eq!(none.err(), Some(StatusCode::BAD_GATEWAY));
    }
    #[tokio::test]
    async fn nothing_is_shown_for_longer_than_allowed() {
        put("test/gone", &json!(1), Span::within(HOUR, Duration::ZERO));
        assert!(find("test/gone").await.is_none());
        put("test/there", &json!(null), Span::within(HOUR, DAY));
        assert_eq!(fresh("test/there").await, Some(Value::Null));
    }
}
