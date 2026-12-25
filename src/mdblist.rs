//! Scores from MDBList. One lookup brings IMDb, Rotten Tomatoes, Metacritic and Letterboxd,
//! which matters most for shows, where OMDb often has only IMDb's.
use crate::{
    cinema::{client, provider, secret},
    titles::{HOUR, forget, json_within, keep, list, pause, recall},
};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::time::Duration;

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const REST: &str = "mdblist/rest";
/// The page waits for scores, so a slow answer is left out.
const PATIENCE: Duration = Duration::from_secs(6);

fn token() -> Result<String, StatusCode> {
    secret("REQUEST_MDBLIST_API_KEY").or_else(|_| secret("MDBLIST_API_KEY"))
}
pub(crate) fn configured() -> bool {
    token().is_ok()
}

/// Every source keeps its own scale: IMDb out of 10, Letterboxd out of 5, the others out of 100.
fn shape(data: &Value) -> Value {
    let of = |source: &str| list(&data["ratings"]).find(|r| r["source"] == source);
    let value = |source: &str, most: f64| {
        let row = of(source)?;
        let n = row["value"].as_f64().filter(|n| (0.0..=most).contains(n))?;
        // Rotten Tomatoes does hand out a 0%. Elsewhere it means nobody voted.
        (n > 0.0 || source == "tomatoes" && row["votes"].as_u64().is_some_and(|v| v > 0))
            .then_some(n)
    };
    let tenths = |n: f64| (n * 10.0).round() / 10.0;
    json!({
        "imdb":value("imdb",10.0).map(tenths),
        "imdb_votes":of("imdb").and_then(|r|r["votes"].as_u64()),
        "critics":value("tomatoes",100.0).map(|n|n.round() as u64),
        "metacritic":value("metacritic",100.0).map(|n|n.round() as u64),
        "letterboxd":value("letterboxd",5.0).map(tenths),
    })
}

pub(crate) async fn scores(imdb: &str) -> Result<Value, StatusCode> {
    let token = token()?;
    let key = format!("mdblist/{imdb}");
    if let Some(found) = recall(&key) {
        return Ok(found);
    }
    // A refused key or a used-up allowance isn't worth asking about again right away.
    if recall(REST).is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let url = provider("REQUEST_MDBLIST_API_URL", "https://api.mdblist.com/")?
        .join(&format!("imdb/any/{imdb}/"))
        .map_err(|_| BAD)?;
    // MDBList takes its key in the address, so this request must never be logged.
    let mut response = client()?
        .get(url)
        .query(&[("apikey", token.trim())])
        .timeout(PATIENCE)
        .send()
        .await
        .map_err(|_| BAD)?;
    let found = match response.status() {
        StatusCode::OK => shape(&json_within(&mut response, 2_000_000).await?),
        // It doesn't know this title. The others may.
        StatusCode::NOT_FOUND => shape(&Value::Null),
        StatusCode::TOO_MANY_REQUESTS => {
            keep(REST.into(), &Value::Null, pause(response.headers()));
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            keep(REST.into(), &Value::Null, HOUR / 4);
            return Err(StatusCode::UNAUTHORIZED);
        }
        _ => return Err(BAD),
    };
    keep(key, &found, 24 * HOUR);
    Ok(found)
}

/// Looks up one well-known show, for the checks in Settings.
pub(crate) async fn test() -> (bool, &'static str) {
    forget(REST);
    match scores("tt0903747").await {
        Ok(v) if v["critics"].is_number() => {
            (true, "Rotten Tomatoes and Letterboxd scores are working.")
        }
        Ok(_) => (false, "MDBList answered without a score. Try again later."),
        Err(StatusCode::UNAUTHORIZED) => (
            false,
            "MDBList refused the key. Copy it again from mdblist.com, under Preferences.",
        ),
        Err(StatusCode::TOO_MANY_REQUESTS) => (
            false,
            "MDBList's daily allowance is used up. Scores come back tomorrow.",
        ),
        Err(_) => (false, "MDBList can't be reached from the container."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_source_keeps_its_scale() {
        let found = shape(&json!({"title":"A Film","score":70,"ratings":[
            {"source":"imdb","value":7.2,"score":72,"votes":359161},
            {"source":"metacritic","value":56,"score":56,"votes":40,"url":"/x"},
            {"source":"trakt","value":74,"score":74,"votes":16284},
            {"source":"tomatoes","value":68,"score":68,"votes":294,"url":"/m/x"},
            {"source":"popcorn","value":73,"score":73,"votes":2699,"url":"/m/x"},
            {"source":"letterboxd","value":3.52,"score":70,"votes":354165,"url":"/film/x/"}]}));
        assert_eq!(
            found,
            json!({"imdb":7.2,"imdb_votes":359161,"critics":68,"metacritic":56,"letterboxd":3.5})
        );
    }
    #[test]
    fn nothing_known_is_not_a_zero() {
        let none = json!({"imdb":null,"imdb_votes":null,"critics":null,"metacritic":null,"letterboxd":null});
        assert_eq!(shape(&Value::Null), none);
        let found = shape(&json!({"ratings":[
            {"source":"imdb","value":null,"votes":null},{"source":"tomatoes","value":0,"votes":0},
            {"source":"metacritic","value":0},{"source":"letterboxd","value":70}]}));
        assert_eq!(found, none);
        // The worst film there is.
        let worst = shape(&json!({"ratings":[{"source":"tomatoes","value":0,"votes":61}]}));
        assert_eq!(worst["critics"], 0);
    }
}
