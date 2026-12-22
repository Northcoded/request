//! One click for operator-approved movie sources. No free-form URLs or hashes from clients.
use super::*;
use crate::stream;
use std::env;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const OFF: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const REVIEW: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
pub(super) const CLOUD: &str = "Existing TorBox library (read only)";
static CLAIM: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) fn enabled() -> bool {
    configured()
        && stream::enabled()
        && env::var("REQUEST_ENABLE_CINEMA").as_deref() == Ok("true")
        && env::var("REQUEST_ENABLE_MOVIE_REQUESTS").as_deref() == Ok("true")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Movie {
    title: String,
    year: i64,
    tmdb: Option<u64>,
    #[serde(default)]
    poll: bool,
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

impl Movie {
    fn score(&self, raw: &str) -> Option<u8> {
        let parts = words(raw.rsplit(['/', '\\']).next()?);
        let title = words(&self.title);
        if !parts.starts_with(&title) || parts.get(title.len())? != &self.year.to_string() {
            return None;
        }
        let tags = &parts[title.len() + 1..];
        if tags.iter().any(|w| {
            matches!(
                w.as_str(),
                "sample"
                    | "trailer"
                    | "extras"
                    | "extra"
                    | "featurette"
                    | "bonus"
                    | "preview"
                    | "cam"
                    | "hdcam"
                    | "part"
                    | "cd1"
                    | "cd2"
                    | "disc1"
                    | "disc2"
                    | "interview"
                    | "deleted"
                    | "teaser"
            ) || (w.starts_with('s') && w.contains('e') && w.chars().any(|c| c.is_ascii_digit()))
        }) {
            return None;
        }
        Some(if tags.iter().any(|t| t == "1080p") {
            4
        } else if tags.iter().any(|t| t == "2160p") {
            3
        } else if tags.iter().any(|t| t == "720p") {
            2
        } else {
            1
        })
    }

    fn choose(&self, files: &Value) -> Option<(u8, i64)> {
        let mut matches = files.as_array()?.iter().filter_map(|f| {
            let name = f["name"].as_str()?;
            let id = f["id"].as_i64()?;
            if id < 0
                || f["size"].as_u64()? < 10_000_000
                || !stream::movie_filename_matches(name, &self.title, self.year)
            {
                return None;
            }
            Some((self.score(name)?, id))
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}

impl TorBox {
    async fn query(&self, endpoint: &str, params: &[(&str, String)]) -> Result<Value, StatusCode> {
        let res = self
            .http
            .get(self.endpoint(endpoint)?)
            .bearer_auth(&self.key)
            .query(params)
            .send()
            .await
            .map_err(|_| UPSTREAM)?;
        Self::decode(res).await
    }

    async fn cloud_match(&self, movie: &Movie) -> Result<Option<(String, i64)>, StatusCode> {
        let mut choices = Vec::new();
        for page in 0..5 {
            let data = self
                .query(
                    "v1/api/torrents/mylist",
                    &[("limit", "50".into()), ("offset", (page * 50).to_string())],
                )
                .await?;
            let rows = data.as_array().ok_or(UPSTREAM)?;
            for item in rows {
                if item["download_present"] != true {
                    continue;
                }
                if let (Some((score, _)), Some(hash), Some(id)) = (
                    movie.choose(&item["files"]),
                    item["hash"].as_str().and_then(info_hash),
                    item["id"].as_i64().filter(|n| *n > 0),
                ) {
                    choices.push((score, hash, id));
                }
            }
            if rows.len() < 50 {
                break;
            }
        }
        Ok(choices.into_iter().max().map(|(_, hash, id)| (hash, id)))
    }

    async fn indexed_match(&self, movie: &Movie) -> Result<String, StatusCode> {
        let raw = env::var("REQUEST_MOVIE_INDEXERS").unwrap_or_default();
        if raw.trim().is_empty() {
            return Err(StatusCode::NOT_FOUND);
        }
        let ids = raw
            .split(',')
            .map(|s| s.trim().parse::<u32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| OFF)?;
        if ids.contains(&0) || ids.len() > 20 {
            return Err(OFF);
        }
        let base = stream::scoped_network_base("REQUEST_PROWLARR_URL")?;
        let key = env::var("REQUEST_PROWLARR_API_KEY").map_err(|_| OFF)?;
        if key.trim().is_empty() {
            return Err(OFF);
        }
        let mut params = vec![
            ("query", format!("{} {}", movie.title, movie.year)),
            ("categories", "2000".into()),
            ("limit", "100".into()),
        ];
        params.extend(ids.iter().map(|id| ("indexerIds", id.to_string())));
        let mut res = self
            .http
            .get(base.join("api/v1/search").map_err(|_| OFF)?)
            .header("X-Api-Key", key)
            .query(&params)
            .send()
            .await
            .map_err(|_| UPSTREAM)?;
        if !res.status().is_success() {
            return Err(UPSTREAM);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| UPSTREAM)? {
            if bytes.len() + chunk.len() > 3_000_000 {
                return Err(UPSTREAM);
            }
            bytes.extend_from_slice(&chunk);
        }
        let rows: Vec<Value> = serde_json::from_slice(&bytes).map_err(|_| UPSTREAM)?;
        let mut choices: Vec<_> = rows
            .iter()
            .filter_map(|r| {
                if r["protocol"] != "torrent" || !ids.iter().any(|id| r["indexerId"] == *id) {
                    return None;
                }
                let hash = info_hash(r["infoHash"].as_str()?)?;
                Some((movie.score(r["title"].as_str()?)?, hash))
            })
            .collect();
        choices.sort_unstable_by(|a, b| b.cmp(a));
        choices.dedup();
        choices.truncate(50);
        if choices.is_empty() {
            return Err(StatusCode::NOT_FOUND);
        }
        let hashes = choices
            .iter()
            .map(|(_, h)| h.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let cached = self
            .query(
                "v1/api/torrents/checkcached",
                &[("hash", hashes), ("format", "list".into())],
            )
            .await?;
        let rows = cached.as_array().ok_or(UPSTREAM)?;
        choices
            .into_iter()
            .map(|(_, h)| h)
            .find(|h| {
                rows.iter().any(|r| {
                    r["hash"]
                        .as_str()
                        .or_else(|| r.as_str())
                        .is_some_and(|v| v.eq_ignore_ascii_case(h))
                })
            })
            .ok_or(StatusCode::NOT_FOUND)
    }
}

async fn claim(db: &SqlitePool, movie: &Movie, client: &TorBox) -> Result<i64, StatusCode> {
    // A pending submission owns its source across polls, restarts and retries.
    let approval = format!("Household-approved movie indexers ({})", movie.year);
    let pending: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM debrid_transfers WHERE media_type='movie' AND title=? AND rights=?
         AND state NOT IN ('deleted','failed') ORDER BY id DESC LIMIT 1",
    )
    .bind(&movie.title)
    .bind(&approval)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    if let Some(id) = pending {
        return Ok(id);
    }
    if movie.poll {
        return Err(StatusCode::CONFLICT);
    }
    let cloud = client.cloud_match(movie).await?;
    let (hash, remote) = match cloud {
        Some((hash, id)) => (hash, Some(id)),
        None => (client.indexed_match(movie).await?, None),
    };
    let fingerprint = format!("bt:{hash}");
    let owned: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM debrid_transfers WHERE fingerprint=? AND media_type='movie' AND state!='deleted'",
    )
    .bind(&fingerprint)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    if let Some(id) = owned {
        return Ok(id);
    }
    if let Some(id) = remote {
        let row=sqlx::query("INSERT INTO debrid_transfers(title,media_type,fingerprint,rights,state,remote_id) VALUES(?,'movie',?,?,'ready',?) ON CONFLICT(fingerprint) DO NOTHING")
            .bind(&movie.title).bind(fingerprint).bind(CLOUD).bind(id).execute(db).await.map_err(|_|DB)?;
        if row.rows_affected() == 0 {
            return Err(StatusCode::CONFLICT);
        }
        return Ok(row.last_insert_rowid());
    }
    let (_, Json(row)) = super::create(
        State(db.clone()),
        Json(NewTransfer {
            title: movie.title.clone(),
            media_type: "movie".into(),
            hash,
            rights: approval,
            authorized: true,
        }),
    )
    .await?;
    row["id"].as_i64().ok_or(DB)
}

fn ready(id: &str, verified: bool) -> Result<Json<Value>, StatusCode> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(UPSTREAM);
    }
    let base = stream::scoped_network_base("REQUEST_JELLYFIN_URL")?;
    Ok(Json(json!({"state":"available","verified":verified,
        "link":format!("{base}web/index.html#!/details?id={id}")})))
}

async fn verify(db: SqlitePool, id: i64) -> Result<Json<Value>, StatusCode> {
    let Json(row) = stream::status(State(db.clone()), Path(id)).await?;
    match row["state"].as_str() {
        Some("preparing") => Ok(Json(json!({"state":"scanning"}))),
        Some("available") => {
            let (transfer, file): (i64, i64) =
                sqlx::query_as("SELECT transfer_id,file_id FROM stream_movies WHERE id=?")
                    .bind(id)
                    .fetch_one(&db)
                    .await
                    .map_err(|_| DB)?;
            let _redirect = super::resolve(State(db), Path((transfer, file))).await?;
            let item = row["jellyfin_item_id"].as_str().ok_or(UPSTREAM)?;
            ready(item, stream::probe(item).await)
        }
        _ => Err(StatusCode::CONFLICT),
    }
}

pub(crate) async fn request(
    State(db): State<SqlitePool>,
    Json(mut movie): Json<Movie>,
) -> Result<Json<Value>, StatusCode> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    if !(1900..=2100).contains(&movie.year) || !valid_text(&movie.title, 160) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let original = movie.title.clone();
    movie.title = stream::safe_name(&original).ok_or(REVIEW)?;
    let key = stream::movie_key(&movie.title);
    if key.len() < 3 {
        return Err(REVIEW);
    }
    let lock = CLAIM.try_lock().map_err(|_| StatusCode::LOCKED)?;
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM stream_movies WHERE title_key=? AND release_year=?
         AND state!='removed' ORDER BY id DESC LIMIT 1",
    )
    .bind(&key)
    .bind(movie.year)
    .fetch_optional(&db)
    .await
    .map_err(|_| DB)?;
    if let Some(id) = existing {
        drop(lock);
        return verify(db, id).await;
    }
    stream::preflight()?;
    let Json(library) = crate::cinema::library(axum::extract::Query(crate::cinema::Search {
        q: original,
        page: 0,
        match_only: false,
    }))
    .await?;
    let items = library["items"].as_array().ok_or(UPSTREAM)?;
    for i in items.iter().filter(|i| i["kind"] == "movie") {
        let provider_id = i["tmdb"].as_str().and_then(|s| s.parse::<u64>().ok());
        let same_id = movie.tmdb.is_some() && movie.tmdb == provider_id;
        let same_title = i["year"] == movie.year
            && i["title"]
                .as_str()
                .is_some_and(|s| stream::movie_key(s) == key);
        if same_id || same_title {
            if !same_id && movie.tmdb.is_some() && i["tmdb"].is_string() {
                return Err(REVIEW);
            }
            let item = i["id"]
                .as_str()
                .and_then(|s| s.strip_prefix("jf:"))
                .ok_or(UPSTREAM)?;
            return ready(item, stream::probe(item).await);
        }
    }
    if library["total"].as_u64().unwrap_or(0) > 100 {
        return Err(REVIEW);
    }
    let client = TorBox::new()?;
    let id = claim(&db, &movie, &client).await?;
    let Json(info) = super::inspect(State(db.clone()), Path(id)).await?;
    match info["transfer"]["state"].as_str() {
        Some("transferring") => return Ok(Json(json!({"state":"waiting"}))),
        Some("ready") => (),
        _ => return Err(StatusCode::CONFLICT),
    }
    let (_, file) = movie.choose(&info["files"]).ok_or(REVIEW)?;
    let (_, Json(row)) = stream::create(
        State(db.clone()),
        Json(stream::PublishMovie {
            transfer_id: id,
            file_id: file,
            title: movie.title,
            year: movie.year,
            authorized: true,
        }),
    )
    .await?;
    drop(lock);
    verify(db, row["id"].as_i64().ok_or(DB)?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_matching_feature() {
        let m = Movie {
            title: "Test Story".into(),
            year: 2024,
            tmdb: None,
            poll: false,
        };
        let file = json!({"id":0,"name":"folder/Test.Story.2024.1080p.mkv","size":500000000});
        assert_eq!(m.choose(&json!([file])), Some((4, 0)));
        assert!(m.choose(&json!([file, file])).is_none());
        for name in [
            "Another.Test.Story.2024.mkv",
            "Test.Story.2.2024.mp4",
            "Test.Story.1990.mp4",
            "Test.Story.2024.Sample.mkv",
            "Test.Story.2024.S01E02.mkv",
        ] {
            assert!(m.score(name).is_none());
        }
    }
}
