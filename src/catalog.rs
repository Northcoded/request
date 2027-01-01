use axum::{Extension, Json, extract::Query, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, LazyLock, OnceLock},
    time::{Duration, Instant},
};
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
/// An answer of a sensible size. A broken or hostile server can't fill the memory.
async fn small<T: serde::de::DeserializeOwned>(mut response: reqwest::Response) -> Option<T> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 3_000_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}
#[derive(Deserialize)]
pub struct Search {
    q: String,
    author: Option<String>,
}
#[derive(Deserialize)]
struct Response {
    docs: Vec<Book>,
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Book {
    key: String,
    title: String,
    #[serde(default)]
    author_name: Vec<String>,
    #[serde(default, skip_serializing)]
    subject: Option<Vec<String>>,
    first_publish_year: Option<i32>,
    cover_i: Option<i64>,
    ratings_average: Option<f64>,
    ratings_count: Option<u64>,
}
// Open Library sometimes serves an editorial note in place of the work title.
// Apply the same correction to cached shelves, search results and author pages.
fn clean_books(mut books: Vec<Book>) -> Vec<Book> {
    books.retain_mut(|book| {
        let name = book.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if name
            .to_lowercase()
            .starts_with("no, original english-language")
        {
            if !book
                .author_name
                .iter()
                .any(|a| a.trim().eq_ignore_ascii_case("Morgan Housel"))
            {
                return false;
            }
            book.title = "The Psychology of Money".into();
        } else {
            book.title = name;
        }
        !book.title.is_empty()
    });
    let cards: Vec<_> = books
        .iter()
        .filter(|b| b.key.starts_with("/works/"))
        .take(100)
        .map(|b| {
            serde_json::json!({
                "id":b.key,"kind":"book","title":b.title,"author":b.author_name.join(", "),
                "keywords":b.subject.iter().flatten().take(12).map(|s|serde_json::json!({"name":s.chars().take(80).collect::<String>()})).collect::<Vec<_>>(),
                "year":b.first_publish_year,"rating":b.ratings_average,"votes":b.ratings_count,
                "poster":b.cover_i.filter(|n|*n>0).map(|n|format!("/api/v1/books/cover/id/{n}"))
            })
        })
        .collect();
    crate::local::cards(&cards);
    books
}
pub async fn search(
    Extension(client): Extension<Client>,
    Query(query): Query<Search>,
) -> Result<Json<Vec<Book>>, (StatusCode, &'static str)> {
    let q = query.q.trim();
    if q.chars().count() < 2 || q.chars().count() > 120 {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    {
        let mut last = client.last.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep(Duration::from_secs(1).saturating_sub(t.elapsed())).await;
        }
        *last = Some(Instant::now());
    }
    let failure = |_| {
        (
            StatusCode::BAD_GATEWAY,
            "Open Library is temporarily unavailable",
        )
    };
    let request = client.http.get("https://openlibrary.org/search.json");
    let request = match query.author.as_deref().map(str::trim) {
        Some(author) if (1..=120).contains(&author.chars().count()) => {
            request.query(&[("title", q), ("author", author)])
        }
        Some(_) => return Err((StatusCode::BAD_REQUEST, "Invalid author")),
        None => request.query(&[("q", q)]),
    };
    let response = request
        .query(&[
            ("limit", "24"),
            (
                "fields",
                "key,title,author_name,first_publish_year,cover_i,ratings_average,ratings_count,subject",
            ),
        ])
        .send()
        .await
        .map_err(failure)?
        .error_for_status()
        .map_err(failure)?;
    let result: Response = small(response).await.ok_or((
        StatusCode::BAD_GATEWAY,
        "Open Library is temporarily unavailable",
    ))?;
    Ok(Json(
        clean_books(result.docs).into_iter().take(24).collect(),
    ))
}

#[derive(Serialize)]
pub struct AudioBook {
    id: String,
    title: String,
    language: String,
    totaltime: String,
    authors: Vec<AudioAuthor>,
    description: Option<String>,
    readers: Vec<String>,
    chapters: Vec<String>,
    sections: Option<u64>,
    genres: Vec<String>,
    copyright_year: String,
}
#[derive(Serialize)]
struct AudioAuthor {
    first_name: String,
    last_name: String,
}
fn field(v: &serde_json::Value, key: &str) -> String {
    match &v[key] {
        serde_json::Value::String(s) => s.trim().chars().take(500).collect(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn recording(v: &serde_json::Value) -> Option<AudioBook> {
    let id = field(v, "id");
    let title = field(v, "title");
    if id.is_empty() || id.len() > 16 || !id.bytes().all(|b| b.is_ascii_digit()) || title.is_empty()
    {
        return None;
    }
    let list = |key: &str| v[key].as_array().into_iter().flatten();
    let authors = list("authors")
        .map(|a| AudioAuthor {
            first_name: field(a, "first_name"),
            last_name: field(a, "last_name"),
        })
        .filter(|a| !a.first_name.is_empty() || !a.last_name.is_empty())
        .collect();
    let mut readers = std::collections::BTreeSet::new();
    let mut chapters = Vec::new();
    for section in list("sections") {
        let name = field(section, "title");
        if !name.is_empty() && chapters.len() < 100 {
            chapters.push(name)
        }
        for reader in section["readers"].as_array().into_iter().flatten() {
            let name = field(reader, "display_name");
            if !name.is_empty() && readers.len() < 100 {
                readers.insert(name);
            }
        }
    }
    let description = v["description"]
        .as_str()
        .map(|raw| {
            let fragment = scraper::Html::parse_fragment(raw);
            fragment
                .root_element()
                .text()
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(6000)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty());
    Some(AudioBook {
        id,
        title,
        language: field(v, "language"),
        totaltime: field(v, "totaltime"),
        authors,
        description,
        readers: readers.into_iter().collect(),
        chapters,
        sections: field(v, "num_sections")
            .parse()
            .ok()
            .or_else(|| v["sections"].as_array().map(|a| a.len() as u64))
            .filter(|n| *n > 0),
        genres: list("genres")
            .map(|g| field(g, "name"))
            .filter(|g| !g.is_empty())
            .take(10)
            .collect(),
        copyright_year: field(v, "copyright_year"),
    })
}
pub async fn public_domain(
    Extension(client): Extension<Client>,
    Query(query): Query<Search>,
) -> Result<Json<Vec<AudioBook>>, (StatusCode, &'static str)> {
    let q = query.q.trim();
    if !(2..=120).contains(&q.chars().count()) {
        return Err((StatusCode::BAD_REQUEST, "Enter 2–120 characters"));
    }
    {
        let mut last = client.audio_last.lock().await;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Please wait before searching again",
            ));
        }
        *last = Some(Instant::now());
    }
    let failure = |_| {
        (
            StatusCode::BAD_GATEWAY,
            "LibriVox is temporarily unavailable",
        )
    };
    let mut response = client
        .http
        .get(
            crate::cinema::provider(
                "REQUEST_LIBRIVOX_URL",
                "https://librivox.org/api/feed/audiobooks/",
            )
            .and_then(|u| {
                u.join("/api/feed/audiobooks/")
                    .map_err(|_| StatusCode::BAD_GATEWAY)
            })
            .map_err(|status| (status, "LibriVox is temporarily unavailable"))?,
        )
        .query(&[
            ("title", q),
            ("format", "json"),
            ("limit", "24"),
            ("extended", "1"),
        ])
        .send()
        .await
        .map_err(failure)?;
    // Nothing found is an answer too.
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(Json(Vec::new()));
    }
    response = response.error_for_status().map_err(failure)?;
    let mut bytes = Vec::new();
    let invalid = (StatusCode::BAD_GATEWAY, "Unexpected LibriVox response");
    while let Some(chunk) = response.chunk().await.map_err(failure)? {
        if bytes.len() + chunk.len() > 8_000_000 {
            return Err(invalid);
        }
        bytes.extend_from_slice(&chunk)
    }
    let result: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    let books = match result.get("books") {
        Some(value) => {
            let items = value.as_array().ok_or(invalid)?;
            let parsed: Vec<_> = items.iter().filter_map(recording).take(24).collect();
            if !items.is_empty() && parsed.is_empty() {
                return Err(invalid);
            }
            parsed
        }
        None if result
            .get("error")
            .and_then(|v| v.as_str())
            .is_some_and(|v| {
                let v = v.to_lowercase();
                v.contains("no results") || v.contains("could not be found")
            }) =>
        {
            Vec::new()
        }
        None => return Err((StatusCode::BAD_GATEWAY, "Unexpected LibriVox response")),
    };
    Ok(Json(books.into_iter().take(24).collect()))
}

#[derive(Clone, Serialize)]
pub struct BookDetail {
    description: Option<String>,
}

fn description(value: &serde_json::Value) -> Option<String> {
    let field = value.get("description")?;
    let text = field
        .as_str()
        .or_else(|| field.get("value").and_then(|v| v.as_str()))?;
    let text: String = text.trim().chars().take(6000).collect();
    if text.is_empty() { None } else { Some(text) }
}

pub async fn detail(
    Extension(client): Extension<Client>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<BookDetail>, (StatusCode, &'static str)> {
    if !id
        .strip_prefix("OL")
        .and_then(|s| s.strip_suffix('W'))
        .is_some_and(|s| !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err((StatusCode::BAD_REQUEST, "Invalid book identifier"));
    }
    static TOLD: LazyLock<Mutex<std::collections::HashMap<String, BookDetail>>> =
        LazyLock::new(Default::default);
    if let Some(known) = TOLD.lock().await.get(&id) {
        return Ok(Json(known.clone()));
    }
    {
        let mut last = client.last.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep(Duration::from_secs(1).saturating_sub(t.elapsed())).await;
        }
        *last = Some(Instant::now());
    }
    let failure = |_| {
        (
            StatusCode::BAD_GATEWAY,
            "Book description temporarily unavailable",
        )
    };
    let response = client
        .http
        .get(format!("https://openlibrary.org/works/{id}.json"))
        .send()
        .await
        .map_err(failure)?
        .error_for_status()
        .map_err(failure)?;
    let value: serde_json::Value = small(response).await.ok_or((
        StatusCode::BAD_GATEWAY,
        "Book description temporarily unavailable",
    ))?;
    let detail = BookDetail {
        description: description(&value),
    };
    if let (Some(db), Some(plot)) = (crate::local::DB.get(), &detail.description) {
        let _ = sqlx::query("UPDATE media SET card=json_set(card,'$.overview',?) WHERE id=?")
            .bind(plot.chars().take(2400).collect::<String>())
            .bind(format!("/works/{id}"))
            .execute(db)
            .await;
    }
    let mut told = TOLD.lock().await;
    if told.len() >= 500 {
        told.clear();
    }
    told.insert(id, detail.clone());
    Ok(Json(detail))
}

#[cfg(test)]
mod tests {
    #[test]
    fn editorial_note_is_not_a_title() {
        let make = |title: &str| {
            serde_json::from_value(serde_json::json!({"key":"/works/test","title":title,"author_name":["Morgan Housel"]})).unwrap()
        };
        let books = super::clean_books(vec![
            make("No, original English-language edition"),
            make("Same as Ever"),
        ]);
        assert_eq!(books[0].title, "The Psychology of Money");
        assert_eq!(books[1].title, "Same as Ever");
    }
    use super::*;
    #[test]
    fn reads_recording_metadata() {
        let book=recording(&serde_json::json!({"title":"Test","id":9,"authors":null,"description":"<b>Book</b> &amp; friends","sections":[{"title":"Part 1","readers":[{"display_name":"Jo"}]},{"readers":[{"display_name":"Jo"}]}]})).unwrap();
        assert_eq!(book.description.as_deref(), Some("Book & friends"));
        assert_eq!(book.readers, ["Jo"]);
        assert_eq!(book.sections, Some(2));
        assert_eq!(book.chapters, ["Part 1"]);
        assert!(recording(&serde_json::json!({"id":"bad","title":"X"})).is_none());
    }
    #[test]
    fn parses_description_variants() {
        assert_eq!(
            description(&serde_json::json!({"description":" A story "})).as_deref(),
            Some("A story")
        );
        assert_eq!(
            description(&serde_json::json!({"description":{"value":"Another story"}})).as_deref(),
            Some("Another story")
        );
        assert_eq!(description(&serde_json::json!({})), None);
    }
}

#[derive(Deserialize)]
pub struct Browse {
    genre: Option<String>,
    shelf: String,
    author: Option<String>,
}
/// When each shelf was read, in seconds since 1970, and what was on it.
type Shelves = std::collections::HashMap<String, (u64, Vec<Book>)>;
static SHELVES: LazyLock<Mutex<Shelves>> = LazyLock::new(Default::default);
static READING: LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(Default::default);
static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
/// Shelves from before a restart are shown at once and renewed behind the scenes.
pub fn start(data: &std::path::Path) {
    let file = data.join("shelves.json");
    if let Some(kept) = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Shelves>(&b).ok())
        && let Ok(mut shelves) = SHELVES.try_lock()
    {
        *shelves = kept;
    }
    let _ = FILE.set(file);
}
pub async fn browse(
    Extension(client): Extension<Client>,
    axum::extract::State(db): axum::extract::State<sqlx::SqlitePool>,
    Query(input): Query<Browse>,
) -> Result<Json<Vec<Book>>, StatusCode> {
    let name = input.author.as_deref().unwrap_or("").trim();
    let genre = input.genre.as_deref().unwrap_or("");
    let key = match input.shelf.as_str() {
        "genre"
            if matches!(
                genre,
                "horror"
                    | "fantasy"
                    | "science fiction"
                    | "romance"
                    | "mystery"
                    | "history"
                    | "biography"
                    | "thriller"
            ) && name.chars().count() <= 120 =>
        {
            format!("genre:{genre}:{}", name.to_lowercase())
        }
        "author" if (1..=120).contains(&name.chars().count()) => {
            format!("author:{}", name.to_lowercase())
        }
        "trending" | "new" => input.shelf.clone(),
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let known = SHELVES.lock().await.get(&key).cloned();
    if let Some((at, books)) = known {
        if now().saturating_sub(at) >= 1800
            && READING
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(key.clone())
        {
            let (shelf, genre, name) = (input.shelf.clone(), genre.to_owned(), name.to_owned());
            tokio::spawn(async move {
                let _ = read_shelf(&client, &db, &key, &shelf, &genre, &name).await;
                READING
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&key);
            });
        }
        return Ok(Json(clean_books(books)));
    }
    read_shelf(&client, &db, &key, &input.shelf, genre, name)
        .await
        .map(clean_books)
        .map(Json)
}
async fn read_shelf(
    client: &Client,
    db: &sqlx::SqlitePool,
    key: &str,
    shelf: &str,
    genre: &str,
    name: &str,
) -> Result<Vec<Book>, StatusCode> {
    // Space background catalog requests without refusing an interactive search.
    {
        let mut last = client.last.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep(Duration::from_secs(1).saturating_sub(t.elapsed())).await;
        }
        *last = Some(Instant::now());
    }
    let year: String = sqlx::query_scalar("SELECT strftime('%Y','now')")
        .fetch_one(db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let search = client
        .http
        .get("https://openlibrary.org/search.json")
        .query(&[
            (
                "fields",
                "key,title,author_name,first_publish_year,cover_i,ratings_average,ratings_count,subject",
            ),
            ("limit", "40"),
        ]);
    let req = match shelf {
        "trending" => client
            .http
            .get("https://openlibrary.org/trending/daily.json")
            .query(&[("limit", "24")]),
        "new" => search.query(&[
            (
                "q",
                format!("first_publish_year:{year} language:eng cover_i:[1 TO *]"),
            ),
            ("sort", "new".to_owned()),
        ]),
        "genre" => {
            let req = search.query(&[("subject", genre)]);
            if name.is_empty() {
                req
            } else {
                req.query(&[("author", name)])
            }
        }
        _ => search.query(&[("author", name)]),
    };
    let mut response = req
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    {
        if bytes.len() + chunk.len() > 3_000_000 {
            return Err(StatusCode::BAD_GATEWAY);
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)?;
    let rows = data
        .get("works")
        .or_else(|| data.get("docs"))
        .and_then(|d| d.as_array())
        .ok_or(StatusCode::BAD_GATEWAY)?;
    let mut seen = std::collections::HashSet::new();
    let books: Vec<Book> = rows
        .iter()
        .filter_map(|v| serde_json::from_value::<Book>(v.clone()).ok())
        .filter(|b| {
            b.key.starts_with("/works/OL")
                && !b.title.trim().is_empty()
                && !b.author_name.is_empty()
                && (name.is_empty()
                    || b.author_name
                        .iter()
                        .any(|a| a.to_lowercase() == name.to_lowercase()))
                && (shelf != "new" || b.first_publish_year.is_some_and(|y| y.to_string() == year))
                && seen.insert(b.key.clone())
        })
        .take(24)
        .collect();
    crate::covers::ahead(books.iter().filter_map(|b| b.cover_i).collect());
    let mut shelves = SHELVES.lock().await;
    if shelves.len() >= 64 && !shelves.contains_key(key) {
        shelves.retain(|k, _| k == "trending" || k == "new");
    }
    shelves.insert(key.to_owned(), (now(), books.clone()));
    if let (Some(file), Ok(text)) = (FILE.get(), serde_json::to_vec(&*shelves)) {
        let part = file.with_extension("part");
        if tokio::fs::write(&part, text).await.is_ok() {
            let _ = tokio::fs::rename(&part, file).await;
        }
    }
    Ok(books)
}

#[derive(Deserialize)]
pub struct AuthorQuery {
    name: String,
    page: Option<u32>,
}
#[derive(Serialize)]
pub struct AuthorPage {
    biography: Option<String>,
    source: Option<String>,
    works: Vec<Book>,
    more: bool,
}

impl Client {
    async fn catalog_json(
        &self,
        req: reqwest::RequestBuilder,
    ) -> Result<serde_json::Value, StatusCode> {
        {
            let mut last = self.last.lock().await;
            if let Some(t) = *last {
                tokio::time::sleep(Duration::from_secs(1).saturating_sub(t.elapsed())).await;
            }
            *last = Some(Instant::now());
        }
        let bad = |_| StatusCode::BAD_GATEWAY;
        let mut response = req
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(bad)?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(bad)? {
            if bytes.len() + chunk.len() > 3_000_000 {
                return Err(StatusCode::BAD_GATEWAY);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)
    }
    async fn biography(&self, name: &str) -> Option<(String, String)> {
        let data = self
            .catalog_json(
                self.http
                    .get("https://openlibrary.org/search/authors.json")
                    .query(&[("q", name), ("limit", "12")]),
            )
            .await
            .ok()?;
        let mut exact = data["docs"].as_array()?.iter().filter(|v| {
            v["name"]
                .as_str()
                .is_some_and(|s| s.to_lowercase() == name.to_lowercase())
        });
        let key = exact.next()?["key"]
            .as_str()?
            .trim_start_matches("/authors/");
        if exact.next().is_some()
            || key
                .strip_prefix("OL")?
                .strip_suffix('A')?
                .parse::<u64>()
                .is_err()
        {
            return None;
        }
        let url = format!("https://openlibrary.org/authors/{key}");
        let profile = self
            .catalog_json(self.http.get(format!("{url}.json")))
            .await
            .ok()?;
        let bio = profile["bio"]
            .as_str()
            .or_else(|| profile["bio"]["value"].as_str())?
            .trim();
        if bio.is_empty() {
            return None;
        }
        Some((bio.chars().take(2400).collect(), url))
    }
}

pub async fn author(
    Extension(client): Extension<Client>,
    Query(q): Query<AuthorQuery>,
) -> Result<Json<AuthorPage>, StatusCode> {
    let name = q.name.trim();
    let page = q.page.unwrap_or(1);
    if !(1..=120).contains(&name.chars().count()) || !(1..=10000).contains(&page) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let data=client.catalog_json(client.http.get("https://openlibrary.org/search.json")
        .query(&[("author",name),("limit","40"),("page",&page.to_string()),("fields","key,title,author_name,first_publish_year,cover_i,ratings_average,ratings_count,subject")])).await?;
    let docs = data["docs"].as_array().ok_or(StatusCode::BAD_GATEWAY)?;
    let more = data["numFound"]
        .as_u64()
        .map_or(docs.len() == 40, |total| u64::from(page) * 40 < total);
    let works = docs
        .iter()
        .filter_map(|v| serde_json::from_value::<Book>(v.clone()).ok())
        .filter(|b| {
            b.key.starts_with("/works/OL")
                && !b.title.trim().is_empty()
                && b.author_name
                    .iter()
                    .any(|a| a.to_lowercase() == name.to_lowercase())
        })
        .collect();
    let profile = if page == 1 {
        tokio::time::timeout(Duration::from_secs(6), client.biography(name))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let (biography, source) = profile.unzip();
    Ok(Json(AuthorPage {
        works: clean_books(works),
        biography,
        source,
        more,
    }))
}
