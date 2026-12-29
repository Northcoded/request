//! Shelves with an idea behind them: what just came home, a decade Letterboxd loves, and what suits
//! the youngest one on the couch.
use crate::{
    cinema::{listed, tmdb_titles},
    known::{Answer, DAY, HOUR, Newest, Span, tell},
    mdblist,
    titles::{self, date, days, list, spoken, text, today, with_kind},
};
use axum::{Json, extract::Path, http::StatusCode};
use serde_json::{Value, json};
use std::collections::HashSet;
use tokio::task::JoinSet;

/// Titles on one shelf.
const LONG: usize = 24;
/// Questions to TMDB at the same moment.
const ABREAST: usize = 8;
/// What MDBList said is gone after a week, also when it only decided the order.
const WEEK: std::time::Duration = std::time::Duration::from_secs(7 * 86_400);

fn number(card: &Value) -> Option<u64> {
    card["tmdb"].as_str()?.parse().ok()
}
/// The first pages of several TMDB lists, as cards with a poster, in order. A page that doesn't
/// arrive is left out, unless none do.
async fn read(lists: &[(String, u32)], kind: &'static str) -> Result<Vec<Vec<Value>>, StatusCode> {
    let mut wanted: Vec<(usize, u32, String)> = lists
        .iter()
        .enumerate()
        .flat_map(|(n, (path, pages))| (1..=*pages).map(move |p| (n, p, path.clone())))
        .rev()
        .collect();
    let mut asked = JoinSet::new();
    let mut found = Vec::new();
    let mut trouble = None;
    loop {
        while asked.len() < ABREAST
            && let Some((n, page, path)) = wanted.pop()
        {
            asked.spawn(async move {
                let data = listed(&path, &[("page", &page.to_string())]).await?;
                let Json(cards) = tmdb_titles(&with_kind(&data, kind))?;
                Ok::<_, StatusCode>((n, page, cards))
            });
        }
        match asked.join_next().await {
            None => break,
            Some(Ok(Ok(page))) => found.push(page),
            Some(Ok(Err(why))) => trouble = Some(why),
            Some(Err(_)) => trouble = Some(StatusCode::BAD_GATEWAY),
        }
    }
    if let (true, Some(why)) = (found.is_empty(), trouble) {
        return Err(why);
    }
    found.sort_by_key(|(n, page, _)| (*n, *page));
    let mut out = vec![Vec::new(); lists.len()];
    for (n, _, cards) in found {
        out[n].extend(list(&cards).filter(|c| c["poster"].is_string()).cloned());
    }
    for shelf in &mut out {
        let mut seen = HashSet::new();
        shelf.retain(|c| seen.insert(number(c)));
    }
    Ok(out)
}

/// Movies whose first day at home was in the last months, newest first.
async fn at_home() -> Result<(Value, Span), StatusCode> {
    let now = days(&today()).unwrap_or(0);
    let path = format!(
        "discover/movie?region=US&with_release_type=4|5&release_date.gte={}&release_date.lte={}&sort_by=popularity.desc&vote_count.gte=20",
        date(now - 75),
        date(now)
    );
    // Reserve half the candidate budget for recent releases, even if
    // they have fewer votes than the blockbusters on the popularity page.
    let recent = path
        .replace("popularity.desc", "primary_release_date.desc")
        .replace("vote_count.gte=20", "vote_count.gte=5");
    let lists = read(&[(path, 1), (recent, 1)], "movie").await?;
    let mut seen = HashSet::new();
    let cards = lists
        .into_iter()
        .flatten()
        .filter(|c| seen.insert(number(c)));
    let mut open = cards.rev().collect::<Vec<_>>();
    let mut asked = JoinSet::new();
    let mut out = Vec::new();
    loop {
        while asked.len() < ABREAST
            && let Some(card) = open.pop()
        {
            // This fetches the whole page of a title, so opening it later takes no time at all.
            asked.spawn(async move {
                let facts = titles::facts("movie", number(&card)?).await.ok()?;
                Some((text(&facts["home"]["on"], 10)?, card))
            });
        }
        let Some(done) = asked.join_next().await else {
            break;
        };
        // An old film on a new disc has been home for years.
        if let Some((on, mut card)) = done.ok().flatten()
            && days(&on).is_some_and(|d| (0..=100).contains(&(now - d)))
        {
            card["tag"] = json!(format!("Out {}", spoken(&on)));
            out.push((on, card));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    let items: Vec<_> = out.into_iter().map(|(_, card)| card).take(LONG).collect();
    let found = json!({"name":"New at home","note":"Straight from the cinema. No sticky floors.","items":items});
    Ok((found, Span::of(4 * HOUR)))
}

/// Which decade it is today, and what people call it.
fn decade(day: i64) -> (i64, String) {
    let first = [2020, 1990, 2010, 1980, 2000, 1970][day.rem_euclid(6) as usize];
    let name = if first < 2000 {
        format!("’{}s", first % 100)
    } else {
        format!("{first}s")
    };
    (first, name)
}
/// The best known films of a decade in the order Letterboxd likes them.
async fn loved(first: i64, name: String) -> Result<(Value, Span), StatusCode> {
    let path = format!(
        "discover/movie?primary_release_date.gte={first}-01-01&primary_release_date.lte={}-12-31&sort_by=vote_count.desc",
        first + 9
    );
    let cards = read(&[(path, 6)], "movie").await?.remove(0);
    let ids: Vec<u64> = cards.iter().filter_map(number).collect();
    let said = mdblist::many("movie", &ids).await?;
    let mut liked: Vec<(f64, Value)> = cards
        .into_iter()
        .filter_map(|mut card| {
            let v = said.get(&number(&card)?)?;
            let liked = v["liked"].as_f64()?;
            v["votes"].as_u64().filter(|n| *n >= 20_000)?;
            card["tag"] = json!(format!("{} · ★ {liked:.1}", card["year"]));
            Some((liked, card))
        })
        .collect();
    // Equal ones stay in order of fame.
    liked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let items: Vec<_> = liked.into_iter().map(|(_, card)| card).take(LONG).collect();
    let found = json!({"name":format!("Letterboxd’s best of the {name}"),"note":"Another decade every day.","items":items});
    Ok((found, Span::within(6 * DAY, WEEK)))
}

/// One shelf with its name, for the page to put among the others.
pub async fn shelf(Path(name): Path<String>, Newest(newest): Newest) -> Result<Answer, StatusCode> {
    match name.as_str() {
        "at-home" => tell("shelf/at-home", newest, at_home).await,
        "letterboxd" if mdblist::configured() => {
            // A new day starts at nine in UTC, so the shelf never changes during a movie night.
            let (first, name) = decade(days_with_night());
            tell(&format!("shelf/loved/{first}"), newest, move || {
                loved(first, name)
            })
            .await
        }
        "letterboxd" => Err(StatusCode::SERVICE_UNAVAILABLE),
        _ => Err(StatusCode::NOT_FOUND),
    }
}
fn days_with_night() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() as i64 - 9 * 3600) / 86_400)
}

/// Shelves to choose from by age: a name, a line, a TMDB list and how many of its pages.
fn aisle(kind: &str, little: bool) -> Vec<(&'static str, &'static str, String, u32)> {
    let now = days(&today()).unwrap_or(0);
    // Family and animation. Older children get everything, and their age sorts it out.
    let base = match (kind, little) {
        ("tv", true) => "discover/tv?with_genres=10762|10751|16",
        ("tv", false) => "discover/tv?without_genres=10763|10767",
        (_, true) => {
            "discover/movie?certification_country=US&certification.lte=PG&with_genres=10751|16"
        }
        _ => "discover/movie?certification_country=US&certification.lte=PG-13",
    };
    let one = |more: String| format!("{base}&{more}");
    if kind == "tv" {
        return vec![
            (
                "Popular right now",
                "",
                one("sort_by=popularity.desc&vote_count.gte=20".into()),
                5,
            ),
            (
                "Crowd pleasers",
                "The whole couch agrees.",
                one("sort_by=vote_count.desc".into()),
                6,
            ),
            (
                "New shows",
                "",
                one(format!(
                    "sort_by=popularity.desc&vote_count.gte=5&first_air_date.gte={}",
                    date(now - 730)
                )),
                3,
            ),
            (
                "The ones you grew up with",
                "Yes, the theme song still holds up.",
                one("sort_by=vote_count.desc&first_air_date.gte=1980-01-01&first_air_date.lte=2004-12-31".into()),
                5,
            ),
        ];
    }
    vec![
        (
            "New at home",
            "Straight from the cinema. No sticky floors.",
            one(format!(
                "sort_by=popularity.desc&region=US&with_release_type=4|5&primary_release_date.gte={}&release_date.lte={}",
                date(now - 500),
                date(now)
            )),
            3,
        ),
        (
            "Crowd pleasers",
            "The whole couch agrees.",
            one("sort_by=vote_count.desc".into()),
            7,
        ),
        (
            "Done before bedtime",
            "85 minutes at most.",
            one("sort_by=vote_count.desc&with_runtime.gte=40&with_runtime.lte=85".into()),
            5,
        ),
        (
            "The ones you grew up with",
            "Rewinding is no longer required.",
            one("sort_by=vote_count.desc&primary_release_date.gte=1980-01-01&primary_release_date.lte=2003-12-31".into()),
            6,
        ),
    ]
}
/// What suits someone of this age, by Common Sense Media's own word. An estimate isn't enough here.
pub async fn fitting(
    Path((kind, age)): Path<(String, u64)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let kind = match kind.as_str() {
        "movie" => "movie",
        "tv" => "tv",
        _ => return Err(StatusCode::NOT_FOUND),
    };
    if !(2..=17).contains(&age) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if !mdblist::configured() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let little = age <= 9;
    // The candidates are the same for every age, so moving from five to six asks nobody anything.
    let key = format!("aisle/{kind}/{}", if little { "little" } else { "older" });
    let pool = tell(&key, newest, move || async move {
        let aisle = aisle(kind, little);
        let lists: Vec<_> = aisle.iter().map(|a| (a.2.clone(), a.3)).collect();
        let rows: Vec<_> = read(&lists, kind)
            .await?
            .into_iter()
            .zip(aisle)
            .map(|(items, (name, note, ..))| json!({"name":name,"note":note,"items":items}))
            .collect();
        Ok((json!(rows), Span::of(DAY)))
    })
    .await?;
    let ids: Vec<u64> = list(&pool.value)
        .flat_map(|row| list(&row["items"]))
        .filter_map(number)
        .collect();
    let said = mdblist::many(kind, &ids).await?;
    let mut seen = HashSet::new();
    let rows: Vec<_> = list(&pool.value)
        .filter_map(|row| {
            let items: Vec<_> = list(&row["items"])
                .filter_map(|card| {
                    let id = number(card)?;
                    let v = said.get(&id)?;
                    let own = v["age"].as_u64().filter(|_| v["sure"] == true)?;
                    (own <= age && !seen.contains(&id)).then(|| {
                        let mut card = card.clone();
                        card["age"] = json!(own);
                        (id, card)
                    })
                })
                .take(LONG)
                .collect();
            // Three posters aren't a shelf.
            (items.len() > 3).then(|| {
                seen.extend(items.iter().map(|i| i.0));
                let items: Vec<_> = items.into_iter().map(|i| i.1).collect();
                json!({"name":row["name"],"note":row["note"],"items":items})
            })
        })
        .collect();
    Ok(Answer {
        value: json!(rows),
        old: pool.old,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_day_has_its_decade() {
        let week: HashSet<_> = (20_000..20_006).map(|d| decade(d).0).collect();
        assert_eq!(week.len(), 6);
        assert_eq!(decade(1), (1990, "’90s".into()));
        assert_eq!(decade(6), (2020, "2020s".into()));
    }
    #[test]
    fn little_ones_get_family_films() {
        for (_, _, path, pages) in aisle("movie", true) {
            assert!(path.contains("certification.lte=PG&with_genres=10751|16") && pages < 9);
        }
        assert!(
            aisle("movie", false)
                .iter()
                .all(|a| a.2.contains("lte=PG-13&"))
        );
        assert!(
            aisle("tv", true)
                .iter()
                .all(|a| a.2.starts_with("discover/tv?with_genres=10762|"))
        );
    }
}
