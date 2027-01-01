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
    let request = request.query(&[("apikey", token.trim())]).query(more);
    let again = request.try_clone();
    let fine = |r: &reqwest::Result<reqwest::Response>| match r {
        Ok(r) => !r.status().is_server_error(),
        // It took long enough already.
        Err(e) => e.is_timeout(),
    };
    let mut answer = request.send().await;
    // A connection that went stale or a server that stumbled is fine a moment later.
    if !fine(&answer)
        && let Some(again) = again
    {
        tokio::time::sleep(Duration::from_millis(400)).await;
        answer = again.send().await;
    }
    let mut response = answer.map_err(|e| {
        if e.is_timeout() {
            StatusCode::GATEWAY_TIMEOUT
        } else {
            BAD
        }
    })?;
    match response.status() {
        StatusCode::OK => json_within(&mut response, 8_000_000)
            .await
            .map(Some)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY),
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
        // It was reached, and has trouble of its own.
        s if s.is_server_error() => Err(StatusCode::FAILED_DEPENDENCY),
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

/// MDBList points at TMDB's posters in several sizes. Only the file's name counts.
fn poster(v: &Value) -> Option<String> {
    let name = v.as_str()?.rsplit('/').next()?;
    let stem = name.strip_suffix(".jpg")?;
    ((1..=60).contains(&stem.len()) && stem.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| format!("https://image.tmdb.org/t/p/w500/{name}"))
}
/// A title out of one of MDBList's lists, as a card. The number beside it is MDBList's own, so
/// only one that is marked as TMDB's will do.
fn member(v: &Value) -> Option<Value> {
    let number = [
        &v["ids"]["tmdb"],
        &v["ids"]["tmdbid"],
        &v["tmdb_id"],
        &v["tmdbid"],
    ]
    .into_iter()
    .find_map(|n| n.as_u64().or_else(|| n.as_str()?.parse().ok()))
    .filter(|n| *n > 0)?;
    let kind = [&v["mediatype"], &v["media_type"], &v["type"]]
        .into_iter()
        .find_map(Value::as_str)?;
    let kind = match kind {
        "movie" => "movie",
        "show" | "tv" | "series" => "tv",
        _ => return None,
    };
    let title = text(&v["title"], 160).or_else(|| text(&v["name"], 160))?;
    let year = [&v["release_year"], &v["year"]]
        .into_iter()
        .find_map(Value::as_u64)
        .or_else(|| v["released"].as_str()?.get(..4)?.parse().ok());
    Some(
        json!({"id":format!("tmdb:{kind}:{number}"),"kind":kind,"tmdb":number.to_string(),
        "title":title,"year":year,"poster":poster(&v["poster"])}),
    )
}
/// The worlds a title belongs to, and what it came from or led to.
fn family(data: &Value) -> Value {
    let worlds: Vec<_> = list(&data["franchises"])
        // TMDB's film series has a shelf of its own already.
        .filter(|f| f["kind"] != "collection")
        .filter_map(|f| {
            let titles: Vec<_> = list(&f["items"]).filter_map(member).collect();
            let count = f["released_count"].as_u64().unwrap_or(0)
                + f["upcoming_count"].as_u64().unwrap_or(0);
            let name = text(&f["name"], 80).filter(|_| titles.len() > 1)?;
            Some(json!({"name":name,"list":f["list_id"].as_u64(),"count":count,"titles":titles}))
        })
        .take(3)
        .collect();
    let kin: Vec<_> = list(&data["related"])
        .filter_map(|r| {
            let mut card = member(r)?;
            let word = match r["relation"].as_str()? {
                "parent" => "The original",
                "based_on" => "Based on this",
                "prequel" => "Prequel",
                "sequel" => "Sequel",
                "spinoff" => "Spin-off",
                "adaptation" => "Adaptation",
                "side_story" => "Side story",
                "alternative" => "Another version",
                _ => return None,
            };
            card["tag"] = match card["year"].as_u64() {
                Some(year) => json!(format!("{word} · {year}")),
                None => json!(word),
            };
            Some(card)
        })
        .take(20)
        .collect();
    json!({"worlds":worlds,"kin":kin})
}
// Public list references from github.com/JahsiasWhite/mdblist-movie-tv-lists.
// Fetch only the selected list. No client-supplied URL or API key.
fn catalogue() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("curated.json")).expect("valid list directory")
    })
}
pub async fn directory() -> Json<Value> {
    Json(json!({"configured":configured(),"lists":catalogue()}))
}
fn picks(data: &Value) -> Value {
    let mut seen = std::collections::HashSet::new();
    let cards: Vec<_> = [data, &data["movies"], &data["shows"]]
        .into_iter()
        .flat_map(list)
        .filter(|row| row["adult"] != true && row["adult"] != 1)
        .filter_map(member)
        .filter(|c| seen.insert(c["id"].to_string()))
        .take(80)
        .collect();
    json!(cards)
}
pub async fn curated(
    Path((owner, slug)): Path<(String, String)>,
    known::Newest(newest): known::Newest,
) -> Result<Answer, StatusCode> {
    let key = format!("{owner}/{slug}");
    if !list(catalogue()).any(|r| r["path"] == key) {
        return Err(StatusCode::NOT_FOUND);
    }
    token()?;
    tell(&format!("curated/{key}"), newest, move || async move {
        Ok((collection(&key).await?, Span::within(DAY, WEEK)))
    })
    .await
}
/// What is on one of the lists above.
pub(crate) async fn collection(key: &str) -> Result<Value, StatusCode> {
    let data = ask(
        &format!("lists/{key}/items/"),
        &[
            ("append_to_response", "poster"),
            ("limit", "80"),
            ("unified", "true"),
        ],
        None,
    )
    .await?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok(picks(&data))
}

/// Every title of one world, in the order they came out.
pub(crate) async fn world(id: u64, newest: bool) -> Result<Answer, StatusCode> {
    token()?;
    tell(&format!("world/{id}"), newest, move || async move {
        let path = format!("lists/{id}/items");
        let more = [
            ("append_to_response", "poster"),
            ("limit", "200"),
            ("sort", "released"),
            ("order", "asc"),
        ];
        let data = match ask(&path, &more, None).await {
            Err(StatusCode::BAD_REQUEST) => ask(&path, &more[..2], None).await,
            other => other,
        }?
        .ok_or(StatusCode::NOT_FOUND)?;
        let mut titles: Vec<_> = [&data, &data["movies"], &data["shows"]]
            .into_iter()
            .flat_map(list)
            .filter_map(member)
            .collect();
        // Movies and shows come apart. Those without a year aren't out yet.
        titles.sort_by_key(|t| t["year"].as_u64().unwrap_or(9999));
        Ok((json!(titles), Span::within(6 * DAY, WEEK)))
    })
    .await
}

/// Everything MDBList says about one title.
pub(crate) async fn about(imdb: &str, newest: bool) -> Result<Answer, StatusCode> {
    token()?;
    let imdb = imdb.to_owned();
    tell(&format!("mdblist/{imdb}"), newest, move || async move {
        let path = format!("imdb/any/{imdb}/");
        // Release days are for movies only, and any of the extras can change. The scores are worth
        // another question.
        let mut data = Err(StatusCode::BAD_REQUEST);
        for extras in [
            "parental,related,franchises,releases",
            "parental,related,franchises",
            "",
        ] {
            let more = [("append_to_response", extras)];
            let more = if extras.is_empty() { &[][..] } else { &more };
            data = ask(&path, more, None).await;
            if !matches!(data, Err(StatusCode::BAD_REQUEST)) {
                break;
            }
        }
        let data = data?
        // It doesn't know this title. The others may.
        .unwrap_or_default();
        let since = |d: i64| days(&today()).unwrap_or(0) - d;
        let settled = text(&data["released"], 10)
            .and_then(|d| days(&d))
            .is_some_and(|d| since(d) > 365);
        let found = json!({"scores":scores(&data),"age":age(&data),"home":home(&data),"family":family(&data)});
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
    let mut said = about("tt0903747", true).await;
    for _ in 0..2 {
        if !matches!(
            said,
            Err(StatusCode::GATEWAY_TIMEOUT | StatusCode::FAILED_DEPENDENCY | BAD)
        ) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        said = about("tt0903747", true).await;
    }
    match said {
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
        Err(StatusCode::GATEWAY_TIMEOUT) => (
            false,
            "MDBList is very slow right now. Scores come back by themselves.",
        ),
        Err(StatusCode::UNPROCESSABLE_ENTITY) => (
            false,
            "MDBList answered, but not with anything Request can read. Try again later.",
        ),
        Err(StatusCode::FAILED_DEPENDENCY) => (
            false,
            "MDBList has trouble on its side. Scores come back by themselves.",
        ),
        Err(_) => (
            false,
            "api.mdblist.com can't be reached from the container. Check its DNS and any ad blocker.",
        ),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn curated_lists_use_provider_ids_and_filter_explicit_items() {
        assert!(
            super::list(super::catalogue())
                .any(|r| r["path"] == "slander2328/stoner-comedy-movies")
        );
        let rows = serde_json::json!([
          {"id":77,"title":"No TMDB ID","mediatype":"movie"},
          {"ids":{"tmdb":9},"title":"Movie","mediatype":"movie"},
          {"ids":{"tmdb":9},"title":"Show","mediatype":"show"},
          {"ids":{"tmdb":9},"title":"Repeat","mediatype":"movie"},
          {"ids":{"tmdb":10},"title":"Adult","mediatype":"movie","adult":1}
        ]);
        let found = super::picks(&rows);
        assert_eq!(found.as_array().unwrap().len(), 2);
        assert_eq!(found[1]["kind"], "tv");
    }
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
    fn a_title_finds_its_family() {
        let film = |n: u64, title: &str, year: u64| {
            json!({"id":n+900,"title":title,"type":"movie","year":year,"ids":{"tmdb":n,"imdb":"tt1"},
                "poster":"https://image.tmdb.org/t/p/original/abc1.jpg"})
        };
        let show = json!({"title":"A Show","mediatype":"show","release_year":2021,"ids":{"tmdb":"77"},"poster":"https://evil.example/../x.png",
            "relation":"spinoff","relation_label":"Spin-off"});
        let data = json!({"franchises":[
            {"name":"The Films","kind":"collection","list_id":1,"items":[film(1,"A",2001),film(2,"B",2003)]},
            {"name":"The Universe","kind":"universe","list_id":9,"released_count":30,"upcoming_count":2,"items":[film(1,"A",2001),show,{"title":"No number","type":"movie"}]},
            {"name":"Alone","kind":"universe","list_id":10,"items":[film(1,"A",2001)]}],
            "related":[show,{"title":"C","type":"movie","ids":{"tmdb":3},"relation":"cousin"}]});
        let found = family(&data);
        assert_eq!(found["worlds"].as_array().map(Vec::len), Some(1));
        let world = &found["worlds"][0];
        assert_eq!((&world["list"], &world["count"]), (&json!(9), &json!(32)));
        assert_eq!(
            world["titles"][0],
            json!({"id":"tmdb:movie:1","kind":"movie","tmdb":"1","title":"A","year":2001,
            "poster":"https://image.tmdb.org/t/p/w500/abc1.jpg"})
        );
        assert_eq!(
            found["kin"],
            json!([{"id":"tmdb:tv:77","kind":"tv","tmdb":"77","title":"A Show","year":2021,"poster":null,"tag":"Spin-off · 2021"}])
        );
        assert_eq!(family(&Value::Null), json!({"worlds":[],"kin":[]}));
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
