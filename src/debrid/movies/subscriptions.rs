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
    include_previous: Option<bool>,
    season: Option<i64>,
}

pub(crate) async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(input): Json<Subscribe>,
) -> Result<Json<Value>, Refusal> {
    if !shows::enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if input.tmdb <= 0 || input.season.is_some() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let quality = quality::read(input.quality.as_deref())?.map(Quality::label);
    let info = crate::titles::order_seasons(input.tmdb as u64).await?;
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
    // It reads before it writes, and nobody may save anything in between.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await.map_err(|_| DB)?;
    let new: bool =
        sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?)")
            .bind(input.tmdb)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DB)?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO show_subscriptions(tmdb,first_season,season,name,poster,backdrop,device,quality)
         SELECT ?1,?2,?2,?3,?4,?5,?6,?7 WHERE (SELECT count(*) FROM show_subscriptions)<100
           OR EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?1)
         ON CONFLICT(tmdb) DO UPDATE SET device=coalesce(excluded.device,device),
         quality=coalesce(excluded.quality,quality) RETURNING id")
        .bind(input.tmdb).bind(first).bind(name).bind(card["poster"].as_str())
        .bind(card["backdrop"].as_str()).bind(push::device(&headers)).bind(quality)
        .fetch_optional(&mut *tx).await.map_err(|_|DB)?;
    let id = id.ok_or_else(|| {
        refuse(
            StatusCode::CONFLICT,
            "You're following 100 shows. Unsubscribe from one first.",
        )
    })?;
    let count = if new && input.include_previous.unwrap_or(true) {
        queue(
            &mut tx,
            input.tmdb,
            &info,
            first,
            quality,
            push::device(&headers).as_deref(),
        )
        .await?
    } else {
        0
    };
    tx.commit().await.map_err(|_| DB)?;
    crate::workers::SCHEDULE.notify_one();
    let message = if count > 0 {
        format!("Subscribed. Also checking {count} earlier seasons for missing copies.")
    } else {
        "Subscribed. Request will get missing episodes as they air and follow future seasons."
            .into()
    };
    Ok(Json(json!({"id":id,"message":message,"queued":count})))
}

/// One-shot season requests use the existing durable finale queue. Stagger large series.
async fn queue(
    tx: &mut sqlx::SqliteConnection,
    tmdb: i64,
    info: &Value,
    before: i64,
    quality: Option<&str>,
    device: Option<&str>,
) -> Result<u64, Refusal> {
    let card = &info["card"];
    let name = card["title"].as_str().ok_or(UPSTREAM)?;
    let mut total = 0u64;
    for row in crate::titles::list(&info["season_list"]) {
        let Some(n) = row["season"]
            .as_i64()
            .filter(|n| (1..=100).contains(n) && *n < before)
        else {
            continue;
        };
        let key = format!("tv:{tmdb}:{n}");
        total+=sqlx::query("INSERT OR IGNORE INTO finales(tmdb,season,name,poster,backdrop,device,quality,next_at,batch)
            SELECT ?1,?2,?3,?4,?5,?6,?7,unixepoch()+?8,1
            WHERE NOT EXISTS(SELECT 1 FROM titles WHERE tmdb=?1 AND season=?2 AND kind='season' AND episode IS NULL)
            AND NOT EXISTS(SELECT 1 FROM follows WHERE subject=?9 OR subject LIKE ?9||':%')
            AND NOT EXISTS(SELECT 1 FROM asks WHERE state='working' AND (subject=?9 OR subject LIKE ?9||':%'))
            AND NOT EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?1 AND first_season<=?2)")
            .bind(tmdb).bind(n).bind(name).bind(card["poster"].as_str()).bind(card["backdrop"].as_str()).bind(device).bind(quality)
            .bind(total as i64*60).bind(key).execute(&mut *tx).await.map_err(|_|DB)?.rows_affected();
    }
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM finales")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| DB)?
        > 100
    {
        return Err(refuse(
            StatusCode::CONFLICT,
            "Too many seasons waiting. Choose individual seasons or skip earlier seasons.",
        ));
    }
    Ok(total)
}

pub(crate) async fn all(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(input): Json<Subscribe>,
) -> Result<Json<Value>, Refusal> {
    if !shows::enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if input.tmdb <= 0 || input.season.is_some_and(|s| !(1..=100).contains(&s)) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let quality = quality::read(input.quality.as_deref())?.map(Quality::label);
    let mut info = crate::titles::order_seasons(input.tmdb as u64).await?;
    if let Some(n) = input.season {
        let list = info["season_list"].as_array_mut().ok_or(UPSTREAM)?;
        list.retain(|row| row["season"] == n);
        if list.is_empty() {
            return Err(StatusCode::BAD_REQUEST.into());
        }
    }
    let _lock = turn().await?;
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await.map_err(|_| DB)?;
    let count = queue(
        &mut tx,
        input.tmdb,
        &info,
        101,
        quality,
        push::device(&headers).as_deref(),
    )
    .await?;
    tx.commit().await.map_err(|_| DB)?;
    Ok(Json(
        json!({"queued":count,"message":if count==1 {"Checking one season. Follow it in Downloads.".into()} else if count>0 {format!("Checking {count} seasons. Follow each one in Downloads.")} else {"No additional seasons to queue.".into()}}),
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
    calendar: String,
}
pub(super) async fn list(db: &SqlitePool) -> Result<Vec<Value>, StatusCode> {
    let rows = sqlx::query_as::<_,Subscription>(
        "SELECT s.*,(SELECT count(*) FROM subscription_episodes e WHERE e.subscription=s.id AND e.next_at IS NOT NULL) AS pending
         FROM show_subscriptions s ORDER BY s.name").fetch_all(db).await.map_err(|_|DB)?;
    Ok(rows.into_iter().map(|s|json!({
        "kind":"subscription","id":s.id,"tmdb":s.tmdb.to_string(),"season":s.season,
        "first_season":s.first_season,"title":s.name,"poster":s.poster,"backdrop":s.backdrop,
        "quality":s.quality,"calendar":serde_json::from_str::<Value>(&s.calendar).ok(),"last":s.next_on,"pending":s.pending,"link":null,
        "state":if s.ended {"ended"} else {"subscribed"}
    })).collect())
}

/// Reserve a check before asking TMDB, including when offline. No indexer is contacted here.
async fn discover(db: &SqlitePool) -> Result<bool, sqlx::Error> {
    let due: Option<(i64,i64,u32)> = sqlx::query_as(
        "UPDATE show_subscriptions SET next_at=unixepoch()+3600 WHERE id=(
           SELECT id FROM show_subscriptions WHERE next_at<=unixepoch() AND ended=0 ORDER BY next_at,id LIMIT 1)
         RETURNING id,tmdb,season").fetch_optional(db).await?;
    let Some((id, tmdb, season)) = due else {
        return Ok(false);
    };
    let Ok(schedule) = crate::titles::schedule(tmdb, season).await else {
        return Ok(true);
    };
    let mut tx = db.begin().await?;
    let updated = sqlx::query(
        "UPDATE show_subscriptions SET season=?,next_on=?,calendar=?,ended=?,next_at=unixepoch()+?
         WHERE id=? AND season=?",
    )
    .bind(schedule.following.unwrap_or(season))
    .bind(schedule.next_on)
    .bind(schedule.calendar.to_string())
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
    tx.commit().await.map(|_| true)
}

/// Schedule corrections can arrive after a season rolls over or a series ends.
/// Audit one season per pass. The ledger preserves prior handoffs, cancellations
/// and intentional removals. Only newly discovered aired episodes enter the queue.
async fn reconcile(db: &SqlitePool) -> Result<bool, sqlx::Error> {
    let due: Option<(i64, i64, u32, String)> = sqlx::query_as(
        "UPDATE show_subscriptions SET audit_at=unixepoch()+3600 WHERE id=(
         SELECT id FROM show_subscriptions WHERE audit_at<=unixepoch()
         AND (first_season<season OR ended=1) ORDER BY audit_at,id LIMIT 1)
         RETURNING id,tmdb,coalesce(audit_season,first_season),name",
    )
    .fetch_optional(db)
    .await?;
    let Some((id, tmdb, season, name)) = due else {
        return Ok(false);
    };
    let Ok(schedule) = crate::titles::schedule(tmdb, season).await else {
        return Ok(false);
    };
    let Ok(items) = guide::library(tmdb, season, &name).await else {
        return Ok(false);
    };
    let mut missing = schedule.aired;
    for item in &items {
        let Some(range) = guide::numbers(item) else {
            return Ok(false);
        };
        for episode in range {
            missing.remove(&episode);
        }
    }
    let mut tx = db.begin().await?;
    let updated = sqlx::query(
        "UPDATE show_subscriptions SET
          audit_at=unixepoch()+CASE WHEN ?1+1<season+ended THEN 3600 ELSE 86400 END,
          audit_season=CASE WHEN ?1+1<season+ended THEN ?1+1 ELSE first_season END
         WHERE id=?2 AND tmdb=?3 AND ?1 BETWEEN first_season AND season+ended-1",
    )
    .bind(season)
    .bind(id)
    .bind(tmdb)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Ok(false);
    }
    let added=sqlx::query(
        "INSERT OR IGNORE INTO subscription_episodes(subscription,season,episode)
        SELECT ?1,?2,j.value FROM json_each(?3) j
        WHERE NOT EXISTS(SELECT 1 FROM stream_seasons s JOIN stream_episodes e ON e.season_id=s.id
          WHERE s.tmdb=?4 AND s.season=?2 AND s.state!='failed' AND j.value BETWEEN e.first AND e.last)
        AND NOT EXISTS(SELECT 1 FROM asks WHERE subject='tv:'||?4||':'||?2||':'||j.value)")
        .bind(id).bind(season).bind(json!(missing).to_string()).bind(tmdb).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(added.rows_affected() > 0)
}

#[derive(sqlx::FromRow)]
struct Due {
    subscription: Option<i64>,
    request: Option<i64>,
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
async fn acquire(db: &SqlitePool) -> Result<Option<bool>, sqlx::Error> {
    let Some(due) = sqlx::query_as::<_, Due>(
        "SELECT * FROM (SELECT e.subscription,NULL AS request,e.season,e.episode,e.attempts,s.tmdb,s.name,s.device,s.quality,e.next_at FROM subscription_episodes e
         JOIN show_subscriptions s ON s.id=e.subscription WHERE e.next_at<=unixepoch()
         UNION ALL SELECT NULL,g.request,f.season,g.episode,g.attempts,f.tmdb,f.name,f.device,f.quality,g.next_at
         FROM season_gaps g JOIN finales f ON f.id=g.request WHERE g.next_at<=unixepoch())
         ORDER BY next_at,season,episode LIMIT 1",
    )
    .fetch_optional(db)
    .await?
    else {
        return Ok(None);
    };
    let show = shows::Show {
        tmdb: due.tmdb,
        season: due.season,
        episode: Some(due.episode),
        quality: due.quality,
        subscription: due.subscription,
        gap: due.request,
        ..Default::default()
    };
    let key = show.key();
    let body = show.body();
    let existing: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM stream_seasons s JOIN stream_episodes e ON e.season_id=s.id
            WHERE (s.subject=?1 OR s.subject=?2) AND s.state='available' AND ?3 BETWEEN e.first AND e.last)
         OR EXISTS(SELECT 1 FROM follows WHERE subject=?1 OR subject=?2)",
    )
    .bind(&key)
    .bind(format!("tv:{}:{}", due.tmdb, due.season)).bind(due.episode)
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
    if let Some(id) = due.request {
        let mut tx = db.begin().await?;
        if let Some(seconds) = delay {
            sqlx::query("UPDATE season_gaps SET next_at=unixepoch()+?,attempts=attempts+? WHERE request=? AND episode=?")
            .bind(seconds).bind(count_attempt).bind(id).bind(due.episode).execute(&mut *tx).await?;
        } else {
            sqlx::query("DELETE FROM season_gaps WHERE request=? AND episode=?")
                .bind(id)
                .bind(due.episode)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM finales WHERE id=? AND NOT EXISTS(SELECT 1 FROM season_gaps WHERE request=?)").bind(id).bind(id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        return Ok(Some(searched));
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
    Ok(Some(searched))
}

pub(crate) async fn pass(db: &SqlitePool, next_search: &mut std::time::Instant) -> u64 {
    if !shows::enabled() {
        return 60;
    }
    let mut active = discover(db).await.unwrap_or_else(|_| {
        eprintln!("Could not check TV subscription schedules");
        true
    });
    if !active {
        active = reconcile(db).await.unwrap_or_else(|_| {
            eprintln!("Could not reconcile older TV seasons");
            false
        });
    }
    if std::time::Instant::now() >= *next_search {
        match acquire(db).await {
            Ok(None) => (),
            Ok(Some(false)) => active = true,
            Ok(Some(true)) => {
                *next_search = std::time::Instant::now() + Duration::from_secs(60);
                active = true;
            }
            Err(_) => {
                eprintln!("Could not update TV subscription progress");
                active = true;
            }
        }
    }
    if active { 5 } else { 30 }
}
