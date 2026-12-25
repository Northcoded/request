//! What Request put in Jellyfin, and one button to clear it out after watching.
use super::*;
use crate::stream::seasons;

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    if !enabled() {
        return Ok(Json(vec![]));
    }
    let titles = Title::all(&db).await?;
    let finales = finale::list(&db).await?;
    let premieres = premiere::list(&db).await?;
    let offered = watched::offered(&db).await?;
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
                if let Some(season) = t.season {
                    row["season"] = json!(season);
                } else {
                    row["key"] = json!(t.shelf);
                    row["year"] = json!(t.year);
                }
                row
            })
            .chain(finales)
            .chain(premieres)
            .collect(),
    ))
}

pub(crate) async fn finish(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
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
