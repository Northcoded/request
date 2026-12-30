//! What Request put in Jellyfin, and one button to clear it out after watching.
use super::*;
use crate::stream::seasons;

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    if !enabled() {
        return Ok(Json(vec![]));
    }
    let titles =
        sqlx::query_as::<_, Title>("SELECT * FROM titles ORDER BY at DESC,id DESC LIMIT 1000")
            .fetch_all(&db)
            .await
            .map_err(|_| DB)?;
    let finales = finale::list(&db).await?;
    let subscriptions = subscriptions::list(&db).await?;
    let premieres = premiere::list(&db).await?;
    let offered = watched::offered(&db).await?;
    // Rule out owned and pending seasons in one read before asking for metadata.
    let candidates: Vec<_> = titles
        .iter()
        .filter(|t| offered.contains(&(t.kind.clone(), t.id)))
        .filter_map(candidate)
        .collect();
    let mut after = HashMap::new();
    let mut shows = HashMap::new();
    for (tmdb, season) in available(&db, &candidates).await.unwrap_or_default() {
        if let std::collections::hash_map::Entry::Vacant(entry) = shows.entry(tmdb) {
            entry.insert(crate::titles::facts("tv", tmdb as u64).await.ok());
        }
        if let Some(show) = &shows[&tmdb]
            && let Some(next) = next_in(show, tmdb, season)
        {
            after.insert((tmdb, season), next);
        }
    }
    Ok(Json(
        titles
            .into_iter()
            .map(|t| {
                let watched = offered.contains(&(t.kind.clone(), t.id));
                let art = t
                    .item
                    .as_ref()
                    .map(|id| format!("/api/v1/cinema/art/{id}/Primary"));
                let link = t
                    .item
                    .as_ref()
                    .filter(|_| t.state == "available")
                    .and_then(|id| ready(id, true).ok())
                    .map(|Json(v)| v["link"].clone());
                let mut row = json!({"kind":t.kind,"id":t.id,"title":t.name,"state":t.state,
                    "tmdb":t.tmdb.map(|n| n.to_string()),"subject":t.subject,"watched":watched,
                    "art":art,"link":link,"at":t.at,"kept":t.kept,"quality":t.quality,
                    "lost":t.lost.then(|| json!({"why":t.why}))});
                if watched && let Some(next) = candidate(&t).and_then(|key| after.get(&key)) {
                    row["next"] = json!({"season":next.season,"finished":next.finished});
                }
                if let Some(season) = t.season {
                    row["season"] = json!(season);
                    row["episode"] = json!(t.episode);
                } else {
                    row["key"] = json!(t.shelf);
                    row["year"] = json!(t.year);
                }
                row
            })
            .chain(subscriptions)
            .chain(finales)
            .chain(premieres)
            .collect(),
    ))
}

/// The season after this one.
pub(super) struct Next {
    tmdb: i64,
    pub(super) season: u32,
    /// Every episode is out.
    finished: bool,
}
fn candidate(t: &Title) -> Option<(i64, u32)> {
    if t.episode.is_some() || t.tmdb? <= 0 {
        return None;
    }
    Some((t.tmdb?, u32::try_from(t.season?).ok()?.checked_add(1)?))
}

async fn available(db: &SqlitePool, pairs: &[(i64, u32)]) -> Result<Vec<(i64, u32)>, sqlx::Error> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as(
        "WITH wanted(show_id,n) AS (
            SELECT DISTINCT json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?)
        )
        SELECT show_id,n FROM wanted w
        WHERE NOT EXISTS(SELECT 1 FROM asks WHERE state='working' AND
          (subject='tv:'||w.show_id||':'||w.n OR subject LIKE 'tv:'||w.show_id||':'||w.n||':%'))
        AND NOT EXISTS(SELECT 1 FROM finales WHERE tmdb=w.show_id AND season=w.n)
        AND NOT EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=w.show_id AND first_season<=w.n)
        AND NOT EXISTS(SELECT 1 FROM stream_seasons WHERE tmdb=w.show_id AND season=w.n
          AND state NOT IN ('removed','failed'))",
    )
    .bind(json!(pairs).to_string())
    .fetch_all(db)
    .await
}
fn next_in(show: &Value, tmdb: i64, season: u32) -> Option<Next> {
    let found = show["season_list"]
        .as_array()?
        .iter()
        .find(|s| s["season"].as_u64() == Some(u64::from(season)))?;
    Some(Next {
        tmdb,
        season,
        finished: found["finished"] == true,
    })
}
/// Recheck when acting, even if Home already showed the button.
pub(super) async fn following(db: &SqlitePool, title: &Title) -> Option<Next> {
    let (tmdb, season) = candidate(title)?;
    let show = crate::titles::facts("tv", tmdb as u64).await.ok()?;
    available(db, &[(tmdb, season)]).await.ok()?.first()?;
    next_in(&show, tmdb, season)
}
/// Clears a season out and gets the one after it, or waits for that one's finale.
pub(crate) async fn next(
    State(db): State<SqlitePool>,
    headers: axum::http::HeaderMap,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let title = Title::one(&db, &kind, id).await?;
    let Some(next) = following(&db, &title).await else {
        return Err(refuse(
            StatusCode::CONFLICT,
            "The next season is already here or on its way.",
        ));
    };
    // The same picture as the season they just saw.
    let quality = title
        .quality
        .clone()
        .filter(|q| Quality::parse(q).is_some());
    let _ = finish(State(db.clone()), Path((kind, id))).await?;
    let (this, n) = (next.season - 1, next.season);
    let message = if next.finished {
        let show = shows::Show {
            tmdb: next.tmdb,
            season: n,
            quality,
            ..Default::default()
        };
        // It carries on when the page closes.
        tokio::spawn(async move { follow::show(State(db), headers, Json(show)).await.is_ok() });
        format!("Season {this} is cleared out, and season {n} is on its way.")
    } else {
        let wait = finale::Wait {
            tmdb: next.tmdb,
            season: n,
            quality,
        };
        let _ = finale::add(State(db), headers, Json(wait)).await?;
        format!("Season {this} is cleared out. Season {n} comes once its last episode is out.")
    };
    Ok(Json(json!({"message":message})))
}

pub(crate) async fn finish(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if kind == "subscription" {
        return subscriptions::cancel(&db, id).await;
    }
    if kind == "finale" {
        return finale::cancel(&db, id).await;
    }
    if kind == "premiere" {
        return premiere::cancel(&db, id).await;
    }
    // A request in progress could be publishing from the same transfer.
    let _lock = turn().await?;
    let title = Title::one(&db, &kind, id).await?;
    if on_screen(&db, &kind, title.shown()).await {
        return Err(refuse(
            StatusCode::CONFLICT,
            "Someone is watching it right now. Clear it out when they're done.",
        ));
    }
    // A copy on its way to replace this one isn't wanted any more either.
    call_off(&db, &title.subject, title.media()).await?;
    let removed = if kind == "movie" {
        stream::remove(State(db.clone()), Path(id))
            .await
            .map(|_| ())
    } else {
        seasons::remove(&db, id).await
    };
    if let Err(status) = removed {
        return Err(refuse(
            status,
            "Nothing was removed. Its file in the streams folder isn't the one Request wrote.",
        ));
    }
    watched::forget(&db, &kind, id).await;
    lost::forgotten(&db, &title).await;
    asks::forget(&db, &title.subject).await;
    let message = if title.shares(&db, false).await? {
        keep::cleared(&db, &title).await;
        "Removed from Jellyfin. TorBox keeps the files, because another season uses them."
    } else {
        match crate::debrid::delete(State(db.clone()), Path(title.transfer)).await {
            Ok(_) => "Removed from Jellyfin and TorBox.",
            Err(StatusCode::FORBIDDEN) => {
                keep::cleared(&db, &title).await;
                "Removed from Jellyfin. It was already in your TorBox library, so it stays there."
            }
            Err(StatusCode::NOT_FOUND) => {
                forget(&db, title.transfer).await?;
                "Removed from Jellyfin. TorBox no longer had it."
            }
            Err(_) => "Removed from Jellyfin. TorBox didn't confirm, so it may still be there.",
        }
    };
    Ok(Json(json!({"message":message})))
}

#[tokio::test]
async fn batch_excludes_pending_or_present_seasons() {
    let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::raw_sql(
        "CREATE TABLE asks(subject TEXT,state TEXT);
        CREATE TABLE finales(tmdb INTEGER,season INTEGER);
        CREATE TABLE show_subscriptions(tmdb INTEGER,first_season INTEGER);
        CREATE TABLE stream_seasons(tmdb INTEGER,season INTEGER,state TEXT);
        INSERT INTO asks VALUES('tv:7:2:1','working'),('tv:7:3','working'),('tv:7:4','stopped');
        INSERT INTO finales VALUES(7,5);
        INSERT INTO show_subscriptions VALUES(7,8);
        INSERT INTO stream_seasons VALUES(7,6,'available'),(7,7,'removed');",
    )
    .execute(&db)
    .await
    .unwrap();
    let mut candidates: Vec<_> = (1..=10).map(|season| (7, season)).collect();
    candidates.extend([(7, 4), (8, 2)]);
    let mut found = available(&db, &candidates).await.unwrap();
    found.sort();
    assert_eq!(found, vec![(7, 1), (7, 4), (7, 7), (8, 2)]);
}
