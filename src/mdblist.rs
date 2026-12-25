//! MDBList. One lookup brings IMDb, Rotten Tomatoes, Metacritic and Letterboxd scores, the age
//! Common Sense Media gives a title, its days at home, and the rest of its family.
//!
//! Its rules for a household: your own key, nothing kept for longer than a week, and nothing asked
//! before someone wants to see it.
use crate::{
    cinema::{client, provider, secret},
    known::{self, Answer, DAY, HOUR, Span, forget, keep, recall, tell},
    titles::{days, json_within, list, pause, text, today},
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const REST: &str = "mdblist/rest";
/// The page waits for scores, so a slow answer is left out.
const PATIENCE: Duration = Duration::from_secs(6);
const WEEK: Duration = Duration::from_secs(7 * 86_400);
/// Titles in one request.
const MOST: usize = 200;

fn token() -> Result<String, StatusCode> {
    secret("REQUEST_MDBLIST_API_KEY").or_else(|_| secret("MDBLIST_API_KEY"))
}
pub(crate) fn configured() -> bool {
    token().is_ok()
}

/// One question. None when MDBList doesn't know the title.
async fn ask(
    path: &str,
    more: &[(&str, &str)],
    ids: Option<&[u64]>,
) -> Result<Option<Value>, StatusCode> {
    let token = token()?;
    // A refused key or a used-up allowance isn't worth asking about again right away.
    if recall(REST).is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let url = provider("REQUEST_MDBLIST_API_URL", "https://api.mdblist.com/")?
        .join(path)
        .map_err(|_| BAD)?;
    let http = client()?;
    // MDBList takes its key in the address, so this request must never be logged.
    let request = match ids {
        Some(ids) => http.post(url).json(&json!({"ids":ids})),
        None => http.get(url).timeout(PATIENCE),
    };
    let mut response = request
        .query(&[("apikey", token.trim())])
        .query(more)
        .send()
        .await
        .map_err(|_| BAD)?;
    match response.status() {
        StatusCode::OK => json_within(&mut response, 8_000_000).await.map(Some),
        StatusCode::NOT_FOUND => Ok(None),
        StatusCode::BAD_REQUEST => Err(StatusCode::BAD_REQUEST),
        StatusCode::TOO_MANY_REQUESTS => {
            keep(REST.into(), &Value::Null, pause(response.headers()));
            Err(StatusCode::TOO_MANY_REQUESTS)
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            keep(REST.into(), &Value::Null, HOUR / 4);
            Err(StatusCode::UNAUTHORIZED)
        }
        _ => Err(BAD),
    }
}

/// Every source keeps its own scale: IMDb out of 10, Letterboxd out of 5, the others out of 100.
fn scores(data: &Value) -> Value {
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

fn years(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_f64().map(|n| n.round() as u64))
        .or_else(|| v.as_str()?.trim().trim_end_matches('+').parse().ok())
        .filter(|n| (1..=18).contains(n))
}
/// How old someone should be, and whether that is Common Sense Media's word for it.
fn suits(data: &Value) -> Option<(u64, bool)> {
    let guide = &data["parental"];
    years(&data["commonsense_media"]["common_sense"])
        .or_else(|| years(&guide["age"]).filter(|_| guide["source"] == "csm"))
        .or_else(|| years(&data["age_rating"]).filter(|_| data["commonsense"] == true))
        .map(|n| (n, true))
        .or_else(|| {
            years(&guide["age"])
                .or_else(|| years(&data["age_rating"]))
                .map(|n| (n, false))
        })
}
/// Who a title suits, and why. MDBList works an age out by itself where Common Sense Media has
/// none, and then the page says so.
fn age(data: &Value) -> Value {
    let Some((age, sure)) = suits(data) else {
        return Value::Null;
    };
    let (guide, said) = (&data["parental"], &data["commonsense_media"]);
    let parts: Vec<_> = ["violence", "nudity", "language", "drinking"]
        .into_iter()
        .filter_map(|key| {
            let part = list(&guide["categories"]).find(|c| c["key"] == key);
            let own = &said[&format!("parental_{key}")];
            let score = part
                .and_then(|p| p["score"].as_f64())
                .or_else(|| own.as_f64())
                .map(|n| n.round() as u64)
                .filter(|n| *n <= 5)?;
            Some(json!({"key":key,"score":score,
                "about":part.and_then(|p|text(&p["summary"],280))}))
        })
        .collect();
    let others = &guide["users_age"];
    json!({
        "age":age,
        "from":if sure {"csm"} else {
            match guide["source"].as_str() {Some("imdb")=>"imdb",Some("ai")=>"ai",_=>"mdblist"}
        },
        "pick":sure && said["common_sense_selection"]==true,
        "others":years(&others["age"]).map(|n|json!({"age":n,"votes":others["votes"].as_u64()})),
        "parts":parts,
    })
}
/// When a movie comes home: the first digital day, and its discs.
fn home(data: &Value) -> Value {
    let day = |v: &Value| text(v, 10).filter(|d| days(d).is_some());
    let first = day(&data["released"]);
    let fits = |d: &String| first.as_ref().is_none_or(|f| d >= f);
    let (digital, disc) = (&data["releases"]["digital"], &data["releases"]["physical"]);
    let on = day(&digital["date"])
        .or_else(|| day(&data["released_digital"]))
        .filter(fits);
    let pressed = day(&disc["date"]).filter(fits).map(|d| {
        json!({"on":d,"uhd":list(&disc["formats"]).any(|f|f=="4K"),"vision":disc["dolby_vision"]==true})
    });
    if on.is_none() && pressed.is_none() {
        return Value::Null;
    }
    json!({"on":on,"via":text(&digital["detail"],40),"disc":pressed})
}

/// Everything MDBList says about one title.
pub(crate) async fn about(imdb: &str, newest: bool) -> Result<Answer, StatusCode> {
    token()?;
    let imdb = imdb.to_owned();
    tell(&format!("mdblist/{imdb}"), newest, move || async move {
        let path = format!("imdb/any/{imdb}/");
        let more = [("append_to_response", "parental,releases,related,franchises")];
        let data = match ask(&path, &more, None).await {
            // The extras can change. The scores are worth a second question.
            Err(StatusCode::BAD_REQUEST) => ask(&path, &[], None).await,
            other => other,
        }?
        // It doesn't know this title. The others may.
        .unwrap_or_default();
        let since = |d: i64| days(&today()).unwrap_or(0) - d;
        let settled = text(&data["released"], 10)
            .and_then(|d| days(&d))
            .is_some_and(|d| since(d) > 365);
        let found = json!({"scores":scores(&data),"age":age(&data),"home":home(&data)});
        Ok((found, Span::within(if settled { WEEK } else { DAY }, WEEK)))
    })
    .await
}

/// What one title on a shelf needs: its age, and how Letterboxd likes it.
fn brief(data: &Value) -> Value {
    let liked = list(&data["ratings"]).find(|r| r["source"] == "letterboxd");
    let suits = suits(data);
    json!({
        "age":suits.map(|s|s.0),"sure":suits.is_some_and(|s|s.1),
        "liked":liked.and_then(|r|r["value"].as_f64()).filter(|n|(0.5..=5.0).contains(n)),
        "votes":liked.and_then(|r|r["votes"].as_u64()),
    })
}
/// The same for a whole shelf. Two hundred titles cost one request, and each is kept for a week.
pub(crate) async fn many(kind: &str, ids: &[u64]) -> Result<HashMap<u64, Value>, StatusCode> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    token()?;
    let key = |id: &u64| format!("brief/{kind}/{id}");
    let mut found = HashMap::new();
    let mut open: Vec<u64> = Vec::new();
    for id in ids {
        match known::fresh(&key(id)).await {
            Some(v) => drop(found.insert(*id, v)),
            None => open.push(*id),
        }
    }
    if open.is_empty() {
        return Ok(found);
    }
    // Two phones showing the same shelf ask once.
    let _mine = TURN.lock().await;
    let mut still = Vec::new();
    for id in open {
        match known::fresh(&key(&id)).await {
            Some(v) => drop(found.insert(id, v)),
            None if !still.contains(&id) => still.push(id),
            None => (),
        }
    }
    let path = format!("tmdb/{}/", if kind == "tv" { "show" } else { "movie" });
    let mut trouble = None;
    for part in still.chunks(MOST) {
        let answer = match trouble {
            None => ask(&path, &[], Some(part)).await,
            Some(why) => Err(why),
        };
        match answer {
            Ok(rows) => {
                let rows = rows.unwrap_or_default();
                // The number beside a title is MDBList's own. TMDB's is among its other ones.
                let own = |r: &Value| {
                    let n = &r["ids"]["tmdb"];
                    n.as_u64().or_else(|| n.as_str()?.parse().ok())
                };
                for id in part {
                    let row = list(&rows).find(|r| own(r) == Some(*id));
                    let v = row.map_or(Value::Null, brief);
                    let fresh = if v["age"].is_null() { DAY } else { WEEK };
                    known::put(&key(id), &v, Span::within(fresh, WEEK));
                    found.insert(*id, v);
                }
            }
            Err(why) => {
                trouble = Some(why);
                for id in part {
                    if let Some(v) = known::kept(&key(id)).await {
                        found.insert(*id, v);
                    }
                }
            }
        }
    }
    match trouble {
        Some(why) if found.is_empty() => Err(why),
        _ => Ok(found),
    }
}

#[derive(Deserialize)]
pub struct Shelf {
    ids: String,
}
/// Ages for the posters on screen, by TMDB number. Null for a title nobody gave one.
pub async fn ages(
    Path(kind): Path<String>,
    Query(shelf): Query<Shelf>,
) -> Result<Json<Value>, StatusCode> {
    if !matches!(kind.as_str(), "movie" | "tv") {
        return Err(StatusCode::NOT_FOUND);
    }
    let ids: Vec<u64> = shelf
        .ids
        .split(',')
        .map(|n| n.parse().ok().filter(|n| *n > 0))
        .collect::<Option<_>>()
        .filter(|ids: &Vec<u64>| ids.len() <= MOST)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let found = many(&kind, &ids).await?;
    Ok(Json(json!(
        found
            .into_iter()
            .map(|(id, v)| {
                let age = v["age"].is_u64().then(|| json!([v["age"], v["sure"]]));
                (id.to_string(), json!(age))
            })
            .collect::<HashMap<_, _>>()
    )))
}

/// Looks up one well-known show, for the checks in Settings.
pub(crate) async fn test() -> (bool, &'static str) {
    forget(REST);
    // A real question, or an answer from last week would hide a key that no longer works.
    known::drop("mdblist/tt0903747").await;
    match about("tt0903747", true).await {
        Ok(v) if v.value["scores"]["critics"].is_number() => (
            true,
            if v.value["age"]["from"] == "csm" {
                "Scores and Common Sense Media ages are working."
            } else {
                "Scores are working. Common Sense Media ages are missing from the answer."
            },
        ),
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
        let found = scores(&json!({"title":"A Film","score":70,"ratings":[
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
        assert_eq!(scores(&Value::Null), none);
        let found = scores(&json!({"ratings":[
            {"source":"imdb","value":null,"votes":null},{"source":"tomatoes","value":0,"votes":0},
            {"source":"metacritic","value":0},{"source":"letterboxd","value":70}]}));
        assert_eq!(found, none);
        // The worst film there is.
        let worst = scores(&json!({"ratings":[{"source":"tomatoes","value":0,"votes":61}]}));
        assert_eq!(worst["critics"], 0);
    }
    #[test]
    fn an_age_says_whose_it_is() {
        // As MDBList answers for a film Common Sense Media reviewed.
        let reviewed = json!({"commonsense":true,"age_rating":15,"commonsense_media":{"common_sense":15,
            "common_sense_selection":false,"parental_violence":4,"parental_nudity":2,"parental_language":3,"parental_drinking":2}});
        let found = age(&reviewed);
        assert_eq!((&found["age"], &found["from"]), (&json!(15), &json!("csm")));
        assert_eq!(
            found["parts"][0],
            json!({"key":"violence","score":4,"about":null})
        );
        assert_eq!(
            brief(&reviewed),
            json!({"age":15,"sure":true,"liked":null,"votes":null})
        );
        // The guide explains it, and other people have their say.
        let guide = |source: &str| {
            json!({"commonsense":source=="csm","age_rating":6,"parental":{"age":6,"source":source,
            "users_age":{"age":7,"label":"7+","votes":12},"categories":[
                {"key":"language","label":"Language","score":1,"level":"Mild","summary":"Nothing stronger than \"heck\"."},
                {"key":"violence","label":"Violence","score":2,"level":"Mild","summary":"A boat sinks."}]}})
        };
        let found = age(&guide("csm"));
        assert_eq!(found["others"], json!({"age":7,"votes":12}));
        assert_eq!(found["parts"][0]["about"], "A boat sinks.");
        assert_eq!(found["parts"].as_array().map(Vec::len), Some(2));
        // An estimate never passes for a review.
        assert_eq!(age(&guide("ai"))["from"], "ai");
        assert_eq!(brief(&guide("imdb"))["sure"], false);
        assert_eq!(
            age(&json!({"age_rating":"12+","commonsense":false}))["from"],
            "mdblist"
        );
        for none in [
            json!({}),
            json!({"age_rating":null,"commonsense":false}),
            json!({"age_rating":0}),
        ] {
            assert!(age(&none).is_null());
        }
    }
    #[test]
    fn a_film_comes_home() {
        let data = json!({"released":"2026-07-01","released_digital":"2026-09-02","releases":{
            "digital":{"date":"2026-09-01","detail":"Netflix"},
            "physical":{"date":"2026-10-06","detail":"4K, Blu-ray","formats":["4K","Blu-ray"],"dolby_vision":true,"upcoming":false}}});
        assert_eq!(
            home(&data),
            json!({"on":"2026-09-01","via":"Netflix","disc":{"on":"2026-10-06","uhd":true,"vision":true}})
        );
        // Before the cinemas is a mistake.
        assert!(home(&json!({"released":"2026-07-01","released_digital":"2026-06-01"})).is_null());
        assert_eq!(
            home(&json!({"released_digital":"2026-06-01"}))["on"],
            "2026-06-01"
        );
        assert!(home(&json!({"releases":{"digital":null,"physical":{"date":"soon"}}})).is_null());
    }
}
