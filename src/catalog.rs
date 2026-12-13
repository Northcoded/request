use axum::{Extension, Json, extract::Query, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::{Duration, Instant}};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    last: Arc<Mutex<Option<Instant>>>,
    audio_last: Arc<Mutex<Option<Instant>>>,
}
impl Client {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Request/0.1 (https://github.com/nickmackenzie1/request)")
                .build()?,
            audio_last: Arc::new(Mutex::new(None)),
            last: Arc::new(Mutex::new(None)),
        })
    }
}
#[derive(Deserialize)]
pub struct Search { q: String }
#[derive(Deserialize)]
struct Response { docs: Vec<Book> }
#[derive(Deserialize, Serialize)]
pub struct Book {
    key: String,
    title: String,
    #[serde(default)]
    author_name: Vec<String>,
    first_publish_year: Option<i32>,
    cover_i: Option<i64>,
}
pub async fn search(Extension(client): Extension<Client>, Query(query): Query<Search>) -> Result<Json<Vec<Book>>, (StatusCode, &'static str)> {
    let q = query.q.trim();
    if q.chars().count() < 2 || q.chars().count() > 120 {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    {
        let mut last = client.last.lock().await;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return Err((StatusCode::TOO_MANY_REQUESTS, "Please wait before searching again"));
        }
        *last = Some(Instant::now());
    }
    let failure = |_| (StatusCode::BAD_GATEWAY, "Open Library is temporarily unavailable");
    let response = client.http.get("https://openlibrary.org/search.json")
        .query(&[("q", q), ("limit", "24"), ("fields", "key,title,author_name,first_publish_year,cover_i")])
        .send().await.map_err(failure)?
        .error_for_status().map_err(failure)?;
    let result: Response = response.json().await.map_err(failure)?;
    Ok(Json(result.docs.into_iter().take(24).collect()))
}

#[derive(Deserialize, Serialize)]
pub struct AudioBook {
    id: String,
    title: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    totaltime: String,
    #[serde(default)]
    authors: Vec<AudioAuthor>,
}
#[derive(Deserialize, Serialize)]
struct AudioAuthor {
    #[serde(default)]
    first_name: String,
    #[serde(default)]
    last_name: String,
}
pub async fn public_domain(Extension(client): Extension<Client>, Query(query): Query<Search>) -> Result<Json<Vec<AudioBook>>, (StatusCode, &'static str)> {
    let q = query.q.trim();
    if !(2..=120).contains(&q.chars().count()) {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    {
        let mut last = client.audio_last.lock().await;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return Err((StatusCode::TOO_MANY_REQUESTS, "Please wait before searching again"));
        }
        *last = Some(Instant::now());
    }
    let failure = |_| (StatusCode::BAD_GATEWAY, "LibriVox is temporarily unavailable");
    let response = client.http.get("https://librivox.org/api/feed/audiobooks/")
        .query(&[("title", q), ("format", "json"), ("limit", "24")])
        .send().await.map_err(failure)?.error_for_status().map_err(failure)?;
    let result: serde_json::Value = response.json().await.map_err(failure)?;
    let books = match result.get("books") {
        Some(value) => serde_json::from_value::<Vec<AudioBook>>(value.clone()).map_err(|_| (StatusCode::BAD_GATEWAY, "Unexpected LibriVox response"))?,
        None if result.get("error").and_then(|v| v.as_str()).is_some_and(|v| v.to_lowercase().contains("no results")) => Vec::new(),
        None => return Err((StatusCode::BAD_GATEWAY, "Unexpected LibriVox response")),
    };
    Ok(Json(books.into_iter().take(24).collect()))
}

#[derive(Serialize)]
pub struct BookDetail { description: Option<String> }

fn description(value: &serde_json::Value) -> Option<String> {
    let field = value.get("description")?;
    let text = field.as_str().or_else(|| field.get("value").and_then(|v| v.as_str()))?;
    let text: String = text.trim().chars().take(6000).collect();
    if text.is_empty() { None } else { Some(text) }
}

pub async fn detail(Extension(client): Extension<Client>, axum::extract::Path(id): axum::extract::Path<String>) -> Result<Json<BookDetail>, (StatusCode, &'static str)> {
    if !id.strip_prefix("OL").and_then(|s| s.strip_suffix('W')).is_some_and(|s| !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_digit())) {
        return Err((StatusCode::BAD_REQUEST, "Invalid book identifier"));
    }
    {
        let mut last = client.last.lock().await;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return Err((StatusCode::TOO_MANY_REQUESTS, "Please wait a moment and retry"));
        }
        *last = Some(Instant::now());
    }
    let failure = |_| (StatusCode::BAD_GATEWAY, "Book description temporarily unavailable");
    let response = client.http.get(format!("https://openlibrary.org/works/{id}.json")).send().await.map_err(failure)?.error_for_status().map_err(failure)?;
    let value: serde_json::Value = response.json().await.map_err(failure)?;
    Ok(Json(BookDetail { description: description(&value) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_description_variants() {
        assert_eq!(description(&serde_json::json!({"description":" A story "})).as_deref(), Some("A story"));
        assert_eq!(description(&serde_json::json!({"description":{"value":"Another story"}})).as_deref(), Some("Another story"));
        assert_eq!(description(&serde_json::json!({})), None);
    }
}
