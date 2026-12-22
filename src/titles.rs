//! Cast, trailers, related titles and scores for one movie, series or person.
//! Shaped on the server, so the page gets a few kilobytes and never a key.
use crate::cinema::{bounded, client, secret, tmdb_titles};
use axum::{Json, extract::Path, http::StatusCode};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const HOUR: Duration = Duration::from_secs(3600);
type Cache = HashMap<String, (Instant, Duration, Value)>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

fn recall(key: &str) -> Option<Value> {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let (at, keep, value) = cache.get(key)?;
    (at.elapsed() < *keep).then(|| value.clone())
}
fn keep(key: String, value: &Value, time: Duration) {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 600 {
        cache.retain(|_, (at, keep, _)| at.elapsed() < *keep);
        if cache.len() >= 600 {
            cache.clear();
        }
    }
    cache.insert(key, (Instant::now(), time, value.clone()));
}

async fn tmdb(path: String, more: &str) -> Result<Value, StatusCode> {
    let token = secret("REQUEST_TMDB_TOKEN")?;
    let request = client()?
        .get(format!("https://api.themoviedb.org/3/{path}"))
        .bearer_auth(token.trim())
        .query(&[
            ("language", "en-CA"),
            ("include_video_language", "en"),
            ("append_to_response", more),
        ]);
    serde_json::from_slice(&bounded(request, 3_000_000).await?).map_err(|_| BAD)
}

fn text(v: &Value, max: usize) -> Option<String> {
    let s: String = v.as_str()?.trim().chars().take(max).collect();
    (!s.is_empty()).then_some(s)
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
/// TMDB image paths are a slash and a plain file name. Anything else is dropped.
fn picture(path: &Value, size: &str) -> Option<String> {
    let p = path.as_str()?;
    let plain = p.strip_prefix('/')?;
    plain
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        .then(|| format!("https://image.tmdb.org/t/p/{size}{p}"))
}

fn certificate(data: &Value) -> Option<String> {
    ["CA", "US"].iter().find_map(|country| {
        let movie = list(&data["release_dates"]["results"])
            .filter(|r| r["iso_3166_1"] == *country)
            .flat_map(|r| list(&r["release_dates"]))
            .find_map(|d| text(&d["certification"], 12));
        movie.or_else(|| {
            list(&data["content_ratings"]["results"])
                .filter(|r| r["iso_3166_1"] == *country)
                .find_map(|r| text(&r["rating"], 12))
        })
    })
}
fn trailer(data: &Value) -> Option<Value> {
    let score = |v: &Value| {
        (
            v["type"] == "Trailer",
            v["official"] == true,
            v["size"].as_u64().unwrap_or(0),
        )
    };
    let best = list(&data["videos"]["results"])
        .filter(|v| {
            v["site"] == "YouTube"
                && matches!(v["type"].as_str(), Some("Trailer" | "Teaser"))
                && v["key"].as_str().is_some_and(|k| {
                    k.len() == 11
                        && k.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
        })
        .max_by_key(|v| score(v))?;
    Some(json!({"key":best["key"],"name":text(&best["name"],120)}))
}
fn shape(data: &Value, kind: &str) -> Value {
    let credits = if data["aggregate_credits"].is_object() {
        &data["aggregate_credits"]
    } else {
        &data["credits"]
    };
    let cast: Vec<_> = list(&credits["cast"])
        .filter_map(|p| {
            let role = text(&p["character"], 90).or_else(|| text(&p["roles"][0]["character"], 90));
            Some(
                json!({"id":p["id"].as_u64()?,"name":text(&p["name"],90)?,"role":role,
                "photo":picture(&p["profile_path"],"w185")}),
            )
        })
        .take(16)
        .collect();
    let mut makers: Vec<String> = if kind == "tv" {
        list(&data["created_by"])
            .filter_map(|p| text(&p["name"], 90))
            .collect()
    } else {
        list(&credits["crew"])
            .filter(|p| p["job"] == "Director")
            .filter_map(|p| text(&p["name"], 90))
            .collect()
    };
    makers.dedup();
    makers.truncate(3);
    let related = tmdb_titles(&with_kind(&data["recommendations"], kind))
        .map(|Json(v)| v)
        .unwrap_or_else(|_| json!([]));
    let votes = data["vote_count"].as_u64().unwrap_or(0);
    json!({
        "tagline":text(&data["tagline"],200),
        "minutes":data["runtime"].as_u64().filter(|n|*n>0),
        "seasons":data["number_of_seasons"].as_u64().filter(|n|*n>0),
        "genres":list(&data["genres"]).filter_map(|g|text(&g["name"],40)).take(3).collect::<Vec<_>>(),
        "certificate":certificate(data),
        "makers":makers,
        "cast":cast,
        "trailer":trailer(data),
        "related":related,
        "imdb":text(&data["imdb_id"],12).or_else(||text(&data["external_ids"]["imdb_id"],12)),
        // A handful of votes says little, so leave the score out.
        "score":data["vote_average"].as_f64().filter(|n|*n>0. && votes>=20).map(|n|(n*10.).round()/10.),
        "votes":votes,
    })
}
/// Recommendations usually name their own type. Fill it in when they do not.
fn with_kind(list: &Value, kind: &str) -> Value {
    let mut list = list.clone();
    for row in list["results"].as_array_mut().into_iter().flatten() {
        if !row["media_type"].is_string() {
            row["media_type"] = json!(kind);
        }
    }
    list
}

pub async fn title(Path((kind, id)): Path<(String, u64)>) -> Result<Json<Value>, StatusCode> {
    let more = match kind.as_str() {
        "movie" => "credits,videos,release_dates,recommendations",
        "tv" => "aggregate_credits,videos,content_ratings,recommendations,external_ids",
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let key = format!("{kind}/{id}");
    if let Some(found) = recall(&key) {
        return Ok(Json(found));
    }
    let found = shape(&tmdb(key.clone(), more).await?, &kind);
    keep(key, &found, 12 * HOUR);
    Ok(Json(found))
}

fn person_shape(data: &Value) -> Value {
    let mut work: Vec<_> = list(&data["combined_credits"]["cast"])
        .chain(list(&data["combined_credits"]["crew"]).filter(|c| c["job"] == "Director"))
        .filter(|c| {
            // Talk shows and news would otherwise crowd out the actual work.
            let chat = list(&c["genre_ids"]).any(|g| matches!(g.as_u64(), Some(10763 | 10767)));
            let own = c["character"].as_str().is_some_and(|r| {
                r.starts_with("Self") || r.starts_with("Himself") || r.starts_with("Herself")
            });
            !chat && !own
        })
        .cloned()
        .collect();
    work.sort_by_key(|c| std::cmp::Reverse(c["vote_count"].as_u64().unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    work.retain(|c| seen.insert((c["media_type"].to_string(), c["id"].as_u64())));
    work.truncate(30);
    let titles = tmdb_titles(&json!({"results":work}))
        .map(|Json(v)| v)
        .unwrap_or_else(|_| json!([]));
    json!({"name":text(&data["name"],90),"photo":picture(&data["profile_path"],"w342"),
        "born":text(&data["birthday"],10),"died":text(&data["deathday"],10),
        "place":text(&data["place_of_birth"],120),"about":text(&data["biography"],700),
        "titles":titles})
}
pub async fn person(Path(id): Path<u64>) -> Result<Json<Value>, StatusCode> {
    let key = format!("person/{id}");
    if let Some(found) = recall(&key) {
        return Ok(Json(found));
    }
    let found = person_shape(&tmdb(key.clone(), "combined_credits").await?);
    keep(key, &found, 24 * HOUR);
    Ok(Json(found))
}

fn scores(data: &Value) -> Value {
    let real = |v: &Value, max: usize| text(v, max).filter(|s| s != "N/A");
    let from = |source: &str| {
        list(&data["Ratings"])
            .find(|r| r["Source"] == source)
            .and_then(|r| real(&r["Value"], 12))
    };
    let whole = |s: Option<String>, end: &str| {
        s.and_then(|s| s.strip_suffix(end)?.parse::<u64>().ok())
            .filter(|n| *n <= 100)
    };
    json!({
        "imdb":real(&data["imdbRating"],4).and_then(|s|s.parse::<f64>().ok()).filter(|n|(0.0..=10.0).contains(n)),
        "imdb_votes":real(&data["imdbVotes"],16).and_then(|s|s.replace(',',"").parse::<u64>().ok()),
        "critics":whole(from("Rotten Tomatoes"),"%"),
        "metacritic":whole(from("Metacritic"),"/100"),
        "awards":real(&data["Awards"],160),
    })
}
pub async fn ratings(Path(imdb): Path<String>) -> Result<Json<Value>, StatusCode> {
    let digits = imdb.strip_prefix("tt").ok_or(StatusCode::BAD_REQUEST)?;
    if !(7..=10).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let token = secret("REQUEST_OMDB_API_KEY")?;
    let key = format!("omdb/{imdb}");
    if let Some(found) = recall(&key) {
        return Ok(Json(found));
    }
    // A refused key or a used-up daily allowance is not worth asking about again right away.
    if recall("omdb/rest").is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    // OMDb only accepts its key in the address, so this request must never be logged.
    let mut response = client()?
        .get("https://www.omdbapi.com/")
        .query(&[("i", imdb.as_str()), ("apikey", token.trim())])
        .send()
        .await
        .map_err(|_| BAD)?;
    if response.status() == StatusCode::UNAUTHORIZED {
        keep("omdb/rest".into(), &Value::Null, HOUR / 4);
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    if !response.status().is_success() {
        return Err(BAD);
    }
    let mut raw = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| BAD)? {
        if raw.len() + chunk.len() > 200_000 {
            return Err(BAD);
        }
        raw.extend_from_slice(&chunk);
    }
    let data: Value = serde_json::from_slice(&raw).map_err(|_| BAD)?;
    let known = data["Response"] == "True";
    let found = scores(&data);
    keep(key, &found, if known { 24 * HOUR } else { HOUR });
    Ok(Json(found))
}

/// Looks up one public-domain film, for the test button in Settings.
pub(crate) async fn test_scores() -> (bool, &'static str) {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove("omdb/rest");
    match ratings(Path("tt0063350".into())).await {
        Ok(Json(v)) if v["imdb"].is_number() => (true, "OMDb scores are working."),
        Ok(_) => (false, "OMDb answered without a score. Try again later."),
        Err(StatusCode::SERVICE_UNAVAILABLE) => (
            false,
            "No key reached Request. Pass REQUEST_OMDB_API_KEY to the container and recreate it.",
        ),
        Err(StatusCode::TOO_MANY_REQUESTS) => (
            false,
            "OMDb refused the key. Check it, activate it from OMDb's email, or wait if the daily limit is used up.",
        ),
        Err(_) => (false, "OMDb can't be reached from the container."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_a_movie() {
        let v = shape(
            &json!({"runtime":109,"tagline":"A new kind.","vote_average":8.43,"vote_count":9000,"imdb_id":"tt0054215",
                "genres":[{"name":"Horror"}],
                "credits":{"cast":[{"id":7301,"name":"Anthony Perkins","character":"Norman Bates","profile_path":"/a.jpg"},
                                   {"id":2,"name":"","character":"x"},{"id":3,"name":"No Photo","profile_path":"/../x"}],
                           "crew":[{"job":"Director","name":"Alfred Hitchcock"},{"job":"Editor","name":"E"}]},
                "videos":{"results":[{"site":"YouTube","type":"Trailer","key":"bad key","official":true},
                    {"site":"YouTube","type":"Teaser","key":"aaaaaaaaaaa","official":true,"size":1080},
                    {"site":"YouTube","type":"Trailer","key":"bbbbbbbbbbb","official":false,"size":480},
                    {"site":"Vimeo","type":"Trailer","key":"ccccccccccc"}]},
                "release_dates":{"results":[{"iso_3166_1":"US","release_dates":[{"certification":""},{"certification":"R"}]}]},
                "recommendations":{"results":[{"id":5,"title":"The Birds","release_date":"1963-03-28"}]}}),
            "movie",
        );
        assert_eq!(v["cast"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["cast"][0]["photo"],
            "https://image.tmdb.org/t/p/w185/a.jpg"
        );
        assert!(v["cast"][1]["photo"].is_null());
        assert_eq!(v["makers"], json!(["Alfred Hitchcock"]));
        assert_eq!(v["trailer"]["key"], "bbbbbbbbbbb");
        assert_eq!((&v["certificate"], &v["score"]), (&json!("R"), &json!(8.4)));
        assert_eq!(v["related"][0]["id"], "tmdb:movie:5");
        assert!(shape(&json!({"vote_average":10.0,"vote_count":2}), "movie")["score"].is_null());
    }
    #[test]
    fn series_use_their_own_fields() {
        let v = shape(
            &json!({"number_of_seasons":3,"created_by":[{"name":"Jo"}],"external_ids":{"imdb_id":"tt1"},
                "aggregate_credits":{"cast":[{"id":1,"name":"A","roles":[{"character":"B"}]}]},
                "content_ratings":{"results":[{"iso_3166_1":"US","rating":"TV-MA"},{"iso_3166_1":"CA","rating":"14+"}]}}),
            "tv",
        );
        assert_eq!(v["cast"][0]["role"], "B");
        assert_eq!(
            (&v["certificate"], &v["imdb"]),
            (&json!("14+"), &json!("tt1"))
        );
    }
    #[test]
    fn missing_scores_stay_missing() {
        let v = scores(
            &json!({"imdbRating":"8.5","imdbVotes":"740,123","Awards":"N/A",
            "Ratings":[{"Source":"Rotten Tomatoes","Value":"97%"},{"Source":"Metacritic","Value":"N/A"}]}),
        );
        assert_eq!(
            (&v["imdb"], &v["critics"], &v["imdb_votes"]),
            (&json!(8.5), &json!(97), &json!(740123))
        );
        assert!(v["metacritic"].is_null() && v["awards"].is_null());
        assert!(scores(&json!({"Response":"False"}))["imdb"].is_null());
    }
    #[test]
    fn a_person_is_their_work_not_their_interviews() {
        let v = person_shape(&json!({"name":"Janet","combined_credits":{"cast":[
            {"id":1,"media_type":"tv","name":"Late Talk","genre_ids":[10767],"vote_count":999},
            {"id":2,"media_type":"movie","title":"Self Portrait","character":"Self","vote_count":999},
            {"id":3,"media_type":"movie","title":"Small","character":"A","vote_count":5},
            {"id":4,"media_type":"movie","title":"Big","character":"B","vote_count":500},
            {"id":4,"media_type":"movie","title":"Big","character":"C","vote_count":500}]}}));
        let names: Vec<_> = v["titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["title"].clone())
            .collect();
        assert_eq!(names, ["Big", "Small"]);
    }
}
