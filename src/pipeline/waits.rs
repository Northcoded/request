//! Audiobooks people want before anyone has them. Request looks on the day they come out, and from
//! then on less and less often, until it finds one or gives up.
use super::*;
use crate::{
    discovery,
    push::{self, To},
    titles::{days, spoken, today},
};
use axum::{
    Json,
    extract::{Path as RoutePath, State},
    http::{HeaderMap, StatusCode},
};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: i64 = 86_400;
/// Every look asks each source once, so two of them never follow right after each other.
const GAP: Duration = Duration::from_secs(600);
/// Three looks a day at first, once a day for a month, then every three days.
const FRESH: i64 = 3 * DAY;
const KEEN: i64 = 30 * DAY;
const PATIENCE: i64 = 150 * DAY;
/// Long enough after midnight for a new release to be there.
const MORNING: i64 = 9 * 3600;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    title: String,
    author: String,
    #[serde(default)]
    asin: Option<String>,
    #[serde(default)]
    cover: Option<String>,
    authorized: bool,
}
type Due = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    i64,
    Option<String>,
);

fn name(title: &str, author: &str) -> String {
    format!("{}/{}", soul::words(title), soul::words(author))
}
fn asin(s: &str) -> bool {
    s.len() == 10 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}
/// The day Audible gives for it now.
async fn day_of(asin: &str) -> Option<String> {
    let data = crate::coming::audible(&format!("1.0/catalog/products/{asin}"), &[])
        .await
        .ok()?;
    crate::titles::text(&data["product"]["release_date"], 10).filter(|d| days(d).is_some())
}

pub async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(wait): Json<Wait>,
) -> std::result::Result<(StatusCode, Json<Value>), StatusCode> {
    let clean = |s: &str| s.replace(['/', '\\'], " - ").trim().to_owned();
    let (title, author) = (clean(&wait.title), clean(&wait.author));
    if !wait.authorized || !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    if !safe(&title)
        || !safe(&author)
        || soul::words(&title).is_empty()
        || soul::words(&author).is_empty()
        || wait.asin.as_deref().is_some_and(|a| !asin(a))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let cover = wait
        .cover
        .filter(|c| c.len() < 300 && c.starts_with("https://m.media-amazon.com/"));
    let on = match &wait.asin {
        Some(a) => day_of(a).await,
        None => None,
    };
    let fail = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let many: i64 = sqlx::query_scalar("SELECT count(*) FROM book_waits")
        .fetch_one(&db)
        .await
        .map_err(fail)?;
    if many >= 100 {
        return Err(StatusCode::CONFLICT);
    }
    // Someone who has just looked and found nothing gets the next look tomorrow.
    let first = match on.as_deref().and_then(days) {
        Some(day) => (day * DAY + MORNING - unix()).max(0),
        None => DAY,
    };
    sqlx::query("INSERT INTO book_waits(name,title,author,cover,asin,out_on,device,next_at) VALUES(?,?,?,?,?,?,?,unixepoch()+?) ON CONFLICT(name) DO UPDATE SET device=coalesce(excluded.device,device),asin=coalesce(excluded.asin,asin),out_on=coalesce(excluded.out_on,out_on),cover=coalesce(excluded.cover,cover)")
        .bind(name(&title, &author))
        .bind(&title)
        .bind(&author)
        .bind(cover)
        .bind(&wait.asin)
        .bind(&on)
        .bind(push::device(&headers))
        .bind(first)
        .execute(&db)
        .await
        .map_err(fail)?;
    let message = match on.as_deref().filter(|d| *d > today().as_str()) {
        Some(day) => format!(
            "It’s out on {}. Request looks for it from then on.",
            spoken(day)
        ),
        None => "Request keeps looking until it finds a recording.".into(),
    };
    Ok((StatusCode::CREATED, Json(json!({"message":message}))))
}
pub async fn list(State(db): State<SqlitePool>) -> std::result::Result<Json<Value>, StatusCode> {
    type Shown = (
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    );
    let rows: Vec<Shown> = sqlx::query_as(
        "SELECT id,title,author,cover,asin,CASE WHEN out_on>date('now') THEN out_on END,looked>0 FROM book_waits ORDER BY coalesce(out_on,'9'),title",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, title, author, cover, asin, day, looked)| {
                json!({"id":id,"title":title,"author":author,"cover":cover,"asin":asin,"day":day,"looking":looked})
            })
            .collect(),
    ))
}
pub async fn cancel(State(db): State<SqlitePool>, RoutePath(id): RoutePath<i64>) -> StatusCode {
    if close(&db, id).await {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}
async fn close(db: &SqlitePool, id: i64) -> bool {
    sqlx::query("DELETE FROM book_waits WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1)
}
async fn later(db: &SqlitePool, id: i64, seconds: i64) {
    let _ = sqlx::query("UPDATE book_waits SET next_at=unixepoch()+? WHERE id=?")
        .bind(seconds)
        .bind(id)
        .execute(db)
        .await;
}
fn unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
/// How long until the next look, or nothing when it has been long enough. `since` counts from the
/// day it came out, or from the day someone asked.
fn pause(since: i64) -> Option<i64> {
    match since {
        s if s < FRESH => Some(DAY / 3),
        s if s < KEEN => Some(DAY),
        s if s < PATIENCE => Some(3 * DAY),
        _ => None,
    }
}
/// Looks for one book that is due. Says whether any source was asked.
async fn check(
    db: &SqlitePool,
    engine: &Arc<discovery::Engine>,
    shelf: &collection::Cache,
) -> bool {
    let due: Option<Due> = sqlx::query_as(
        "SELECT id,title,author,asin,out_on,unixepoch()-created_at,device FROM book_waits WHERE next_at<=unixepoch() ORDER BY next_at LIMIT 1",
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    let Some((id, title, author, asin, known, age, device)) = due else {
        return false;
    };
    // Written first, so a crash or a slow search can never turn into a tight loop.
    later(db, id, DAY).await;
    if shelf.has(&title, &author).await {
        close(db, id).await;
        return false;
    }
    let mut on = known;
    if let Some(asin) = &asin
        && let Some(day) = day_of(asin).await
    {
        let _ = sqlx::query("UPDATE book_waits SET out_on=? WHERE id=?")
            .bind(&day)
            .bind(id)
            .execute(db)
            .await;
        on = Some(day);
    }
    let out = on
        .as_deref()
        .and_then(days)
        .map(|d| unix() - (d * DAY + MORNING));
    if let Some(left) = out.filter(|s| *s < 0) {
        // Dates move, so it is read again at least twice a week.
        later(db, id, (-left).clamp(600, 3 * DAY)).await;
        return false;
    }
    let _ = sqlx::query("UPDATE book_waits SET looked=looked+1 WHERE id=?")
        .bind(id)
        .execute(db)
        .await;
    let answer = soul::fetch(
        db.clone(),
        engine.clone(),
        soul::Download::of(&title, &author),
    )
    .await;
    let (word, body) = match answer {
        Ok(_) => ("found", format!("{title} is out, and it’s downloading.")),
        Err(StatusCode::NOT_FOUND) => {
            // A book from years ago gets as long as a new one.
            let since = out.map_or(age, |s| s.min(age));
            if let Some(wait) = pause(since) {
                later(db, id, wait).await;
                return true;
            }
            (
                "gone",
                format!(
                    "No recording of {title} has turned up in months, so Request stopped looking."
                ),
            )
        }
        // Something is down. That says nothing about the book.
        Err(_) => {
            later(db, id, 3600).await;
            return true;
        }
    };
    if close(db, id).await {
        push::post(
            db,
            To::Asker(device.as_deref()),
            json!({"title":title,"body":body,"tag":format!("book-wait-{word}-{id}"),"url":"/downloads"}),
        );
    }
    true
}
pub async fn work(
    db: SqlitePool,
    engine: Arc<discovery::Engine>,
    shelf: collection::Cache,
    mut stop: Stop,
) {
    if !crate::acquisition::enabled() {
        return;
    }
    while !*stop.borrow() {
        let rest = if check(&db, &engine, &shelf).await {
            gap()
        } else {
            Duration::from_secs(20).min(gap())
        };
        tokio::select! {
            _ = tokio::time::sleep(rest) => {}
            _ = stop.changed() => {}
        }
    }
}
/// Tests don't wait ten minutes between two books.
fn gap() -> Duration {
    if std::env::var("REQUEST_PUSH_FIXTURE").as_deref() == Ok("true") {
        Duration::from_millis(500)
    } else {
        GAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn looks_less_and_less_often() {
        assert_eq!(pause(0), Some(DAY / 3));
        assert_eq!(pause(5 * DAY), Some(DAY));
        assert_eq!(pause(60 * DAY), Some(3 * DAY));
        assert_eq!(pause(151 * DAY), None);
        assert_eq!(
            name("The Shining!", "Stephen King"),
            name("the shining", "stephen  king")
        );
    }
}
