//! What Request put in Jellyfin, and one button to clear it out after watching.
use super::*;
use crate::stream::seasons;

type MovieRow = (i64, String, String, i64, String, Option<String>, i64);
type SeasonRow = (i64, String, i64, i64, String, Option<String>, i64);

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    if !enabled() {
        return Ok(Json(vec![]));
    }
    let link = |id: Option<String>| {
        id.and_then(|id| ready(&id, true).ok())
            .map(|Json(v)| v["link"].clone())
    };
    let movies: Vec<MovieRow> = sqlx::query_as(
        "SELECT id,title,title_key,release_year,state,jellyfin_item_id,created_at FROM stream_movies
         WHERE state NOT IN ('removed','failed') ORDER BY id DESC LIMIT 500",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let shows: Vec<SeasonRow> = sqlx::query_as(
        "SELECT id,title,tmdb,season,state,jellyfin_item_id,created_at FROM stream_seasons
         WHERE state NOT IN ('removed','failed') ORDER BY id DESC LIMIT 500",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let finales = finale::list(&db).await?;
    let offered = watched::offered(&db).await?;
    let offer = |kind: &str, id: i64| offered.contains(&(kind.to_owned(), id));
    let art = |item: &Option<String>| {
        item.as_ref()
            .map(|id| format!("/api/v1/cinema/art/{id}/Primary"))
    };
    Ok(Json(
        movies
            .into_iter()
            .map(|(id, title, key, year, state, item, at)| {
                json!({"kind":"movie","id":id,"title":title,"key":key,"year":year,"state":state,
                    "watched":offer("movie", id),"art":art(&item),"link":link(item),"at":at})
            })
            .chain(shows.into_iter().map(|(id, title, tmdb, season, state, item, at)| {
                json!({"kind":"season","id":id,"title":title,"tmdb":tmdb.to_string(),"season":season,
                    "state":state,"watched":offer("season", id),"art":art(&item),"link":link(item),"at":at})
            }))
            .chain(finales)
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
    let table = match kind.as_str() {
        "movie" => "stream_movies",
        "season" => "stream_seasons",
        _ => return Err(StatusCode::NOT_FOUND.into()),
    };
    // A request in progress could be publishing from the same transfer.
    let _lock = turn().await?;
    let transfer: i64 = sqlx::query_scalar(&format!("SELECT transfer_id FROM {table} WHERE id=?"))
        .bind(id)
        .fetch_optional(&db)
        .await
        .map_err(|_| DB)?
        .ok_or(StatusCode::NOT_FOUND)?;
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
    let subject = if kind == "movie" {
        "SELECT 'movie:'||title_key||':'||release_year FROM stream_movies WHERE id=?"
    } else {
        "SELECT 'tv:'||tmdb||':'||season FROM stream_seasons WHERE id=?"
    };
    if let Ok(Some(key)) = sqlx::query_scalar::<_, String>(subject)
        .bind(id)
        .fetch_optional(&db)
        .await
    {
        asks::forget(&db, &key).await;
    }
    let shared: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM stream_movies WHERE transfer_id=?1 AND state NOT IN ('removed','failed')
         UNION ALL SELECT 1 FROM stream_seasons WHERE transfer_id=?1 AND state NOT IN ('removed','failed'))",
    )
    .bind(transfer)
    .fetch_one(&db)
    .await
    .map_err(|_| DB)?;
    let message = if shared {
        "Removed from Jellyfin. TorBox keeps the files, because another season uses them."
    } else {
        match crate::debrid::delete(State(db.clone()), Path(transfer)).await {
            Ok(_) => "Removed from Jellyfin and TorBox.",
            Err(StatusCode::FORBIDDEN) => {
                "Removed from Jellyfin. It was already in your TorBox library, so it stays there."
            }
            Err(StatusCode::NOT_FOUND) => {
                forget(&db, transfer).await?;
                "Removed from Jellyfin. TorBox no longer had it."
            }
            Err(_) => "Removed from Jellyfin. TorBox didn't confirm, so it may still be there.",
        }
    };
    Ok(Json(json!({"message":message})))
}
