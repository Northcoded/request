//! "Tell me when the season's done." Waits for the last episode, then requests the whole season.
use super::*;
use crate::push::{self, To};
use axum::http::HeaderMap;

/// Looking for a finished season costs one search on every indexer, so twice a day is plenty.
const AGAIN: i64 = 12 * 3600;
/// After the finale, how long to keep looking for a full season.
const PATIENCE: i64 = 30 * 86400;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wait {
    pub(super) tmdb: i64,
    pub(super) season: u32,
    #[serde(default)]
    pub(super) quality: Option<String>,
}

pub(crate) async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(wait): Json<Wait>,
) -> Result<Json<Value>, Refusal> {
    if !shows::enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if wait.tmdb <= 0 || !(1..=100).contains(&wait.season) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let quality = quality::read(wait.quality.as_deref())?.map(Quality::label);
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM finales")
        .fetch_one(&db)
        .await
        .map_err(|_| DB)?;
    if waiting >= 100 {
        return Err(refuse(
            StatusCode::CONFLICT,
            "That's 100 seasons already. Let one go first.",
        ));
    }
    let card = crate::titles::card("tv", wait.tmdb as u64).await;
    let Some(name) = card["title"].as_str() else {
        return Err(refuse(
            UPSTREAM,
            "TMDB can't be reached right now. Try again shortly.",
        ));
    };
    let _lock = turn().await?;
    shows::allow_pack(&db, wait.tmdb, wait.season).await?;
    sqlx::query(
        "INSERT INTO finales(tmdb,season,name,poster,backdrop,device,quality) VALUES(?,?,?,?,?,?,?)
         ON CONFLICT(tmdb,season) DO UPDATE SET device=coalesce(excluded.device,device),
         quality=excluded.quality",
    )
    .bind(wait.tmdb)
    .bind(wait.season)
    .bind(name)
    .bind(card["poster"].as_str())
    .bind(card["backdrop"].as_str())
    .bind(push::device(&headers))
    .bind(quality)
    .execute(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(json!({"message":format!(
        "Got it. Once the last episode of season {} is out, Request gets the whole season.", wait.season)})))
}

pub(super) async fn list(db: &SqlitePool) -> Result<Vec<Value>, StatusCode> {
    type Row = (
        i64,
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
        bool,
        bool,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id,tmdb,season,name,poster,backdrop,ended_at IS NOT NULL,batch AND (last_on IS NULL OR ended_at IS NOT NULL),last_on FROM finales ORDER BY name,season",
    )
    .fetch_all(db)
    .await
    .map_err(|_| DB)?;
    Ok(rows
        .into_iter()
        .map(|(id, tmdb, season, title, poster, backdrop, ended, batch, last)| {
            json!({"kind":"finale","id":id,"tmdb":tmdb.to_string(),"season":season,"title":title,
                "poster":poster,"backdrop":backdrop,"batch":batch,"state":if ended {"ended"} else {"airing"},"link":null,"last":last})
        })
        .collect())
}
pub(super) async fn cancel(db: &SqlitePool, id: i64) -> Result<Json<Value>, Refusal> {
    let _lock = turn().await?;
    let gone = sqlx::query("DELETE FROM finales WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    if gone.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND.into());
    }
    Ok(Json(
        json!({"message":"Okay, Request won't wait for this one."}),
    ))
}

type Due = (
    i64,
    i64,
    u32,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
);
/// Looks at one season that is due. Called from the same loop that follows requests.
pub(super) async fn check(db: &SqlitePool) {
    if !shows::enabled() {
        return;
    }
    let due: Option<Due> = sqlx::query_as(
        "SELECT id,tmdb,season,name,device,unixepoch()-ended_at,quality FROM finales WHERE next_at<=unixepoch() AND NOT EXISTS(SELECT 1 FROM season_gaps WHERE request=finales.id)
         ORDER BY next_at LIMIT 1",
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    let Some((id, tmdb, season, name, device, ended, quality)) = due else {
        return;
    };
    // Written first, so a crash or a slow search can never turn into a tight loop.
    later(db, id, AGAIN).await;
    crate::titles::forget_season(tmdb, season);
    let wanted = match crate::titles::season(tmdb, season).await {
        Err(crate::titles::AIRING) => {
            let _ = sqlx::query("UPDATE finales SET last_on=? WHERE id=?")
                .bind(crate::titles::last_night(tmdb, season))
                .bind(id)
                .execute(db)
                .await;
            return;
        }
        Err(_) => return later(db, id, 3600).await,
        Ok(wanted) => wanted,
    };
    // For bulk requests, fill holes individually when a pack would duplicate library files.
    let Ok(Some(batch)) = sqlx::query_scalar::<_, bool>("SELECT batch FROM finales WHERE id=?")
        .bind(id)
        .fetch_optional(db)
        .await
    else {
        return;
    };
    if batch {
        let Ok(items) = guide::library(tmdb, season, &name).await else {
            return later(db, id, 1800).await;
        };
        let Ok(owned)=sqlx::query_scalar::<_,u32>("SELECT episode FROM titles WHERE kind='season' AND tmdb=? AND season=? AND episode IS NOT NULL").bind(tmdb).bind(season).fetch_all(db).await else {return};
        if !items.is_empty() || !owned.is_empty() {
            let mut missing = wanted.episodes;
            for ep in items
                .iter()
                .filter_map(guide::numbers)
                .flatten()
                .chain(owned)
            {
                missing.remove(&ep);
            }
            if missing.is_empty() {
                close(db, id).await;
                return;
            }
            let Ok(mut tx) = db.begin().await else { return };
            for n in missing {
                if sqlx::query("INSERT OR IGNORE INTO season_gaps(request,episode) SELECT id,? FROM finales WHERE id=?")
                    .bind(n).bind(id).execute(&mut *tx).await.is_err(){return}
            }
            if tx.commit().await.is_ok() {
                crate::workers::SCHEDULE.notify_one();
            }
            return;
        }
    }
    if ended.is_none() {
        let _ = sqlx::query("UPDATE finales SET ended_at=unixepoch() WHERE id=?")
            .bind(id)
            .execute(db)
            .await;
    }
    let answer = shows::request(
        State(db.clone()),
        Json(shows::Show {
            tmdb,
            season,
            quality: quality.clone(),
            order: Some(id),
            ..Default::default()
        }),
    )
    .await;
    match &answer {
        Ok(Json(v)) => {
            let ready = v["state"] == "available";
            let message = if v["existing"] == true {
                None
            } else if ready {
                Some(follow::season_ready(db, (tmdb, season), &name, device.as_deref(), v).await)
            } else {
                // From here on it is an ordinary request that finishes by itself.
                follow::hand_over(
                    db,
                    (tmdb, season),
                    quality.as_deref(),
                    &name,
                    device.as_deref(),
                )
                .await;
                None
            };
            if close(db, id).await
                && let Some(message) = message
            {
                push::post(db, To::Asker(device.as_deref()), message);
            }
        }
        Err(refusal) if follow::passing(refusal) => later(db, id, 1800).await,
        // Nobody has put the full season together yet, or this copy was no good.
        Err(_) if ended.is_none_or(|age| age < PATIENCE) => (),
        Err(_) => {
            if close(db, id).await {
                let message = follow::season_trouble(
                    tmdb,
                    season,
                    &name,
                    "The season ended a month ago, but no full copy has turned up. Request stopped looking.",
                )
                .await;
                push::post(db, To::Asker(device.as_deref()), message);
            }
        }
    }
}
async fn later(db: &SqlitePool, id: i64, seconds: i64) {
    let _ = sqlx::query("UPDATE finales SET next_at=unixepoch()+? WHERE id=?")
        .bind(seconds)
        .bind(id)
        .execute(db)
        .await;
}
async fn close(db: &SqlitePool, id: i64) -> bool {
    sqlx::query("DELETE FROM finales WHERE id=?")
        .bind(id)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1)
}
