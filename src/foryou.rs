//! Recommendations. Lists worth trusting are read once a day and kept here, so a page never waits
//! for them. What suits this household is worked out in the app, which knows what was watched.
//!
//! Only titles, years and their order are kept from a list. Every title comes from TMDB.
use crate::{
    cinema::{listed, secret, tmdb_titles},
    known::now,
    mdblist,
    titles::{list, with_kind},
};
use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{collections::HashMap, sync::OnceLock, time::Duration};

const ERROR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const DAY: i64 = 86_400;
/// Titles kept from one list, and sent to a page at a time.
const KEPT: usize = 60;
const SENT: usize = 30;
/// Between questions, so nobody's limit is ever in sight.
const PAUSE: Duration = Duration::from_millis(120);

#[derive(Deserialize)]
struct Source {
    id: String,
    name: String,
    /// How a card says where it came from.
    short: String,
    group: String,
    note: String,
    /// One of these says where the titles are.
    path: Option<String>,
    tmdb: Option<String>,
    director: Option<String>,
    #[serde(default)]
    titles: Vec<(String, u16)>,
    kind: Option<String>,
}
fn sources() -> &'static [Source] {
    static ALL: OnceLock<Vec<Source>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("recommended.json")).expect("valid recommendations")
    })
}
impl Source {
    fn ready(&self) -> bool {
        self.path.is_none() || mdblist::configured()
    }
}

/// When a list last answered, what it says about itself, and what went wrong.
type Standing = (String, Option<i64>, Option<String>, Option<String>);
struct Found {
    /// Kind, TMDB number and the card when the list already had it.
    titles: Vec<(String, i64, Option<Value>)>,
    note: Option<String>,
}
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn found(cards: &Value) -> Vec<(String, i64, Option<Value>)> {
    list(cards)
        .filter_map(|c| {
            Some((
                c["kind"].as_str()?.to_owned(),
                c["tmdb"].as_str()?.parse().ok()?,
                Some(c.clone()),
            ))
        })
        .collect()
}

/// The film with this name and year. A near miss is no match: a remake would be the wrong film.
fn right(data: &Value, title: &str, year: u16) -> Option<i64> {
    let name = plain(title);
    let mut same: Vec<_> = list(&data["results"])
        .filter(|r| r["adult"] != true)
        .filter(|r| {
            ["title", "original_title"]
                .iter()
                .any(|f| r[*f].as_str().is_some_and(|t| plain(t) == name))
        })
        .filter_map(|r| {
            let out: i64 = r["release_date"].as_str()?.get(..4)?.parse().ok()?;
            let off = (out - i64::from(year)).abs();
            (off < 2).then_some((
                off,
                std::cmp::Reverse(r["vote_count"].as_i64().unwrap_or(0)),
                r["id"].as_i64()?,
            ))
        })
        .collect();
    same.sort();
    // TMDB may spell it differently. Then its best answer counts, if it is well known and from that year.
    same.first().map(|m| m.2).or_else(|| {
        let first = list(&data["results"]).next()?;
        (first["adult"] != true
            && first["vote_count"].as_u64().unwrap_or(0) >= 100
            && first["release_date"].as_str()?.get(..4)?.parse() == Ok(year))
        .then(|| first["id"].as_i64())?
    })
}
async fn matched(db: &SqlitePool, title: &str, year: u16) -> Result<Option<i64>, StatusCode> {
    let name = format!("{}/{year}", plain(title));
    let known: Option<(Option<i64>, i64)> =
        sqlx::query_as("SELECT tmdb,at FROM recommendation_matches WHERE name=?")
            .bind(&name)
            .fetch_optional(db)
            .await
            .map_err(|_| ERROR)?;
    if let Some((id, at)) = known
        && (id.is_some() || at > now() - 30 * DAY)
    {
        return Ok(id);
    }
    tokio::time::sleep(PAUSE).await;
    let data = listed("search/movie", &[("query", title)]).await?;
    let id = right(&data, title, year);
    sqlx::query("INSERT INTO recommendation_matches VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET tmdb=excluded.tmdb,at=excluded.at")
        .bind(name).bind(id).bind(now()).execute(db).await.map_err(|_| ERROR)?;
    Ok(id)
}

/// Films by one director that enough people have rated, best first, and what they average.
fn directed(credits: &Value) -> (Vec<Value>, Option<f64>) {
    let mut seen = std::collections::HashSet::new();
    let mut films: Vec<_> = list(&credits["crew"])
        .filter(|c| c["job"] == "Director" && c["media_type"] == "movie" && c["adult"] != true)
        .filter(|c| c["vote_count"].as_u64().unwrap_or(0) >= 100)
        // Shorts and documentaries about themselves aren't what someone means by their films.
        .filter(|c| seen.insert(c["id"].as_u64()))
        .cloned()
        .collect();
    let score = |c: &Value| c["vote_average"].as_f64().unwrap_or(0.0);
    films.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let average = (films.len() > 3)
        .then(|| films.iter().map(score).sum::<f64>() / films.len() as f64)
        .map(|n| (n * 10.0).round() / 10.0);
    (films, average)
}

async fn read(db: &SqlitePool, source: &Source) -> Result<Found, StatusCode> {
    let mut note = None;
    let titles = if let Some(path) = &source.path {
        // MDBList has names and posters. The rest of the card comes from TMDB below.
        found(&mdblist::collection(path).await?)
            .into_iter()
            .map(|(kind, id, _)| (kind, id, None))
            .collect()
    } else if let Some(path) = &source.tmdb {
        let kind = source.kind.as_deref().unwrap_or("movie");
        let mut all = Vec::new();
        for page in ["1", "2", "3"] {
            let data = listed(path, &[("page", page)]).await?;
            let Json(cards) = tmdb_titles(&with_kind(&data, kind))?;
            let more = data["total_pages"].as_u64().unwrap_or(1) > page.parse().unwrap_or(1);
            all.extend(found(&cards));
            if !more {
                break;
            }
            tokio::time::sleep(PAUSE).await;
        }
        all
    } else if let Some(name) = &source.director {
        let people = listed("search/person", &[("query", name)]).await?;
        let id = list(&people["results"])
            .filter(|p| p["adult"] != true && p["known_for_department"] == "Directing")
            .find(|p| p["name"].as_str().is_some_and(|n| plain(n) == plain(name)))
            .and_then(|p| p["id"].as_u64())
            .ok_or(StatusCode::NOT_FOUND)?;
        let credits = listed(&format!("person/{id}/combined_credits"), &[]).await?;
        let (films, average) = directed(&credits);
        note = average.map(|n| format!("{} films, {n:.1} on average at TMDB.", films.len()));
        let Json(cards) = tmdb_titles(&json!({"results":films}))?;
        found(&cards)
    } else {
        let mut all = Vec::new();
        for (title, year) in &source.titles {
            if let Some(id) = matched(db, title, *year).await? {
                all.push(("movie".to_owned(), id, None));
            }
        }
        all
    };
    Ok(Found { titles, note })
}

/// A card as every other shelf has it, from a title's own page at TMDB.
async fn card(kind: &str, id: i64) -> Result<Option<Value>, StatusCode> {
    let mut page = listed(&format!("{kind}/{id}"), &[]).await?;
    page["genre_ids"] = list(&page["genres"]).map(|g| g["id"].clone()).collect();
    let minutes = page["runtime"].as_u64().filter(|n| *n > 0);
    let Json(cards) = tmdb_titles(&with_kind(&json!({"results":[page]}), kind))?;
    Ok(list(&cards).next().cloned().map(|mut c| {
        c["minutes"] = json!(minutes);
        c
    }))
}

async fn refresh(db: &SqlitePool, source: &Source) -> Result<(), StatusCode> {
    let mut got = read(db, source).await?;
    got.titles
        .retain(|(kind, _, _)| matches!(kind.as_str(), "movie" | "tv"));
    // A long list shows other titles later. The first 200 cards are plenty.
    got.titles
        .truncate(if source.titles.is_empty() { KEPT } else { 200 });
    // An empty answer is more likely a hiccup than the end of a list.
    if got.titles.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut kept = Vec::new();
    for (kind, id, ready) in got.titles {
        let at: Option<i64> =
            sqlx::query_scalar("SELECT at FROM recommendation_cards WHERE kind=? AND tmdb=?")
                .bind(&kind)
                .bind(id)
                .fetch_optional(db)
                .await
                .map_err(|_| ERROR)?;
        let fresh = match ready {
            Some(card) => Some(card),
            None if at.is_some_and(|at| at > now() - 90 * DAY) => None,
            None => {
                tokio::time::sleep(PAUSE).await;
                match card(&kind, id).await {
                    Ok(Some(card)) => Some(card),
                    // One page that won't open doesn't spoil a list.
                    _ if at.is_some() => None,
                    _ => continue,
                }
            }
        };
        if let Some(mut card) = fresh {
            // A shelf needs the first lines only.
            if let Some(text) = card["overview"].as_str().filter(|t| t.len() > 300) {
                let short: String = text.chars().take(280).collect();
                card["overview"] = json!(format!(
                    "{}…",
                    short.rsplit_once(' ').map_or(&*short, |s| s.0)
                ));
            }
            sqlx::query("INSERT INTO recommendation_cards VALUES(?,?,?,?) ON CONFLICT(kind,tmdb) DO UPDATE SET card=json_patch(card,excluded.card),at=excluded.at")
                .bind(&kind).bind(id).bind(card.to_string()).bind(now()).execute(db).await.map_err(|_| ERROR)?;
        }
        kept.push(json!([kind, id]));
    }
    if kept.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut tx = db.begin().await.map_err(|_| ERROR)?;
    sqlx::query("INSERT INTO recommendation_sources VALUES(?1,?2,?2,?3,NULL) ON CONFLICT(id) DO UPDATE SET checked=?2,fresh=?2,note=?3,problem=NULL")
        .bind(&source.id).bind(now()).bind(got.note).execute(&mut *tx).await.map_err(|_| ERROR)?;
    sqlx::query("DELETE FROM recommendation_picks WHERE source=?")
        .bind(&source.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
    sqlx::query("INSERT INTO recommendation_picks SELECT ?,key,json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?)")
        .bind(&source.id).bind(json!(kept).to_string()).execute(&mut *tx).await.map_err(|_| ERROR)?;
    tx.commit().await.map_err(|_| ERROR)
}

/// Reads the list that has waited longest, and says when to come back. A list is asked again a day
/// later. After trouble that is an hour, and what it said before stays up.
pub async fn pass(db: &SqlitePool) -> u64 {
    if secret("REQUEST_TMDB_TOKEN").is_err()
        || std::env::var("REQUEST_ENABLE_CINEMA").as_deref() != Ok("true")
    {
        return 600;
    }
    let checked: HashMap<String, i64> =
        sqlx::query_as("SELECT id,checked FROM recommendation_sources")
            .fetch_all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();
    let due = |s: &&Source| checked.get(&s.id).is_none_or(|at| *at <= now() - DAY);
    let next = sources()
        .iter()
        .filter(|s| s.ready())
        .filter(due)
        .min_by_key(|s| checked.get(&s.id).copied().unwrap_or(0));
    let Some(source) = next else {
        // MDBList asks that nothing of theirs is kept for longer than a week.
        for s in sources().iter().filter(|s| s.path.is_some()) {
            let _ = sqlx::query("DELETE FROM recommendation_picks WHERE source=? AND (SELECT fresh FROM recommendation_sources WHERE id=source)<?")
                .bind(&s.id).bind(now() - 7 * DAY).execute(db).await;
        }
        let _ = sqlx::query("DELETE FROM recommendation_cards WHERE NOT EXISTS (SELECT 1 FROM recommendation_picks p WHERE p.kind=recommendation_cards.kind AND p.tmdb=recommendation_cards.tmdb)")
            .execute(db).await;
        return 600;
    };
    if let Err(e) = refresh(db, source).await {
        let problem = match e {
            StatusCode::NOT_FOUND => "This list is empty or gone.",
            StatusCode::TOO_MANY_REQUESTS => "Asked for a break. Request tries again in an hour.",
            StatusCode::UNAUTHORIZED => "The key was refused.",
            _ => "Didn’t answer. Request tries again in an hour.",
        };
        let _ = sqlx::query("INSERT INTO recommendation_sources(id,checked,problem) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET checked=?2,problem=?3")
            .bind(&source.id).bind(now() - DAY + 3600).bind(problem).execute(db).await;
    }
    2
}

/// Every list with some of its titles, and what the household said about them. A long list shows
/// another part each day.
pub async fn feed(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let state: Vec<Standing> =
        sqlx::query_as("SELECT id,fresh,note,problem FROM recommendation_sources")
            .fetch_all(&db)
            .await
            .map_err(|_| ERROR)?;
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT p.source,p.kind,p.tmdb,c.card FROM recommendation_picks p JOIN recommendation_cards c USING(kind,tmdb) ORDER BY p.source,p.position",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| ERROR)?;
    let mut picks: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (source, kind, id, card) in rows {
        picks
            .entry(source)
            .or_default()
            .push((format!("{kind}:tmdb:{id}"), card));
    }
    let mut cards = serde_json::Map::new();
    let mut lists = Vec::new();
    for s in sources() {
        let known = state.iter().find(|r| r.0 == s.id);
        let all = picks.remove(&s.id).unwrap_or_default();
        let turn = if all.len() > SENT {
            (now() / DAY) as usize * SENT % all.len()
        } else {
            0
        };
        let keys: Vec<_> = all
            .iter()
            .enumerate()
            .cycle()
            .skip(turn)
            .take(all.len().min(SENT))
            .map(|(place, (key, card))| {
                if !cards.contains_key(key)
                    && let Ok(card) = serde_json::from_str(card)
                {
                    cards.insert(key.clone(), card);
                }
                json!([key, place])
            })
            .collect();
        lists.push(json!({
            "id":s.id,"name":s.name,"short":s.short,"group":s.group,
            "note":known.and_then(|k|k.2.as_deref()).unwrap_or(&s.note),
            "total":all.len(),"picks":keys,
            "fresh":known.and_then(|k|k.1),"problem":known.and_then(|k|k.3.as_deref()),
            "needs":(!s.ready()).then_some("MDBList"),
        }));
    }
    let taste: Vec<(String, String)> =
        sqlx::query_as("SELECT key,verdict FROM taste ORDER BY at DESC LIMIT 5000")
            .fetch_all(&db)
            .await
            .map_err(|_| ERROR)?;
    let taste: HashMap<_, _> = taste.into_iter().collect();
    Ok(Json(json!({"lists":lists,"cards":cards,"taste":taste})))
}

#[derive(Deserialize)]
pub struct Verdict {
    key: String,
    title: String,
    /// Nothing takes it back.
    verdict: Option<String>,
}
pub async fn say(
    State(db): State<SqlitePool>,
    Json(said): Json<Verdict>,
) -> Result<StatusCode, StatusCode> {
    if !matches!(said.key.split_once(':'),Some(("movie"|"tv"|"book",id)) if !id.trim().is_empty())
        || said.key.len() > 1600
        || said.title.trim().is_empty()
        || said.title.len() > 1600
        || !matches!(said.verdict.as_deref(), None | Some("more" | "seen"))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let query = match said.verdict {
        Some(verdict) => sqlx::query("INSERT INTO taste(key,title,verdict) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET verdict=excluded.verdict,at=unixepoch()")
            .bind(said.key).bind(said.title).bind(verdict),
        None => sqlx::query("DELETE FROM taste WHERE key=?").bind(said.key),
    };
    query.execute(&db).await.map_err(|_| ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_list_has_one_place_to_look() {
        let mut ids = std::collections::HashSet::new();
        for s in sources() {
            assert!(ids.insert(&s.id), "{} twice", s.id);
            let ways = [
                s.path.is_some(),
                s.tmdb.is_some(),
                s.director.is_some(),
                !s.titles.is_empty(),
            ];
            assert_eq!(ways.iter().filter(|w| **w).count(), 1, "{}", s.id);
        }
    }
    #[test]
    fn a_remake_is_not_a_match() {
        let data = json!({"results":[
            {"id":1,"title":"The Killing","release_date":"2011-01-01","vote_count":900},
            {"id":2,"title":"The Killing","release_date":"1956-06-06","vote_count":50},
            {"id":3,"title":"The Killing Fields","release_date":"1956-06-06","vote_count":999},
            {"id":4,"title":"Bande à part","original_title":"Bande à part","release_date":"1964-08-05"}]});
        assert_eq!(right(&data, "The Killing", 1956), Some(2));
        assert_eq!(right(&data, "The Killing", 1957), Some(2));
        assert_eq!(right(&data, "The Killing", 1990), None);
        assert_eq!(right(&data, "Bande a part", 1964), None);
        let spelled = json!({"results":[{"id":5,"title":"Around the World in 80 Days","release_date":"1956-10-17","vote_count":400}]});
        assert_eq!(
            right(&spelled, "Around the World in Eighty Days", 1956),
            Some(5)
        );
        assert_eq!(
            right(&spelled, "Around the World in Eighty Days", 2004),
            None
        );
    }
    #[test]
    fn a_director_is_judged_by_films_people_saw() {
        let film = |id, score, votes, job: &str| json!({"id":id,"title":"F","media_type":"movie","job":job,"vote_average":score,"vote_count":votes});
        let (films, average) = directed(&json!({"crew":[
            film(1, 7.0, 500, "Director"), film(1, 7.0, 500, "Director"), film(2, 9.0, 500, "Director"),
            film(3, 8.0, 500, "Director"), film(4, 8.0, 500, "Director"), film(5, 1.0, 3, "Director"), film(6, 1.0, 500, "Writer")]}));
        assert_eq!(
            films
                .iter()
                .map(|f| f["id"].as_i64().unwrap())
                .collect::<Vec<_>>(),
            [2, 3, 4, 1]
        );
        assert_eq!(average, Some(8.0));
    }
}
