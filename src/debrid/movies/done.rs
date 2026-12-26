//! What Request put in Jellyfin, and one button to clear it out after watching.
use super::*;
use crate::stream::seasons;

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    if !enabled() {
        return Ok(Json(vec![]));
    }
    let titles = Title::all(&db).await?;
    let finales = finale::list(&db).await?;
    let subscriptions = subscriptions::list(&db).await?;
    let premieres = premiere::list(&db).await?;
    let offered = watched::offered(&db).await?;
    // Only for what someone just finished, so this stays quick.
    let mut after = HashMap::new();
    for t in titles
        .iter()
        .filter(|t| offered.contains(&(t.kind.clone(), t.id)))
    {
        if let Some(next) = following(&db, t).await {
            after.insert(t.subject.clone(), next);
        }
    }
    Ok(Json(
        titles
            .into_iter()
            .take(1000)
            .map(|t| {
                let watched = offered.contains(&(t.kind.clone(), t.id));
                let art = t
                    .item
                    .as_ref()
                    .map(|id| format!("/api/v1/cinema/art/{id}/Primary"));
                let link = t
                    .item
                    .as_ref()
                    .and_then(|id| ready(id, true).ok())
                    .map(|Json(v)| v["link"].clone());
                let mut row = json!({"kind":t.kind,"id":t.id,"title":t.name,"state":t.state,
                    "tmdb":t.tmdb.map(|n| n.to_string()),"subject":t.subject,"watched":watched,
                    "art":art,"link":link,"at":t.at,"kept":t.kept,"quality":t.quality,
                    "lost":t.lost.then(|| json!({"why":t.why}))});
                if let Some(next) = after.get(&t.subject) {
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
/// None when there is no next season yet, or when it is already here or on its way.
pub(super) async fn following(db: &SqlitePool, title: &Title) -> Option<Next> {
    if title.episode.is_some() {
        return None;
    }
    let (tmdb, season) = (title.tmdb?, title.season? + 1);
    let show = crate::titles::facts("tv", u64::try_from(tmdb).ok()?)
        .await
        .ok()?;
    let found = show["season_list"]
        .as_array()?
        .iter()
        .find(|s| s["season"].as_i64() == Some(season))?;
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM asks WHERE (subject=?1 OR subject LIKE ?1||':%') AND state='working')
         OR EXISTS(SELECT 1 FROM finales WHERE tmdb=?2 AND season=?3)
         OR EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?2 AND first_season<=?3)
         OR EXISTS(SELECT 1 FROM titles WHERE tmdb=?2 AND season=?3)",
    )
    .bind(format!("tv:{tmdb}:{season}"))
    .bind(tmdb)
    .bind(season)
    .fetch_one(db)
    .await
    .ok()?;
    (!taken).then_some(Next {
        tmdb,
        season: u32::try_from(season).ok()?,
        finished: found["finished"] == true,
    })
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
