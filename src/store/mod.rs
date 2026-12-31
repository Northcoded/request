//! The household's own video store. It keeps running whether anyone looks or not: each time someone
//! does, it lives through the hours it missed. What it sells comes from the lists on For you.
mod sim;

use crate::{foryou, known::now};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sim::{AISLES, DECOR, EXTRAS, FRIEND, Film, GOALS, Report, Skill, Store, aisle_of, level};
use sqlx::SqlitePool;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex as Now, OnceLock},
};
use tokio::sync::Mutex;

const ERROR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
/// Seconds of real time in a store hour while it is open, and at night. A store day is an hour long.
const OPEN: i64 = 285;
const NIGHT: i64 = 15;
/// A store nobody has looked at for longer than this was closed for the rest of the time.
const AWAY: i64 = 14 * 86_400;
/// Between two people who want to be told what to watch.
const NEXT: i64 = 45;
const FIRST: usize = 40;
const SHOWN: usize = 120;

/// One store, so one change at a time.
static ONE: Mutex<()> = Mutex::const_new(());

struct List {
    id: String,
    name: String,
    group: String,
    films: Vec<i64>,
}
/// Every film on a list that is turned on.
#[derive(Default)]
struct Catalog {
    films: HashMap<i64, Film>,
    lists: Vec<List>,
    /// In a steady order, for what happens by chance.
    pool: Vec<Film>,
}
type Card = (
    i64,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<f64>,
);

async fn catalog(db: &SqlitePool) -> Result<Arc<Catalog>, StatusCode> {
    static KEPT: OnceLock<Now<(i64, Arc<Catalog>)>> = OnceLock::new();
    let kept = KEPT.get_or_init(Now::default);
    {
        let k = kept.lock().map_err(|_| ERROR)?;
        if !k.1.pool.is_empty() && now() - k.0 < 300 {
            return Ok(k.1.clone());
        }
    }
    let new = Arc::new(read(db).await?);
    *kept.lock().map_err(|_| ERROR)? = (now(), new.clone());
    Ok(new)
}
async fn read(db: &SqlitePool) -> Result<Catalog, StatusCode> {
    let cards: Vec<Card> = sqlx::query_as(
        "SELECT tmdb,json_extract(card,'$.title'),CAST(json_extract(card,'$.year') AS INTEGER),json_extract(card,'$.poster'),
           json_extract(card,'$.genreIds'),CAST(json_extract(card,'$.rating') AS REAL) FROM recommendation_cards WHERE kind='movie'",
    )
    .fetch_all(db)
    .await
    .map_err(|_| ERROR)?;
    let mut films: HashMap<i64, Film> = cards
        .into_iter()
        .filter_map(|(id, title, year, poster, genres, score)| {
            Some((
                id,
                Film {
                    id,
                    title: title?,
                    year: year.filter(|y| *y > 1870)?,
                    poster,
                    genres: genres
                        .and_then(|g| serde_json::from_str(&g).ok())
                        .unwrap_or_default(),
                    score: score.unwrap_or_default(),
                    ..Film::default()
                },
            ))
        })
        .collect();
    // Which list, who made it, the year it is about, and the film.
    let picks: Vec<(String, String, Option<i64>, i64)> = sqlx::query_as(
        "SELECT * FROM (SELECT source,'list/'||source,NULL,tmdb FROM recommendation_picks WHERE kind='movie' ORDER BY source,position)
         UNION ALL SELECT * FROM (SELECT 'blog/'||b.blog,b.voice,b.year,p.tmdb FROM blog_picks p JOIN blog_posts b USING(url)
           WHERE p.kind='movie' ORDER BY b.found DESC,b.rowid,p.position)",
    )
    .fetch_all(db)
    .await
    .map_err(|_| ERROR)?;
    let off: HashSet<String> = sqlx::query_scalar("SELECT source FROM recommendation_off")
        .fetch_all(db)
        .await
        .map_err(|_| ERROR)?
        .into_iter()
        .collect();
    let names: HashMap<String, (String, String)> = foryou::names()
        .into_iter()
        .map(|(id, name, group)| (id, (name, group)))
        .collect();
    let mut voices: HashMap<i64, HashSet<String>> = HashMap::new();
    let mut years: HashMap<(i64, i64), HashSet<String>> = HashMap::new();
    let mut on: HashMap<String, Vec<i64>> = HashMap::new();
    for (source, voice, year, id) in picks {
        if off.contains(&source) || !films.contains_key(&id) {
            continue;
        }
        if let Some(year) = year {
            years.entry((year, id)).or_default().insert(voice.clone());
        }
        voices.entry(id).or_default().insert(voice);
        if names.contains_key(&source) {
            let l = on.entry(source).or_default();
            if !l.contains(&id) && l.len() < 200 {
                l.push(id);
            }
        }
    }
    films.retain(|id, f| {
        f.lists = voices.get(id).map_or(0, |v| v.len() as u32);
        f.lists > 0
    });
    for (source, ids) in &on {
        for id in ids {
            if let (Some(f), Some(name)) = (films.get_mut(id), names.get(source))
                && f.on.len() < 3
            {
                f.on.push(name.0.clone());
            }
        }
    }
    for f in films.values_mut() {
        f.on.sort();
    }
    let ranked = |mut ids: Vec<(usize, i64)>| -> Vec<i64> {
        ids.sort_by_key(|(n, id)| (std::cmp::Reverse(*n), *id));
        ids.into_iter().take(200).map(|(_, id)| id).collect()
    };
    let mut lists = Vec::new();
    let most = ranked(voices.iter().map(|(id, v)| (v.len(), *id)).collect());
    if most.len() >= FIRST {
        lists.push(List {
            id: "most".into(),
            name: "The movies everyone lists".into(),
            group: "Best of".into(),
            films: most,
        });
    }
    // In the order they have on For you.
    for (id, name, group) in foryou::names() {
        if let Some(films) = on.remove(&id).filter(|f| f.len() > 4) {
            lists.push(List {
                id,
                name,
                group,
                films,
            });
        }
    }
    let mut about: Vec<i64> = years.keys().map(|k| k.0).collect();
    about.sort_unstable_by(|a, b| b.cmp(a));
    about.dedup();
    for year in about {
        let films = ranked(
            years
                .iter()
                .filter(|(k, v)| k.0 == year && v.len() > 1)
                .map(|(k, v)| (v.len(), k.1))
                .collect(),
        );
        if films.len() > 4 {
            lists.push(List {
                id: format!("year-{year}"),
                name: format!("Best films of {year}"),
                group: "Best of the year".into(),
                films,
            });
        }
    }
    let mut pool: Vec<Film> = films.values().cloned().collect();
    pool.sort_by_key(|f| f.id);
    Ok(Catalog { films, lists, pool })
}

async fn kept(db: &SqlitePool) -> Result<Option<(Store, i64)>, StatusCode> {
    let row: Option<(String, i64)> = sqlx::query_as("SELECT state,at FROM video_store WHERE id=1")
        .fetch_optional(db)
        .await
        .map_err(|_| ERROR)?;
    row.map(|(state, at)| Ok((serde_json::from_str(&state).map_err(|_| ERROR)?, at)))
        .transpose()
}
async fn keep(db: &SqlitePool, s: &Store, at: i64) -> Result<(), StatusCode> {
    let state = serde_json::to_string(s).map_err(|_| ERROR)?;
    sqlx::query("INSERT INTO video_store VALUES(1,?,?) ON CONFLICT(id) DO UPDATE SET state=excluded.state,at=excluded.at")
        .bind(state)
        .bind(at)
        .execute(db)
        .await
        .map_err(|_| ERROR)?;
    Ok(())
}
/// How long the hour that starts after this many lasts.
fn lasts(hour: i64) -> i64 {
    if hour.rem_euclid(sim::DAY) >= sim::OPENS {
        OPEN
    } else {
        NIGHT
    }
}
/// How many hours it missed, and where its clock stands after them.
fn missed(hour: i64, at: i64, now: i64) -> (i64, i64) {
    let start = at.max(now - AWAY);
    let (mut hours, mut clock) = (0, start);
    while clock + lasts(hour + hours) <= now {
        clock += lasts(hour + hours);
        hours += 1;
    }
    (hours, if hours > 0 { clock } else { at })
}
/// The store as it is this minute. The caller holds the lock.
async fn current(db: &SqlitePool, all: &Catalog) -> Result<Option<(Store, i64)>, StatusCode> {
    let Some((mut s, at)) = kept(db).await? else {
        return Ok(None);
    };
    let (hours, at) = missed(s.hour, at, now());
    if hours > 0 {
        s.this_year = this_year();
        at_home(db, &mut s).await?;
        for _ in 0..hours {
            s.tick(&all.pool);
        }
        keep(db, &s, at).await?;
    }
    if s.ask.is_none() && now() - s.asked_at >= NEXT {
        s.wonder();
        if s.ask.is_some() {
            keep(db, &s, at).await?;
        }
    }
    Ok(Some((s, at)))
}
async fn at_home(db: &SqlitePool, s: &mut Store) -> Result<(), StatusCode> {
    let seen: Vec<i64> = sqlx::query_scalar("SELECT tmdb FROM film_history")
        .fetch_all(db)
        .await
        .map_err(|_| ERROR)?;
    let rated: Vec<(i64, i64)> = sqlx::query_as("SELECT tmdb,halves FROM movie_ratings")
        .fetch_all(db)
        .await
        .map_err(|_| ERROR)?;
    s.at_home(&seen.into_iter().collect(), &rated.into_iter().collect());
    Ok(())
}
fn this_year() -> i64 {
    1970 + (now() as f64 / 31_556_952.0) as i64
}

fn shown(all: &Catalog, s: &Store, f: &Film) -> Value {
    // The lists may have changed since somebody asked for it.
    let f = all.films.get(&f.id).unwrap_or(f);
    let (low, high) = s.guess(f);
    json!({"id":f.id,"title":f.title,"year":f.year,"poster":f.poster,"aisle":aisle_of(&f.genres),"lists":f.lists,"on":f.on,
        "low":low,"high":high,"price":s.price_of(f),"deal":s.deals.contains(&f.id),"owned":s.tapes.iter().any(|t|t.film.id==f.id)})
}
fn lists(all: &Catalog) -> Vec<Value> {
    all.lists
        .iter()
        .map(|l| json!({"id":l.id,"name":l.name,"group":l.group,"films":l.films.len(),
            "posters":l.films.iter().filter_map(|id| all.films[id].poster.as_deref()).take(4).collect::<Vec<_>>()}))
        .collect()
}
fn whole(all: &Catalog, s: &Store, at: i64) -> Value {
    let (level, xp, need) = level(s.me.xp);
    let clubs = &s.league.clubs;
    let tapes: Vec<_> = s.tapes.iter().map(|t| json!({
        "id":t.film.id,"title":t.film.title,"year":t.film.year,"poster":t.film.poster,"aisle":aisle_of(&t.film.genres),"demand":t.appeal,"cult":t.cult,
        "home":t.home(),"binned":t.bin>0,"out":t.outs.len()+t.bin,"wear":(t.wear*100.0).round(),"rented":t.rented,"week":t.week,"last":t.last_week,"earned":t.earned,
        "worth":t.worth(),"pick":t.pick,"seen":t.seen,"fame":t.fame,"window":s.window_films.contains(&t.film.id)})).collect();
    let regulars: Vec<_> = s.regulars.iter().map(|r| json!({"name":r.name,"loves":r.loves,"bond":r.bond.round(),"friend":r.bond>=FRIEND,"visits":r.visits,"last":r.last})).collect();
    let wishes: Vec<_> = s
        .wishes
        .iter()
        .map(|w| json!({"who":w.who,"until":w.until,"film":shown(all,s,&w.film)}))
        .collect();
    let extras: Vec<_> = EXTRAS
        .iter()
        .map(|(id, name, what, price)| {
            let n = s.extras.iter().filter(|e| e == id).count() as i64;
            json!({"id":id,"name":name,"what":what,"price":price*(1+n),"have":n,"more":*id=="shelves"&&n<8||n==0})
        })
        .collect();
    let table: Vec<_> = s
        .table()
        .into_iter()
        .map(|n| {
            let c = &clubs[n];
            json!({"name":c.name,"you":n==0,"won":c.won,"drawn":c.drawn,"lost":c.lost,"rentals":c.rentals,"points":c.points()})
        })
        .collect();
    let goals: Vec<_> = GOALS
        .iter()
        .map(|(id, what, xp)| json!({"what":what,"xp":xp,"done":s.goals.iter().any(|g|g==id)}))
        .collect();
    let aisles: Vec<_> = AISLES.iter().map(|a| a.0).collect();
    let mut v = json!({
        "open":true,"name":s.name,"hour":s.hour,"next":(at+lasts(s.hour)-now()).clamp(1,OPEN),"tick":lasts(s.hour),"lit":s.is_open(),"cash":s.cash,"rep":s.rep.round(),
        "level":level,"xp":xp,"need":need,"points":s.me.points(),
        "skills":{"taste":s.me.taste,"haggle":s.me.haggle,"charm":s.me.charm,"hustle":s.me.hustle},
        "aisles":aisles,"tapes":tapes,"space":s.space(),"staff":s.staff,"applicants":s.applicants,"jobs":s.jobs(),"regulars":regulars,"wishes":wishes,
    });
    let week = Report {
        theirs: s.theirs(),
        rival: clubs[s.rival()].name.clone(),
        ..s.this_week.clone()
    };
    let more = json!({
        "window":s.window,"windowName":s.window_name,"windowSince":s.window_since,"prices":[s.price_new,s.price_old],"rent":s.rent(),"wages":s.wages(),"extras":extras,
        "league":{"name":s.league_name(),"tier":s.league.tier,"season":s.league.season,"round":s.league.round,"rounds":sim::ROUNDS,"rival":clubs[s.rival()].name,"table":table},
        "week":week,"weeks":s.weeks,"mail":s.mail,"ticker":s.ticker,"trophies":s.trophies,"goals":goals,
        "busy":s.hour<s.buzz_until,"quiet":s.hour<s.slump_until,"shift":s.can_shift(),
    });
    let decor: Vec<_> = DECOR
        .iter()
        .map(|(kind, id, name, price)| {
            let own = *price == 0 || s.look.owned.contains(&format!("{kind}:{id}"));
            json!({"kind":kind,"id":id,"name":name,"price":price,"own":own})
        })
        .collect();
    // How it is going stays a secret until the week is over, all but the count.
    let mine = s.mine.as_ref().map(|m| {
        json!({"id":m.film.id,"title":m.film.title,"year":m.film.year,"poster":m.film.poster,"rented":m.rented,"until":m.since+sim::WEEK})
    });
    let ask = s.ask.as_ref().map(|a| {
        let options: Vec<_> = a
            .options
            .iter()
            .filter_map(|id| s.tapes.iter().find(|t| t.film.id == *id))
            .map(|t| json!({"id":t.film.id,"title":t.film.title,"poster":t.film.poster}))
            .collect();
        json!({"id":a.id,"who":a.who,"loves":a.loves,"mood":a.mood,"options":options})
    });
    let floor = json!({
        "mine":mine,"canBring":s.can_bring(),"brought":s.brought,"craze":s.craze.filter(|c| c.1 > s.hour).map(|c| c.0),"ask":ask,"visits":s.visits,
        "look":{"walls":s.look.walls,"carpet":s.look.carpet,"sign":s.look.sign,"posters":s.look.posters,
            "things":s.look.owned.iter().filter_map(|o| o.strip_prefix("thing:")).collect::<Vec<_>>()},"decor":decor,
    });
    for part in [more, floor] {
        if let (Some(v), Value::Object(part)) = (v.as_object_mut(), part) {
            v.extend(part);
        }
    }
    v
}

pub async fn view(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let all = catalog(&db).await?;
    let _one = ONE.lock().await;
    Ok(Json(match current(&db, &all).await? {
        Some((s, at)) => whole(&all, &s, at),
        None => json!({"open":false,"lists":lists(&all)}),
    }))
}

#[derive(Deserialize)]
pub struct Look {
    list: Option<String>,
    #[serde(default)]
    q: String,
}
/// The lists to buy from, or what is on one of them.
pub async fn market(
    State(db): State<SqlitePool>,
    Query(look): Query<Look>,
) -> Result<Json<Value>, StatusCode> {
    let all = catalog(&db).await?;
    let _one = ONE.lock().await;
    let Some((s, _)) = current(&db, &all).await? else {
        return Err(StatusCode::CONFLICT);
    };
    let q = look.q.trim().to_lowercase();
    let films: Vec<&Film> = if !q.is_empty() {
        let mut f: Vec<_> = all
            .pool
            .iter()
            .filter(|f| f.title.to_lowercase().contains(&q))
            .collect();
        f.sort_by_key(|f| std::cmp::Reverse(f.lists));
        f
    } else if let Some(id) = &look.list {
        let l = all
            .lists
            .iter()
            .find(|l| l.id == *id)
            .ok_or(StatusCode::NOT_FOUND)?;
        l.films.iter().map(|id| &all.films[id]).collect()
    } else {
        s.deals.iter().filter_map(|id| all.films.get(id)).collect()
    };
    let name = look
        .list
        .and_then(|id| all.lists.iter().find(|l| l.id == id).map(|l| &l.name));
    let films: Vec<_> = films
        .into_iter()
        .take(SHOWN)
        .map(|f| shown(&all, &s, f))
        .collect();
    Ok(Json(
        json!({"name":name,"films":films,"lists":if name.is_none() && q.is_empty() { lists(&all) } else { vec![] }}),
    ))
}

/// A film as the app knows it, for one that is on no list.
#[derive(Deserialize)]
pub struct Known {
    id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    year: i64,
    poster: Option<String>,
    #[serde(default)]
    genres: Vec<i64>,
}
impl Known {
    fn film(self) -> Option<Film> {
        let title = self.title.trim();
        let fine = self.id > 0
            && (1..=200).contains(&title.chars().count())
            && !title.chars().any(char::is_control)
            && (1870..2100).contains(&self.year)
            && self.genres.len() <= 12;
        fine.then(|| Film {
            id: self.id,
            title: title.into(),
            year: self.year,
            // Only TMDB's own pictures. Anything else gets a printed cover.
            poster: self.poster.filter(|p| {
                p.strip_prefix("https://image.tmdb.org/t/p/w500/")
                    .is_some_and(|f| {
                        f.len() < 90
                            && f.chars()
                                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                    })
            }),
            genres: self.genres,
            ..Film::default()
        })
    }
}
/// The film itself, what someone at home gave it, and whether they have seen it.
async fn at_home_film(
    db: &SqlitePool,
    all: &Catalog,
    known: Known,
) -> Result<(Film, Option<i64>, bool), StatusCode> {
    let id = known.id;
    let halves: Option<i64> = sqlx::query_scalar("SELECT halves FROM movie_ratings WHERE tmdb=?")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|_| ERROR)?;
    let seen: Option<i64> = sqlx::query_scalar("SELECT 1 FROM film_history WHERE tmdb=?")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|_| ERROR)?;
    let film = all
        .films
        .get(&id)
        .cloned()
        .or_else(|| known.film())
        .ok_or(StatusCode::BAD_REQUEST)?;
    Ok((film, halves, seen.is_some()))
}
#[derive(Deserialize)]
pub struct Shelf {
    films: Vec<Known>,
}
/// What someone could bring in: what the app has at home, and everything rated, watched or saved. Each with a hunch.
pub async fn could_bring(
    State(db): State<SqlitePool>,
    Json(home): Json<Shelf>,
) -> Result<Json<Value>, StatusCode> {
    if home.films.len() > 2000 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let all = catalog(&db).await?;
    let _one = ONE.lock().await;
    let Some((s, _)) = current(&db, &all).await? else {
        return Err(StatusCode::CONFLICT);
    };
    type Rated = (i64, i64, String, Option<i64>, Option<String>, String);
    let rated: Vec<Rated> =
        sqlx::query_as("SELECT tmdb,halves,title,year,poster,genres FROM movie_ratings ORDER BY halves DESC,updated DESC")
            .fetch_all(&db)
            .await
            .map_err(|_| ERROR)?;
    let seen: Vec<i64> = sqlx::query_scalar("SELECT tmdb FROM film_history ORDER BY played DESC")
        .fetch_all(&db)
        .await
        .map_err(|_| ERROR)?;
    let seen_set: HashSet<i64> = seen.iter().copied().collect();
    let stars: HashMap<i64, i64> = rated.iter().map(|r| (r.0, r.1)).collect();
    let mut had: HashSet<i64> = s.brought.iter().map(|p| p.id).collect();
    let mut films: Vec<Film> = Vec::new();
    let known = rated
        .into_iter()
        .map(|(id, _, title, year, poster, genres)| Known {
            id,
            title,
            year: year.unwrap_or_default(),
            poster,
            genres: serde_json::from_str(&genres).unwrap_or_default(),
        })
        .chain(home.films);
    for k in known {
        if had.insert(k.id)
            && let Some(f) = all.films.get(&k.id).cloned().or_else(|| k.film())
        {
            films.push(f);
        }
    }
    films.extend(
        seen.into_iter()
            .filter(|id| had.insert(*id))
            .filter_map(|id| all.films.get(&id).cloned()),
    );
    let films: Vec<_> = films
        .iter()
        .take(600)
        .map(|f| {
            let halves = stars.get(&f.id).copied();
            let seen = seen_set.contains(&f.id);
            json!({"id":f.id,"title":f.title,"year":f.year,"poster":f.poster,"genres":f.genres,"aisle":aisle_of(&f.genres),"lists":f.lists,
                "halves":halves,"seen":seen,"hunch":s.hunch(f, halves, seen)})
        })
        .collect();
    Ok(Json(json!({ "films": films })))
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Do {
    Open {
        name: String,
        list: String,
    },
    Buy {
        id: i64,
    },
    Sell {
        id: i64,
    },
    Window {
        list: Option<String>,
    },
    Price {
        new: i64,
        old: i64,
    },
    Hire {
        id: u32,
    },
    Fire {
        id: u32,
    },
    Skill {
        skill: Skill,
    },
    Extra {
        id: String,
    },
    Answer {
        id: u32,
        choice: usize,
    },
    Bring {
        #[serde(flatten)]
        film: Known,
    },
    Recommend {
        ask: u32,
        id: i64,
    },
    Decorate {
        kind: String,
        name: String,
    },
    Hang {
        frame: usize,
        id: i64,
    },
    Shift {
        served: u32,
        lost: u32,
        earned: i64,
    },
}
fn no(why: &str) -> Response {
    (StatusCode::CONFLICT, Json(json!({"message":why}))).into_response()
}
pub async fn manage(
    State(db): State<SqlitePool>,
    Json(change): Json<Do>,
) -> Result<Response, StatusCode> {
    let all = catalog(&db).await?;
    let _one = ONE.lock().await;
    let store = current(&db, &all).await?;
    if let Do::Open { name, list } = change {
        if store.is_some() {
            return Ok(no("There is a store already."));
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 30 || name.chars().any(char::is_control) {
            return Err(StatusCode::BAD_REQUEST);
        }
        let Some(l) = all.lists.iter().find(|l| l.id == list) else {
            return Err(StatusCode::NOT_FOUND);
        };
        // A short list is topped up with what everyone else recommends.
        let rest = all.lists.iter().flat_map(|l| &l.films);
        let mut had = HashSet::new();
        let first: Vec<Film> = l
            .films
            .iter()
            .chain(rest)
            .filter(|id| had.insert(**id))
            .take(FIRST)
            .map(|id| all.films[id].clone())
            .collect();
        let seed = now() as u64 ^ 0x5EED_0F7A_9E55;
        let mut s = Store::open(name, seed, this_year(), first);
        s.window = Some(l.id.clone());
        s.window_name = l.name.clone();
        s.window_films = l.films.clone();
        at_home(&db, &mut s).await?;
        s.clear_out(&all.pool);
        s.goals();
        let at = now();
        keep(&db, &s, at).await?;
        return Ok(Json(whole(&all, &s, at)).into_response());
    }
    let Some((mut s, at)) = store else {
        return Ok(no("Open a store first."));
    };
    let done = match change {
        Do::Open { .. } => unreachable!("answered above"),
        Do::Buy { id } => {
            let Some(f) = all
                .films
                .get(&id)
                .or_else(|| s.wishes.iter().map(|w| &w.film).find(|f| f.id == id))
                .cloned()
            else {
                return Err(StatusCode::NOT_FOUND);
            };
            if s.tapes.len() >= s.space() {
                return Ok(no(
                    "The shelves are full. Sell something, or get more shelves.",
                ));
            }
            if s.cash < s.price_of(&f) {
                return Ok(no("There isn’t enough money for that."));
            }
            s.buy(f)
        }
        Do::Sell { id } => s.sell(id),
        Do::Window { list } => match list {
            Some(id) => {
                let Some(l) = all.lists.iter().find(|l| l.id == id) else {
                    return Err(StatusCode::NOT_FOUND);
                };
                if s.window.as_ref() != Some(&l.id) {
                    s.window = Some(l.id.clone());
                    s.window_name = l.name.clone();
                    s.window_films = l.films.clone();
                    s.window_since = s.hour;
                }
                true
            }
            None => {
                s.window = None;
                s.window_name.clear();
                s.window_films.clear();
                true
            }
        },
        Do::Price { new, old } => {
            if !(1..=9).contains(&new) || !(1..=9).contains(&old) {
                return Err(StatusCode::BAD_REQUEST);
            }
            (s.price_new, s.price_old) = (new, old);
            true
        }
        Do::Hire { id } => s.hire(id),
        Do::Fire { id } => s.fire(id),
        Do::Skill { skill } => s.train(skill),
        Do::Extra { id } => s.extra(&id),
        Do::Answer { id, choice } => s.answer(id, choice),
        Do::Bring { film } => {
            if !s.can_bring() {
                return Ok(no("One film a week. The stand is taken."));
            }
            let (f, halves, seen) = at_home_film(&db, &all, film).await?;
            s.bring(f, halves, seen)
        }
        Do::Recommend { ask, id } => match s.advise(ask, id) {
            Some(fit) => {
                s.asked_at = now();
                s.goals();
                keep(&db, &s, at).await?;
                let mut v = whole(&all, &s, at);
                v["fit"] = json!(fit);
                return Ok(Json(v).into_response());
            }
            None => return Ok(no("They already left.")),
        },
        Do::Decorate { kind, name } => {
            if !s.decorate(&kind, &name) {
                return Ok(no("There isn’t enough money for that."));
            }
            true
        }
        Do::Hang { frame, id } => s.hang(frame, id),
        Do::Shift {
            served,
            lost,
            earned,
        } => s.shift(served, lost, earned),
    };
    if !done {
        return Ok(no("That can’t be done right now."));
    }
    s.goals();
    keep(&db, &s, at).await?;
    Ok(Json(whole(&all, &s, at)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_catches_up_and_forgives_long_absences() {
        // It opens at noon, twelve hours in.
        assert_eq!(missed(12, 1000, 1000 + OPEN - 1), (0, 1000));
        assert_eq!(missed(12, 1000, 1000 + 3 * OPEN + 9), (3, 1000 + 3 * OPEN));
        assert_eq!(missed(0, 1000, 1000 + 3600), (24, 4600), "A day is an hour");
        assert_eq!(missed(12, 5000, 1000), (0, 5000));
        let far = 1000 + 400 * 86_400;
        let (hours, at) = missed(0, 1000, far);
        assert!((14 * 24 * 24 - 24..=14 * 24 * 24 + 24).contains(&hours) && far - at < OPEN);
    }
}
