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
        body: movie_body(&movie),
        name: movie.title.clone(),
    };
    asks::begin(
        &db,
        &subject.key,
        subject.kind,
        &subject.body,
        &subject.name,
        !movie.poll,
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
    let season = show.season;
    let subject = Subject {
        kind: "tv",
        key: show.key(),
        body: show.body(),
        name: format!("Season {season}"),
    };
    asks::begin(
        &db,
        &subject.key,
        subject.kind,
        &subject.body,
        &subject.name,
        !show.poll,
    )
    .await;
    let answer = shows::request(State(db.clone()), Json(show)).await;
    note(&db, subject, push::device(&headers), &answer).await;
    answer
}

pub(super) fn movie_body(movie: &Movie) -> Value {
    json!({"title":movie.title,"year":movie.year,"tmdb":movie.tmdb,
        "quality":movie.quality,"switch":movie.switch})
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
        .bind(following(&subject.body).to_string())
        .bind(&subject.name)
        .bind(device)
        .execute(db)
        .await;
        return;
    }
    let done: Option<Option<String>> =
        sqlx::query_scalar("DELETE FROM follows WHERE subject=? RETURNING back")
            .bind(&subject.key)
            .fetch_optional(db)
            .await
            .ok()
            .flatten();
    if answer.is_ok() {
        credit(db, &subject.key, device.as_deref()).await;
    }
    // This person is looking at it. Others in the house may still want to know.
    if let (Some(back), Ok(Json(v))) = (done, answer)
        && back.as_deref() != Some("nobody")
    {
        let mut message = ready_message(&subject.key, &subject.body, &subject.name, v).await;
        if back.is_some() {
            message = lost::back(message);
        }
        push::post(db, To::Others(device.as_deref()), message);
    }
}

/// What to ask when nobody is looking: how it is going, and nothing new.
fn following(body: &Value) -> Value {
    let mut body = body.clone();
    body["poll"] = json!(true);
    body["next"] = json!(false);
    body["switch"] = json!(false);
    body
}
/// Remembers who asked for a title, so they hear when something happens to it later.
async fn credit(db: &SqlitePool, key: &str, device: Option<&str>) {
    let Some(device) = device else {
        return;
    };
    for (table, subject) in [
        ("stream_movies", "'movie:'||title_key||':'||release_year"),
        ("stream_seasons", "subject"),
    ] {
        let _ = sqlx::query(&format!(
            "UPDATE {table} SET device=? WHERE device IS NULL AND {subject}=?
             AND state NOT IN ('removed','failed')"
        ))
        .bind(device)
        .bind(key)
        .execute(db)
        .await;
    }
}
/// Follows the search for another copy of a lost title until it is there.
pub(super) async fn take_over(db: &SqlitePool, title: &Title, hears: &str) {
    let _ = sqlx::query(
        "INSERT INTO follows(kind,subject,body,name,device,page_at,back) VALUES(?,?,?,?,?,0,?)
         ON CONFLICT(subject) DO UPDATE SET body=excluded.body",
    )
    .bind(title.media())
    .bind(&title.subject)
    .bind(following(&title.body()).to_string())
    .bind(&title.name)
    .bind(&title.device)
    .bind(hears)
    .execute(db)
    .await;
}
pub(super) async fn title_ready(title: &Title, answer: &Value) -> Value {
    ready_message(&title.subject, &title.body(), &title.name, answer).await
}
pub(super) async fn title_trouble(title: &Title, why: &str) -> Value {
    trouble(&title.subject, &title.body(), &title.name, why).await
}

fn season_body(tmdb: i64, season: u32, quality: Option<&str>) -> (String, Value) {
    (
        format!("tv:{tmdb}:{season}"),
        json!({"tmdb":tmdb,"season":season,"quality":quality}),
    )
}
/// Follows a season that Request asked for by itself. Nobody has the page open.
pub(super) async fn hand_over(
    db: &SqlitePool,
    (tmdb, season): (i64, u32),
    quality: Option<&str>,
    name: &str,
    device: Option<&str>,
) {
    let (key, body) = season_body(tmdb, season, quality);
    hand(db, "tv", &key, &body, name, device).await;
}
pub(super) async fn hand(
    db: &SqlitePool,
    kind: &str,
    key: &str,
    body: &Value,
    name: &str,
    device: Option<&str>,
) {
    asks::begin(db, key, kind, body, name, true).await;
    let _ = sqlx::query(
        "INSERT INTO follows(kind,subject,body,name,device,page_at) VALUES(?,?,?,?,?,0)
         ON CONFLICT(subject) DO UPDATE SET device=coalesce(excluded.device,device)",
    )
    .bind(kind)
    .bind(key)
    .bind(following(body).to_string())
    .bind(name)
    .bind(device)
    .execute(db)
    .await;
}
pub(super) async fn season_ready(
    db: &SqlitePool,
    (tmdb, season): (i64, u32),
    name: &str,
    device: Option<&str>,
    answer: &Value,
) -> Value {
    let (key, body) = season_body(tmdb, season, None);
    credit(db, &key, device).await;
    ready_message(&key, &body, name, answer).await
}
pub(super) async fn media_ready(
    db: &SqlitePool,
    key: &str,
    body: &Value,
    name: &str,
    device: Option<&str>,
    answer: &Value,
) -> Value {
    credit(db, key, device).await;
    ready_message(key, body, name, answer).await
}
pub(super) async fn movie_trouble(key: &str, body: &Value, name: &str, why: &str) -> Value {
    trouble(key, body, name, why).await
}
pub(super) async fn season_trouble(tmdb: i64, season: u32, name: &str, why: &str) -> Value {
    let (key, body) = season_body(tmdb, season, None);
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
pub(super) async fn dress(key: &str, body: &Value, name: &str) -> (Value, String, Option<i64>) {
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
    let name = match body["episode"].as_u64() {
        Some(n) => format!("{name}, episode {n}"),
        None => name,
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
        answer["total"]
            .as_u64()
            .filter(|_| body["episode"].is_null())
            .map(|n| format!("{n} episodes")),
        year.filter(|_| body["season"].is_null())
            .map(|y| y.to_string()),
        quality.map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect();
    let line = if body["season"].is_null() {
        "Lights down, popcorn up."
    } else if body["episode"].is_number() {
        "A new episode is in Jellyfin."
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
    Option<String>,
);
/// Restore requests interrupted between accepting the job and handing it to
/// the poller. Never replay a new search, quality switch or cancellation.
pub(crate) async fn recover(db: &SqlitePool) -> Result<(), sqlx::Error> {
    if !super::enabled() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE follows SET page_at=0,checked_at=0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO follows(kind,subject,body,name,page_at,checked_at,created_at)
        SELECT a.kind,a.subject,json_set(a.body,'$.poll',json('true'),'$.next',json('false'),'$.switch',json('false')),a.title,0,0,a.created_at
        FROM asks a WHERE a.state='working' AND json_valid(a.body)
        AND (a.kind='movie' OR ?)
        AND NOT EXISTS(SELECT 1 FROM lost l WHERE l.subject=a.subject)
        AND (EXISTS(SELECT 1 FROM titles t WHERE t.subject=a.subject)
         OR EXISTS(SELECT 1 FROM movie_choices c WHERE c.state='used' AND
           (CASE WHEN c.release_year=0 THEN c.title_key ELSE 'movie:'||c.title_key||':'||c.release_year END)=a.subject))")
        .bind(shows::enabled()).execute(&mut *tx).await?;
    tx.commit().await
}
/// One batch, followed by a five-second pause.
pub(crate) async fn pass(db: &SqlitePool) -> u64 {
    books(db).await;
    if !super::enabled() {
        return 5;
    }
    // The three checks touch shared title state. Keep their order while
    // unrelated download verification proceeds independently.
    let maintenance = async {
        finale::check(db).await;
        premiere::check(db).await;
        watched::check(db).await;
    };
    tokio::join!(maintenance, check_due(db));
    5
}
async fn check_due(db: &SqlitePool) {
    let due: Vec<Follow> = sqlx::query_as(
        "SELECT id,kind,subject,body,name,device,misses,unixepoch()-created_at,back FROM follows
             WHERE page_at<unixepoch()-?1
             AND checked_at<=unixepoch()-CASE WHEN created_at>unixepoch()-600 THEN 10 ELSE 60 END
             ORDER BY checked_at LIMIT 10",
    )
    .bind(AWAY)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    // Let other jobs finish even if one panics. Propagate the failure to the
    // supervisor after draining the batch, so it can apply backoff.
    let mut group = tokio::task::JoinSet::new();
    let mut failed = false;
    for follow in due {
        if group.len() >= 3 {
            failed |= matches!(group.join_next().await, Some(Err(_)));
        }
        let pool = db.clone();
        group.spawn(async move { check(&pool, follow).await });
    }
    while let Some(result) = group.join_next().await {
        failed |= result.is_err();
    }
    assert!(!failed, "background request check panicked");
}
async fn check(db: &SqlitePool, follow: Follow) {
    let (id, kind, key, raw, name, device, misses, age, back) = follow;
    if !sqlx::query(
        "UPDATE follows SET checked_at=unixepoch() WHERE id=? AND page_at<unixepoch()-?",
    )
    .bind(id)
    .bind(AWAY)
    .execute(db)
    .await
    .is_ok_and(|r| r.rows_affected() == 1)
    {
        return;
    }
    let body: Value = serde_json::from_str(&raw).unwrap_or_default();
    asks::begin(db, &key, &kind, &body, &name, false).await;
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
    // A download that is getting somewhere may take its time. So may someone's evening. A bad moment
    // says nothing about either.
    let hours = match &answer {
        Ok(Json(v)) if v["choice"]["wait"] != true && v["phase"] != "watching" => 12,
        _ => 48,
    };
    let late = age > hours * 3600;
    let message = match &answer {
        Ok(Json(v)) if v["state"] == "available" => {
            asks::forget(db, &key).await;
            credit(db, &key, device.as_deref()).await;
            ready_message(&key, &body, &name, v).await
        }
        _ if late => {
            abandon(db, &key).await;
            let why = format!("still wasn't ready after {hours} hours.");
            lost::gave_up(db, &key, &format!("Another copy {why}")).await;
            asks::stop(db, &key, &format!("It {why}"), true).await;
            trouble(&key, &body, &name, "It still isn't ready. Take a look?").await
        }
        Ok(_) => return asks::settle(db, &key, &answer).await,
        Err(refusal) if passing(refusal) => return,
        // Jellyfin may be restarting, so give it a few chances.
        Err(refusal) if misses < 4 && !refusal.over => {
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
            lost::gave_up(db, &key, why).await;
            trouble(&key, &body, &name, why).await
        }
    };
    if !late {
        asks::settle(db, &key, &answer).await;
    }
    // Someone may have come back to the page in the meantime. Then it shows there instead.
    let ours = sqlx::query("DELETE FROM follows WHERE id=? AND page_at<unixepoch()-?")
        .bind(id)
        .bind(AWAY)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1);
    if !ours {
        return;
    }
    // A title that is back tells whoever wanted it. Nobody needs to hear about the rest.
    match (back.as_deref(), &answer) {
        (None, _) => push::post(db, To::Asker(device.as_deref()), message),
        (Some("nobody"), Ok(Json(v))) if v["state"] == "available" => (),
        (Some(hears), _) => {
            let to = if hears == "all" {
                To::Everyone
            } else {
                To::Asker(device.as_deref())
            };
            push::post(db, to, lost::gone(lost::back(message)));
        }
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
