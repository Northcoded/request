//! A viewer is a preference set within a household. All routes use Request's existing session.
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;

const BAD: StatusCode = StatusCode::BAD_REQUEST;
const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

#[derive(Deserialize)]
pub struct Name {
    name: String,
}
pub async fn create(
    State(db): State<SqlitePool>,
    Json(input): Json<Name>,
) -> Result<Json<i64>, StatusCode> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(BAD);
    }
    sqlx::query_scalar("INSERT OR IGNORE INTO viewers(name) SELECT ? WHERE (SELECT count(*) FROM viewers)<24 RETURNING id")
        .bind(name).fetch_optional(&db).await.map_err(|_|DB)?.map(Json).ok_or(StatusCode::CONFLICT)
}
pub async fn read(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, StatusCode> {
    let viewers: Vec<(i64, String)> = sqlx::query_as("SELECT id,name FROM viewers ORDER BY id")
        .fetch_all(&db)
        .await
        .map_err(|_| DB)?;
    if !viewers.iter().any(|v| v.0 == id) {
        return Err(StatusCode::NOT_FOUND);
    }
    let rows:Vec<(String,String,String,String,i64)>=sqlx::query_as("SELECT key,action,value,card,updated FROM opinions WHERE viewer=? ORDER BY updated DESC,rowid DESC")
        .bind(id).fetch_all(&db).await.map_err(|_|DB)?;
    let mut ratings = vec![];
    let mut taste = json!({});
    let mut reasons = json!({});
    for (key, action, value, text, updated) in rows {
        let mut card: Value = serde_json::from_str(&text).map_err(|_| DB)?;
        match action.as_str() {
            "rating" => {
                card["updated"] = json!(updated);
                card["halves"] = json!(value.parse::<u8>().map_err(|_| DB)?);
                ratings.push(card)
            }
            "taste" => taste[key] = json!(value),
            _ => reasons[key] = json!({"reason":value,"card":card}),
        }
    }
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id,day,card FROM screenings WHERE viewer=? ORDER BY day DESC,id DESC",
    )
    .bind(id)
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let mut diary = vec![];
    for (n, day, text) in rows {
        let card: Value = serde_json::from_str(&text).map_err(|_| DB)?;
        diary.push(json!({"id":n,"day":day,"card":card}));
    }
    Ok(Json(
        json!({"viewers":viewers,"ratings":ratings,"taste":taste,"reasons":reasons,"diary":diary}),
    ))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    kind: String,
    title: String,
    tmdb: Option<String>,
    id: String,
    year: Option<u16>,
    author: Option<String>,
    poster: Option<String>,
    #[serde(default)]
    genre_ids: Vec<u32>,
}
#[derive(Deserialize)]
pub struct Change {
    action: String,
    key: String,
    value: String,
    card: Card,
}
pub async fn write(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
    Json(input): Json<Change>,
) -> Result<StatusCode, StatusCode> {
    let Change {
        action,
        key,
        value,
        card: c,
    } = input;
    if key.len() > 1600
        || c.id.len() > 1600
        || c.title.trim().is_empty()
        || c.title.len() > 1600
        || c.genre_ids.len() > 64
        || c.author.as_ref().is_some_and(|s| s.len() > 800)
    {
        return Err(BAD);
    }
    let kind = c.kind.as_str();
    if kind == "book" {
        if !key.starts_with("book:") || key.len() < 7 || c.id.is_empty() {
            return Err(BAD);
        }
    } else {
        let n = c
            .tmdb
            .as_deref()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|n| (1..=999999999).contains(n))
            .ok_or(BAD)?;
        if !matches!(kind, "movie" | "tv") || key != format!("{kind}:tmdb:{n}") {
            return Err(BAD);
        }
    }
    let poster = c.poster.filter(|s| {
        s.len() < 512
            && !s.contains(['?', '#'])
            && (s.starts_with("https://image.tmdb.org/t/p/")
                || s.starts_with("https://covers.openlibrary.org/")
                || s.strip_prefix("/api/v1/books/cover/")
                    .and_then(|path| path.split_once('/'))
                    .is_some_and(|(kind, n)| {
                        matches!(kind, "id" | "isbn")
                            && !n.is_empty()
                            && n.bytes().all(|c| c.is_ascii_digit() || c == b'X')
                    }))
    });
    let card=json!({"id":c.id,"kind":kind,"tmdb":c.tmdb,"title":c.title,"author":c.author,"poster":poster,"year":c.year,"genreIds":c.genre_ids}).to_string();
    if sqlx::query_scalar::<_, i64>("SELECT id FROM viewers WHERE id=?")
        .bind(id)
        .fetch_optional(&db)
        .await
        .map_err(|_| DB)?
        .is_none()
    {
        return Err(StatusCode::NOT_FOUND);
    }
    match action.as_str() {
        "log" if kind == "movie" => {
            let day = crate::titles::days(&value).ok_or(BAD)?;
            if value.len() != 10
                || value.as_str() < "1888-01-01"
                || value > crate::titles::today()
                || crate::titles::date(day) != value
            {
                return Err(BAD);
            }
            sqlx::query("INSERT INTO screenings(viewer,key,day,card) VALUES(?,?,?,?)")
                .bind(id)
                .bind(key)
                .bind(value)
                .bind(card)
                .execute(&db)
                .await
                .map_err(|_| DB)?;
            return Ok(StatusCode::NO_CONTENT);
        }
        "remove" if kind == "movie" => {
            sqlx::query("DELETE FROM screenings WHERE viewer=? AND key=? AND id=?")
                .bind(id)
                .bind(key)
                .bind(value.parse::<i64>().map_err(|_| BAD)?)
                .execute(&db)
                .await
                .map_err(|_| DB)?;
            return Ok(StatusCode::NO_CONTENT);
        }
        "rating"
            if (kind != "movie" || id != 1)
                && (value.is_empty()
                    || value.parse::<u8>().is_ok_and(|n| (1..=10).contains(&n))) => {}
        "taste" if id != 1 && matches!(value.as_str(), "" | "seen" | "more") => (),
        "reason"
            if matches!(
                value.as_str(),
                "" | "later" | "genre" | "shorter" | "dislike"
            ) => {}
        _ => return Err(BAD),
    }
    if value.is_empty() {
        sqlx::query("DELETE FROM opinions WHERE viewer=? AND key=? AND action=?")
            .bind(id)
            .bind(key)
            .bind(action)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
    } else {
        sqlx::query("INSERT INTO opinions(viewer,key,action,value,card) VALUES(?,?,?,?,?) ON CONFLICT(viewer,key,action) DO UPDATE SET value=excluded.value,card=excluded.card,updated=unixepoch()")
            .bind(id).bind(key).bind(action).bind(value).bind(card).execute(&db).await.map_err(|_|DB)?;
    }
    Ok(StatusCode::NO_CONTENT)
}
