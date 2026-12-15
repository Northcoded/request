use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

// Persist identifiers and display metadata only. Never save URLs or provider credentials.
#[derive(Deserialize, Serialize)]
pub struct Saved {
    key: String,
    title: String,
    author_name: Vec<String>,
    cover_i: Option<i64>,
    first_publish_year: Option<i32>,
    ratings_average: Option<f64>,
    ratings_count: Option<u64>,
    recording: Option<String>,
}

#[derive(Deserialize)]
pub struct Change {
    book: Saved,
    save: bool,
}

pub async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Saved>>, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT book FROM household_bookmarks ORDER BY saved_at DESC, rowid DESC",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    rows.iter()
        .map(|s| serde_json::from_str(s).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR))
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

pub async fn change(
    State(db): State<SqlitePool>,
    Json(input): Json<Change>,
) -> Result<StatusCode, StatusCode> {
    if !crate::acquisition::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let b = input.book;
    if b.key.is_empty()
        || b.key.len() > 600
        || b.title.trim().is_empty()
        || b.title.len() > 1000
        || b.author_name.len() > 100
        || b.author_name.iter().any(|a| a.len() > 500)
        || b.recording.as_ref().is_some_and(|s| s.len() > 500)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if input.save {
        let data=serde_json::to_string(&b).map_err(|_|StatusCode::BAD_REQUEST)?;
        if data.len()>8192 {return Err(StatusCode::BAD_REQUEST);}
        sqlx::query("INSERT INTO household_bookmarks(book_key,book) VALUES (?,?) ON CONFLICT(book_key) DO NOTHING")
            .bind(&b.key).bind(data).execute(&db).await
    } else {
        sqlx::query("DELETE FROM household_bookmarks WHERE book_key=?").bind(&b.key).execute(&db).await
    }.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}
