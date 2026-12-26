//! A household can follow a show while it airs. Discovery has its own clock so an episode
//! without a good release never holds back the next one or a later season.
use super::*;
use crate::push::{self, To};
use axum::http::HeaderMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Subscribe {
    tmdb: i64,
    quality: Option<String>,
}

pub(crate) async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(input): Json<Subscribe>,
) -> Result<Json<Value>, Refusal> {
    if !shows::enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if input.tmdb <= 0 {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let quality = quality::read(input.quality.as_deref())?.map(Quality::label);
    let info = crate::titles::facts("tv", input.tmdb as u64).await?;
    let card = &info["card"];
    let name = card["title"].as_str().ok_or(UPSTREAM)?;
    let first = info["subscribe_from"].as_i64().ok_or_else(|| {
        refuse(
            StatusCode::CONFLICT,
            "There are no upcoming seasons to follow. Choose a season instead.",
        )
    })?;
    let _lock = turn().await?;
    let waiting: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM finales WHERE tmdb=? AND season>=?)")
            .bind(input.tmdb)
            .bind(first)
            .fetch_one(&db)
            .await
            .map_err(|_| DB)?;
    if waiting {
        return Err(refuse(
            StatusCode::CONFLICT,
            "Stop waiting for the finale first to get episodes as they air.",
        ));
    }
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO show_subscriptions(tmdb,first_season,season,name,poster,backdrop,device,quality)
         SELECT ?1,?2,?2,?3,?4,?5,?6,?7 WHERE (SELECT count(*) FROM show_subscriptions)<100
           OR EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?1)
         ON CONFLICT(tmdb) DO UPDATE SET device=coalesce(excluded.device,device),
         quality=coalesce(excluded.quality,quality) RETURNING id")
        .bind(input.tmdb).bind(first).bind(name).bind(card["poster"].as_str())
        .bind(card["backdrop"].as_str()).bind(push::device(&headers)).bind(quality)
        .fetch_optional(&db).await.map_err(|_|DB)?;
    let id = id.ok_or_else(|| {
        refuse(
            StatusCode::CONFLICT,
            "You're following 100 shows. Unsubscribe from one first.",
        )
    })?;
    Ok(Json(
        json!({"id":id,"message":"Subscribed. Request will get missing episodes as they air and follow future seasons."}),
    ))
}

pub(super) async fn cancel(db: &SqlitePool, id: i64) -> Result<Json<Value>, Refusal> {
    let _lock = turn().await?;
    let result = sqlx::query("DELETE FROM show_subscriptions WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND.into());
    }
    Ok(Json(
        json!({"message":"Unsubscribed. Episodes already requested or in Jellyfin stay."}),
    ))
}

#[derive(sqlx::FromRow)]
struct Subscription {
    id: i64,
    tmdb: i64,
    season: u32,
    first_season: u32,
    name: String,
    poster: Option<String>,
    backdrop: Option<String>,
    quality: Option<String>,
    next_on: Option<String>,
    ended: bool,
    pending: i64,
}
pub(super) async fn list(db: &SqlitePool) -> Result<Vec<Value>, StatusCode> {
    let rows = sqlx::query_as::<_,Subscription>(
        "SELECT s.*,(SELECT count(*) FROM subscription_episodes e WHERE e.subscription=s.id AND e.next_at IS NOT NULL) AS pending
         FROM show_subscriptions s ORDER BY s.name").fetch_all(db).await.map_err(|_|DB)?;
    Ok(rows.into_iter().map(|s|json!({
        "kind":"subscription","id":s.id,"tmdb":s.tmdb.to_string(),"season":s.season,
        "first_season":s.first_season,"title":s.name,"poster":s.poster,"backdrop":s.backdrop,
        "quality":s.quality,"last":s.next_on,"pending":s.pending,"link":null,
        "state":if s.ended {"ended"} else {"subscribed"}
    })).collect())
}

/// Reserve a check before asking TMDB, including when offline. No indexer is contacted here.
async fn discover(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let due: Option<(i64,i64,u32)> = sqlx::query_as(
        "UPDATE show_subscriptions SET next_at=unixepoch()+3600 WHERE id=(
           SELECT id FROM show_subscriptions WHERE next_at<=unixepoch() AND ended=0 ORDER BY next_at,id LIMIT 1)
         RETURNING id,tmdb,season").fetch_optional(db).await?;
    let Some((id, tmdb, season)) = due else {
        return Ok(());
    };
    let Ok(schedule) = crate::titles::schedule(tmdb, season).await else {
        return Ok(());
    };
    let mut tx = db.begin().await?;
    let updated = sqlx::query(
        "UPDATE show_subscriptions SET season=?,next_on=?,ended=?,next_at=unixepoch()+?
         WHERE id=? AND season=?",
    )
    .bind(schedule.following.unwrap_or(season))
    .bind(schedule.next_on)
    .bind(schedule.ended)
    .bind(if schedule.following.is_some() {
        0
    } else {
        7200
    })
    .bind(id)
    .bind(season)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 1 {
        for episode in schedule.aired {
            sqlx::query(
                "INSERT INTO subscription_episodes(subscription,season,episode)
                         VALUES(?,?,?) ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(season)
            .bind(episode)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await
}

#[derive(sqlx::FromRow)]
struct Due {
    subscription: i64,
    tmdb: i64,
    season: u32,
    episode: u32,
    attempts: i64,
    name: String,
    device: Option<String>,
    quality: Option<String>,
}
/// A non-null time means an episode is still wanted. Null means it was already in Jellyfin,
/// was handed over to ordinary download tracking, or needs an explicit retry in Downloads.
async fn acquire(db: &SqlitePool) -> Result<bool, sqlx::Error> {
    let Some(due) = sqlx::query_as::<_, Due>(
        "SELECT e.*,s.tmdb,s.name,s.device,s.quality FROM subscription_episodes e
         JOIN show_subscriptions s ON s.id=e.subscription WHERE e.next_at<=unixepoch()
         ORDER BY e.next_at,e.season,e.episode LIMIT 1",
    )
    .fetch_optional(db)
    .await?
    else {
        return Ok(false);
    };
    let show = shows::Show {
        tmdb: due.tmdb,
        season: due.season,
        episode: Some(due.episode),
        quality: due.quality,
        subscription: Some(due.subscription),
        ..Default::default()
    };
    let key = show.key();
    let body = show.body();
    let existing: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM titles WHERE (subject=?1 OR subject=?2) AND state='available')
         OR EXISTS(SELECT 1 FROM follows WHERE subject=?1 OR subject=?2)",
    )
    .bind(&key)
    .bind(format!("tv:{}:{}", due.tmdb, due.season))
    .fetch_one(db)
    .await?;
    let mut searched = !existing;
    let mut count_attempt = false;
    let mut delay: Option<i64> = None;
    if !existing {
        let device = due.device.as_deref();
        let answer = shows::request(State(db.clone()), Json(show)).await;
        match &answer {
            Ok(Json(v)) if v["existing"] == true => searched = false,
            Ok(Json(v)) if v["state"] == "available" => {
                let message = follow::media_ready(db, &key, &body, &due.name, device, v).await;
                push::post(db, To::Asker(device), message);
            }
            Ok(_) => {
                follow::hand(db, "tv", &key, &body, &due.name, device).await;
                asks::settle(db, &key, &answer).await;
            }
            Err(r) if follow::passing(r) || r.status == UPSTREAM => delay = Some(1800),
            Err(r) if r.later && due.attempts < 36 => {
                count_attempt = true;
                delay = Some(if due.attempts < 8 { 6 * 3600 } else { 86400 });
            }
            Err(r) if r.status == StatusCode::GONE => (),
            Err(_) => {
                asks::begin(db, &key, "tv", &body, &due.name, true).await;
                asks::settle(db, &key, &answer).await;
            }
        }
    }
    sqlx::query(
        "UPDATE subscription_episodes SET next_at=unixepoch()+?,attempts=attempts+?
                 WHERE subscription=? AND season=? AND episode=?",
    )
    .bind(delay)
    .bind(count_attempt)
    .bind(due.subscription)
    .bind(due.season)
    .bind(due.episode)
    .execute(db)
    .await?;
    Ok(searched)
}

pub(crate) async fn run(db: SqlitePool) {
    let mut next_search = std::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if !shows::enabled() {
            continue;
        }
        if discover(&db).await.is_err() {
            eprintln!("Could not check TV subscription schedules");
        }
        if std::time::Instant::now() >= next_search {
            match acquire(&db).await {
                Ok(false) => (),
                Ok(true) => next_search = std::time::Instant::now() + Duration::from_secs(60),
                Err(_) => eprintln!("Could not update TV subscription progress"),
            }
        }
    }
}
