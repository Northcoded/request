//! Recommendations. Lists worth trusting are read once a day and kept here, so a page never waits
//! for them. What suits this household is worked out in the app, which knows what was watched.
//!
//! Only titles, years and their order are kept from a list. Every title comes from TMDB.
use crate::{
    blogs::{self, Blog},
    cinema::{listed, secret, tmdb_titles},
    known::now,
    mdblist,
    titles::{list, with_kind},
};
use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
    time::Duration,
};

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
    /// A page that is a list by itself.
    page: Option<String>,
    director: Option<String>,
    #[serde(default)]
    titles: Vec<(String, u16)>,
    kind: Option<String>,
    /// A section of the films at the Internet Archive, or an empty name for the best known.
    archive: Option<String>,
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
/// A title's key and its card.
type Title = (String, String);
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

/// A title by its exact name, for lists found on the web. Something nobody has seen is more likely a
/// heading that happens to be a title too.
pub(crate) async fn exact(
    db: &SqlitePool,
    kind: &str,
    title: &str,
    year: i64,
) -> Result<Option<i64>, StatusCode> {
    let name = format!("{kind}!{}/{year}", plain(title));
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
    let data = listed(&format!("search/{kind}"), &[("query", title)]).await?;
    let id = same(&data, kind, title, year);
    if let Some(id) = id {
        // The answer has all a shelf needs, so nobody has to ask again.
        let row = list(&data["results"]).find(|r| r["id"].as_i64() == Some(id));
        let Json(cards) = tmdb_titles(&with_kind(&json!({"results":[row]}), kind))?;
        if let Some(card) = list(&cards).next() {
            put(db, kind, id, card.clone()).await?;
        }
    }
    sqlx::query("INSERT INTO recommendation_matches VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET tmdb=excluded.tmdb,at=excluded.at")
        .bind(name).bind(id).bind(now()).execute(db).await.map_err(|_| ERROR)?;
    Ok(id)
}
/// A book by its exact name and author. Open Library has its cover and a number to know it by.
pub(crate) async fn book(
    db: &SqlitePool,
    title: &str,
    author: &str,
) -> Result<Option<i64>, StatusCode> {
    let short = title.split([':', '(']).next().unwrap_or(title).trim();
    let family = plain(author.split_whitespace().last().unwrap_or_default());
    if short.is_empty() || family.is_empty() {
        return Ok(None);
    }
    let name = format!("book!{}/{family}", plain(short));
    let known: Option<(Option<i64>, i64)> =
        sqlx::query_as("SELECT tmdb,at FROM recommendation_matches WHERE name=?")
            .bind(&name)
            .fetch_optional(db)
            .await
            .map_err(|_| ERROR)?;
    if let Some((id, at)) = known
        && (id.is_some() || at > now() - 90 * DAY)
    {
        return Ok(id);
    }
    let base = crate::cinema::provider("REQUEST_OPENLIBRARY_API_URL", "https://openlibrary.org/")?;
    if base.scheme() == "https" {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let ask = crate::cinema::client()?
        .get(base.join("search.json").map_err(|_| ERROR)?)
        .header(
            "User-Agent",
            "Request/0.1 (https://github.com/Northcoded/request)",
        )
        .query(&[
            ("title", short),
            ("author", author),
            ("fields", "key,title,author_name,first_publish_year,cover_i"),
            ("limit", "5"),
        ]);
    let data: Value = serde_json::from_slice(&crate::cinema::bounded(ask, 1_000_000).await?)
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let found = list(&data["docs"]).find_map(|b| {
        let same = plain(b["title"].as_str()?.split([':', '(']).next()?) == plain(short);
        let by = list(&b["author_name"])
            .filter_map(Value::as_str)
            .find(|a| plain(a).ends_with(&family))?;
        let key = b["key"].as_str()?;
        let id: i64 = key.strip_prefix("/works/OL")?.strip_suffix('W')?.parse().ok()?;
        let cover = b["cover_i"].as_i64().filter(|c| *c > 0)?;
        same.then(|| (id, json!({"id":key,"kind":"book","title":b["title"],"author":by,"year":b["first_publish_year"],"poster":format!("/api/v1/books/cover/id/{cover}")})))
    });
    let id = found.as_ref().map(|f| f.0);
    if let Some((id, card)) = found {
        put(db, "book", id, card).await?;
    }
    sqlx::query("INSERT INTO recommendation_matches VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET tmdb=excluded.tmdb,at=excluded.at")
        .bind(name).bind(id).bind(now()).execute(db).await.map_err(|_| ERROR)?;
    Ok(id)
}
fn same(data: &Value, kind: &str, title: &str, year: i64) -> Option<i64> {
    let name = plain(title);
    let fields = if kind == "tv" {
        ["name", "original_name", "first_air_date"]
    } else {
        ["title", "original_title", "release_date"]
    };
    list(&data["results"])
        .filter(|r| r["adult"] != true && r["poster_path"].is_string())
        .filter(|r| r["vote_count"].as_i64().unwrap_or(0) >= 20)
        .filter(|r| {
            fields[..2]
                .iter()
                .any(|f| r[*f].as_str().is_some_and(|t| plain(t) == name))
        })
        .filter_map(|r| {
            let out: i64 = r[fields[2]].as_str()?.get(..4)?.parse().ok()?;
            // A show on this year's list may have started long ago.
            let fits = if kind == "tv" {
                out <= year + 1
            } else {
                (out - year).abs() < 2
            };
            fits.then_some((r["vote_count"].as_i64()?, r["id"].as_i64()?))
        })
        .max()
        .map(|m| m.1)
}
/// Has a card ready for a title.
pub(crate) async fn fill(db: &SqlitePool, kind: &str, id: i64) -> Result<bool, StatusCode> {
    let at: Option<i64> =
        sqlx::query_scalar("SELECT at FROM recommendation_cards WHERE kind=? AND tmdb=?")
            .bind(kind)
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(|_| ERROR)?;
    // Nothing about a book's card changes.
    if at.is_some_and(|at| kind == "book" || at > now() - 90 * DAY) {
        return Ok(true);
    }
    tokio::time::sleep(PAUSE).await;
    match card(kind, id).await {
        Ok(Some(card)) => {
            put(db, kind, id, card).await?;
            Ok(true)
        }
        // One page that won't open doesn't spoil a list.
        _ => Ok(at.is_some()),
    }
}
async fn put(db: &SqlitePool, kind: &str, id: i64, mut card: Value) -> Result<(), StatusCode> {
    // A shelf needs the first lines only.
    if let Some(text) = card["overview"].as_str().filter(|t| t.len() > 300) {
        let short: String = text.chars().take(280).collect();
        card["overview"] = json!(format!(
            "{}…",
            short.rsplit_once(' ').map_or(&*short, |s| s.0)
        ));
    }
    sqlx::query("INSERT INTO recommendation_cards VALUES(?,?,?,?) ON CONFLICT(kind,tmdb) DO UPDATE SET card=json_patch(card,excluded.card),at=excluded.at")
        .bind(kind).bind(id).bind(card.to_string()).bind(now()).execute(db).await.map_err(|_| ERROR)?;
    Ok(())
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
    } else if let Some(page) = source
        .page
        .as_ref()
        .filter(|_| source.kind.as_deref() == Some("book"))
    {
        let mut all = Vec::new();
        for (title, by) in blogs::books(page).await? {
            if let Some(id) = book(db, &title, &by).await? {
                all.push(("book".to_owned(), id, None));
            }
        }
        all
    } else if let Some(page) = &source.page {
        let mut all: Vec<(String, i64, Option<Value>)> = Vec::new();
        for (title, year) in blogs::list(page, &source.name).await? {
            if let Some(id) = exact(db, "movie", &title, year).await?
                && !all.iter().any(|t| t.1 == id)
            {
                all.push(("movie".to_owned(), id, None));
            }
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
    } else if let Some(section) = &source.archive {
        let said = crate::archive::films::said(db).await?;
        crate::archive::films::section(section, &said)
            .take(300)
            .map(|f| ("movie".to_owned(), f.id, None))
            .collect()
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
        .retain(|(kind, _, _)| matches!(kind.as_str(), "movie" | "tv" | "book"));
    // A long list shows other titles later. The first 200 cards are plenty.
    got.titles.truncate(
        if source.titles.is_empty() && source.page.is_none() && source.archive.is_none() {
            KEPT
        } else {
            300
        },
    );
    // An empty answer is more likely a hiccup than the end of a list.
    if got.titles.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut kept = Vec::new();
    for (kind, id, ready) in got.titles {
        match ready {
            Some(card) => put(db, &kind, id, card).await?,
            None => {
                if !fill(db, &kind, id).await? {
                    continue;
                }
            }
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

enum Next {
    List(&'static Source),
    Blog(&'static Blog),
}
async fn off(db: &SqlitePool) -> Result<HashSet<String>, StatusCode> {
    sqlx::query_scalar("SELECT source FROM recommendation_off")
        .fetch_all(db)
        .await
        .map(|v: Vec<String>| v.into_iter().collect())
        .map_err(|_| ERROR)
}
fn key(blog: &Blog) -> String {
    format!("blog/{}", blog.id)
}
/// With nothing else due, turns a page in one of the archives. They take turns.
async fn dig(db: &SqlitePool, off: &HashSet<String>) -> u64 {
    static TURN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let open: Vec<_> = blogs::all()
        .iter()
        .filter(|b| b.dig.is_some() && !off.contains(&key(b)))
        .collect();
    let turn = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut wait = 600;
    for n in 0..open.len() {
        let blog = open[(turn + n) % open.len()];
        let work = tokio::time::timeout(Duration::from_secs(480), blogs::dig(db, blog));
        match work.await {
            Ok(Ok(false)) => {}
            // A page every few seconds is no trouble to anyone.
            Ok(Ok(true)) => return if blogs::hurry() { 0 } else { 4 },
            // Someone who asks for a break gets one.
            Ok(Err(StatusCode::TOO_MANY_REQUESTS)) => wait = 1800,
            _ => return 60,
        }
    }
    wait
}
/// Reads the source that has waited longest, and says when to come back. Each is asked again a day
/// later. After trouble that is an hour, or a day for a blog, and what it said before stays up. One
/// that is turned off is left alone.
pub async fn pass(db: &SqlitePool) -> u64 {
    if secret("REQUEST_TMDB_TOKEN").is_err()
        || std::env::var("REQUEST_ENABLE_CINEMA").as_deref() != Ok("true")
    {
        return 600;
    }
    let Ok(off) = off(db).await else { return 60 };
    let checked: HashMap<String, i64> =
        sqlx::query_as("SELECT id,checked FROM recommendation_sources")
            .fetch_all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();
    let lists = sources()
        .iter()
        .filter(|s| s.ready())
        .map(|s| (s.id.clone(), Next::List(s)));
    let blogs = blogs::all()
        .iter()
        .filter(|b| b.feed.is_some())
        .map(|b| (key(b), Next::Blog(b)));
    // The lists come first the first time, so there is something to see soon.
    let next = lists
        .chain(blogs)
        .filter(|(id, _)| !off.contains(id))
        .filter(|(id, _)| checked.get(id).is_none_or(|at| *at <= now() - DAY))
        .min_by_key(|(id, _)| checked.get(id).copied().unwrap_or(0));
    let Some((id, next)) = next else {
        static SWEPT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
        if SWEPT.load(std::sync::atomic::Ordering::Relaxed) > now() - 3600 {
            return dig(db, &off).await;
        }
        SWEPT.store(now(), std::sync::atomic::Ordering::Relaxed);
        // MDBList asks that nothing of theirs is kept for longer than a week.
        for s in sources().iter().filter(|s| s.path.is_some()) {
            let _ = sqlx::query("DELETE FROM recommendation_picks WHERE source=? AND (SELECT fresh FROM recommendation_sources WHERE id=source)<?")
                .bind(&s.id).bind(now() - 7 * DAY).execute(db).await;
        }
        let _ = sqlx::query("DELETE FROM recommendation_cards WHERE kind<>'book' AND NOT EXISTS (SELECT 1 FROM recommendation_picks p WHERE p.kind=recommendation_cards.kind AND p.tmdb=recommendation_cards.tmdb)
            AND NOT EXISTS (SELECT 1 FROM blog_picks b WHERE b.kind=recommendation_cards.kind AND b.tmdb=recommendation_cards.tmdb)")
            .execute(db).await;
        return dig(db, &off).await;
    };
    let (done, again) = match next {
        Next::List(source) => (refresh(db, source).await, 3600),
        Next::Blog(blog) => {
            let work = tokio::time::timeout(Duration::from_secs(480), blogs::visit(db, blog));
            let done = match work.await {
                Ok(Ok(note)) => sqlx::query("INSERT INTO recommendation_sources VALUES(?1,?2,?2,?3,NULL) ON CONFLICT(id) DO UPDATE SET checked=?2,fresh=?2,note=?3,problem=NULL")
                    .bind(&id).bind(now()).bind(note).execute(db).await.map(|_| ()).map_err(|_| ERROR),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(StatusCode::GATEWAY_TIMEOUT),
            };
            (done, DAY)
        }
    };
    if let Err(e) = done {
        let problem = match e {
            StatusCode::NOT_FOUND => "This list is empty or gone.",
            StatusCode::TOO_MANY_REQUESTS => "Asked for a break. Request tries again later.",
            StatusCode::UNAUTHORIZED => "The key was refused.",
            StatusCode::FORBIDDEN => "It turns programs away.",
            StatusCode::UNPROCESSABLE_ENTITY => "Its feed couldn’t be read.",
            _ => "Didn’t answer. Request tries again later.",
        };
        let _ = sqlx::query("INSERT INTO recommendation_sources(id,checked,problem) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET checked=?2,problem=?3")
            .bind(&id).bind(now() - DAY + again).bind(problem).execute(db).await;
    }
    if blogs::hurry() { 0 } else { 2 }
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
    let off = off(&db).await?;
    let mut cards = serde_json::Map::new();
    let mut lists = Vec::new();
    // Some of a list, with the place each title has on it.
    let mut some = |all: &[(String, String)], turn: usize, most: usize| -> Vec<Value> {
        all.iter()
            .enumerate()
            .cycle()
            .skip(turn)
            .take(all.len().min(most))
            .map(|(place, (key, card))| {
                if !cards.contains_key(key)
                    && let Ok(card) = serde_json::from_str(card)
                {
                    cards.insert(key.clone(), card);
                }
                json!([key, place])
            })
            .collect()
    };
    let blogs: Vec<_> = blogs::all()
        .iter()
        .filter(|b| b.open() && !off.contains(&key(b)))
        .collect();
    let on = json!(blogs.iter().map(|b| &b.id).collect::<Vec<_>>()).to_string();
    // What several people put on their list of one year. The more of them, the higher.
    let years: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "WITH g AS (SELECT b.year,p.kind,p.tmdb,count(DISTINCT b.voice) AS n,avg(p.position) AS place FROM blog_picks p JOIN blog_posts b USING(url)
           WHERE b.year IS NOT NULL AND b.blog IN (SELECT value FROM json_each(?)) GROUP BY 1,2,3 HAVING n>1),
         r AS (SELECT *,row_number() OVER(PARTITION BY year,kind ORDER BY n DESC,place) AS k FROM g)
         SELECT r.year,r.kind,r.tmdb,c.card FROM r JOIN recommendation_cards c USING(kind,tmdb) WHERE k<=60 ORDER BY r.year DESC,r.kind='book',r.kind='tv',k",
    )
    .bind(&on).fetch_all(&db).await.map_err(|_| ERROR)?;
    let mut by_year: Vec<((i64, String), Vec<Title>)> = Vec::new();
    for (year, kind, id, card) in years {
        let title = (format!("{kind}:tmdb:{id}"), card);
        match by_year
            .last_mut()
            .filter(|y| y.0.0 == year && y.0.1 == kind)
        {
            Some(y) => y.1.push(title),
            None => by_year.push(((year, kind), vec![title])),
        }
    }
    let day = (now() / DAY) as usize;
    let recent = by_year.first().map_or(0, |y| y.0.0) - 2;
    for ((year, kind), all) in by_year.iter().filter(|(_, all)| all.len() > 2) {
        let what = match kind.as_str() {
            "tv" => "shows",
            "book" => "books",
            _ => "films",
        };
        // Older years show a dozen at a time, another dozen each day.
        let most = if *year < recent { 12 } else { SENT };
        lists.push(json!({"id":format!("year-{year}-{kind}"),"name":format!("Best {what} of {year}"),"short":format!("Best {what} of {year}"),
            "group":"Best of the year","note":"By how many lists agree.","total":all.len(),"picks":some(all, if all.len() > most { day * most % all.len() } else { 0 }, most)}));
    }
    // The titles that keep coming back, whoever makes the list.
    let voices: Vec<(String, i64, i64, String)> = sqlx::query_as(
        "WITH v AS (SELECT p.kind,p.tmdb,b.voice AS who FROM blog_picks p JOIN blog_posts b USING(url) WHERE b.blog IN (SELECT value FROM json_each(?1))
           UNION SELECT kind,tmdb,'list/'||source FROM recommendation_picks WHERE source NOT IN (SELECT source FROM recommendation_off)),
         g AS (SELECT kind,tmdb,count(*) AS n FROM v GROUP BY 1,2 HAVING n>4),
         r AS (SELECT *,row_number() OVER(PARTITION BY kind ORDER BY n DESC) AS k FROM g)
         SELECT r.kind,r.tmdb,r.n,c.card FROM r JOIN recommendation_cards c USING(kind,tmdb) WHERE k<=400 ORDER BY r.kind='book',r.kind='tv',k",
    )
    .bind(&on).fetch_all(&db).await.map_err(|_| ERROR)?;
    for (kind, what) in [("movie", "movies"), ("tv", "shows"), ("book", "books")] {
        let all: Vec<_> = voices
            .iter()
            .filter(|v| v.0 == kind)
            .take(60)
            .map(|v| (format!("{kind}:tmdb:{}", v.1), v.3.clone()))
            .collect();
        if all.len() > 9 {
            lists.push(json!({"id":format!("most-{kind}"),"name":format!("The {what} everyone lists"),"short":"On the most lists","group":"Best of",
                "note":"","total":all.len(),"picks":some(&all, if all.len() > SENT { day * SENT % all.len() } else { 0 }, SENT)}));
        }
    }
    for s in sources().iter().filter(|s| !off.contains(&s.id)) {
        let known = state.iter().find(|r| r.0 == s.id);
        let all = picks.remove(&s.id).unwrap_or_default();
        let turn = if all.len() > SENT {
            (now() / DAY) as usize * SENT % all.len()
        } else {
            0
        };
        lists.push(json!({
            "id":s.id,"name":s.name,"short":s.short,"group":s.group,
            "note":known.and_then(|k|k.2.as_deref()).unwrap_or(&s.note),
            "total":all.len(),"picks":some(&all, turn, SENT),
            "fresh":known.and_then(|k|k.1),"problem":known.and_then(|k|k.3.as_deref()),
            "needs":(!s.ready()).then_some("MDBList"),
        }));
    }
    // A site that collects other people's lists has no taste of its own to show.
    let blogs: Vec<_> = blogs.into_iter().filter(|b| !b.many()).collect();
    let alone = json!(blogs.iter().map(|b| &b.id).collect::<Vec<_>>()).to_string();
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "WITH r AS (SELECT b.blog,p.kind,p.tmdb,row_number() OVER(PARTITION BY b.blog ORDER BY b.found DESC,b.rowid,p.position) AS k
           FROM blog_picks p JOIN blog_posts b USING(url) WHERE b.blog IN (SELECT value FROM json_each(?)))
         SELECT r.blog,r.kind,r.tmdb,c.card FROM r JOIN recommendation_cards c USING(kind,tmdb) WHERE k<=60 ORDER BY r.blog,k",
    )
    .bind(&alone).fetch_all(&db).await.map_err(|_| ERROR)?;
    let mut written: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (blog, kind, id, card) in rows {
        let (list, key) = (
            written.entry(blog).or_default(),
            format!("{kind}:tmdb:{id}"),
        );
        if list.len() < SENT && !list.iter().any(|(k, _)| *k == key) {
            list.push((key, card));
        }
    }
    for b in blogs {
        let Some(all) = written.get(&b.id) else {
            continue;
        };
        let note = state
            .iter()
            .find(|r| r.0 == key(b))
            .and_then(|k| k.2.as_ref());
        lists.push(json!({"id":key(b),"name":b.name,"short":b.name,"group":b.group.as_deref().unwrap_or("Blogs"),"note":note,"total":all.len(),"picks":some(all, 0, SENT)}));
    }
    for (kind, id, n, _) in voices {
        if let Some(card) = cards.get_mut(&format!("{kind}:tmdb:{id}")) {
            card["lists"] = json!(n);
        }
    }
    let taste: Vec<(String, String)> =
        sqlx::query_as("SELECT key,verdict FROM taste ORDER BY at DESC LIMIT 5000")
            .fetch_all(&db)
            .await
            .map_err(|_| ERROR)?;
    let taste: HashMap<_, _> = taste.into_iter().collect();
    let ratings: Vec<String> = sqlx::query_scalar(
        "SELECT json_object(
        'id','tmdb:movie:'||tmdb,'kind','movie','tmdb',cast(tmdb AS TEXT),
        'title',title,'year',year,'poster',poster,'genreIds',json(genres),'halves',halves,'updated',updated)
        FROM movie_ratings ORDER BY updated DESC,tmdb",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| ERROR)?;
    let ratings = ratings
        .iter()
        .map(|s| serde_json::from_str::<Value>(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ERROR)?;
    Ok(Json(
        json!({"lists":lists,"cards":cards,"taste":taste,"ratings":ratings}),
    ))
}

/// What every list that is turned on is called, and the heading it stands under.
pub(crate) fn names() -> Vec<(String, String, String)> {
    let lists = sources()
        .iter()
        .map(|s| (s.id.clone(), s.name.clone(), s.group.clone()));
    let blogs = blogs::all()
        .iter()
        .filter(|b| b.open() && !b.many())
        .map(|b| {
            let group = b.group.as_deref().unwrap_or("Blogs");
            (key(b), b.name.clone(), group.into())
        });
    lists.chain(blogs).collect()
}

/// Everything that can be turned on and off, and how it is doing.
pub async fn choices(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let off = off(&db).await?;
    let state: Vec<Standing> =
        sqlx::query_as("SELECT id,fresh,note,problem FROM recommendation_sources")
            .fetch_all(&db)
            .await
            .map_err(|_| ERROR)?;
    let counts: HashMap<String, i64> = sqlx::query_as(
        "SELECT source,count(*) FROM recommendation_picks GROUP BY source UNION ALL
         SELECT 'blog/'||blog,count(DISTINCT p.kind||p.tmdb) FROM blog_picks p JOIN blog_posts USING(url) GROUP BY blog",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| ERROR)?
    .into_iter()
    .collect();
    let dug: HashMap<String, (i64, i64)> = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT blog,sum(done),count(*) FROM blog_posts GROUP BY blog",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| ERROR)?
    .into_iter()
    .map(|(blog, done, all)| (blog, (done, all)))
    .collect();
    let row = |id: String, name: &str, group: &str, about: Option<&str>, site: Option<&str>| {
        let known = state.iter().find(|r| r.0 == id);
        json!({"id":id,"name":name,"group":group,"on":!off.contains(&id),"site":site,"count":counts.get(&id).copied().unwrap_or(0),
            "about":known.and_then(|k|k.2.as_deref()).or(about),"fresh":known.and_then(|k|k.1),"problem":known.and_then(|k|k.3.as_deref())})
    };
    let mut rows: Vec<Value> = sources()
        .iter()
        .map(|s| {
            let mut r = row(s.id.clone(), &s.name, &s.group, Some(&s.note), None);
            if !s.ready() {
                r["problem"] = json!("Needs an MDBList key.");
            }
            r
        })
        .collect();
    rows.extend(blogs::all().iter().filter(|b| b.open()).map(|b| {
        let group = b.group.as_deref().unwrap_or("Blogs");
        let mut r = row(key(b), &b.name, group, None, Some(&b.site));
        if b.dig.is_some()
            && let Some((done, all)) = dug.get(&b.id)
        {
            r["read"] = json!(done);
            r["lists"] = json!(all);
        }
        r
    }));
    let closed: Vec<_> = blogs::all()
        .iter()
        .filter_map(|b| Some(json!({"name":b.name,"site":b.site,"why":b.why.as_deref()?})))
        .collect();
    Ok(Json(json!({"sources":rows,"closed":closed})))
}
#[derive(Deserialize)]
pub struct Switch {
    ids: Vec<String>,
    on: bool,
}
pub async fn choose(
    State(db): State<SqlitePool>,
    Json(switch): Json<Switch>,
) -> Result<StatusCode, StatusCode> {
    let known = |id: &String| {
        sources().iter().any(|s| s.id == *id)
            || blogs::all().iter().any(|b| b.open() && key(b) == *id)
    };
    if switch.ids.is_empty() || switch.ids.len() > 500 || !switch.ids.iter().all(known) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let ids = json!(switch.ids).to_string();
    let query = if switch.on {
        "DELETE FROM recommendation_off WHERE source IN (SELECT value FROM json_each(?))"
    } else {
        "INSERT OR IGNORE INTO recommendation_off SELECT value FROM json_each(?)"
    };
    sqlx::query(query)
        .bind(ids)
        .execute(&db)
        .await
        .map_err(|_| ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    tmdb: i64,
    // Zero explicitly removes the rating. Missing scores must not delete anything.
    halves: u8,
    title: String,
    year: Option<u16>,
    poster: Option<String>,
    #[serde(default)]
    genre_ids: Vec<u32>,
}

pub async fn rate(
    State(db): State<SqlitePool>,
    Json(r): Json<Rating>,
) -> Result<StatusCode, StatusCode> {
    if !(1..=999_999_999).contains(&r.tmdb)
        || r.halves > 10
        || r.title.trim().is_empty()
        || r.title.len() > 1600
        || r.genre_ids.len() > 64
        || r.year.is_some_and(|y| !(1800..=9999).contains(&y))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if r.halves == 0 {
        sqlx::query("DELETE FROM movie_ratings WHERE tmdb=?")
            .bind(r.tmdb)
            .execute(&db)
            .await
            .map_err(|_| ERROR)?;
    } else {
        // Only retain public artwork. Library links may expire or include private parameters.
        let poster = r.poster.filter(|s| {
            s.starts_with("https://image.tmdb.org/t/p/") && s.len() < 512 && !s.contains(['?', '#'])
        });
        sqlx::query("INSERT INTO movie_ratings(tmdb,halves,title,year,poster,genres) VALUES(?,?,?,?,?,?)
            ON CONFLICT(tmdb) DO UPDATE SET halves=excluded.halves,title=excluded.title,
            year=coalesce(excluded.year,year),poster=coalesce(excluded.poster,poster),
            genres=CASE WHEN excluded.genres='[]' THEN genres ELSE excluded.genres END,updated=unixepoch()")
            .bind(r.tmdb).bind(r.halves).bind(r.title.trim()).bind(r.year).bind(poster)
            .bind(json!(r.genre_ids).to_string()).execute(&db).await.map_err(|_|ERROR)?;
    }
    Ok(StatusCode::NO_CONTENT)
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
                s.page.is_some(),
                s.tmdb.is_some(),
                s.director.is_some(),
                !s.titles.is_empty(),
                s.archive.is_some(),
            ];
            assert_eq!(ways.iter().filter(|w| **w).count(), 1, "{}", s.id);
        }
    }
    #[test]
    fn a_name_from_the_web_has_to_fit() {
        let film = |id, title: &str, day: &str, votes| json!({"id":id,"title":title,"name":title,"release_date":day,"first_air_date":day,"vote_count":votes,"poster_path":"/a.jpg"});
        let data = json!({"results":[film(1, "Really", "2026-01-01", 3), film(2, "Wicker", "2026-01-01", 40), film(3, "The Pitt", "2025-01-09", 900)]});
        assert_eq!(same(&data, "movie", "really", 2026), None);
        assert_eq!(same(&data, "movie", "WICKER", 2026), Some(2));
        assert_eq!(same(&data, "movie", "Wicker", 2020), None);
        assert_eq!(same(&data, "tv", "The Pitt", 2027), Some(3));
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
