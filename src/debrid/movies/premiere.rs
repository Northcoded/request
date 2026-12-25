//! "Get it when it's out." Waits until a movie can be watched at home, then looks for a good copy
//! every day and requests the first one.
//!
//! Before that day, whatever carries the title is a recording from a cinema or a fake, so Request
//! doesn't even look.
use super::*;
use crate::push::{self, To};
use axum::http::HeaderMap;
use std::sync::atomic::{AtomicI64, Ordering};

const DAY: i64 = 86_400;
/// Every look costs one search on every indexer, so two of them never follow right after each other.
const GAP: i64 = 600;
/// The first copies often follow within hours, so the first days get three looks each.
const FRESH: i64 = 3 * DAY;
/// How long to look every day, and how long to look at all.
const KEEN: i64 = 30 * DAY;
const PATIENCE: i64 = 150 * DAY;
/// Long enough after midnight for a new release to be there.
const MORNING: i64 = 7 * 3600;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wait {
    title: String,
    year: i64,
    tmdb: i64,
    #[serde(default)]
    quality: Option<String>,
}
impl Wait {
    fn subject(&self) -> String {
        format!("movie:{}:{}", stream::movie_key(&self.title), self.year)
    }
}

pub(crate) async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(wait): Json<Wait>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if wait.tmdb <= 0 || !(1900..=2100).contains(&wait.year) || !valid_text(&wait.title, 160) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let quality = quality::read(wait.quality.as_deref())?.map(Quality::label);
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM premieres")
        .fetch_one(&db)
        .await
        .map_err(|_| DB)?;
    if waiting >= 100 {
        return Err(refuse(
            StatusCode::CONFLICT,
            "That's 100 movies already. Let one go first.",
        ));
    }
    let Some(home) = crate::titles::home(wait.tmdb as u64).await else {
        return Err(refuse(
            UPSTREAM,
            "TMDB can't be reached right now. Try again shortly.",
        ));
    };
    let card = crate::titles::card("movie", wait.tmdb as u64).await;
    // Someone just looked and found nothing, so the next look is tomorrow's.
    let subject = wait.subject();
    let looked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM asks WHERE subject=? AND state='failed' AND updated_at>unixepoch()-7200)",
    )
    .bind(&subject)
    .fetch_one(&db)
    .await
    .map_err(|_| DB)?;
    sqlx::query(
        "INSERT INTO premieres(tmdb,title,year,poster,backdrop,device,quality,home_on,looked,next_at)
         VALUES(?,?,?,?,?,?,?,?,?9,CASE WHEN ?9 THEN unixepoch()+?10 ELSE 0 END)
         ON CONFLICT(tmdb) DO UPDATE SET device=coalesce(excluded.device,device),
         quality=excluded.quality,home_on=excluded.home_on",
    )
    .bind(wait.tmdb)
    .bind(&wait.title)
    .bind(wait.year)
    .bind(card["poster"].as_str())
    .bind(card["backdrop"].as_str())
    .bind(push::device(&headers))
    .bind(quality)
    .bind(home.on.as_deref())
    .bind(looked)
    .bind(DAY)
    .execute(&db)
    .await
    .map_err(|_| DB)?;
    asks::forget(&db, &subject).await;
    let message = match &home.on {
        Some(day) if !home.out => format!(
            "Got it. It's out at home on {}, and Request looks for it from then on.",
            crate::titles::spoken(day)
        ),
        _ if home.out => "Got it. Request looks every day until there's a good copy.".into(),
        _ => "Got it. Request looks for it as soon as it's out at home.".into(),
    };
    Ok(Json(json!({"message":message})))
}

pub(super) async fn list(db: &SqlitePool) -> Result<Vec<Value>, StatusCode> {
    type Row = (
        i64,
        i64,
        String,
        i64,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
        i64,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id,tmdb,title,year,poster,backdrop,quality,
         CASE WHEN home_on>date('now') THEN home_on END,looked>0,created_at FROM premieres ORDER BY title",
    )
    .fetch_all(db)
    .await
    .map_err(|_| DB)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, tmdb, title, year, poster, backdrop, quality, day, looking, at)| {
                json!({"kind":"premiere","id":id,"tmdb":tmdb.to_string(),"title":title,"year":year,
                "poster":poster,"backdrop":backdrop,"quality":quality,"state":"waiting","link":null,
                "last":day,"looking":looking,"at":at})
            },
        )
        .collect())
}
pub(super) async fn cancel(db: &SqlitePool, id: i64) -> Result<Json<Value>, Refusal> {
    if !close(db, id).await {
        return Err(StatusCode::NOT_FOUND.into());
    }
    Ok(Json(
        json!({"message":"Okay, Request won't wait for this one."}),
    ))
}

type Due = (
    i64,
    i64,
    String,
    i64,
    Option<String>,
    Option<String>,
    i64,
    i64,
);
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
/// Looks at one movie that is due. Called from the same loop that follows requests.
pub(super) async fn check(db: &SqlitePool) {
    static AFTER: AtomicI64 = AtomicI64::new(0);
    let due: Option<Due> = sqlx::query_as(
        "SELECT id,tmdb,title,year,device,quality,looked,unixepoch()-created_at FROM premieres
         WHERE next_at<=unixepoch() ORDER BY next_at LIMIT 1",
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    let Some((id, tmdb, title, year, device, quality, looked, age)) = due else {
        return;
    };
    // Written first, so a crash or a slow search can never turn into a tight loop.
    later(db, id, DAY).await;
    // Request or someone else may have put it in Jellyfin in the meantime.
    let there: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM titles WHERE kind='movie' AND tmdb=?)")
            .bind(tmdb)
            .fetch_one(db)
            .await
            .unwrap_or(false);
    if there {
        close(db, id).await;
        return;
    }
    if looked > 0 || age > 3600 {
        crate::titles::forget(&format!("movie/{tmdb}"));
    }
    let Some(home) = crate::titles::home(tmdb as u64).await else {
        return later(db, id, 3600).await;
    };
    let _ = sqlx::query("UPDATE premieres SET home_on=? WHERE id=?")
        .bind(home.on.as_deref())
        .bind(id)
        .execute(db)
        .await;
    if !home.ripe {
        // Dates change, so read them again now and then.
        let wait = home
            .days
            .map_or(3 * DAY, |n| n * DAY - now() % DAY + MORNING);
        return later(db, id, wait.clamp(3600, 3 * DAY)).await;
    }
    if AFTER.load(Ordering::Relaxed) > now() {
        return later(db, id, GAP).await;
    }
    AFTER.store(now() + if looked > 0 { GAP } else { 0 }, Ordering::Relaxed);
    let _ = sqlx::query("UPDATE premieres SET looked=looked+1 WHERE id=?")
        .bind(id)
        .execute(db)
        .await;
    let movie = Movie {
        title: title.clone(),
        year,
        tmdb: Some(tmdb as u64),
        poll: false,
        next: false,
        quality,
        switch: false,
        instant: false,
    };
    let body = follow::movie_body(&movie);
    let key = format!("movie:{}:{year}", stream::movie_key(&title));
    let answer = super::request(State(db.clone()), Json(movie)).await;
    let message = match &answer {
        Ok(Json(v)) if v["state"] == "available" => {
            follow::movie_ready(db, &key, &body, &title, device.as_deref(), v).await
        }
        Ok(_) => {
            // From here on it is an ordinary request that finishes by itself.
            if close(db, id).await {
                follow::hand(db, "movie", &key, &body, &title, device.as_deref()).await;
            }
            return;
        }
        Err(refusal) if follow::passing(refusal) => return later(db, id, 1800).await,
        Err(_) => {
            // An old movie someone asked for today gets as long as a new one.
            let since = home.days.map_or(age, |n| (-n * DAY).min(age));
            if since < PATIENCE {
                let new = home.days.is_some_and(|n| -n * DAY < FRESH);
                let wait = match since {
                    _ if new => DAY / 3,
                    s if s < KEEN => DAY,
                    _ => 3 * DAY,
                };
                return later(db, id, wait).await;
            }
            let why = "No good copy has turned up in months, so Request stopped looking.";
            follow::movie_trouble(&key, &body, &title, why).await
        }
    };
    if close(db, id).await {
        push::post(db, To::Asker(device.as_deref()), message);
    }
}
async fn later(db: &SqlitePool, id: i64, seconds: i64) {
    let _ = sqlx::query("UPDATE premieres SET next_at=unixepoch()+? WHERE id=?")
        .bind(seconds)
        .bind(id)
        .execute(db)
        .await;
}
async fn close(db: &SqlitePool, id: i64) -> bool {
    sqlx::query("DELETE FROM premieres WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1)
}
