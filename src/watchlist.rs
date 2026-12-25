//! My list: movies and shows the household saved for later, the same on every device.
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MOST: i64 = 1000;

/// Only what a card shows. A link to play it is looked up again each time.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Card {
    id: String,
    kind: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    year: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    imdb: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    overview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    poster: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backdrop: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    genre_ids: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    genres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minutes: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rating: Option<f64>,
}
impl Card {
    /// The same title gets the same key, wherever it was saved from.
    fn key(&self) -> String {
        match &self.tmdb {
            Some(n) => format!("{}:tmdb:{n}", self.kind),
            None => self.id.clone(),
        }
    }
    fn fits(&self) -> bool {
        let number =
            |s: &String| !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit());
        // Pictures come from TMDB or through Request itself, never from an address someone typed.
        let picture = |s: &String| {
            s.len() <= 300
                && (s.starts_with("https://image.tmdb.org/t/p/")
                    || s.starts_with("/api/v1/cinema/art/"))
        };
        matches!(self.kind.as_str(), "movie" | "tv")
            && (1..=120).contains(&self.id.len())
            && (1..=300).contains(&self.title.trim().len())
            && self.tmdb.as_ref().is_none_or(number)
            && self.imdb.as_ref().is_none_or(|s| s.len() <= 12)
            && self.overview.as_ref().is_none_or(|s| s.len() <= 6000)
            && self.poster.as_ref().is_none_or(picture)
            && self.backdrop.as_ref().is_none_or(picture)
            && self.genre_ids.len() <= 30
            && self.genres.len() <= 30
            && self.genres.iter().all(|g| g.len() <= 60)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    title: Card,
    save: bool,
}

/// What was saved last comes first.
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Card>>, StatusCode> {
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT card FROM watchlist ORDER BY saved_at DESC,rowid DESC")
            .fetch_all(&db)
            .await
            .map_err(|_| DB)?;
    Ok(Json(
        rows.iter()
            .filter_map(|raw| serde_json::from_str(raw).ok())
            .collect(),
    ))
}
pub(crate) async fn change(
    State(db): State<SqlitePool>,
    Json(input): Json<Change>,
) -> Result<StatusCode, StatusCode> {
    if !input.title.fits() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = input.title.key();
    if !input.save {
        // It may have been saved before TMDB's number for it was known.
        sqlx::query("DELETE FROM watchlist WHERE key IN (?,?)")
            .bind(&key)
            .bind(&input.title.id)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
        return Ok(StatusCode::NO_CONTENT);
    }
    let card = serde_json::to_string(&input.title).map_err(|_| StatusCode::BAD_REQUEST)?;
    let saved = sqlx::query(
        "INSERT INTO watchlist(key,card) SELECT ?1,?2 WHERE (SELECT count(*) FROM watchlist)<?3
         ON CONFLICT(key) DO UPDATE SET card=excluded.card",
    )
    .bind(&key)
    .bind(card)
    .bind(MOST)
    .execute(&db)
    .await
    .map_err(|_| DB)?;
    if saved.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(v: serde_json::Value) -> Card {
        serde_json::from_value(v).unwrap()
    }
    #[test]
    fn keeps_only_what_a_card_shows() {
        let c = card(
            serde_json::json!({"id":"tmdb:movie:578","kind":"movie","title":"Jaws","year":1975,"tmdb":"578",
            "genreIds":[27],"poster":"https://image.tmdb.org/t/p/w500/a.jpg","link":"http://secret/"}),
        );
        assert!(c.fits());
        assert_eq!(c.key(), "movie:tmdb:578");
        let raw = serde_json::to_string(&c).unwrap();
        assert!(raw.contains("genreIds") && !raw.contains("secret"));
    }
    #[test]
    fn refuses_what_is_not_a_title() {
        for bad in [
            serde_json::json!({"id":"x","kind":"book","title":"A"}),
            serde_json::json!({"id":"x","kind":"movie","title":" "}),
            serde_json::json!({"id":"x","kind":"movie","title":"A","tmdb":"1;drop"}),
            serde_json::json!({"id":"x","kind":"movie","title":"A","poster":"https://evil.example/x.jpg"}),
            serde_json::json!({"id":"x","kind":"tv","title":"A","backdrop":"javascript:alert(1)"}),
        ] {
            assert!(!card(bad.clone()).fits(), "{bad}");
        }
    }
}
