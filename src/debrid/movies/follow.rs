//! Finishes a request on the server when nobody is watching the page, then tells their phone.
use super::*;
use crate::push::{self, To};
use axum::http::HeaderMap;

/// The page asks at least every ten seconds. Past this, nobody is looking.
const AWAY: i64 = 20;

type Answer = Result<Json<Value>, Refusal>;
struct Subject {
    kind: &'static str,
    key: String,
    /// What to ask again later.
    body: Value,
    name: String,
}

pub(crate) async fn movie(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(movie): Json<Movie>,
) -> Answer {
    let subject = Subject {
        kind: "movie",
        key: format!("movie:{}:{}", stream::movie_key(&movie.title), movie.year),
        body: json!({"title":movie.title,"year":movie.year,"tmdb":movie.tmdb,"poll":true}),
        name: movie.title.clone(),
    };
    asks::begin(
        &db,
        &subject.key,
        subject.kind,
        &subject.body,
        &subject.name,
    )
    .await;
    let answer = super::request(State(db.clone()), Json(movie)).await;
    note(&db, subject, push::device(&headers), &answer).await;
    answer
}
pub(crate) async fn show(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(show): Json<shows::Show>,
) -> Answer {
    let (tmdb, season) = show.which();
    let subject = Subject {
        kind: "tv",
        key: format!("tv:{tmdb}:{season}"),
        body: json!({"tmdb":tmdb,"season":season,"poll":true}),
        name: format!("Season {season}"),
    };
    asks::begin(
        &db,
        &subject.key,
        subject.kind,
        &subject.body,
        &subject.name,
    )
    .await;
    let answer = shows::request(State(db.clone()), Json(show)).await;
    note(&db, subject, push::device(&headers), &answer).await;
    answer
}

/// The outcome says nothing about the copy, only that this was a bad moment to ask.
pub(super) fn passing(refusal: &Refusal) -> bool {
    matches!(refusal.status.as_u16(), 423 | 429 | 503 | 504)
}

/// Keeps track of what the page is waiting for.
async fn note(db: &SqlitePool, subject: Subject, device: Option<String>, answer: &Answer) {
    let waiting = match answer {
        Ok(Json(v)) => v["state"] != "available",
        Err(refusal) => {
            if passing(refusal) {
                let followed =
                    sqlx::query("UPDATE follows SET page_at=unixepoch() WHERE subject=?")
                        .bind(&subject.key)
                        .execute(db)
                        .await
                        .is_ok_and(|r| r.rows_affected() == 1);
                // Nothing would try again by itself, so say so.
                if !followed {
                    asks::settle(db, &subject.key, answer).await;
                }
                return;
            }
            false
        }
    };
    asks::settle(db, &subject.key, answer).await;
    if waiting {
        let _ = sqlx::query(
            "INSERT INTO follows(kind,subject,body,name,device,page_at) VALUES(?,?,?,?,?,unixepoch())
             ON CONFLICT(subject) DO UPDATE SET page_at=unixepoch(),misses=0,
             device=coalesce(excluded.device,device)",
        )
        .bind(subject.kind)
        .bind(&subject.key)
        .bind(subject.body.to_string())
        .bind(&subject.name)
        .bind(device)
        .execute(db)
        .await;
        return;
    }
    let done = sqlx::query("DELETE FROM follows WHERE subject=?")
        .bind(&subject.key)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1);
    // This person is looking at it. Others in the house may still want to know.
    if done && let Ok(Json(v)) = answer {
        let message = ready_message(&subject.key, &subject.body, &subject.name, v).await;
        push::post(db, To::Others(device.as_deref()), message);
    }
}

fn season_body(tmdb: i64, season: u32) -> (String, Value) {
    (
        format!("tv:{tmdb}:{season}"),
        json!({"tmdb":tmdb,"season":season,"poll":true}),
    )
}
/// Follows a season that Request asked for by itself. Nobody has the page open.
pub(super) async fn hand_over(
    db: &SqlitePool,
    tmdb: i64,
    season: u32,
    name: &str,
    device: Option<&str>,
) {
    let (key, body) = season_body(tmdb, season);
    asks::begin(db, &key, "tv", &body, name).await;
    let _ = sqlx::query(
        "INSERT INTO follows(kind,subject,body,name,device,page_at) VALUES('tv',?,?,?,?,0)
         ON CONFLICT(subject) DO UPDATE SET device=coalesce(excluded.device,device)",
    )
    .bind(key)
    .bind(body.to_string())
    .bind(name)
    .bind(device)
    .execute(db)
    .await;
}
pub(super) async fn season_ready(tmdb: i64, season: u32, name: &str, answer: &Value) -> Value {
    let (key, body) = season_body(tmdb, season);
    ready_message(&key, &body, name, answer).await
}
pub(super) async fn season_trouble(tmdb: i64, season: u32, name: &str, why: &str) -> Value {
    let (key, body) = season_body(tmdb, season);
    trouble(&key, &body, name, why).await
}
fn address(body: &Value) -> String {
    let id = body["tmdb"].as_u64();
    match (id, body["season"].as_u64()) {
        (Some(id), Some(season)) => format!("/?open=tv/{id}&season={season}"),
        (Some(id), None) => format!("/?open=movie/{id}"),
        _ => "/".into(),
    }
}
/// The title with its artwork. A push still goes out without them.
async fn dress(key: &str, body: &Value, name: &str) -> (Value, String, Option<i64>) {
    let season = body["season"].as_u64();
    let card = match body["tmdb"].as_u64() {
        Some(id) => crate::titles::card(if season.is_some() { "tv" } else { "movie" }, id).await,
        None => Value::Null,
    };
    let title = card["title"].as_str().unwrap_or(name).to_owned();
    let name = match season {
        Some(n) if card["title"].is_string() => format!("{title}, season {n}"),
        _ => title,
    };
    let year = card["year"].as_i64().or(body["year"].as_i64());
    let message =
        json!({"tag":key,"url":address(body),"icon":card["poster"],"image":card["backdrop"]});
    (message, name, year)
}
async fn ready_message(key: &str, body: &Value, name: &str, answer: &Value) -> Value {
    let (mut message, name, year) = dress(key, body, name).await;
    let quality = answer["choice"]["quality"]
        .as_str()
        .filter(|q| q.ends_with('p'));
    let facts: Vec<String> = [
        answer["total"].as_u64().map(|n| format!("{n} episodes")),
        year.filter(|_| body["season"].is_null())
            .map(|y| y.to_string()),
        quality.map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect();
    let line = if body["season"].is_null() {
        "Lights down, popcorn up."
    } else {
        "Your next binge is waiting."
    };
    message["title"] = json!(format!("{name} is ready"));
    message["body"] = json!(if facts.is_empty() {
        line.to_owned()
    } else {
        format!("{}\n{line}", facts.join(" · "))
    });
    message["play"] = answer["link"].clone();
    message
}

type Follow = (
    i64,
    String,
    String,
    String,
    String,
    Option<String>,
    i64,
    i64,
);
/// Runs for as long as Request does.
pub(crate) async fn run(db: SqlitePool) {
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        books(&db).await;
        if !super::enabled() {
            continue;
        }
        finale::check(&db).await;
        watched::check(&db).await;
        // Often at first, then once a minute for a long Usenet download.
        let due: Vec<Follow> = sqlx::query_as(
            "SELECT id,kind,subject,body,name,device,misses,unixepoch()-created_at FROM follows
             WHERE page_at<unixepoch()-?1
             AND checked_at<=unixepoch()-CASE WHEN created_at>unixepoch()-600 THEN 10 ELSE 60 END
             ORDER BY checked_at LIMIT 10",
        )
        .bind(AWAY)
        .fetch_all(&db)
        .await
        .unwrap_or_default();
        for follow in due {
            check(&db, follow).await;
        }
    }
}
async fn check(db: &SqlitePool, follow: Follow) {
    let (id, kind, key, raw, name, device, misses, age) = follow;
    let _ = sqlx::query("UPDATE follows SET checked_at=unixepoch() WHERE id=?")
        .bind(id)
        .execute(db)
        .await;
    let body: Value = serde_json::from_str(&raw).unwrap_or_default();
    asks::begin(db, &key, &kind, &body, &name).await;
    let state = State(db.clone());
    let answer = if kind == "tv" {
        match serde_json::from_value(body.clone()) {
            Ok(show) => shows::request(state, Json(show)).await,
            Err(_) => Err(StatusCode::BAD_REQUEST.into()),
        }
    } else {
        match serde_json::from_value(body.clone()) {
            Ok(movie) => super::request(state, Json(movie)).await,
            Err(_) => Err(StatusCode::BAD_REQUEST.into()),
        }
    };
    let message = match &answer {
        Ok(Json(v)) if v["state"] == "available" => {
            asks::forget(db, &key).await;
            ready_message(&key, &body, &name, v).await
        }
        _ if age > 12 * 3600 => {
            asks::stop(db, &key, "It still wasn't ready after twelve hours.", true).await;
            trouble(&key, &body, &name, "It still isn't ready. Take a look?").await
        }
        Ok(_) => return asks::settle(db, &key, &answer).await,
        Err(refusal) if passing(refusal) => return,
        // Jellyfin may be restarting, so give it a few chances.
        Err(_) if misses < 4 => {
            let _ = sqlx::query("UPDATE follows SET misses=misses+1 WHERE id=?")
                .bind(id)
                .execute(db)
                .await;
            return;
        }
        Err(refusal) => {
            let why = refusal
                .message
                .as_deref()
                .unwrap_or("Something got in the way.");
            trouble(&key, &body, &name, why).await
        }
    };
    if age <= 12 * 3600 {
        asks::settle(db, &key, &answer).await;
    }
    // Someone may have come back to the page in the meantime. Then it shows there instead.
    let ours = sqlx::query("DELETE FROM follows WHERE id=? AND page_at<unixepoch()-?")
        .bind(id)
        .bind(AWAY)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1);
    if ours {
        push::post(db, To::Asker(device.as_deref()), message);
    }
}
async fn trouble(key: &str, body: &Value, name: &str, why: &str) -> Value {
    let (mut message, name, _) = dress(key, body, name).await;
    message["title"] = json!(format!("{name} needs a hand"));
    message["body"] = json!(why);
    message["image"] = Value::Null;
    message
}

/// Audiobooks report their own progress. Everyone hears about those, as nobody is recorded as asking.
async fn books(db: &SqlitePool) {
    let rows: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT e.id,e.state,j.id,r.title FROM acquisition_events e
         JOIN acquisition_jobs j ON j.id=e.job_id JOIN media_requests r ON r.id=j.request_id
         WHERE e.id>(SELECT last_event FROM push_state) AND e.state IN ('completed','failed')
         AND e.created_at<unixepoch()-8 AND j.state=e.state
         AND NOT EXISTS(SELECT 1 FROM acquisition_jobs n WHERE n.fallback_from=j.id)
         ORDER BY e.id LIMIT 20",
    )
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (event, state, job, title) in rows {
        let moved = sqlx::query("UPDATE push_state SET last_event=? WHERE last_event<?")
            .bind(event)
            .bind(event)
            .execute(db)
            .await
            .is_ok_and(|r| r.rows_affected() == 1);
        if !moved {
            continue;
        }
        let done = state == "completed";
        let message = json!({
            "title": if done { format!("{title} is ready") } else { format!("{title} needs a hand") },
            "body": if done { "Audiobook\nHeadphones on." } else { "The download didn't finish. Tap to see why." },
            "tag": format!("book:{job}"),
            "url": "/?view=downloads",
        });
        push::post(db, To::Everyone, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn words_without_artwork() {
        let v = json!({"choice":{"quality":"1080p"},"link":"http://x/"});
        let m = ready_message("k", &json!({"year":1995}), "Casino", &v).await;
        assert_eq!(m["title"], "Casino is ready");
        assert_eq!(m["body"], "1995 · 1080p\nLights down, popcorn up.");
        assert_eq!((&m["url"], &m["play"]), (&json!("/"), &json!("http://x/")));
        assert_eq!(
            address(&json!({"tmdb":7,"season":2})),
            "/?open=tv/7&season=2"
        );
    }
}
