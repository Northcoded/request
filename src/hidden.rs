use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

#[derive(Serialize, Deserialize, sqlx::FromRow)]
pub struct Title {
    key: String,
    title: String,
}
#[derive(Deserialize)]
pub struct Change {
    item: Title,
    hidden: bool,
}

pub async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Title>>, StatusCode> {
    sqlx::query_as("SELECT key,title FROM hidden_titles ORDER BY hidden_at DESC,rowid DESC")
        .fetch_all(&db)
        .await
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
pub async fn change(
    State(db): State<SqlitePool>,
    Json(change): Json<Change>,
) -> Result<StatusCode, StatusCode> {
    let Title { key, title } = change.item;
    if !matches!(key.split_once(':'),Some(("movie"|"tv"|"book",id)) if !id.trim().is_empty())
        || key.len() > 1600
        || title.trim().is_empty()
        || title.len() > 1600
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let query = if change.hidden {
        sqlx::query("INSERT INTO hidden_titles(key,title) VALUES (?,?) ON CONFLICT(key) DO NOTHING")
            .bind(key)
            .bind(title)
    } else {
        sqlx::query("DELETE FROM hidden_titles WHERE key=?").bind(key)
    };
    query
        .execute(&db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn hide_and_restore_independently() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query(include_str!("../migrations/0031_hidden.sql"))
            .execute(&db)
            .await
            .unwrap();
        let update = |key: &str, hidden| {
            change(
                State(db.clone()),
                Json(Change {
                    item: Title {
                        key: key.into(),
                        title: "Dune".into(),
                    },
                    hidden,
                }),
            )
        };
        for key in ["movie:1", "tv:1", "book:dune:herbert", "movie:1"] {
            assert_eq!(update(key, true).await, Ok(StatusCode::NO_CONTENT));
        }
        assert_eq!(update("other:1", true).await, Err(StatusCode::BAD_REQUEST));
        assert_eq!(list(State(db.clone())).await.unwrap().0.len(), 3);
        assert_eq!(update("tv:1", false).await, Ok(StatusCode::NO_CONTENT));
        let Json(rows) = list(State(db)).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.key != "tv:1"));
    }
}
