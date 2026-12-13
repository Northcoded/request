use axum::{Extension, Json, extract::Query, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::{Duration, Instant}};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    last: Arc<Mutex<Option<Instant>>>,
}
impl Client {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Request/0.1 (https://github.com/nickmackenzie1/request)")
                .build()?,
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
