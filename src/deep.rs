//! Deep Cuts. Local selection, bounded provider requests, household history.
use crate::{cinema, known, local, titles};
use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
};

use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{collections::BTreeSet, time::Duration};
use tokio::sync::Mutex;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const BAD: StatusCode = StatusCode::BAD_GATEWAY;
static GROW: Mutex<()> = Mutex::const_new(());
static SYNC: Mutex<()> = Mutex::const_new(());

pub async fn catalogue(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let visits: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT substr(key,12),visits,seen FROM impressions
 WHERE key LIKE 'movie:tmdb:%' AND seen>=unixepoch()-7776000 ORDER BY seen DESC LIMIT 10000",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let played = played(&db).await?;
    let films = local::films().await;
    Ok(Json(
        json!({"semantic":crate::discovery::semantic::status(),"films":films,"played":played,"visits":visits}),
    ))
}

// Explicit history imports supplement Jellyfin. Taste remains owned by For you.
pub async fn mark(
    State(db): State<SqlitePool>,
    Json(ids): Json<Vec<i64>>,
) -> Result<StatusCode, StatusCode> {
    if ids.is_empty() || ids.len() > 10000 || ids.iter().any(|n| !(1..=999999999).contains(n)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    record(&db, json!(ids)).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn record(db: &SqlitePool, ids: Value) -> Result<(), StatusCode> {
    sqlx::query("INSERT OR IGNORE INTO film_history(tmdb) SELECT value FROM json_each(?)")
        .bind(ids.to_string())
        .execute(db)
        .await
        .map_err(|_| DB)?;
    Ok(())
}

async fn played(db: &SqlitePool) -> Result<Vec<String>, StatusCode> {
    sqlx::query_scalar("SELECT cast(tmdb as text) FROM film_history UNION SELECT cast(t.tmdb as text)
  FROM watched w JOIN titles t ON t.kind=w.kind AND t.id=w.title_id WHERE t.kind='movie' AND t.tmdb IS NOT NULL")
 .fetch_all(db).await.map_err(|_|DB)
}

async fn sync() -> Result<BTreeSet<i64>, StatusCode> {
    let (base, key) = cinema::jelly()?;
    let read = async |path: &str, args: &[(&str, &str)]| -> Result<Value, StatusCode> {
        let req = cinema::client()?
            .get(base.join(path).map_err(|_| BAD)?)
            .header(header::AUTHORIZATION, key.clone())
            .query(args);
        serde_json::from_slice(&cinema::bounded(req, 4_000_000).await?).map_err(|_| BAD)
    };
    let users = read("Users", &[]).await?;
    let mut ids = BTreeSet::new();
    for person in users.as_array().ok_or(BAD)?.iter().take(20) {
        let user = person["Id"].as_str().ok_or(BAD)?;
        for page in 0..80 {
            let data = read(
                "Items",
                &[
                    ("userId", user),
                    ("Recursive", "true"),
                    ("IncludeItemTypes", "Movie"),
                    ("Fields", "ProviderIds"),
                    ("IsPlayed", "true"),
                    ("EnableUserData", "true"),
                    ("Limit", "250"),
                    ("StartIndex", &(page * 250).to_string()),
                ],
            )
            .await?;
            let rows = data["Items"].as_array().ok_or(BAD)?;
            for row in rows {
                if row["Type"] == "Movie"
                    && row["UserData"]["Played"] == true
                    && let Some(id) = row["ProviderIds"]["Tmdb"]
                        .as_str()
                        .and_then(|n| n.parse::<i64>().ok())
                        .filter(|id| *id > 0)
                {
                    ids.insert(id);
                }
            }
            if rows.len() < 250
                || data["TotalRecordCount"]
                    .as_u64()
                    .is_some_and(|n| n <= (page + 1) * 250)
            {
                break;
            }
        }
    }
    Ok(ids)
}
pub async fn history(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let _guard = SYNC.lock().await;
    let last: i64 = sqlx::query_scalar("SELECT synced FROM deep_progress")
        .fetch_one(&db)
        .await
        .map_err(|_| DB)?;
    if known::now() - last > 900 {
        let ids = tokio::time::timeout(Duration::from_secs(25), sync())
            .await
            .map_err(|_| BAD)??;
        let mut tx = db.begin().await.map_err(|_| DB)?;
        sqlx::query("INSERT OR IGNORE INTO film_history(tmdb) SELECT value FROM json_each(?)")
            .bind(json!(ids).to_string())
            .execute(&mut *tx)
            .await
            .map_err(|_| DB)?;
        sqlx::query("UPDATE deep_progress SET synced=unixepoch()")
            .execute(&mut *tx)
            .await
            .map_err(|_| DB)?;
        tx.commit().await.map_err(|_| DB)?;
    }
    Ok(Json(json!(played(&db).await?)))
}

// Traverse decades, vote bands and languages independently of the trending feed.
fn page(cursor: i64) -> String {
    let decades = [
        1990, 1970, 2000, 1980, 2010, 1960, 1950, 2020, 1940, 1930, 1920, 1910,
    ];
    let low = decades[(cursor % 12) as usize];
    let languages = ["ja", "fr", "it", "de", "es", "ko", "zh", "sv", "hi", "pt"];
    let language = languages[((cursor / 60 + cursor) % 10) as usize];
    let foreign = format!("vote_count.gte=100&with_original_language={language}");
    let band = [
        "vote_count.gte=50&vote_count.lte=999",
        "vote_count.gte=20&vote_count.lte=249",
        "vote_count.gte=250&vote_count.lte=4999",
        foreign.as_str(),
        "vote_count.gte=1000",
    ][(cursor / 12 % 5) as usize];
    let n = 1 + cursor / 60 % 20;
    format!(
        "discover/movie?primary_release_date.gte={low}-01-01&primary_release_date.lte={}-12-31&{band}&vote_average.gte=6&sort_by=vote_average.desc&page={n}",
        low + 9
    )
}
pub async fn expand(db: &SqlitePool, visit: bool) -> Result<usize, StatusCode> {
    let Ok(_guard) = GROW.try_lock() else {
        return Ok(0);
    };
    cinema::secret("REQUEST_TMDB_TOKEN")?;
    if visit {
        sqlx::query("UPDATE deep_progress SET opened=unixepoch()")
            .execute(db)
            .await
            .map_err(|_| DB)?;
    }
    let (cursor, opened, last): (i64, i64, i64) =
        sqlx::query_as("SELECT cursor,opened,fetched FROM deep_progress")
            .fetch_one(db)
            .await
            .map_err(|_| DB)?;
    if known::now() - opened > 7 * 86400 || known::now() - last < 120 {
        return Ok(0);
    }
    sqlx::query("UPDATE deep_progress SET fetched=unixepoch()")
        .execute(db)
        .await
        .map_err(|_| DB)?;
    let mut batch = vec![];
    let mut count = 0;
    for n in cursor..cursor + 6 {
        let Ok(data) = cinema::listed(&page(n), &[]).await else {
            break;
        };
        let Json(cards) = cinema::movie_batch(&data)?;
        batch.extend(
            titles::list(&cards)
                .filter(|c| c["poster"].is_string() && c["kind"] == "movie")
                .cloned(),
        );
        count += 1;
    }
    if count == 0 {
        return Err(BAD);
    }
    batch.sort_by_key(|c| c["tmdb"].as_str().and_then(|s| s.parse::<u64>().ok()));
    batch.dedup_by(|a, b| a["id"] == b["id"]);
    let size = batch.len();
    local::save_films(batch).await?;
    sqlx::query("UPDATE deep_progress SET cursor=cursor+?")
        .bind(count)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    Ok(size)
}
pub async fn grow(State(db): State<SqlitePool>) -> Result<Json<usize>, StatusCode> {
    expand(&db, true).await.map(Json)
}

pub async fn like(Path(id): Path<u64>) -> Result<known::Answer, StatusCode> {
    if !(1..=999999999).contains(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = format!("deeper/{id}");
    known::tell(&key,false,move||async move{
        let v=titles::facts("movie",id).await?;
        let seed=local::detail(&format!("movie/{id}"),&v).ok_or(BAD)?;
        let mut pool=vec![];
        for (key,rows) in [("with_cast",&v["cast"]),("with_crew",&v["crew"]),("with_keywords",&v["keywords"])] {
            let ids=titles::list(rows).filter_map(|r|r["id"].as_u64()).take(4)
                .map(|n|n.to_string()).collect::<Vec<_>>().join("|");
            if ids.is_empty(){continue}
            let path=format!("discover/movie?{key}={ids}&vote_count.gte=20&vote_count.lte=3000&sort_by=vote_average.desc");
            if let Ok(data)=cinema::listed(&path,&[]).await && let Ok(Json(items))=cinema::tmdb_titles(&data){
                for mut card in titles::list(&items).cloned(){
                    card["via"]=json!(key);
                    pool.push(card);
                }
            }
        }
        pool.extend(titles::list(&v["related"]).cloned());
        Ok((json!({"seed":seed,"films":pool}),known::Span::of(known::DAY)))
    }).await
}

// Only fixed public queries. No household titles, credentials or user input
// go to Wikidata. Resolve the resulting TMDB IDs through the existing adapter.
pub async fn festival() -> Result<known::Answer, StatusCode> {
    cinema::secret("REQUEST_TMDB_TOKEN")?;
    known::tell("deep/festival", false, || async {
        let query = r#"SELECT DISTINCT ?id WHERE {
        VALUES ?article { <https://en.wikipedia.org/wiki/Golden_Bear>
            <https://en.wikipedia.org/wiki/Golden_Lion>
            <https://en.wikipedia.org/wiki/Palme_d%27Or> }
        ?article schema:about ?award .
        ?film wdt:P166 ?award ; wdt:P4947 ?id .
    } ORDER BY ?id LIMIT 400"#;
        let req = cinema::client()?
            .get(cinema::provider(
                "REQUEST_WIKIDATA_API_URL",
                "https://query.wikidata.org/sparql",
            )?)
            .header(
                header::USER_AGENT,
                "Request/1.0 (https://github.com/Northcoded/request)",
            )
            .query(&[("query", query), ("format", "json")]);
        let data: Value =
            serde_json::from_slice(&cinema::bounded(req, 200000).await?).map_err(|_| BAD)?;
        let ids: Vec<u64> = titles::list(&data["results"]["bindings"])
            .filter_map(|r| r["id"]["value"].as_str()?.parse().ok())
            .filter(|n| *n > 0)
            .collect();
        if ids.is_empty() {
            return Err(BAD);
        }
        let mut cards = vec![];
        let start = (known::now() as usize / 86400 * 8) % ids.len();
        for id in ids.iter().cycle().skip(start).take(ids.len().min(8)) {
            if let Ok(row) = cinema::listed(&format!("movie/{id}"), &[]).await
                && row["id"] == *id
                && row["adult"] == false
            {
                cards.push(row);
            }
        }
        if cards.is_empty() {
            return Err(BAD);
        }
        let Json(found) = cinema::tmdb_titles(&json!({"results":cards}))?;
        Ok((found, known::Span::of(known::DAY)))
    })
    .await
}

/// Use directing credits only. A person's popular acting roles often bury these.
pub async fn director(Path(id): Path<u64>) -> Result<known::Answer, StatusCode> {
    if !(1..=999999999).contains(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    known::tell(&format!("directed/{id}"), false, move || async move {
        let data = cinema::listed(&format!("person/{id}/movie_credits"), &[]).await?;
        if data["id"] != id || !data["crew"].is_array() {
            return Err(BAD);
        }
        let mut seen = BTreeSet::new();
        let mut credits: Vec<_> = titles::list(&data["crew"])
            .filter(|c| {
                c["job"] == "Director"
                    && c["adult"] != true
                    && c["id"].as_u64().is_some_and(|n| n > 0 && seen.insert(n))
            })
            .collect();
        credits.sort_by_key(|c| std::cmp::Reverse(c["release_date"].as_str().unwrap_or("")));
        let mut films = vec![];
        for chunk in credits.chunks(40).take(25) {
            let Json(cards) = cinema::movie_batch(&json!({"results":chunk}))?;
            films.extend(titles::list(&cards).cloned());
        }
        local::save_films(films.clone()).await?;
        Ok((json!(films), known::Span::of(7 * known::DAY)))
    })
    .await
}
