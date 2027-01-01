//! The Internet Archive: looking around, what was taped off TV, and what one item holds. Nothing is
//! downloaded here. Each item shows the rights it lists, and a person picks what to play or save.
pub(crate) mod commentary;
pub(crate) mod drivein;
pub(crate) mod extras;
pub(crate) mod films;
pub(crate) mod finds;
pub(crate) mod follows;
pub(crate) mod hosts;
pub(crate) mod inside;
pub(crate) mod serials;
use crate::{
    known::{Answer, DAY, HOUR, Newest, Span, tell},
    titles::json_within,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
};
use regex::Regex;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
/// A tape or a film is larger than this. A trailer, an ad break or one scene is not.
const WHOLE: u64 = 250_000_000;
const SHOWN: usize = 24;
const PAGE: usize = 48;

fn enabled() -> bool {
    std::env::var("REQUEST_ENABLE_ARCHIVE").as_deref() != Ok("false")
        && std::env::var("REQUEST_ENABLE_CINEMA").as_deref() == Ok("true")
}
pub(crate) fn guard() -> Result<(), StatusCode> {
    enabled()
        .then_some(())
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
}
fn base() -> Result<Url, StatusCode> {
    crate::pipeline::librivox::archive().map_err(|_| BAD)
}
/// Two questions at a time, and none for a minute after archive.org says it is busy.
static TURN: Semaphore = Semaphore::const_new(2);
static BUSY: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(Default::default);

async fn ask(url: Url) -> Result<Value, StatusCode> {
    let _turn = TURN.acquire().await.map_err(|_| BAD)?;
    if BUSY.lock().await.is_some_and(|t| t > Instant::now()) {
        return Err(BAD);
    }
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Request/0.1 (https://github.com/Northcoded/request)")
        .build()
        .map_err(|_| BAD)?;
    let mut answer = http.get(url).send().await.map_err(|_| BAD)?;
    match answer.status().as_u16() {
        200 => json_within(&mut answer, 12_000_000).await,
        404 => Err(StatusCode::NOT_FOUND),
        429 | 503 => {
            *BUSY.lock().await = Some(Instant::now() + Duration::from_secs(60));
            Err(BAD)
        }
        _ => Err(BAD),
    }
}

/// The Archive gives one value or a list of them, whichever the uploader typed.
fn first(v: &Value) -> Option<String> {
    let one = match v {
        Value::Array(all) => all.first()?,
        one => one,
    };
    let s = match one {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then(|| s.chars().take(300).collect())
}
fn all(v: &Value) -> Vec<&str> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        Value::String(s) => vec![s],
        _ => vec![],
    }
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
}
pub(crate) fn valid(id: &str) -> bool {
    (1..=120).contains(&id.len())
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
fn year(row: &Value) -> Option<i64> {
    let given = first(&row["year"]).or_else(|| first(&row["date"]))?;
    given
        .get(..4)?
        .parse()
        .ok()
        // Later than this it is the day someone uploaded it.
        .filter(|y| (1880..=2010).contains(y))
}
/// What an item says about its own rights, in words. Request adds no opinion.
fn rights(row: &Value) -> Option<String> {
    if let Some(url) = first(&row["licenseurl"]) {
        let url = url.to_ascii_lowercase();
        if url.contains("publicdomain") {
            return Some("Public domain".into());
        }
        if let Some(rest) = url.split("/licenses/").nth(1) {
            let code = rest.split('/').next().unwrap_or("");
            if (2..=12).contains(&code.len())
                && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
            {
                return Some(format!("CC {}", code.to_uppercase()));
            }
        }
    }
    let said = plain(&first(&row["rights"]).or_else(|| first(&row["possible-copyright-status"]))?);
    (!said.is_empty()).then(|| said.chars().take(160).collect())
}
fn plain(raw: &str) -> String {
    scraper::Html::parse_fragment(raw)
        .root_element()
        .descendants()
        .filter(|n| {
            !n.parent()
                .and_then(|p| {
                    p.value()
                        .as_element()
                        .map(|e| e.name() == "script" || e.name() == "style")
                })
                .unwrap_or(false)
        })
        .filter_map(|n| n.value().as_text().map(|t| t.to_string()))
        .collect::<Vec<_>>()
        .iter()
        .flat_map(|t| t.split_whitespace())
        .collect::<Vec<_>>()
        .join(" ")
        // People type these into a form in a hurry.
        .replace("( ", "(")
        .replace(" )", ")")
        .trim_end_matches([',', ' ', ';'])
        .to_owned()
}
fn card(row: &Value) -> Option<Value> {
    let id = row["identifier"].as_str().filter(|i| valid(i))?;
    let title = plain(&first(&row["title"])?);
    if title.is_empty() {
        return None;
    }
    Some(
        json!({"id":format!("archive:{id}"),"kind":"archive","title":title,"year":year(row),
        "poster":format!("https://archive.org/services/img/{id}"),
        "sound":row["mediatype"] != "movies","rights":rights(row),"bytes":row["item_size"]}),
    )
}
async fn find(
    question: &str,
    rows: usize,
    page: usize,
    popular: bool,
) -> Result<Value, StatusCode> {
    let mut url = base()?.join("advancedsearch.php").map_err(|_| BAD)?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("q", question)
            .append_pair("rows", &rows.to_string())
            .append_pair("page", &page.to_string())
            .append_pair("output", "json");
        for field in [
            "identifier",
            "title",
            "year",
            "date",
            "mediatype",
            "collection",
            "item_size",
            "licenseurl",
            "rights",
            "creator",
        ] {
            q.append_pair("fl[]", field);
        }
        if popular {
            q.append_pair("sort[]", "downloads desc");
        }
    }
    let mut data = ask(url).await?;
    data["response"]["docs"]
        .is_array()
        .then(|| data["response"].take())
        .ok_or(BAD)
}
fn docs(found: &Value) -> &[Value] {
    found["docs"].as_array().map(Vec::as_slice).unwrap_or(&[])
}
/// Only words reach the search, never its operators.
fn words(s: &str) -> Vec<String> {
    s.replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .take(14)
        .collect()
}

// ---- What was taped off TV ----

const CHANNELS: &[&str] = &[
    "tbs",
    "wtbs",
    "tnt",
    "usa",
    "nbc",
    "abc",
    "cbs",
    "fox",
    "hbo",
    "amc",
    "cmt",
    "upn",
    "wgn",
    "ktla",
    "wpix",
    "wwor",
    "bravo",
    "showtime",
    "cinemax",
    "tcm",
    "cbc",
    "ctv",
    "citytv",
    "itv",
    "bbc",
    "bbc1",
    "bbc2",
    "syfy",
    "disney",
    "nickelodeon",
    "comedy",
    "central",
    "spike",
    "encore",
    "starz",
    "tmc",
    "wb",
    "cw",
    "pbs",
    "sci",
    "fi",
    "scifi",
    "sky",
    "superstation",
];
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
];
/// What people write around a film's name when they mean the film as it was on TV.
const AROUND: &[&str] = &[
    "a",
    "an",
    "and",
    "the",
    "on",
    "at",
    "of",
    "in",
    "from",
    "with",
    "w",
    "its",
    "by",
    "presents",
    "presented",
    "movie",
    "movies",
    "film",
    "night",
    "week",
    "weekend",
    "tv",
    "television",
    "broadcast",
    "recording",
    "recorded",
    "airing",
    "aired",
    "airs",
    "taped",
    "tape",
    "vhs",
    "betamax",
    "beta",
    "rip",
    "full",
    "complete",
    "entire",
    "original",
    "commercials",
    "commercial",
    "ads",
    "breaks",
    "included",
    "woc",
    "network",
    "channel",
    "ch",
    "premiere",
    "special",
    "version",
    "edited",
    "edit",
    "cut",
    "rare",
    "dinner",
    "monstervision",
    "monster",
    "vision",
    "joe",
    "bob",
    "briggs",
    "rhonda",
    "shear",
    "gilbert",
    "gottfried",
    "up",
    "all",
    "late",
    "show",
    "host",
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "afternoon",
    "primetime",
    "classic",
    "classics",
    "american",
    "hd",
    "ntsc",
    "pal",
    "dvd",
    "merged",
    "part",
];
/// Proof that it was on TV, rather than a store-bought tape.
const PROOF: &[&str] = &[
    "broadcast",
    "recording",
    "recorded",
    "airing",
    "aired",
    "taped",
    "commercials",
    "woc",
    "monstervision",
    "tbs",
    "wtbs",
    "tnt",
    "nbc",
    "abc",
    "cbs",
    "hbo",
    "amc",
    "cmt",
    "ctv",
    "itv",
    "superstation",
];
/// Pieces of a tape rather than the tape.
fn scraps(title: &str) -> bool {
    let w = words_all(title);
    let has = |x: &str| w.iter().any(|w| w == x);
    let line = format!(" {} ", w.join(" "));
    [
        "trailer",
        "trailers",
        "bumper",
        "bumpers",
        "bump",
        "bumps",
        "promo",
        "promos",
        "opening",
        "openings",
        "closing",
        "preview",
        "previews",
        "credits",
        "clip",
        "clips",
        "teaser",
        "featurette",
        "segments",
        "partial",
    ]
    .iter()
    .any(|x| has(x))
        || [
            " commercial breaks ",
            " not full ",
            " random bits ",
            " first 25 ",
        ]
        .iter()
        .any(|x| line.contains(x))
        || has("commercials")
            && !["with", "w", "original", "and", "full", "woc", "movie"]
                .iter()
                .any(|x| has(x))
}
/// Not for a shelf everyone at home walks past. Searching still finds it.
fn grown(title: &str) -> bool {
    let w = words_all(title);
    [
        "sex",
        "sexy",
        "nude",
        "nudist",
        "xxx",
        "erotic",
        "porn",
        "sorority",
        "nazi",
        "perversions",
        "sexbytes",
        "hardcore",
        "adult",
        "bondage",
        "erotica",
        "sensual",
        "softcore",
        "fetish",
    ]
    .iter()
    .any(|x| w.iter().any(|w| w == x))
}
fn words_all(s: &str) -> Vec<String> {
    s.replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}
/// Words as written, with None where one part of a title ends and the next begins.
fn parts(title: &str) -> Vec<Option<String>> {
    let mut text = title.replace(['\'', '’'], "").replace('&', " and ");
    for mark in [" w/", " W/", " episode ", " Episode "] {
        text = text.replace(mark, " | ");
    }
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            out.push(Some(std::mem::take(&mut word)));
        }
        if matches!(
            c,
            '|' | '¦' | '(' | ')' | '[' | ']' | '~' | ',' | ';' | '–' | '—' | '+' | '"' | '“' | '”'
        ) {
            out.push(None);
        }
    }
    if !word.is_empty() {
        out.push(Some(word));
    }
    out
}
fn roman(w: &str) -> bool {
    w.bytes()
        .all(|b| matches!(b.to_ascii_lowercase(), b'i' | b'v' | b'x'))
}
/// Films with the name of a day. Most tapes that say it were only made then.
const HOLIDAYS: &[&str] = &[
    "groundhog day",
    "halloween",
    "valentines day",
    "independence day",
    "new years eve",
    "new years day",
    "mothers day",
    "fathers day",
    "thanksgiving",
    "memorial day",
    "labor day",
    "christmas eve",
    "christmas",
    "april fools day",
    "black friday",
    "earth day",
    "boxing day",
    "easter",
    "super bowl",
];
/// This very film as it was on TV, and not a sequel, a scene or something else by that name.
fn taped(film: &str, released: Option<i64>, title: &str) -> bool {
    let wanted = words_all(&film.replace('&', " and "));
    // A tape of many shows names them all, with commas.
    if wanted.is_empty() || scraps(title) || title.matches(',').count() > 3 {
        return false;
    }
    let shouting = !title.chars().any(char::is_lowercase);
    let all = parts(title);
    let any_month = |side: &[&str]| {
        side.iter()
            .any(|w| MONTHS.contains(&w.to_lowercase().as_str()))
    };
    let is_year =
        |w: &str| w.len() == 4 && w.parse::<i64>().is_ok_and(|y| (1920..2100).contains(&y));
    let fits = |side: &[&str], right: bool| {
        let dated = any_month(side) || side.iter().any(|w| is_year(w));
        side.iter().enumerate().all(|(n, w)| {
            let low = w.to_lowercase();
            if w.bytes().all(|b| b.is_ascii_digit()) {
                return is_year(w) || w.len() <= 2 && dated && !(right && n == 0);
            }
            let name = !shouting
                && (3..=5).contains(&w.len())
                && !roman(w)
                && w.chars().any(|c| c.is_ascii_uppercase())
                && !w.chars().any(|c| c.is_ascii_lowercase());
            name || AROUND.contains(&low.as_str())
                || CHANNELS.contains(&low.as_str())
                || MONTHS.contains(&low.as_str())
                // "5th", "11PM"
                || low.len() <= 4 && low.starts_with(|c: char| c.is_ascii_digit())
        })
    };
    // "Nickelodeon (February 2, 2009/Groundhog Day)" was on that day, and isn't about it.
    let holiday = HOLIDAYS.contains(&wanted.join(" ").as_str());
    if holiday {
        let low = words_all(title);
        let near = released.is_some_and(|y| low.iter().any(|w| *w == y.to_string()));
        let film = [
            "movie", "film", "woc", "hbo", "tnt", "tbs", "amc", "premiere",
        ]
        .iter()
        .any(|w| low.iter().any(|l| l == w));
        if !near && !film || !low.starts_with(&wanted) && !near {
            return false;
        }
    }
    'from: for start in 0..all.len() {
        // The film's own words, whatever stands between them.
        let mut at = start;
        for w in &wanted {
            while at > start && all.get(at).is_some_and(Option::is_none) {
                at += 1;
            }
            match all.get(at) {
                Some(Some(x)) if x.to_lowercase() == *w => at += 1,
                _ => continue 'from,
            }
        }
        let words = |side: &mut dyn Iterator<Item = &Option<String>>| -> Vec<String> {
            side.map_while(|w| w.clone()).collect()
        };
        let mut left = words(&mut all[..start].iter().rev());
        left.reverse();
        let right = words(&mut all[at..].iter());
        let refs = |v: &'_ Vec<String>| v.iter().map(String::as_str).collect::<Vec<_>>().join(" ");
        let (l, r) = (refs(&left), refs(&right));
        let (l, r): (Vec<&str>, Vec<&str>) = (
            l.split(' ').filter(|w| !w.is_empty()).collect(),
            r.split(' ').filter(|w| !w.is_empty()).collect(),
        );
        if !fits(&l, false) || !fits(&r, true) {
            continue;
        }
        let rest: Vec<String> = all[..start]
            .iter()
            .chain(&all[at..])
            .flatten()
            .map(|w| w.to_lowercase())
            .collect();
        let line = format!(" {} ", rest.join(" "));
        let proof = rest.iter().any(|w| PROOF.contains(&w.as_str()))
            || [
                " up all night ",
                " night movie ",
                " dinner and a movie ",
                " monster vision ",
            ]
            .iter()
            .any(|p| line.contains(p));
        // An older film by the same name has an older year next to it.
        let older = released.is_some_and(|y| {
            rest.iter()
                .filter(|w| is_year(w))
                .filter_map(|w| w.parse::<i64>().ok())
                .any(|found| found < y - 1)
        });
        return proof && !older;
    }
    false
}

/// A series as it was on TV. Its name stands on its own, or right before an episode or a date.
fn episode(show: &str, title: &str) -> bool {
    let wanted = words_all(&show.replace('&', " and "));
    if wanted.is_empty() || scraps(title) || title.matches(',').count() > 6 {
        return false;
    }
    let marked = title.replace([':', '/', '•'], " | ").replace(" - ", " | ");
    let all = parts(&marked);
    let word = |n: usize| all.get(n).and_then(Option::as_deref);
    let around = |w: &str| {
        let low = w.to_lowercase();
        AROUND.contains(&low.as_str())
            || CHANNELS.contains(&low.as_str())
            || MONTHS.contains(&low.as_str())
            || low.starts_with(|c: char| c.is_ascii_digit())
            || matches!(
                low.as_str(),
                "season" | "episode" | "episodes" | "ep" | "marathon" | "finale" | "pilot"
            )
            || low.len() <= 7
                && low.starts_with('s')
                && low[1..].starts_with(|c: char| c.is_ascii_digit())
            || (3..=5).contains(&w.len()) && w.chars().all(|c| c.is_ascii_uppercase()) && !roman(w)
    };
    let here = (0..all.len()).any(|start| {
        wanted
            .iter()
            .enumerate()
            .all(|(n, w)| word(start + n).is_some_and(|x| x.to_lowercase() == *w))
            // "Barney & Friends" is another show.
            && (start == 0 || word(start - 1).is_none_or(|w| !matches!(w, "and" | "with" | "With" | "And") && around(w)))
            && word(start + wanted.len()).is_none_or(around)
    });
    let line = format!(" {} ", words_all(title).join(" "));
    here && (PROOF
        .iter()
        .any(|p| line.contains(&format!(" {p} ")) && !wanted.iter().any(|w| w == p))
        || [
            "ytv",
            "teletoon",
            "nickelodeon",
            "upn",
            "fox",
            "off air",
            "tv recording",
        ]
        .iter()
        .any(|p| line.contains(&format!(" {p} "))))
}

#[derive(Deserialize)]
pub(crate) struct Film {
    title: String,
    year: Option<i64>,
    /// A series, so any of its episodes will do.
    #[serde(default)]
    show: bool,
    #[serde(default)]
    tmdb: Option<i64>,
}
pub(crate) async fn on_tape(
    Query(film): Query<Film>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let name = words(&film.title);
    if name.is_empty() || film.title.len() > 160 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = format!(
        "archive/aired/{}{}/{}",
        if film.show { "show-" } else { "" },
        name.join("-"),
        film.year.unwrap_or(0)
    );
    tell(&key, newest, move || async move {
        let hints = "broadcast OR recording OR recorded OR airing OR aired OR commercials OR woc OR taped OR tv OR tbs OR tnt OR nbc OR abc OR cbs OR hbo OR amc OR cmt OR monstervision OR \"monster vision\" OR \"night movie\" OR \"dinner and a movie\" OR \"dinner a movie\" OR \"up all night\"";
        let least = if film.show { 60_000_000 } else { WHOLE };
        let found = find(
            &format!(
                "mediatype:movies AND item_size:[{least} TO 90000000000] AND title:(\"{}\") AND title:({hints})",
                name.join(" ")
            ),
            100,
            1,
            true,
        )
        .await?;
        let items: Vec<_> = docs(&found)
            .iter()
            .filter(|d| {
                first(&d["title"]).is_some_and(|t| {
                    if film.show {
                        episode(&film.title, &t)
                    } else {
                        taped(&film.title, film.year, &t)
                    }
                })
            })
            .filter_map(card)
            .take(12)
            .collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await
}

/// What people add to a film's name when it is still the whole film.
const COPY: &[&str] = &[
    "hd",
    "fhd",
    "dvd",
    "quality",
    "restored",
    "restoration",
    "remastered",
    "1080p",
    "720p",
    "480p",
    "4k",
    "full",
    "movie",
    "film",
    "feature",
    "colorized",
    "colourized",
    "complete",
    "version",
    "uncut",
    "widescreen",
    "bluray",
    "public",
    "domain",
    "classic",
    "high",
    "definition",
    "ipod",
];
/// The film itself, by its exact name and year.
fn whole_film(film: &str, released: i64, row: &Value) -> bool {
    let Some(title) = first(&row["title"]) else {
        return false;
    };
    let mut rest = words_all(&title.replace('&', " and "));
    let mut wanted = words_all(&film.replace('&', " and "));
    for side in [&mut rest, &mut wanted] {
        if side.len() > 1 && matches!(side[0].as_str(), "the" | "a" | "an") {
            side.remove(0);
        }
    }
    if wanted.is_empty() || !rest.starts_with(&wanted) || scraps(&title) {
        return false;
    }
    let near = |y: i64| (released - 1..=released + 1).contains(&y);
    let mut said = None;
    for w in &rest[wanted.len()..] {
        match w.parse::<i64>() {
            Ok(y) if (1890..2100).contains(&y) => said = Some(y),
            _ if COPY.contains(&w.as_str()) => {}
            _ => return false,
        }
    }
    said.or_else(|| year(row)).is_some_and(near)
}
/// Copies of this very film, whoever uploaded them. The household decides which one it wants.
pub(crate) async fn whole_films(
    State(db): State<sqlx::SqlitePool>,
    Query(film): Query<Film>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    // People linked these by hand, so they come before anything a search finds.
    let sure = match film.tmdb.and_then(films::held) {
        Some(f) if f.allowed(&films::said(&db).await?) => films::copies(f),
        _ => vec![],
    };
    let name = words(&film.title);
    let (Some(released), false) = (film.year, name.is_empty() || film.title.len() > 160) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let key = format!("archive/copy/{}/{released}", name.join("-"));
    let found = tell(&key, newest, move || async move {
        let found = find(
            &format!(
                "mediatype:movies AND item_size:[{WHOLE} TO 90000000000] AND title:(\"{}\")",
                name.join(" ")
            ),
            200,
            1,
            true,
        )
        .await?;
        let mut rows: Vec<_> = docs(&found)
            .iter()
            .filter(|d| whole_film(&film.title, released, d))
            .collect();
        // The Archive's own film shelves first, and what was made for a small screen last.
        rows.sort_by_key(|d| {
            let small =
                first(&d["title"]).is_some_and(|t| words_all(&t).iter().any(|w| w == "ipod"));
            let places = d["collection"].to_string();
            (
                small,
                !places.contains("\"feature_films\"") && !places.contains("\"silent_films\""),
            )
        });
        let items: Vec<_> = rows.into_iter().filter_map(card).take(40).collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await;
    if sure.is_empty() {
        return found;
    }
    let (more, old) = match found {
        Ok(Answer {
            value: Value::Array(more),
            old,
        }) => (more, old),
        _ => (vec![], false),
    };
    Ok(Answer {
        value: json!(films::before(sure, more)),
        old,
    })
}

// ---- Shelves ----

struct Shelf {
    group: &'static str,
    name: &'static str,
    question: &'static str,
    /// In megabytes. Nothing smaller is the whole thing.
    least: u64,
    /// Whole tapes, as they were on TV.
    taped: bool,
}
const fn tape(
    group: &'static str,
    name: &'static str,
    question: &'static str,
    least: u64,
) -> Shelf {
    Shelf {
        group,
        name,
        question,
        least,
        taped: true,
    }
}
const fn plain_shelf(group: &'static str, name: &'static str, question: &'static str) -> Shelf {
    Shelf {
        group,
        name,
        question,
        least: 0,
        taped: false,
    }
}
/// Words that say a title was on the air, for searches that would find anything otherwise.
const AIRED: &str = "(commercials OR broadcast OR \"off air\" OR vhs OR recording OR taped OR woc)";
/// Most of the TV ones began as channels in Rabbit Ears. AIRED in a search stands for the words above.
const SHELVES: &[Shelf] = &[
    tape(
        "movies",
        "Dinner and a Movie",
        "(title:(\"dinner and a movie\" OR \"dinner a movie\") AND (tbs OR collection:vhsvault OR title:(\"trashes dinner\"))) OR (mediatype:movies AND (subject:(\"dinner and a movie\" OR \"dinner a movie\") OR description:(\"dinner and a movie\" OR \"dinner a movie\")) AND (tbs OR \"claud mann\" OR \"paul gilmartin\" OR \"annabelle gurwitch\"))",
        10,
    ),
    tape(
        "movies",
        "Movies on TBS",
        "title:(tbs OR wtbs OR superstation) AND collection:vhsmovies AND NOT title:(commercials AND NOT (with OR woc))",
        250,
    ),
    tape(
        "movies",
        "MonsterVision",
        "title:(monstervision OR \"monster vision\" OR \"joe bob briggs\")",
        250,
    ),
    tape(
        "movies",
        "USA Up All Night",
        "title:(\"up all night\") AND usa AND NOT collection:vhscommercials",
        250,
    ),
    tape(
        "movies",
        "The Sunday night movie",
        "title:(\"sunday night movie\" OR \"monday night movie\" OR \"saturday night movie\" OR \"friday night movie\" OR \"thursday night movie\" OR \"night at the movies\" OR \"movie of the week\") AND NOT title:(news OR football OR \"rinse repeat\")",
        250,
    ),
    tape(
        "movies",
        "With the commercials left in",
        "title:(\"movie with commercials\" OR \"movie with original commercials\" OR \"with original commercials\" OR woc) AND collection:vhsmovies",
        250,
    ),
    tape(
        "movies",
        "Horror hosts",
        "title:(svengoolie OR \"movie macabre\" OR \"commander usa\" OR cusa OR \"saturday nightmares\" OR \"chiller theatre\" OR \"horror host\" OR \"creature features\" OR elvira)",
        250,
    ),
    tape(
        "movies",
        "Superchannel and pay TV",
        "title:(superchannel OR \"super channel\" OR \"first choice\" OR \"movie network\" OR hbo OR showtime OR cinemax) AND AIRED AND collection:(vhsmovies OR vhstvshows)",
        250,
    ),
    tape(
        "tv",
        "MuchMusic",
        "title:(muchmusic OR \"much music\") OR (subject:(muchmusic) AND title:(vhs OR tv))",
        80,
    ),
    tape(
        "tv",
        "MTV",
        "collection:musictelevision AND title:(mtv)",
        200,
    ),
    tape("tv", "TGIF", "title:(tgif) AND AIRED", 120),
    tape(
        "tv",
        "Sunday night cartoons",
        "title:(simpsons OR futurama OR \"king of the hill\" OR \"family guy\") AND (commercials OR \"off air\" OR broadcast)",
        80,
    ),
    tape(
        "tv",
        "Late night",
        "title:(letterman OR \"tonight show\" OR \"johnny carson\" OR \"saturday night live\" OR \"conan o'brien\") AND AIRED AND year:[1975 TO 2004]",
        120,
    ),
    tape(
        "tv",
        "Game shows",
        "collection:(gameshows OR vhstvshows) AND title:(\"price is right\" OR jeopardy OR \"wheel of fortune\" OR \"family feud\" OR \"supermarket sweep\" OR \"press your luck\" OR pyramid)",
        80,
    ),
    tape(
        "tv",
        "Canadian TV",
        "title:(cbc OR ctv OR citytv OR \"global tv\" OR tvontario OR \"tvo\" OR ckws) AND (vhs OR \"off air\" OR commercials) AND year:[1975 TO 2004] AND NOT collection:vhsinstructionals",
        80,
    ),
    tape(
        "tv",
        "The news",
        "collection:(vhsnews_1980s OR vhsnews_1990s)",
        80,
    ),
    Shelf {
        group: "tv",
        name: "Commercials",
        question: "collection:vhscommercials AND title:(commercials) AND year:[1978 TO 2002]",
        least: 60,
        taped: false,
    },
    tape(
        "kids",
        "Saturday morning",
        "title:(\"saturday morning\") AND AIRED AND collection:(vhskids OR dvdkids OR vhsvault)",
        200,
    ),
    tape("kids", "YTV", "title:(ytv) AND AIRED", 80),
    tape(
        "kids",
        "SNICK and Nickelodeon",
        "title:(snick OR nickelodeon) AND AIRED AND collection:vhskids AND NOT year:[2005 TO 2030]",
        200,
    ),
    tape("kids", "Teletoon", "title:(teletoon) AND AIRED", 60),
    tape(
        "kids",
        "TVO Kids",
        "title:(\"tvo kids\" OR \"tvo crawlspace\" OR \"elephant show\" OR \"today's special\" OR \"polka dot door\" OR \"mr dressup\" OR \"fred penner\")",
        60,
    ),
    tape(
        "kids",
        "Christmas",
        "title:(christmas) AND AIRED AND collection:(vhskids OR vhstvshows)",
        100,
    ),
    plain_shelf("kids", "Classic cartoons", "collection:classic_cartoons"),
    plain_shelf("films", "Classic films", "collection:feature_films"),
    plain_shelf("films", "Silent films", "collection:silent_films"),
    plain_shelf("films", "Film noir", "collection:film_noir"),
    plain_shelf("films", "Educational films", "collection:prelinger"),
    plain_shelf(
        "films",
        "Computer Chronicles",
        "collection:computerchronicles",
    ),
    plain_shelf(
        "sound",
        "Old-time radio",
        "collection:oldtimeradio AND mediatype:audio",
    ),
    plain_shelf(
        "sound",
        "Live concerts",
        "collection:etree AND mediatype:etree",
    ),
    plain_shelf(
        "sound",
        "Grateful Dead",
        "collection:GratefulDead AND mediatype:etree",
    ),
];
/// On a shelf the show's name is on the sign already, so each tape carries the film's.
fn label(shelf: &str, title: &str) -> String {
    let mut t = title.to_owned();
    let cuts: &[&str] = match shelf {
        "Dinner and a Movie" => &[
            "TBS Dinner & a Movie VHS Version",
            "Dinner And A Movie Episode",
            "Dinner & A Movie",
            "Dinner and a Movie",
        ],
        "MonsterVision" => &[
            "Monstervision with Joe Bob Briggs",
            "Monster Vision with Joe Bob Briggs",
            "Joe Bob Briggs MonsterVision",
            "Joe Bob Briggs Presents",
            "MonsterVision Presents",
            "- Joe Bob Briggs",
            "TNT MonsterVision",
            "MonsterVision",
            "Monster Vision",
        ],
        "USA Up All Night" => &["USA Up All Night"],
        "YTV" | "Teletoon" | "TVO Kids" => &["VHS TV -"],
        _ => return t,
    };
    for cut in cuts {
        // Lowercasing plain letters keeps every byte in its place.
        while let Some(at) = t.to_ascii_lowercase().find(&cut.to_ascii_lowercase()) {
            t.replace_range(at..at + cut.len(), " ");
        }
    }
    let t: String = t
        .chars()
        .filter(|c| !matches!(c, '"' | '“' | '”') && (*c as u32) < 0x1F000)
        .collect();
    let t = format!(" {t} ").replace(" '", " ").replace("' ", " ");
    let mut kept: Vec<_> = t
        .split_whitespace()
        .filter(|w| {
            !matches!(
                w.trim_matches(['(', ')', ',']),
                "WOC"
                    | "W/O/C"
                    | "TNT"
                    | "VHS"
                    | "Merged"
                    | "FULL"
                    | "Full"
                    | "Broadcast"
                    | "["
                    | "]"
            )
        })
        .collect();
    if kept.len() > 1 && kept[0].len() == 4 && kept[0].parse::<u32>().is_ok() {
        kept.remove(0);
    }
    let t = kept.join(" ");
    let t = t
        .trim_matches([' ', '-', '–', ':', ',', '~', '|', '\'', '"', '[', '(', '/'])
        .replace("()", "")
        .replace("[]", "");
    let t = t.trim().to_owned();
    if words_all(&t)
        .iter()
        .any(|w| w.chars().any(char::is_alphabetic))
        && t.len() > 2
    {
        t
    } else {
        title.to_owned()
    }
}
/// The search behind a shelf, in full.
fn asking(question: &str, least: u64) -> String {
    let size = if least > 0 {
        format!(
            " AND mediatype:movies AND item_size:[{} TO 90000000000]",
            least * 1_000_000
        )
    } else {
        String::new()
    };
    format!("({}){size}", question.replace("AIRED", AIRED))
}
/// The ones that carry the shelf's own name come before those that only mention it.
fn named(shelf: &str, rows: &mut [Value]) {
    let wanted: Vec<_> = words_all(shelf)
        .into_iter()
        .filter(|w| w != "and")
        .collect();
    rows.sort_by_key(|d| {
        let t = words_all(&first(&d["title"]).unwrap_or_default());
        let t: Vec<_> = t.into_iter().filter(|w| w != "and").collect();
        !t.windows(wanted.len()).any(|w| w == wanted)
    });
}
/// One shelf, filled. Nothing when the search finds nothing fit for it.
async fn filled(
    name: &str,
    question: &str,
    least: u64,
    taped: bool,
) -> Result<Option<Value>, StatusCode> {
    let found = find(&asking(question, least), 60, 1, true).await?;
    let mut had = std::collections::HashSet::new();
    let mut rows = docs(&found).to_vec();
    named(name, &mut rows);
    let items: Vec<_> = rows
        .iter()
        .filter_map(card)
        .filter(|c| {
            let t = c["title"].as_str().unwrap_or("");
            !(taped && scraps(t)) && !grown(t)
        })
        .map(|mut c| {
            c["title"] = json!(label(name, c["title"].as_str().unwrap_or("")));
            c
        })
        // The same tape is often there twice.
        .filter(|c| had.insert(words_all(c["title"].as_str().unwrap_or("")).join(" ")))
        .take(SHOWN)
        .collect();
    Ok((!items.is_empty())
        .then(|| json!({"name":name,"taped":taped,"items":items,"total":found["numFound"]})))
}
/// Several shelves at once, in the order they were asked for. One that fails is missing for an hour.
async fn stocked(wanted: Vec<(String, String, u64, bool)>) -> Result<(Value, Span), StatusCode> {
    let mut asked = tokio::task::JoinSet::new();
    for (n, (name, question, least, taped)) in wanted.into_iter().enumerate() {
        asked.spawn(async move { (n, filled(&name, &question, least, taped).await) });
    }
    let mut rows = Vec::new();
    let mut trouble = None;
    while let Some(done) = asked.join_next().await {
        match done.map_err(|_| BAD)? {
            (_, Err(why)) => trouble = Some(why),
            (_, Ok(None)) => {}
            (n, Ok(Some(row))) => rows.push((n, row)),
        }
    }
    if let (true, Some(why)) = (rows.is_empty(), trouble) {
        return Err(why);
    }
    rows.sort_by_key(|(n, _)| *n);
    let rows: Vec<_> = rows.into_iter().map(|(_, r)| r).collect();
    Ok((
        json!(rows),
        Span::of(if trouble.is_some() { HOUR } else { DAY }),
    ))
}
pub(crate) async fn shelves(
    Path(group): Path<String>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let wanted: Vec<_> = SHELVES
        .iter()
        .filter(|s| s.group == group)
        .map(|s| (s.name.into(), s.question.into(), s.least, s.taped))
        .collect();
    if wanted.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    tell(&format!("archive/shelves/{group}"), newest, move || {
        stocked(wanted)
    })
    .await
}
#[derive(Deserialize)]
pub(crate) struct Whole {
    name: String,
    page: usize,
}
/// Everything a shelf's search finds, and nothing taken out.
pub(crate) async fn shelf(
    Query(Whole { name, page }): Query<Whole>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let s = SHELVES
        .iter()
        .find(|s| words(s.name) == words(&name))
        .ok_or(StatusCode::NOT_FOUND)?;
    if !(1..=100).contains(&page) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = format!("archive/shelf/{}/{page}", words(s.name).join("-"));
    tell(&key, newest, move || async move {
        const MANY: usize = 60;
        let found = find(&asking(s.question, s.least), MANY, page, true).await?;
        let mut rows = docs(&found).to_vec();
        named(s.name, &mut rows);
        let items: Vec<_> = rows
            .iter()
            .filter_map(card)
            .map(|mut c| {
                c["title"] = json!(label(s.name, c["title"].as_str().unwrap_or("")));
                c
            })
            .collect();
        let total = found["numFound"].as_u64().unwrap_or(0);
        Ok((
            json!({"name":s.name,"items":items,"total":total,"more":total > (page * MANY) as u64}),
            Span::of(DAY),
        ))
    })
    .await
}
/// What was on TV that year.
pub(crate) async fn year_of(
    Path(year): Path<i64>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    if !(1940..=2009).contains(&year) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let on = |name: &str, question: String, least, taped| (name.to_owned(), question, least, taped);
    let mut wanted = vec![
        on(
            &format!("On TV in {year}"),
            format!(
                "year:{year} AND (collection:(vhstvshows OR classic_tv) OR title:(woc OR broadcast OR recording)) AND NOT title:(complete OR season OR remaster OR remastered)"
            ),
            80,
            true,
        ),
        on(
            "For the kids",
            format!("year:{year} AND collection:(vhskids OR animationandcartoons)"),
            60,
            true,
        ),
        on(
            "The news",
            format!(
                "year:{year} AND collection:(vhsnews OR newsandpublicaffairs OR tvnews) AND title:(news OR newscast)"
            ),
            40,
            true,
        ),
        on(
            "Music on TV",
            format!("year:{year} AND collection:(musictelevision OR vhsconcerts_music)"),
            60,
            true,
        ),
        on(
            "Commercials",
            format!(
                "year:{year} AND (collection:(vhscommercials OR classic_tv_commercials) OR subject:(commercials)) AND title:(commercials OR commercial OR ads)"
            ),
            1,
            false,
        ),
    ];
    if year < 1970 {
        wanted.push(on(
            "Films",
            format!("year:{year} AND collection:feature_films"),
            80,
            false,
        ));
    }
    tell(&format!("archive/year/{year}"), newest, move || {
        stocked(wanted)
    })
    .await
}
#[derive(Deserialize)]
pub(crate) struct Day {
    day: String,
}
/// Tapes made on this very day, years ago.
pub(crate) async fn today(
    Query(Day { day }): Query<Day>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let real = day.len() == 5
        && day
            .split_once('-')
            .and_then(|(m, d)| Some((m.parse::<u8>().ok()?, d.parse::<u8>().ok()?)))
            .is_some_and(|(m, d)| (1..=12).contains(&m) && (1..=31).contains(&d));
    if !real {
        return Err(StatusCode::BAD_REQUEST);
    }
    let dates: Vec<_> = (1978..=2005).map(|y| format!("{y}-{day}")).collect();
    // The Archive writes January 1 when somebody only knew the year, so the title has to say it then.
    let new_year = if day == "01-01" {
        "title:(\"january 1\" OR \"january 1st\" OR \"jan 1\" OR \"new years\" OR \"new year's\" OR \"1 1\" OR \"01 01\") AND "
    } else {
        ""
    };
    let wanted = vec![(
        "On this day".to_owned(),
        format!(
            "{new_year}date:({}) AND (title:AIRED OR collection:vhsvault OR collection:musictelevision) AND NOT collection:(speed_runs OR speedruns OR gamevideos)",
            dates.join(" OR ")
        ),
        60,
        true,
    )];
    tell(&format!("archive/day/{day}"), newest, move || {
        stocked(wanted)
    })
    .await
}
/// More by whoever made or kept it, or else more about the same things.
pub(crate) async fn like(
    Path(id): Path<String>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let known = look(&id, false).await?.value;
    let quoted = |s: &str| format!("\"{}\"", words(s).join(" "));
    // Everybody uses these, so they say nothing.
    const VAGUE: &str = "|vhs|tv|woc|commercials|commercial|ads|movie|movies|comedy|hd|1980s|1990s|television|tv broadcast|broadcast|recording|vhs recording|cable television|set-top box|morning|saturday|abc|nbc|cbs|fox|drama|";
    let subjects: Vec<_> = known["about_what"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !words(s).is_empty() && !VAGUE.contains(&format!("|{}|", s.to_lowercase())))
        .take(7)
        .map(quoted)
        .collect();
    let by = known["by"].as_str().filter(|b| !words(b).is_empty());
    let mut ways = Vec::new();
    if let Some(by) = by {
        ways.push(format!("creator:({})^3", quoted(by)));
    }
    if !subjects.is_empty() {
        let any = subjects.join(" OR ");
        ways.push(format!("title:({any})^4 OR subject:({any})"));
    }
    if ways.is_empty() {
        ways.push(format!(
            "title:({})",
            words(known["title"].as_str().unwrap_or("")).join(" OR ")
        ));
    }
    // The same corner of the Archive, or meetings and sermons turn up.
    let corner = known["corner"].as_str().unwrap_or("vhsvault").to_owned();
    let kind = if known["sound"] == true {
        "mediatype:(audio OR etree)".to_owned()
    } else {
        format!("mediatype:movies AND item_size:[60000000 TO 90000000000] AND collection:{corner}")
    };
    tell(&format!("archive/like/{id}"), newest, move || async move {
        let found = find(
            &format!("({}) AND {kind} AND NOT identifier:{id}", ways.join(" OR ")),
            40,
            1,
            false,
        )
        .await?;
        let mine = format!("archive:{id}");
        let items: Vec<_> = docs(&found)
            .iter()
            .filter_map(card)
            .filter(|c| {
                let t = c["title"].as_str().unwrap_or("");
                c["id"] != mine.as_str() && !scraps(t) && !grown(t)
            })
            .take(18)
            .collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await
}

// ---- Search ----

#[derive(Deserialize)]
pub(crate) struct Wanted {
    q: String,
    #[serde(default)]
    kind: String,
    page: Option<usize>,
}
/// A search by words, in one corner of the Archive or all of it.
fn question(q: &str, kind: &str) -> Option<String> {
    let name = words(q);
    if name.is_empty() {
        return None;
    }
    let only = match kind {
        "" => "mediatype:(movies OR audio OR etree)",
        "video" => "mediatype:movies",
        "taped" => {
            "mediatype:movies AND (title:(broadcast OR recorded OR recording OR commercials OR aired OR airing OR woc OR tbs OR tnt OR nbc OR abc OR cbs OR hbo OR \"night movie\" OR monstervision OR \"up all night\") OR collection:(vhsmovies OR vhstvshows))"
        }
        "radio" => "mediatype:audio AND collection:(oldtimeradio OR radioprograms)",
        "audio" => "mediatype:(audio OR etree)",
        _ => return None,
    };
    let size = if kind == "taped" {
        format!(" AND item_size:[{WHOLE} TO 90000000000]")
    } else {
        String::new()
    };
    let all = name.join(" AND ");
    // What is called that comes before what only mentions it.
    Some(format!("(title:({all})^20 OR ({all})) AND {only}{size}"))
}
pub(crate) async fn search(
    Query(wanted): Query<Wanted>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let name = words(&wanted.q);
    let page = wanted.page.unwrap_or(1);
    if name.is_empty() || wanted.q.len() > 200 || !(1..=20).contains(&page) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let question = question(&wanted.q, &wanted.kind).ok_or(StatusCode::BAD_REQUEST)?;
    let key = format!("archive/search/{}/{page}/{}", wanted.kind, name.join("-"));
    let tapes = wanted.kind == "taped";
    let mut inside =
        if page == 1 && matches!(wanted.kind.as_str(), "" | "taped" | "video" | "radio") {
            finds::hidden(&wanted.q, wanted.kind == "radio").await
        } else {
            vec![]
        };
    let mut answer = tell(&key, newest, move || async move {
        let found = find(&question, PAGE, page, false).await?;
        let total = found["numFound"].as_u64().unwrap_or(0);
        let items: Vec<_> = docs(&found)
            .iter()
            .filter_map(card)
            .filter(|c| !tapes || !scraps(c["title"].as_str().unwrap_or("")))
            .collect();
        let more = total > (page * PAGE) as u64 && page < 20;
        Ok((
            json!({"items":items,"total":total,"more":more}),
            Span::within(DAY, 7 * DAY),
        ))
    })
    .await?;
    let n = inside.len() as u64;
    if let (true, Some(rest)) = (n > 0, answer.value["items"].as_array_mut()) {
        inside.append(rest);
        answer.value["items"] = json!(inside);
        answer.value["total"] = json!(answer.value["total"].as_u64().unwrap_or(0) + n);
    }
    Ok(answer)
}

// ---- One item ----

/// Where archive.org keeps a file.
fn address(id: &str, file: &str) -> Option<String> {
    if file.is_empty()
        || file.len() > 400
        || file.split('/').any(|p| matches!(p, "" | "." | ".."))
        || file.chars().any(char::is_control)
    {
        return None;
    }
    let mut url = Url::parse("https://archive.org/").ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["download", id])
        .extend(file.split('/'));
    Some(url.into())
}
fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}
/// How well a browser and Jellyfin get along with a file. Nothing when it can't be played.
fn worth(f: &Value, sound: bool) -> Option<u8> {
    let name = f["name"].as_str()?;
    let format = f["format"].as_str().unwrap_or("").to_ascii_lowercase();
    if sound {
        return match ending(name).as_str() {
            "mp3" => Some(9),
            "m4a" | "m4b" => Some(8),
            "ogg" => Some(6),
            "flac" => Some(5),
            _ => None,
        };
    }
    match ending(name).as_str() {
        "mp4" | "m4v" if format.contains("h.264") => Some(9),
        // The Archive's own small copies, 320 pixels wide.
        "mp4" if format.contains("512kb") => Some(6),
        "mp4" | "m4v" => Some(8),
        "webm" => Some(7),
        "mkv" => Some(5),
        "ogv" => Some(4),
        "avi" | "mpg" | "mpeg" | "ts" | "mov" => Some(3),
        _ => None,
    }
}
/// "7799.29", "91:44" or "1:31:44" in seconds.
fn seconds(v: &Value) -> Option<u64> {
    if let Some(n) = number(v) {
        return Some(n as u64);
    }
    v.as_str()?.split(':').try_fold(0u64, |sum, p| {
        Some(sum * 60 + p.trim().parse::<f64>().ok()? as u64)
    })
}
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let (mut digits, mut rest) = (String::new(), String::new());
    for c in s.chars() {
        if c.is_ascii_digit() && digits.len() < 18 {
            if !rest.is_empty() {
                out.push((digits.parse().unwrap_or(0), std::mem::take(&mut rest)));
                digits.clear();
            }
            digits.push(c);
        } else {
            rest.extend(c.to_lowercase());
        }
    }
    out.push((digits.parse().unwrap_or(0), rest));
    out
}
/// The stills the Archive took of a video, a few of them, each with its second.
fn scenes(id: &str, file: &str, files: &[Value]) -> Vec<Value> {
    let bare = file.strip_suffix(".ia.mp4").unwrap_or(file);
    let stem = bare.rsplit_once('.').map_or(bare, |(a, _)| a);
    let start = format!("{id}.thumbs/{stem}_");
    let mut found: Vec<(u64, &str)> = files
        .iter()
        .filter_map(|f| {
            let name = f["name"].as_str()?;
            let at = name.strip_prefix(&start)?.strip_suffix(".jpg")?;
            (at.len() == 6).then(|| Some((at.parse().ok()?, name)))?
        })
        .collect();
    found.sort_unstable();
    // The first is often black.
    if found.len() > 6 {
        found.remove(0);
    }
    let every = found.len().div_ceil(24).max(1);
    found
        .into_iter()
        .step_by(every)
        .filter_map(|(at, name)| Some(json!([at, address(id, name)?])))
        .collect()
}
/// One row for each thing to play. The Archive keeps several copies of most.
fn playable(id: &str, files: &[Value]) -> Vec<Value> {
    let mut open: Vec<_> = files.iter().filter(|f| f["private"] != "true").collect();
    let sound = !open.iter().any(|f| worth(f, false).is_some());
    let size = |f: &Value| number(&f["size"]).unwrap_or(f64::MAX);
    // A DVD's menus are videos too, a few kilobytes each.
    if !sound
        && open
            .iter()
            .any(|f| worth(f, false).is_some() && size(f) > 4e6)
    {
        open.retain(|f| worth(f, false).is_none() || size(f) > 1e6);
    }
    let mut best: HashMap<&str, (u8, &Value)> = HashMap::new();
    for f in &open {
        let (Some(name), Some(n)) = (f["name"].as_str(), worth(f, sound)) else {
            continue;
        };
        let source = f["original"].as_str().unwrap_or(name);
        let known = best.entry(source).or_insert((n, f));
        if n > known.0 {
            *known = (n, f);
        }
    }
    let tall = |f: &Value| number(&f["height"]).unwrap_or(0.0);
    // The upload itself, when it is clearly sharper than the copy a browser plays.
    let better = |source: &str, chosen: &Value| {
        let f = open.iter().find(|f| f["name"] == source)?;
        (!sound && tall(chosen) > 0.0 && tall(f) > tall(chosen) * 1.15 && worth(f, false).is_some())
            .then(|| json!({"file":source,"bytes":number(&f["size"]).map(|n| n as u64),"height":tall(f) as u64,"sha1":hash(f),"url":address(id, source)}))
    };
    let mut rows: Vec<_> = best
        .into_iter()
        .filter_map(|(source, (n, f))| {
            let name = f["name"].as_str()?;
            let title = first(&f["title"]).unwrap_or_else(|| {
                source
                    .rsplit('/')
                    .next()
                    .unwrap_or(source)
                    .rsplit_once('.')
                    .map_or(source, |(a, _)| a)
                    .replace('_', " ")
            });
            // "VTS 01 3" is the third piece of a disc.
            let title = match title.strip_prefix("VTS ").and_then(|t| t.split_once(' ')) {
                Some((_, part)) if part.bytes().all(|b| b.is_ascii_digit()) => format!("Part {part}"),
                _ => title,
            };
            Some((
                natural(source),
                json!({"file":name,"title":title.chars().take(160).collect::<String>(),"url":address(id, name)?,
                "bytes":number(&f["size"]).map(|n| n as u64),"seconds":seconds(&f["length"]),
                "height":number(&f["height"]).filter(|h| *h > 0.0).map(|h| h as u64),"browser":n > 5,"scenes":scenes(id, name, files),
                "sha1":hash(f),"better":better(source, f),"source":source}),
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rows: Vec<_> = rows.into_iter().map(|(_, r)| r).take(2000).collect();
    if !sound {
        let names: Vec<_> = rows
            .iter()
            .map(|r| r["source"].as_str().unwrap_or("").to_owned())
            .collect();
        for (row, (season, n)) in rows.iter_mut().zip(numbers(&names)) {
            row["episode"] = json!([season, n]);
        }
    }
    for row in &mut rows {
        row.as_object_mut().map(|r| r.remove("source"));
    }
    rows
}
fn hash(f: &Value) -> Option<&str> {
    f["sha1"]
        .as_str()
        .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

static CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,2})[ ._-]*e(\d{1,3})(?:\D|$)|(?:^|\D)(\d{1,2})x(\d{2,3})(?:\D|$)")
        .expect("pattern")
});
static SEASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:season|series)[ ._-]*(\d{1,2})(?:\D|$)").expect("pattern")
});
static EPISODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-z])(?:episode|ep)[ ._-]*(\d{1,3})(?:\D|$)").expect("pattern")
});
/// A number that stands alone, as in "Green Acres - 001 - Oliver" or "UFO.01.Identified".
static ALONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[ ._-])(\d{1,3})(?:[ ._-]|$)").expect("pattern"));
/// The season and episode a name spells out.
fn numbered(name: &str) -> (Option<u32>, Option<u32>) {
    let n = |c: &regex::Captures, at: usize| c.get(at).and_then(|m| m.as_str().parse().ok());
    if let Some(c) = CODE.captures(name) {
        return (n(&c, 1).or(n(&c, 3)), n(&c, 2).or(n(&c, 4)));
    }
    (
        SEASON.captures(name).and_then(|c| n(&c, 1)),
        EPISODE.captures(name).and_then(|c| n(&c, 1)),
    )
}
/// A season and an episode for each file of a set. They come from the names when those agree, and
/// otherwise from the order the files are in.
fn numbers(names: &[String]) -> Vec<(Option<u32>, u32)> {
    let mut found: Vec<_> = names.iter().map(|n| numbered(n)).collect();
    if found.iter().any(|(_, e)| e.is_none()) {
        for (row, name) in found.iter_mut().zip(names) {
            let file = name.rsplit('/').next().unwrap_or(name);
            let stem = file.rsplit_once('.').map_or(file, |(a, _)| a);
            row.1 = row.1.or_else(|| {
                ALONE
                    .captures(stem)
                    .and_then(|c| c[1].parse().ok())
                    .filter(|_| names.len() > 1)
            });
        }
    }
    // Some sets count on from season to season, but every season begins at one.
    let mut last: std::collections::BTreeMap<u32, (u32, u32)> = Default::default();
    for (season, n) in &found {
        if let (Some(s), Some(n)) = (season, n) {
            let e = last.entry(*s).or_insert((*n, *n));
            *e = (e.0.min(*n), e.1.max(*n));
        }
    }
    let mut had = std::collections::HashSet::new();
    let fine = found
        .iter()
        .all(|(s, n)| n.is_some_and(|n| n > 0) && had.insert((*s, *n)));
    if !fine {
        let mut next: HashMap<Option<u32>, u32> = HashMap::new();
        return found
            .iter()
            .map(|(s, _)| {
                let n = next.entry(*s).or_insert(0);
                *n += 1;
                (*s, *n)
            })
            .collect();
    }
    found
        .iter()
        .map(|(s, n)| {
            let n = n.unwrap_or(1);
            let before = s
                .and_then(|s| Some((last.get(&s)?.0, last.get(&s.checked_sub(1)?)?.1)))
                .filter(|(from, end)| *from == end + 1)
                .map_or(0, |(_, end)| end);
            (*s, n - before)
        })
        .collect()
}
fn about(id: &str, data: &Value) -> Result<Value, StatusCode> {
    let meta = &data["metadata"];
    if meta["identifier"] != id || data["is_dark"] == true {
        return Err(StatusCode::NOT_FOUND);
    }
    let files = playable(
        id,
        data["files"].as_array().map(Vec::as_slice).unwrap_or(&[]),
    );
    let mut card = card(meta).ok_or(StatusCode::NOT_FOUND)?;
    let words = all(&meta["description"]).join(" ");
    card["about"] = json!(plain(&words).chars().take(2400).collect::<String>());
    card["by"] = json!(first(&meta["creator"]).map(|c| plain(&c)));
    card["date"] = json!(first(&meta["date"]).filter(|d| d.len() <= 10));
    card["about_what"] = json!(
        all(&meta["subject"])
            .into_iter()
            .flat_map(|s| s.split([';', ',']))
            .map(str::trim)
            .filter(|s| (2..60).contains(&s.len()))
            .take(12)
            .collect::<Vec<_>>()
    );
    card["corner"] = json!(all(&meta["collection"]).into_iter().find(|c| {
        valid(c)
            && !c.starts_with("fav-")
            && !matches!(
                *c,
                "opensource_movies"
                    | "community"
                    | "mirrortube"
                    | "social-media-video"
                    | "additional_collections"
                    | "additional_collections_video"
            )
    }));
    card["page"] = json!(format!("https://archive.org/details/{id}"));
    // The longest is what someone came for, the rest are extras.
    card["first"] = json!(
        files
            .iter()
            .enumerate()
            .max_by_key(|(n, f)| (
                f["seconds"].as_u64().or(f["bytes"].as_u64()).unwrap_or(0),
                std::cmp::Reverse(*n)
            ))
            .map_or(0, |(n, f)| {
                let piece = f["title"].as_str().is_some_and(|t| t.starts_with("Part "));
                if card["sound"] == true || piece { 0 } else { n }
            })
    );
    card["files"] = json!(files);
    // Books open in the Archive's reader and old games in its emulator.
    card["opens"] = if meta["mediatype"] == "texts" {
        json!("read")
    } else if meta["mediatype"] == "software" && first(&meta["emulator"]).is_some() {
        json!("play")
    } else if meta["mediatype"] == "image" {
        json!("see")
    } else {
        Value::Null
    };
    if card["opens"] == "see" {
        let size = |f: &&Value| number(&f["size"]).unwrap_or(0.0) as u64;
        card["picture"] = json!(
            data["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| {
                    f["name"].as_str().is_some_and(|n| {
                        matches!(ending(n).as_str(), "jpg" | "jpeg" | "png") && !n.starts_with("__")
                    }) && size(f) < 15_000_000
                })
                .max_by_key(size)
                .and_then(|f| address(id, f["name"].as_str()?))
        );
    }
    Ok(card)
}
/// Everything the Archive says about one item, asked again each time.
pub(crate) async fn listing(id: &str) -> Result<Value, StatusCode> {
    ask(base()?.join(&format!("metadata/{id}")).map_err(|_| BAD)?).await
}
pub(crate) async fn look(id: &str, newest: bool) -> Result<Answer, StatusCode> {
    guard()?;
    if !valid(id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = id.to_owned();
    tell(&format!("archive/whole/{id}"), newest, move || async move {
        let url = base()?.join(&format!("metadata/{id}")).map_err(|_| BAD)?;
        Ok((about(&id, &ask(url).await?)?, Span::within(DAY, 30 * DAY)))
    })
    .await
}
pub(crate) async fn item(
    Path(id): Path<String>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    look(&id, newest).await
}
/// The file someone picked, as the Archive lists it.
pub(crate) struct Picked {
    pub(crate) url: String,
    pub(crate) bytes: Option<i64>,
    pub(crate) sha1: Option<String>,
}
pub(crate) async fn picked(id: &str, file: &str, newest: bool) -> Result<Picked, StatusCode> {
    let answer = look(id, newest).await?;
    if newest && answer.old {
        return Err(BAD);
    }
    let card = answer.value;
    if card["sound"] == true {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    card["files"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|f| [f, &f["better"]])
        .find(|f| f["file"] == file)
        .and_then(|f| {
            Some(Picked {
                url: f["url"].as_str()?.to_owned(),
                bytes: f["bytes"].as_i64().filter(|b| *b > 0),
                sha1: f["sha1"].as_str().map(str::to_owned),
            })
        })
        .ok_or(StatusCode::NOT_FOUND)
}
/// A video's name without what tells its versions apart.
fn stem(file: &str) -> String {
    let mut name = file.to_lowercase();
    while let Some(at) = name.rfind('.').filter(|at| {
        let end = &name[at + 1..];
        end.len() < 5 && end.starts_with(|c: char| c.is_ascii_lowercase())
    }) {
        name.truncate(at);
    }
    name.trim_end_matches("_512kb").to_owned()
}
/// The version of a video that `picked` knows, for a file somebody found another way.
pub(crate) async fn nearest(id: &str, file: &str) -> Result<String, StatusCode> {
    let card = look(id, false).await?.value;
    let files = || card["files"].as_array().into_iter().flatten();
    let named = |f: &&Value| f["file"] == file || f["better"]["file"] == file;
    if files().any(|f| named(&f)) {
        return Ok(file.to_owned());
    }
    let wanted = stem(file);
    files()
        .filter_map(|f| f["file"].as_str())
        .find(|f| stem(f) == wanted)
        .map(str::to_owned)
        .ok_or(StatusCode::NOT_FOUND)
}
/// Opens a file from where it was left. Only archive.org and its own storage servers are followed.
pub(crate) async fn stream(
    url: &str,
    from: u64,
    size: u64,
) -> Result<reqwest::Response, StatusCode> {
    let wanted = Url::parse(url).map_err(|_| BAD)?;
    if wanted.host_str() != Some("archive.org") || !wanted.path().starts_with("/download/") {
        return Err(BAD);
    }
    let mut from_there = base()?;
    from_there.set_path(wanted.path());
    crate::debrid::audio::part(from_there, from, size, crate::debrid::audio::Reach::Archive).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_of_one_video() {
        for other in [
            "a/Ch. 1.ia.mp4",
            "a/Ch. 1_512kb.mp4",
            "a/Ch. 1.mpeg",
            "A/ch. 1.MP4",
        ] {
            assert_eq!(stem(other), stem("a/Ch. 1.mp4"), "{other}");
        }
        assert_ne!(stem("Ch01.mp4"), stem("Ch02.mp4"));
    }
    #[test]
    fn the_whole_film_and_no_other() {
        let row = |title: &str, year: Option<i64>| json!({"title":title,"year":year.map(|y| y.to_string())});
        for (title, year) in [
            ("Night of the Living Dead", Some(1968)),
            ("Night of the Living Dead (1968) - restored", None),
            ("The Night Of The Living Dead 1080p HD", Some(1968)),
        ] {
            assert!(
                whole_film("Night of the Living Dead", 1968, &row(title, year)),
                "{title}"
            );
        }
        for (title, year) in [
            // Nobody knows which one this is.
            ("Night of the Living Dead", None),
            ("Night of the Living Dead", Some(1990)),
            ("Night of the Living Dead trailer", Some(1968)),
            ("Night of the Living Dead 3D commentary", Some(1968)),
            ("Return to Night of the Living Dead", Some(1968)),
        ] {
            assert!(
                !whole_film("Night of the Living Dead", 1968, &row(title, year)),
                "{title}"
            );
        }
    }
    #[test]
    fn episodes_by_name_or_by_order() {
        let of = |names: &[&str]| numbers(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(
            of(&["Show S02E03.mp4", "Show s02 e04.mkv"]),
            [(Some(2), 3), (Some(2), 4)]
        );
        assert_eq!(of(&["show 1x05.avi"]), [(Some(1), 5)]);
        assert_eq!(
            of(&["Mr. Dressup (episode 1 from season 15, 1981).mp4"]),
            [(Some(15), 1)]
        );
        assert_eq!(
            of(&["UFO.01.Identified.avi", "UFO.02.Exposed.avi"]),
            [(None, 1), (None, 2)]
        );
        // Counting on from season to season.
        assert_eq!(
            of(&[
                "Season 1/Acres - 001 - A.mpg",
                "Season 1/Acres - 002 - B.avi",
                "Season 2/Acres - 003 - C.avi"
            ]),
            [(Some(1), 1), (Some(1), 2), (Some(2), 1)]
        );
        // Names that say nothing, or the same thing twice.
        assert_eq!(
            of(&["20170403-131750.MPG", "20170403-133548.MPG"]),
            [(None, 1), (None, 2)]
        );
        assert_eq!(of(&["a 1.mp4", "b 1.mp4"]), [(None, 1), (None, 2)]);
        assert_eq!(of(&["Jaws tape 1986.mpg"]), [(None, 1)]);
    }
    /// Titles as they are at archive.org.
    #[test]
    fn a_film_as_it_was_on_tv() {
        for (film, year, title) in [
            (
                "Dumb and Dumber",
                1994,
                "Dumb and Dumber (1994) 9GO TV Broadcast",
            ),
            ("Dumb and Dumber", 1994, "Dumb And Dumber (CMT Recording)"),
            (
                "Jaws",
                1975,
                "ABC Sunday Night Movie Jaws (July 20, 1986) woc,",
            ),
            ("Jaws", 1975, "ABC Sunday Night Movie Jaws ( 1986, WOC)"),
            (
                "Jaws III",
                1983,
                "1995 | Jaws III | USA Movie | Full Movie with Commercials | USA",
            ),
            (
                "Rocky III",
                1982,
                "Dinner & A Movie: Rocky III w/ Randy Savage and TKO Antipasto (WOC)",
            ),
            (
                "National Lampoon's Vacation",
                1983,
                "National Lampoon’s Vacation (1983) – TBS Dinner & a Movie VHS Version (Rare Intro)",
            ),
            (
                "Somewhere in Time",
                1980,
                "Somewhere In Time Dinner And A Movie Episode Jane S'mores",
            ),
            (
                "Halloween III: Season of the Witch",
                1982,
                "Monstervision with Joe Bob Briggs: Halloween III Season Of The Witch",
            ),
            (
                "Good Will Hunting",
                1997,
                "Good Will Hunting ABC WOC 2001 02 19",
            ),
            (
                "Superman III",
                1983,
                "1993 | Superman III | TBS Movie Sunday | Full Movie with Commercials | TBS",
            ),
            (
                "Friday the 13th",
                1980,
                "Friday The 13th TNT Monstervision WOC",
            ),
            ("Groundhog Day", 1993, "Groundhog Day TBS 1998 WOC"),
            ("Groundhog Day", 1993, "Groundhog Day (1993) NBC broadcast"),
        ] {
            assert!(taped(film, Some(year), title), "{film} in {title}");
        }
        for (film, year, title) in [
            (
                "Dumb and Dumber",
                1994,
                "Dumb And Dumber (1994) Open Matte DVD ISO",
            ),
            (
                "Dumb and Dumber",
                1994,
                "Opening to Dumb and Dumber 1995 VHS [True HQ] (version #1)",
            ),
            (
                "Dumb and Dumber",
                1994,
                "Most Daring: Dumb and Dumber (S7 E6) (2010)",
            ),
            (
                "Dumb and Dumber",
                1994,
                "1994 Dumb And Dumber Movie Commercial # 1",
            ),
            (
                "Jaws",
                1975,
                "1995 | Jaws III | USA Movie | Full Movie with Commercials | USA",
            ),
            ("Jaws", 1975, "Jaws The Revenge AMC TV Cut"),
            ("Jaws", 1975, "Commander USA - Mako The Jaws Of Death"),
            ("Jaws", 1975, "Jaws On TNT Commercial Breaks 1997"),
            ("Jaws", 1975, "Jaws ( 1975) End Credit’s But It’s On AMC"),
            (
                "Superman",
                1978,
                "1993 | Superman III | TBS Movie Sunday | Full Movie with Commercials | TBS",
            ),
            (
                "Ghostbusters",
                2016,
                "Ghostbusters (1984) (January 1988 Recording, ABC Sunday Night Movie, With Commercials)",
            ),
            ("Superman", 1978, "Superman 2 ABC broadcast 1985"),
            (
                "Groundhog Day",
                1993,
                "Noggin Ni Hao Kai Lan Premiere (February 2, 2009/Groundhog Day)",
            ),
            (
                "Groundhog Day",
                1993,
                "The First Day of Nickelodeon Playdate/Nickelodeon (February 2, 2009/Groundhog Day) recording",
            ),
        ] {
            assert!(!taped(film, Some(year), title), "{film} is not {title}");
        }
    }
    #[test]
    fn a_series_as_it_was_on_tv() {
        for (show, title) in [
            (
                "The Simpsons",
                "The Simpsons: \"Homerpalooza\" & \"Summer Of 4 Ft. 2\" Original Broadcast (1996)",
            ),
            (
                "King of the Hill",
                "King of the Hill - After the Mold Rush Full Broadcast w/ Commercials ( Syndication )",
            ),
            (
                "Dragon Ball Z",
                "Dragon Ball Z Marathon - YTV with commercials - Canada (1997)",
            ),
            ("Teen Angel", "Teen Angel ABC broadcast 1997"),
        ] {
            assert!(episode(show, title), "{show} in {title}");
        }
        for (show, title) in [
            ("Heroes", "Marvel Heroes United broadcast 1998"),
            ("The Simpsons", "Opening to The Simpsons 1997 VHS"),
            ("Friends", "Animals Friends (2009) VHS recording"),
            ("Family Guy", "Family Guy commercials"),
            ("Friends", "Barney & Friends S02E14 (1996 PBS Kids Airing)"),
        ] {
            assert!(!episode(show, title), "{show} is not {title}");
        }
    }
    #[test]
    fn a_tape_carries_the_film_s_name() {
        for (shelf, title, short) in [
            (
                "MonsterVision",
                "Monstervision with Joe Bob Briggs: The Funhouse",
                "The Funhouse",
            ),
            (
                "MonsterVision",
                "Friday The 13th TNT Monstervision WOC",
                "Friday The 13th",
            ),
            (
                "USA Up All Night",
                "USA Up All Night Killer Klowns From Outer Space",
                "Killer Klowns From Outer Space",
            ),
            ("USA Up All Night", "USA Up All Night", "USA Up All Night"),
            (
                "Dinner and a Movie",
                "Somewhere In Time Dinner And A Movie Episode Jane S'mores",
                "Somewhere In Time Jane S'mores",
            ),
        ] {
            assert_eq!(label(shelf, title), short);
        }
    }
    #[test]
    fn one_row_for_each_film() {
        let files = [
            json!({"name":"Jaws.mpg","format":"MPEG2","size":"22653605888","length":"9223.54","height":"480"}),
            json!({"name":"Jaws.mp4","format":"h.264","original":"Jaws.mpg","size":"914453864","length":"9223.58","height":"480"}),
            json!({"name":"Extra #2.mp4","format":"MPEG4","size":"94756900","length":"239.08"}),
            json!({"name":"VIDEO_TS.mp4","format":"h.264","size":"16351"}),
            json!({"name":"an-item.thumbs/Jaws_000060.jpg","format":"Thumbnail"}),
            json!({"name":"an-item.thumbs/Jaws_000120.jpg","format":"Thumbnail"}),
            json!({"name":"secret.mp4","format":"h.264","private":"true"}),
            json!({"name":"../up.mp4","format":"h.264"}),
            json!({"name":"Jaws.mp3","format":"MP3"}),
        ];
        let rows = playable("an-item", &files);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[1]["file"], "Jaws.mp4");
        assert_eq!(rows[1]["seconds"], 9223);
        assert_eq!(
            rows[1]["scenes"][1],
            json!([
                120,
                "https://archive.org/download/an-item/an-item.thumbs/Jaws_000120.jpg"
            ])
        );
        assert_eq!(
            rows[0]["url"],
            "https://archive.org/download/an-item/Extra%20%232.mp4"
        );
        let card = about("an-item", &json!({"files":files,"metadata":{"identifier":"an-item","title":"Jaws","mediatype":"movies",
            "description":"<b>On</b> ABC<script>x</script>","licenseurl":"http://creativecommons.org/licenses/by-nc-nd/2.5/"}})).unwrap();
        assert_eq!(
            (&card["first"], &card["rights"]),
            (&json!(1), &json!("CC BY-NC-ND"))
        );
        assert_eq!(seconds(&json!("1:31:44")), Some(5504));
        assert!(!valid("../x") && !valid("a/b") && valid("dumb-and-dumber_9go"));
    }
    #[test]
    fn only_words_are_searched() {
        assert_eq!(
            words("jaws\") OR collection:(x"),
            ["jaws", "or", "collection", "x"]
        );
    }
}
