//! What comes out in the next months: movies at home and in theatres, new shows and seasons, and
//! audiobooks. Movies and shows come from TMDB, audiobooks from Audible's public catalogue.
use crate::{
    cinema::{bounded, client, provider},
    known::{Answer, DAY, HOUR, Newest, Span, tell},
    pipeline::collection,
    shelves::{number, read},
    titles::{self, date, days, list, text, today},
};
use axum::{Extension, extract::Path, http::StatusCode};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use tokio::task::JoinSet;

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const LONG: usize = 60;
const BOOKS: usize = 90;
/// Titles whose own page is read at the same moment.
const ABREAST: usize = 6;

pub(crate) async fn coming(
    Path(kind): Path<String>,
    Extension(cache): Extension<collection::Cache>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    match kind.as_str() {
        "movie" => tell("coming/movie", newest, movies).await,
        "tv" => tell("coming/tv", newest, shows).await,
        "book" => {
            let mine = cache.authors().await;
            tell("coming/book", newest, move || books(mine)).await
        }
        _ => Err(StatusCode::NOT_FOUND),
    }
}
/// Cards with a day and what happens on it, soonest first.
async fn dated(
    cards: Vec<Value>,
    kind: &'static str,
    when: fn(&Value, i64) -> Option<(i64, String)>,
) -> Vec<Value> {
    let now = days(&today()).unwrap_or(0);
    let mut open = cards;
    open.reverse();
    let mut asked = JoinSet::new();
    let mut out = Vec::new();
    loop {
        while asked.len() < ABREAST
            && let Some(mut card) = open.pop()
        {
            asked.spawn(async move {
                let facts = titles::facts(kind, number(&card)?).await.ok()?;
                let (day, tag) = when(&facts, now)?;
                card["day"] = json!(date(day));
                card["tag"] = json!(tag);
                Some((day, card))
            });
        }
        let Some(done) = asked.join_next().await else {
            break;
        };
        out.extend(done.ok().flatten());
    }
    out.sort_by_key(|(day, _)| *day);
    out.into_iter().map(|(_, card)| card).take(LONG).collect()
}
/// The first day at home that is still ahead, or else the first day in theatres.
fn movie_day(facts: &Value, now: i64) -> Option<(i64, String)> {
    let day = |v: &Value| text(v, 10).as_deref().and_then(days);
    let (home, cinema) = (day(&facts["home"]["on"]), day(&facts["home"]["cinema"]));
    // An old film on a new disc has been home for years.
    if cinema.is_some_and(|c| c < now - 400) {
        return None;
    }
    match (home, cinema) {
        (Some(h), _) if h >= now => Some((h, "At home".into())),
        (None, Some(c)) if c >= now => Some((c, "In theatres".into())),
        _ => None,
    }
}
/// A series or a season that starts. Ordinary episodes don't count.
fn show_day(facts: &Value, now: i64) -> Option<(i64, String)> {
    let airing = &facts["facts"]["airing"];
    let first = airing["episode"] == 1;
    let next = text(&airing["next"], 10)
        .filter(|_| first)
        .or_else(|| text(&facts["facts"]["released"], 10).filter(|_| airing["state"] == "coming"));
    let day = next.as_deref().and_then(days).filter(|d| *d >= now)?;
    let season = airing["season"].as_u64().unwrap_or(1);
    Some((
        day,
        if season > 1 {
            format!("Season {season}")
        } else {
            "New show".into()
        },
    ))
}
async fn movies() -> Result<(Value, Span), StatusCode> {
    let now = days(&today()).unwrap_or(0);
    let home = format!(
        "discover/movie?region=US&with_release_type=4|5&release_date.gte={}&release_date.lte={}&primary_release_date.gte={}&sort_by=popularity.desc",
        date(now),
        date(now + 150),
        date(now - 400)
    );
    let cinema = format!(
        "discover/movie?region=US&with_release_type=2|3&release_date.gte={}&release_date.lte={}&primary_release_date.gte={}&sort_by=popularity.desc",
        date(now),
        date(now + 270),
        date(now - 60)
    );
    let lists = read(&[(home, 2), (cinema, 2)], "movie").await?;
    let mut seen = HashSet::new();
    let cards = lists
        .into_iter()
        .flatten()
        .filter(|c| seen.insert(number(c)))
        .collect();
    let rows = dated(cards, "movie", movie_day).await;
    Ok((json!(rows), Span::of(12 * HOUR)))
}
async fn shows() -> Result<(Value, Span), StatusCode> {
    let now = days(&today()).unwrap_or(0);
    // Without news, reality, soaps and talk shows.
    let some = "without_genres=10763,10764,10766,10767&sort_by=popularity.desc";
    let new = format!(
        "discover/tv?first_air_date.gte={}&first_air_date.lte={}&{some}",
        date(now),
        date(now + 270)
    );
    let back = |from: i64, to: i64| {
        format!(
            "discover/tv?air_date.gte={}&air_date.lte={}&first_air_date.lte={}&{some}&vote_count.gte=50",
            date(now + from),
            date(now + to),
            date(now)
        )
    };
    let lists = read(&[(new, 2), (back(0, 30), 2), (back(31, 150), 2)], "tv").await?;
    let mut seen = HashSet::new();
    let cards = lists
        .into_iter()
        .flatten()
        .filter(|c| seen.insert(number(c)))
        .collect();
    let rows = dated(cards, "tv", show_day).await;
    Ok((json!(rows), Span::of(12 * HOUR)))
}

// ---- Audiobooks ----

/// Audible's shelves for fiction, mystery, science fiction, biographies, history, comedy, science
/// and children.
const CATEGORIES: &[&str] = &[
    "21073380011",
    "21073372011",
    "21073381011",
    "21073377011",
    "21073386011",
    "24427736011",
    "21073393011",
    "21073373011",
];
/// Pages of best sellers in each, and of what comes out, 50 titles a page.
const SOLD: usize = 3;
const AHEAD: usize = 10;
const GROUPS: &str = "contributors,product_attrs,product_desc,media,series,category_ladders";
/// What Audible answers.
pub(crate) async fn audible(path: &str, query: &[(&str, &str)]) -> Result<Value, StatusCode> {
    let request = client()?
        .get(
            provider("REQUEST_AUDIBLE_API_URL", "https://api.audible.ca/")?
                .join(path)
                .map_err(|_| BAD)?,
        )
        .query(query)
        .query(&[("response_groups", GROUPS)]);
    serde_json::from_slice(&bounded(request, 3_000_000).await?).map_err(|_| BAD)
}
/// The name people use, and share it under: "Unity: A LitRPG Adventure (Unabridged)" is "Unity".
fn brief(title: &str) -> Option<String> {
    let mut t = title.split(['(', '[']).next().unwrap_or("").trim();
    while t.chars().count() > 34
        && let Some((name, _)) = t.rsplit_once(": ")
        && name.len() > 3
    {
        t = name.trim();
    }
    (!t.is_empty()).then(|| t.chars().take(160).collect())
}
/// One audiobook as a card. Nothing when it isn't in English or isn't for a shelf at home.
fn book(p: &Value, now: i64) -> Option<(i64, Value)> {
    let out = text(&p["release_date"], 10)?;
    let day = days(&out)?;
    let asin = p["asin"]
        .as_str()
        .filter(|a| a.len() == 10 && a.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    let erotic = list(&p["category_ladders"])
        .flat_map(|l| list(&l["ladder"]))
        .any(|c| c["name"].as_str().is_some_and(|n| n.contains("Erotic")));
    // Years away means that nobody has set a date.
    if !(now + 1..=now + 400).contains(&day)
        || p["language"] != "english"
        || p["content_type"].as_str().is_some_and(|t| t != "Product")
        || !matches!(
            p["format_type"].as_str(),
            Some("unabridged" | "original_recording")
        )
        || p["is_adult_product"] == true
        || erotic
        // Plays cut into parts.
        || p["title"].as_str().is_some_and(|t| t.contains("[Dramatized"))
    {
        return None;
    }
    let author = text(&p["authors"][0]["name"], 120)?;
    let cover = p["product_images"]["500"]
        .as_str()
        .filter(|u| u.starts_with("https://m.media-amazon.com/"));
    let part = &p["series"][0];
    let series = text(&part["title"], 120).map(|s| match text(&part["sequence"], 8) {
        Some(n) => format!("{s} · Book {n}"),
        None => s,
    });
    Some((
        day,
        json!({"id":format!("audible:{asin}"),"kind":"book","title":brief(p["title"].as_str()?)?,"author":author,
        "year":out.get(..4).and_then(|y|y.parse::<i64>().ok()),"poster":cover,"asin":asin,"day":out,"tag":author,"series":series}),
    ))
}
/// Whether these are best sellers, whose books they are, and the books.
type Asked = (bool, Option<String>, Vec<Value>);
type Asking = std::pin::Pin<Box<dyn Future<Output = Result<Asked, StatusCode>> + Send>>;
/// What comes out in one category, up to today, or its best sellers.
async fn category(id: &'static str, sold: bool) -> Result<Asked, StatusCode> {
    let now = today();
    let mut out = Vec::new();
    for page in 1..=if sold { SOLD } else { AHEAD } {
        let page = page.to_string();
        let sort = if sold { "BestSellers" } else { "-ReleaseDate" };
        let query = [
            ("num_results", "50"),
            ("page", page.as_str()),
            ("category_id", id),
            ("products_sort_by", sort),
        ];
        let data = match audible("1.0/catalog/products", &query).await {
            Ok(data) => data,
            Err(why) if out.is_empty() => return Err(why),
            Err(_) => break,
        };
        let rows: Vec<_> = list(&data["products"]).cloned().collect();
        let past = rows
            .last()
            .and_then(|p| text(&p["release_date"], 10))
            .is_none_or(|d| d <= now);
        out.extend(rows);
        if !sold && past {
            break;
        }
    }
    Ok((sold, None, out))
}
async fn written_by(author: String) -> Result<Asked, StatusCode> {
    let query = [
        ("num_results", "20"),
        ("author", author.as_str()),
        ("products_sort_by", "-ReleaseDate"),
    ];
    let data = audible("1.0/catalog/products", &query).await?;
    let rows = list(&data["products"]).cloned().collect();
    Ok((false, Some(author), rows))
}
/// Books by the authors in this house, and by people who have a best seller right now.
async fn books(mine: Vec<String>) -> Result<(Value, Span), StatusCode> {
    let now = days(&today()).unwrap_or(0);
    let mut open: Vec<Asking> = Vec::new();
    for id in CATEGORIES {
        open.push(Box::pin(category(id, true)));
        open.push(Box::pin(category(id, false)));
    }
    for author in mine {
        open.push(Box::pin(written_by(author)));
    }
    let mut asked = JoinSet::new();
    let mut found = Vec::new();
    let mut trouble = None;
    loop {
        while asked.len() < 3
            && let Some(next) = open.pop()
        {
            asked.spawn(next);
        }
        match asked.join_next().await {
            None => break,
            Some(Ok(Ok(part))) => found.push(part),
            Some(Ok(Err(why))) => trouble = Some(why),
            Some(Err(_)) => trouble = Some(BAD),
        }
    }
    if let (true, Some(why)) = (found.is_empty(), trouble) {
        return Err(why);
    }
    let rows = chosen(&found, now);
    Ok((
        json!(rows),
        if trouble.is_some() {
            Span::of(HOUR)
        } else {
            Span::of(2 * DAY)
        },
    ))
}
fn chosen(found: &[Asked], now: i64) -> Vec<Value> {
    let first = |p: &Value| text(&p["authors"][0]["name"], 120).map(|n| n.to_lowercase());
    let mut sells: HashMap<String, usize> = HashMap::new();
    for p in found.iter().filter(|f| f.0).flat_map(|f| &f.2) {
        if let Some(name) = first(p) {
            *sells.entry(name).or_default() += 1;
        }
    }
    let mut rows: HashMap<String, (usize, i64, Value)> = HashMap::new();
    for (_, whose, products) in found {
        for p in products {
            let (Some((day, mut card)), Some(name)) = (book(p, now), first(p)) else {
                continue;
            };
            // Audible also finds people with a similar name.
            let yours = match whose {
                Some(author) if author.to_lowercase() == name => true,
                Some(_) => continue,
                None => false,
            };
            let rank = if yours {
                usize::MAX
            } else {
                sells.get(&name).copied().unwrap_or(0)
            };
            if rank == 0 {
                continue;
            }
            if yours {
                card["yours"] = json!(true);
            }
            let title = card["title"].as_str().unwrap_or("").to_lowercase();
            let known = rows
                .entry(format!("{title}/{name}"))
                .or_insert_with(|| (rank, day, card.clone()));
            if rank > known.0 {
                *known = (rank, day, card);
            }
        }
    }
    let mut rows: Vec<_> = rows.into_values().collect();
    rows.sort_by_key(|(rank, day, _)| (std::cmp::Reverse(*rank), *day));
    rows.truncate(BOOKS);
    rows.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.2["title"].as_str().cmp(&b.2["title"].as_str()))
            .then_with(|| a.2["author"].as_str().cmp(&b.2["author"].as_str()))
    });
    rows.into_iter().map(|(_, _, card)| card).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_day_that_matters() {
        let now = days("2027-01-01").unwrap();
        let movie = |on: &str, cinema: &str| {
            movie_day(&json!({"home":{"on":on,"cinema":cinema}}), now).map(|d| (date(d.0), d.1))
        };
        assert_eq!(
            movie("2027-01-14", "2026-11-01"),
            Some(("2027-01-14".into(), "At home".into()))
        );
        assert_eq!(
            movie("", "2027-03-01"),
            Some(("2027-03-01".into(), "In theatres".into()))
        );
        // Out already, or an old film on a new disc.
        assert_eq!(movie("2026-12-01", "2026-10-01"), None);
        assert_eq!(movie("2027-01-14", "1984-06-08"), None);
        let show = |airing: Value| {
            show_day(
                &json!({"facts":{"released":"2027-02-02","airing":airing}}),
                now,
            )
            .map(|d| d.1)
        };
        assert_eq!(
            show(json!({"next":"2027-01-09","episode":1,"season":3})),
            Some("Season 3".into())
        );
        assert_eq!(
            show(json!({"next":"2027-01-09","episode":4,"season":3})),
            None
        );
        assert_eq!(show(json!({"state":"coming"})), Some("New show".into()));
    }
    #[test]
    fn long_names_are_cut_short() {
        for (long, short) in [
            (
                "Born to Rule Omnibus: Rise of the Second Son: A Kingdom Building Adventure",
                "Born to Rule Omnibus",
            ),
            (
                "The Sittaford Mystery (Original Classic 1931 Edition)",
                "The Sittaford Mystery",
            ),
            ("Dune: Messiah", "Dune: Messiah"),
            ("Zero Margin", "Zero Margin"),
        ] {
            assert_eq!(brief(long).as_deref(), Some(short));
        }
    }
    #[test]
    fn only_audiobooks_worth_waiting_for() {
        let now = days("2027-01-01").unwrap();
        let good = json!({"asin":"B0HR14RTSW","title":"Holly Returns","language":"english","format_type":"unabridged","content_type":"Product",
            "release_date":"2027-05-04","authors":[{"name":"Stephen King"}],"product_images":{"500":"https://m.media-amazon.com/a.jpg"}});
        let (_, card) = book(&good, now).unwrap();
        assert_eq!(
            (card["day"].as_str(), card["author"].as_str()),
            (Some("2027-05-04"), Some("Stephen King"))
        );
        for (field, value) in [
            ("language", json!("german")),
            ("release_date", json!("2050-12-30")),
            ("release_date", json!("2026-12-30")),
            ("format_type", json!("abridged")),
            (
                "category_ladders",
                json!([{"ladder":[{"name":"Romance"},{"name":"Erotica"}]}]),
            ),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(book(&bad, now).is_none(), "{field}");
        }
        // Someone with a best seller, or someone from this house. Nobody else.
        let by = |title: &str, author: &str| {
            let mut b = good.clone();
            b["title"] = json!(title);
            b["authors"][0]["name"] = json!(author);
            b
        };
        let found = [
            (true, None, vec![by("Mine", "Lee Child")]),
            (
                false,
                None,
                vec![
                    by("New", "Lee Child"),
                    by("Nobody", "Some One"),
                    by("Mine", "Ann Leckie"),
                ],
            ),
            (
                false,
                Some("Ann Leckie".to_owned()),
                vec![by("Mine", "Ann Leckie"), by("Hers", "Ann Lecky")],
            ),
        ];
        let rows = chosen(&found, now);
        let names: Vec<_> = rows
            .iter()
            .map(|r| (r["title"].as_str().unwrap(), r["yours"] == true))
            .collect();
        assert_eq!(names, [("Mine", true), ("Mine", false), ("New", false)]);
    }
}
