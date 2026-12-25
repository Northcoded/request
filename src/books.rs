//! What listeners, readers, critics and juries thought of a book, and what was filmed from it.
//! Each part is asked for on its own, so a slow source never holds up the others.
use crate::cinema::{bounded, client, provider, secret};
use crate::known::{Answer, DAY, Newest, Span, tell};
use crate::titles::{honours, item, list, listed, named, pages, text};
use axum::{
    extract::{Path, Query},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const WHO: &str = "Request/0.1 (https://github.com/Northcoded/request)";

#[derive(Deserialize)]
pub struct Ask {
    title: String,
    author: String,
    #[serde(default)]
    work: String,
}

/// Letters and digits only, so punctuation and spelling of quotes don't matter.
fn plain(s: &str) -> String {
    s.replace('&', "and")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
/// "Atomic Habits: An Easy & Proven Way" is "Atomic Habits".
fn short(title: &str) -> &str {
    let end = title
        .find([':', '('])
        .filter(|n| *n > 1)
        .unwrap_or(title.len());
    title[..end].trim()
}
fn family(author: &str) -> String {
    plain(author.split_whitespace().last().unwrap_or(author))
}
/// The publisher's text without its markup.
fn prose(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => {
                inside = true;
                out.push(' ');
            }
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => (),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// A score out of five, once enough people have given one.
fn score(rating: &Value, average: &str, count: &str, enough: u64) -> Option<Value> {
    let n = rating[count].as_u64().filter(|n| *n >= enough)?;
    let value = rating[average].as_f64().filter(|v| *v > 0. && *v <= 5.)?;
    Some(json!({"value":(value*10.).round()/10.,"count":n}))
}

/// The recording most people have rated, in English, by this author and with this title.
fn recording(data: &Value, title: &str, author: &str) -> Value {
    let (want, by) = (plain(short(title)), family(author));
    let best = list(&data["products"])
        .filter(|p| {
            p["title"].as_str().is_some_and(|t| plain(short(t)) == want)
                && p["language"].as_str().is_none_or(|l| l == "english")
                && list(&p["authors"])
                    .any(|a| a["name"].as_str().is_some_and(|n| plain(n).contains(&by)))
        })
        .max_by_key(|p| {
            p["rating"]["overall_distribution"]["num_ratings"]
                .as_u64()
                .unwrap_or(0)
        });
    let Some(p) = best else {
        return Value::Null;
    };
    let rating = &p["rating"];
    let of = |part: &str| score(&rating[part], "average_rating", "num_ratings", 5);
    let readers: Vec<_> = list(&p["narrators"])
        .filter_map(|n| text(&n["name"], 80))
        .take(3)
        .collect();
    let series = &p["series"][0];
    let told = p["publisher_summary"]
        .as_str()
        .or(p["merchandising_summary"].as_str())
        .map(|t| prose(t).chars().take(1200).collect::<String>())
        .filter(|t| !t.is_empty());
    json!({
        "overall":of("overall_distribution"),"voice":of("performance_distribution"),"story":of("story_distribution"),
        "readers":readers,"minutes":p["runtime_length_min"].as_u64().filter(|n|*n>0),
        "about":told,"series":text(&series["title"],120),"place":text(&series["sequence"],12),
    })
}
async fn audible(title: &str, author: &str) -> Result<Value, StatusCode> {
    let request = client()?
        .get(
            provider("REQUEST_AUDIBLE_API_URL", "https://api.audible.ca/")?
                .join("1.0/catalog/products")
                .map_err(|_| BAD)?,
        )
        .query(&[
            ("title", short(title)),
            ("author", author),
            ("num_results", "10"),
            ("products_sort_by", "Relevance"),
            (
                "response_groups",
                "contributors,product_attrs,product_desc,rating,series",
            ),
        ]);
    let data: Value =
        serde_json::from_slice(&bounded(request, 1_000_000).await?).map_err(|_| BAD)?;
    Ok(recording(&data, title, author))
}
/// "/works/OL17091839W" and nothing else.
fn work(key: &str) -> Option<&str> {
    let id = key.strip_prefix("/works/").unwrap_or(key);
    let digits = id.strip_prefix("OL")?.strip_suffix('W')?;
    (!digits.is_empty() && digits.len() < 12 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some(id)
}
async fn library(key: &str) -> Result<Value, StatusCode> {
    let Some(id) = work(key) else {
        return Ok(Value::Null);
    };
    let request = client()?
        .get(
            provider("REQUEST_OPENLIBRARY_API_URL", "https://openlibrary.org/")?
                .join(&format!("works/{id}/ratings.json"))
                .map_err(|_| BAD)?,
        )
        .header("User-Agent", WHO);
    let data: Value = serde_json::from_slice(&bounded(request, 50_000).await?).map_err(|_| BAD)?;
    Ok(json!(score(&data["summary"], "average", "count", 5)))
}

/// English names of a page, with its other spellings.
fn called(page: &Value, want: &str) -> bool {
    ["en", "mul", "en-gb", "en-ca"].iter().any(|l| {
        page["labels"][l]["value"]
            .as_str()
            .into_iter()
            .chain(list(&page["aliases"][l]).filter_map(|a| a["value"].as_str()))
            .any(|name| plain(short(name)) == want)
    })
}
fn claims<'a>(page: &'a Value, property: &str) -> impl Iterator<Item = &'a Value> {
    list(&page["claims"][property]).filter(|c| c["rank"] != "deprecated")
}
fn points<'a>(page: &'a Value, property: &str) -> impl Iterator<Item = &'a str> {
    claims(page, property).filter_map(|c| item(&c["mainsnak"]["datavalue"]["value"]["id"]))
}
/// Films and shows on their own, with the number TMDB knows them by.
fn filmed(page: &Value) -> Option<(&'static str, u64)> {
    [("movie", "P4947"), ("tv", "P4983")]
        .into_iter()
        .find_map(|(kind, property)| {
            let id = claims(page, property)
                .find_map(|c| c["mainsnak"]["datavalue"]["value"].as_str())?;
            Some((kind, id.parse().ok()?))
        })
}
/// The book's own page: the title fits, someone wrote it, and it isn't an article about it.
async fn page_of(ask: &Ask) -> Result<Option<Value>, StatusCode> {
    let want = plain(short(&ask.title));
    let words: String = format!("{} {}", short(&ask.title), ask.author)
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut searches = vec![(format!("{words} haswbstatement:P50"), false)];
    if let Some(id) = work(&ask.work) {
        searches.push((format!("haswbstatement:P648={id}"), true));
    }
    for (search, sure) in searches {
        let found = pages(&search, "5").await?;
        let best = found
            .into_iter()
            .filter(|p| {
                filmed(p).is_none()
                    && !points(p, "P31").any(|t| t == "Q13442814")
                    && (sure || called(p, &want))
            })
            // Of several, the one most encyclopedias write about.
            .max_by_key(|p| p["sitelinks"].as_object().map_or(0, |s| s.len()));
        if best.is_some() {
            return Ok(best);
        }
    }
    Ok(None)
}
async fn world(ask: &Ask) -> Result<Value, StatusCode> {
    let Some(page) = page_of(ask).await? else {
        return Ok(json!({"honours":[],"screen":[]}));
    };
    let Some(id) = item(&page["id"]) else {
        return Err(BAD);
    };
    let prizes = async { named(listed(&page, None)).await.unwrap_or_default() };
    // A show is often made from the whole series, so that counts when the book itself has nothing.
    let sources: Vec<&str> = std::iter::once(id)
        .chain(points(&page, "P179").take(2))
        .collect();
    let search = format!(
        "haswbstatement:{} haswbstatement:P4947|P4983",
        sources
            .iter()
            .map(|q| format!("P144={q}"))
            .collect::<Vec<_>>()
            .join("|")
    );
    let (prizes, made) = tokio::join!(prizes, pages(&search, "8"));
    let made = made?;
    let own: Vec<_> = made
        .iter()
        .filter(|p| points(p, "P144").any(|q| q == id))
        .collect();
    let chosen = if own.is_empty() {
        made.iter().collect()
    } else {
        own
    };
    let mut asked = tokio::task::JoinSet::new();
    let mut seen = Vec::new();
    for (kind, number) in chosen.into_iter().filter_map(filmed) {
        if seen.contains(&(kind, number)) {
            continue;
        }
        seen.push((kind, number));
        asked.spawn(async move {
            let Ok(v) = crate::titles::facts(kind, number).await else {
                return None;
            };
            let card = &v["card"];
            // A stage recording or a student film is not what anyone means by "the movie".
            let votes = v["votes"].as_u64().filter(|n| *n >= 30)?;
            Some((
                votes,
                json!({"id":format!("tmdb:{kind}:{number}"),"tmdb":number.to_string(),"kind":kind,
                    "title":text(&card["title"],160)?,"year":card["year"],"overview":card["overview"],
                    "poster":card["poster"],"backdrop":card["backdrop"]}),
            ))
        });
    }
    let mut screen: Vec<(u64, Value)> = Vec::new();
    while let Some(done) = asked.join_next().await {
        screen.extend(done.ok().flatten());
    }
    screen.sort_by_key(|(votes, _)| std::cmp::Reverse(*votes));
    let screen: Vec<_> = screen.into_iter().map(|(_, card)| card).take(4).collect();
    Ok(json!({"honours":honours(&prizes, None),"screen":screen}))
}

/// One part of what is known about a book: `sound`, `readers`, `world` or `review`.
pub async fn about(
    Path(part): Path<String>,
    Query(ask): Query<Ask>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let fits = |s: &str| (1..=200).contains(&s.trim().chars().count());
    if !fits(&ask.title) || !fits(&ask.author) || ask.work.len() > 40 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = format!(
        "book/{part}/{}/{}/{}",
        plain(&ask.title),
        plain(&ask.author),
        work(&ask.work).unwrap_or("")
    );
    if !matches!(part.as_str(), "sound" | "readers" | "world" | "review") {
        return Err(StatusCode::NOT_FOUND);
    }
    tell(&key, newest, move || async move {
        let found = match part.as_str() {
            "sound" => audible(&ask.title, &ask.author).await?,
            "readers" => library(&ask.work).await?,
            "world" => world(&ask).await?,
            _ => crate::reviews::book(short(&ask.title), &ask.author).await?,
        };
        let span = if part == "review" {
            crate::reviews::SPAN
        } else if found.is_null() {
            Span::of(DAY)
        } else {
            Span::of(7 * DAY)
        };
        Ok((found, span))
    })
    .await
}

/// Asks about one book that was filmed, for the checks in Settings.
pub(crate) async fn test() -> (bool, &'static str) {
    let ask = Ask {
        title: "The Martian".into(),
        author: "Andy Weir".into(),
        work: String::new(),
    };
    let (sound, world) = tokio::join!(audible(&ask.title, &ask.author), world(&ask));
    let heard = sound.is_ok_and(|v| v["overall"].is_object());
    let filmed = world.is_ok_and(|v| !v["screen"].as_array().is_none_or(Vec::is_empty));
    let films = secret("REQUEST_TMDB_TOKEN").is_ok();
    match (heard, filmed || !films) {
        (true, true) => (true, "Audible scores and film links are working."),
        (true, false) => (false, "Audible works, but the film of a book wasn't found."),
        (false, true) => (false, "Film links work, but Audible sent no scores."),
        _ => (false, "Neither Audible nor Wikidata answered."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_the_recording() {
        let one = |title: &str, by: &str, language: &str, n: u64| {
            json!({"title":title,"language":language,"authors":[{"name":by}],"narrators":[{"name":"R"}],
                "runtime_length_min":335,"publisher_summary":"<p>Tiny &amp; good.</p><p>Yes.</p>",
                "rating":{"overall_distribution":{"average_rating":4.7854,"num_ratings":n},
                    "performance_distribution":{"average_rating":0.0,"num_ratings":0}}})
        };
        let data = json!({"products":[
            one("Summary of Atomic Habits","Quick Reads","english",99_999),
            one("Atomic Habits","James Clear","french",50_000),
            one("Atomic Habits","James Clear","english",1),
            one("Atomic Habits: An Easy Way","James Clear","english",16_862)]});
        let v = recording(&data, "Atomic Habits", "James Clear");
        assert_eq!(v["overall"], json!({"value":4.8,"count":16_862}));
        assert!(v["voice"].is_null());
        assert_eq!(v["about"], "Tiny & good. Yes.");
        assert!(recording(&data, "Atomic", "James Clear").is_null());
        assert!(recording(&json!({}), "Atomic Habits", "James Clear").is_null());
    }
    #[test]
    fn reads_names_and_numbers() {
        assert_eq!(work("/works/OL17W"), Some("OL17W"));
        assert_eq!(work("OL17W/../x"), None);
        assert_eq!(short("Dune (Dune Chronicles, #1)"), "Dune");
        let page = json!({"labels":{"en":{"value":"The Martian"}},"aliases":{"en":[{"value":"Martian, The"}]},
            "claims":{"P4947":[{"mainsnak":{"datavalue":{"value":"286217"}}}]}});
        assert!(called(&page, "themartian") && !called(&page, "martian"));
        assert_eq!(filmed(&page), Some(("movie", 286_217)));
        assert_eq!(filmed(&json!({})), None);
    }
}
