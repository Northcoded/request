//! Read-only household discovery. Never forward server keys to a player.
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

use crate::known::{Answer, DAY, HOUR, Newest, Span, tell};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const OFF: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

pub(crate) fn secret(name: &str) -> Result<String, StatusCode> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or(OFF)
}

pub(crate) fn client() -> Result<Client, StatusCode> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| BAD)
}

pub(crate) async fn bounded(
    request: reqwest::RequestBuilder,
    limit: usize,
) -> Result<Bytes, StatusCode> {
    let mut response = request.send().await.map_err(|_| BAD)?;
    if !response.status().is_success() {
        return Err(BAD);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| BAD)? {
        if chunk.len() > limit - data.len() {
            return Err(BAD);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data.into())
}

/// A provider's address, or a loopback stand-in for tests that run without sign-in.
pub(crate) fn provider(stand_in: &str, live: &str) -> Result<Url, StatusCode> {
    let fixture = std::env::var(stand_in).ok().filter(|_| {
        std::env::var("REQUEST_AUTH").as_deref() == Ok("off")
            && std::env::var("REQUEST_BIND").is_ok_and(|b| b.starts_with("127.0.0.1:"))
    });
    match fixture {
        Some(raw) => Url::parse(&raw)
            .ok()
            .filter(|u| u.scheme() == "http" && u.host_str() == Some("127.0.0.1"))
            .ok_or(OFF),
        None => Url::parse(live).map_err(|_| OFF),
    }
}
pub(crate) fn tmdb(path: &str) -> Result<Url, StatusCode> {
    provider("REQUEST_TMDB_API_URL", "https://api.themoviedb.org/")?
        .join(&format!("3/{path}"))
        .map_err(|_| OFF)
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn jelly() -> Result<(Url, header::HeaderValue), StatusCode> {
    if std::env::var("REQUEST_ENABLE_CINEMA").as_deref() != Ok("true") {
        return Err(OFF);
    }
    Ok((
        crate::stream::scoped_network_base("REQUEST_JELLYFIN_URL")?,
        crate::jellyfin::authorization()?,
    ))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Search {
    pub(crate) q: String,
    pub(crate) page: u32,
    pub(crate) match_only: bool,
}

/// Where one page of the library is kept.
pub(crate) fn shelf_key(base: &Url, page: u32) -> String {
    format!("jellyfin/{base}/{page}")
}
/// The library as it was last time, right away. A moment later the page hears what changed at home.
pub async fn library(
    Query(search): Query<Search>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let (base, _) = jelly()?;
    if search.match_only && search.q.trim().is_empty() {
        // Share provider-ID pages across clients; never cache a search or playback progress here.
        let key = format!("{}:ids:{}", shelf_key(&base, 0), search.page);
        return tell(&key, newest, move || async move {
            Ok((
                look(search).await?,
                Span::within(Duration::from_secs(30), Duration::from_secs(30)),
            ))
        })
        .await;
    }
    if !search.q.trim().is_empty() {
        let value = look(search).await?;
        return Ok(Answer { value, old: false });
    }
    tell(&shelf_key(&base, search.page), newest, move || async move {
        let mut found = look(search).await?;
        // Only enrich visible library pages. Keep search, ID indexing and workers independent.
        if let Some(rows) = found["items"].as_array_mut() {
            let ids: Vec<_> = rows
                .iter()
                .filter_map(|r| r["id"].as_str()?.strip_prefix("jf:"))
                .collect();
            if let Ok(Ok(hist)) = tokio::time::timeout(
                Duration::from_millis(1500),
                crate::stream::read_history(&ids, &["Movie", "Series"]),
            )
            .await
            {
                for row in rows {
                    if let Some(id) = row["id"].as_str().and_then(|id| id.strip_prefix("jf:"))
                        && let Some(entry) = hist.get(&id.replace('-', ""))
                    {
                        let (state, progress) =
                            crate::stream::position(&entry.people, row["ticks"].as_u64());
                        row["watched"] = json!(state == "watched");
                        row["progress"] = json!(progress);
                    }
                }
            }
        }
        Ok((found, Span::within(Duration::from_secs(15), 7 * DAY)))
    })
    .await
}
/// What Jellyfin says right now.
pub(crate) async fn look(search: Search) -> Result<Value, StatusCode> {
    let (base, key) = jelly()?;
    const LIBRARY_PAGE: u32 = 100;
    const MATCH_PAGE: u32 = 500;
    let (limit, offset, fields) = if search.match_only {
        // The full first page is already available to the browser.
        (
            MATCH_PAGE,
            LIBRARY_PAGE + search.page.min(9999) * MATCH_PAGE,
            "ProviderIds",
        )
    } else {
        (
            LIBRARY_PAGE,
            search.page.min(9999) * LIBRARY_PAGE,
            "Overview,Genres,ProviderIds",
        )
    };
    let mut req = client()?
        .get(base.join("Items").map_err(|_| OFF)?)
        .header(header::AUTHORIZATION, key)
        .query(&[
            ("Recursive", "true"),
            ("IncludeItemTypes", "Movie,Series"),
            ("Fields", fields),
            ("SortBy", "DateCreated,SortName"),
            ("SortOrder", "Descending"),
            ("Limit", &limit.to_string()),
            ("StartIndex", &offset.to_string()),
        ]);
    if !search.match_only && !search.q.trim().is_empty() {
        req = req.query(&[("SearchTerm", search.q.chars().take(120).collect::<String>())]);
    }
    let bytes = bounded(req, 4_000_000).await?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    let rows = data["Items"].as_array().ok_or(BAD)?;
    let mut items = Vec::new();
    for row in rows {
        let id = row["Id"].as_str().unwrap_or_default();
        if !valid(id) || !matches!(row["Type"].as_str(), Some("Movie" | "Series")) {
            continue;
        }
        let kind = if row["Type"] == "Series" {
            "tv"
        } else {
            "movie"
        };
        let link = format!("{base}web/index.html#!/details?id={id}");
        if search.match_only {
            let tmdb = row["ProviderIds"]["Tmdb"].as_str();
            let imdb = row["ProviderIds"]["Imdb"].as_str();
            if tmdb.is_some() || imdb.is_some() {
                items.push(json!({"id":format!("jf:{id}"),"kind":kind,
                                  "tmdb":tmdb,"imdb":imdb,"link":link}));
            }
            continue;
        }
        let poster = row["ImageTags"]["Primary"].is_string();
        let backdrop = row["BackdropImageTags"][0].is_string();
        items.push(json!({
            "id": format!("jf:{id}"), "title":row["Name"], "kind":kind,
            "year":row["ProductionYear"], "overview":row["Overview"], "genres":row["Genres"],
            "ticks":row["RunTimeTicks"],"minutes":row["RunTimeTicks"].as_u64().map(|v|v/600_000_000),
            "tmdb":row["ProviderIds"]["Tmdb"], "imdb":row["ProviderIds"]["Imdb"],
            "poster":poster.then(||format!("/api/v1/cinema/art/{id}/Primary")),
            "backdrop":backdrop.then(||format!("/api/v1/cinema/art/{id}/Backdrop")),
            "link":link
        }));
    }
    let total = &data["TotalRecordCount"];
    if search.match_only {
        let next_page = (!rows.is_empty()
            && search.page < 9999
            && total
                .as_u64()
                .is_some_and(|total| u64::from(offset + limit) < total))
        .then(|| search.page + 1);
        return Ok(json!({"items":items,"next_page":next_page}));
    }
    Ok(json!({"items":items,"total":total}))
}

pub async fn image(Path((id, kind)): Path<(String, String)>) -> Result<Response, StatusCode> {
    let (base, key) = jelly()?;
    if !valid(&id) || !matches!(kind.as_str(), "Primary" | "Backdrop") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let width = if kind == "Primary" { 600 } else { 1920 };
    let url = base
        .join(&format!(
            "Items/{id}/Images/{kind}?format=Jpg&maxWidth={width}"
        ))
        .map_err(|_| OFF)?;
    let req = client()?.get(url).header(header::AUTHORIZATION, key);
    let bytes = bounded(req, 6_000_000).await?;
    if !bytes.starts_with(&[255, 216, 255]) {
        return Err(BAD);
    }
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        bytes,
    )
        .into_response())
}

/// One of TMDB's lists, as it comes.
pub(crate) async fn listed(path: &str, more: &[(&str, &str)]) -> Result<Value, StatusCode> {
    let token = secret("REQUEST_TMDB_TOKEN")?;
    let req = client()?
        .get(tmdb(path)?)
        .bearer_auth(token.trim())
        .query(&[("language", "en-CA"), ("include_adult", "false")])
        .query(more);
    serde_json::from_slice(&bounded(req, 1_000_000).await?).map_err(|_| BAD)
}
pub async fn discover(
    Path(shelf): Path<String>,
    Query(search): Query<Search>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    secret("REQUEST_TMDB_TOKEN")?;
    let (path, fresh) = match shelf.as_str() {
        "movies" => ("trending/movie/week", 3 * HOUR),
        "series" => ("trending/tv/week", 3 * HOUR),
        "comedy" => (
            "discover/movie?with_genres=35&with_runtime.lte=100&vote_count.gte=100",
            DAY,
        ),
        "classics" => (
            "discover/movie?primary_release_date.lte=1960-12-31&vote_count.gte=200",
            DAY,
        ),
        "cast" | "director" if (2..=100).contains(&search.q.chars().count()) => {
            let role = if shelf == "cast" { "cast" } else { "crew" };
            let name = search.q.trim().to_owned();
            return tell(
                &format!("explore/{role}/{name}"),
                newest,
                move || async move {
                    let people = listed("search/person", &[("query", &name)]).await?;
                    let person = crate::titles::list(&people["results"]).find(|p| {
                        p["adult"] != true
                            && p["name"]
                                .as_str()
                                .is_some_and(|s| s.eq_ignore_ascii_case(&name))
                    });
                    let Some(id) = person.and_then(|p| p["id"].as_u64()) else {
                        return Ok((json!([]), Span::of(DAY)));
                    };
                    let credits = listed(&format!("person/{id}/combined_credits"), &[]).await?;
                    let rows: Vec<_> = crate::titles::list(&credits[role])
                        .filter(|r| role == "cast" || r["job"] == "Director")
                        .collect();
                    let mut out = Vec::new();
                    for group in rows.chunks(40).take(6) {
                        let Json(cards) = tmdb_titles(&json!({"results":group}))?;
                        out.extend(crate::titles::list(&cards).cloned());
                    }
                    Ok((json!(out), Span::of(DAY)))
                },
            )
            .await;
        }
        "search" if (2..=120).contains(&search.q.chars().count()) => {
            let data = listed("search/multi", &[("query", &search.q)]).await?;
            let Json(value) = tmdb_titles(&data)?;
            return Ok(Answer { value, old: false });
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    tell(&format!("shelf/{shelf}"), newest, move || async move {
        let mut data = listed(path, &[]).await?;
        // The first series fills the banner, so shows that few people have rated wait further down.
        if shelf == "series"
            && let Some(rows) = data["results"].as_array_mut()
        {
            rows.sort_by_key(|r| r["vote_count"].as_u64().unwrap_or(0) < 200);
        }
        // Keep the provider's actual top ten. Pull in a different deeper
        // page on each refresh so the discovery pool is not just page one.
        let Json(mut value) = tmdb_titles(&data)?;
        let pages = data["total_pages"].as_u64().unwrap_or(1).min(8);
        if pages > 1 {
            let page = 2 + (crate::known::now() as u64 / fresh.as_secs()) % (pages - 1);
            if let Ok(more) = listed(path, &[("page", &page.to_string())]).await
                && let Ok(Json(Value::Array(extra))) = tmdb_titles(&more)
                && let Some(items) = value.as_array_mut()
            {
                for item in extra {
                    if !items.iter().any(|other| other["id"] == item["id"]) {
                        items.push(item)
                    }
                }
            }
        }
        Ok((value, Span::of(fresh)))
    })
    .await
}

/// IMDb ID and runtime for a movie. Both only sharpen a search, so any trouble means None.
pub(crate) async fn movie_facts(id: u64) -> (Option<u64>, Option<u64>) {
    let (Ok(token), Ok(http), Ok(url)) = (
        secret("REQUEST_TMDB_TOKEN"),
        client(),
        tmdb(&format!("movie/{id}")),
    ) else {
        return (None, None);
    };
    let req = http
        .get(url)
        .timeout(Duration::from_secs(6))
        .bearer_auth(token.trim());
    let data = match bounded(req, 1_000_000).await {
        Ok(raw) => serde_json::from_slice(&raw).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    };
    facts(&data)
}
fn facts(data: &Value) -> (Option<u64>, Option<u64>) {
    (
        data["imdb_id"]
            .as_str()
            .and_then(|s| s.strip_prefix("tt")?.parse().ok()),
        data["runtime"].as_u64().filter(|n| *n > 0),
    )
}

pub(crate) fn tmdb_titles(data: &Value) -> Result<Json<Value>, StatusCode> {
    let cards = movie_batch(data)?;
    if let Value::Array(items) = &cards.0 {
        crate::local::cards(items);
    }
    Ok(cards)
}
pub(crate) fn movie_batch(data: &Value) -> Result<Json<Value>, StatusCode> {
    let mut items = Vec::new();
    for row in data["results"].as_array().ok_or(BAD)?.iter().take(40) {
        let Some(id) = row["id"].as_u64() else {
            continue;
        };
        let kind = row["media_type"].as_str().unwrap_or("movie");
        if row["adult"] == true || !matches!(kind, "tv" | "movie") {
            continue;
        }
        let (title, date) = if kind == "tv" {
            ("name", "first_air_date")
        } else {
            ("title", "release_date")
        };
        if row[title].as_str().is_none_or(|s| s.trim().is_empty()) {
            continue;
        }
        let mut item = json!({
            "id":format!("tmdb:{kind}:{id}"),"tmdb":id.to_string(),"kind":kind,
            "title":row[title],"overview":row["overview"],
            "year":row[date].as_str().and_then(|s|s.get(..4)) .and_then(|y|y.parse::<u32>().ok()),
            "poster":art(&row["poster_path"],"w500"),"backdrop":art(&row["backdrop_path"],"w1280"),
            "rating":row["vote_average"],"votes":row["vote_count"],"genreIds":row["genre_ids"],"language":row["original_language"],"countries":row["origin_country"]
        });
        // A null in a JSON merge patch erases previously enriched data.
        if let Some(minutes) = row["runtime"].as_u64().filter(|m| *m > 0) {
            item["minutes"] = json!(minutes);
        }
        if let Some(date) = row[date]
            .as_str()
            .filter(|d| crate::titles::days(d).is_some())
        {
            item["released"] = json!(date);
        }
        items.push(item);
    }
    Ok(Json(json!(items)))
}

fn art(path: &Value, size: &str) -> Option<String> {
    let p = path.as_str()?.strip_prefix('/')?;
    (p.ends_with(".jpg") && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))
        .then(|| format!("https://image.tmdb.org/t/p/{size}/{p}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_facts_are_optional() {
        assert_eq!(
            facts(&json!({"imdb_id":"tt0063350","runtime":96})),
            (Some(63350), Some(96))
        );
        assert_eq!(facts(&json!({"imdb_id":"","runtime":0})), (None, None));
        assert_eq!(facts(&Value::Null), (None, None));
    }
    #[test]
    fn tmdb_results_keep_movie_and_tv_ids_separate() {
        let fixture = json!({"results":[
            {"id":7,"title":"Movie","release_date":"1991-10-01","poster_path":"/test.jpg"},
            {"id":7,"media_type":"tv","name":"Series","first_air_date":"2003-04-01"},
            {"id":2,"media_type":"person","name":"Someone"},
            {"id":3,"adult":true,"title":"Excluded"},
            {"id":4,"title":""}
        ]});
        let Json(rows) = tmdb_titles(&fixture).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 2);
        assert_eq!(rows[0]["id"], "tmdb:movie:7");
        assert_eq!(rows[1]["id"], "tmdb:tv:7");
        assert_eq!(rows[1]["title"], "Series");
        assert_eq!(rows[1]["year"], 2003);
        assert!(tmdb_titles(&json!({"error":"unavailable"})).is_err());
    }

    #[test]
    fn fixed_art_sources() {
        assert!(valid(&"a".repeat(32)));
        assert!(!valid("../Items"));
        assert!(art(&json!("//host/x.jpg"), "w500").is_none());
        assert!(art(&json!("/abc.jpg"), "w500").is_some());
    }
}
