//! The Internet Archive: looking around, what was taped off TV, and what one item holds. Nothing is
//! downloaded here. Each item shows the rights it lists, and a person picks what to play or save.
use crate::{
    known::{Answer, DAY, HOUR, Newest, Span, tell},
    titles::json_within,
};
use axum::{
    extract::{Path, Query},
    http::StatusCode,
};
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
fn guard() -> Result<(), StatusCode> {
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
fn valid(id: &str) -> bool {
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
        "sound":row["mediatype"] != "movies","rights":rights(row)}),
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
        "sex", "sexy", "nude", "nudist", "xxx", "erotic", "porn", "sorority", "nazi",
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

#[derive(Deserialize)]
pub(crate) struct Film {
    title: String,
    year: Option<i64>,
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
        "archive/taped/{}/{}",
        name.join("-"),
        film.year.unwrap_or(0)
    );
    tell(&key, newest, move || async move {
        let hints = "broadcast OR recording OR recorded OR airing OR aired OR commercials OR woc OR taped OR tv OR tbs OR tnt OR nbc OR abc OR cbs OR hbo OR amc OR cmt OR monstervision OR \"monster vision\" OR \"night movie\" OR \"dinner and a movie\" OR \"dinner a movie\" OR \"up all night\"";
        let found = find(
            &format!(
                "mediatype:movies AND item_size:[{WHOLE} TO 90000000000] AND title:(\"{}\") AND title:({hints})",
                name.join(" ")
            ),
            100,
            1,
            true,
        )
        .await?;
        let items: Vec<_> = docs(&found)
            .iter()
            .filter(|d| first(&d["title"]).is_some_and(|t| taped(&film.title, film.year, &t)))
            .filter_map(card)
            .take(12)
            .collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await
}

// ---- Shelves ----

type Shelf = (&'static str, &'static str, bool);
/// Its name, its search, and whether only whole tapes belong on it.
const SHELVES: &[Shelf] = &[
    (
        "Dinner and a Movie",
        "title:(\"dinner and a movie\" OR \"dinner a movie\") AND (tbs OR collection:vhsvault) AND NOT collection:(twitchstreams OR community_media)",
        true,
    ),
    (
        "MonsterVision",
        "title:(monstervision OR \"monster vision\" OR \"joe bob briggs\")",
        true,
    ),
    (
        "USA Up All Night",
        "title:(\"up all night\") AND usa AND NOT collection:vhscommercials",
        true,
    ),
    (
        "The Sunday night movie",
        "title:(\"sunday night movie\" OR \"monday night movie\" OR \"saturday night movie\" OR \"friday night movie\" OR \"thursday night movie\" OR \"night at the movies\" OR \"movie with commercials\" OR \"movie with original commercials\") AND NOT title:(news OR football)",
        true,
    ),
    (
        "Classic films",
        "collection:feature_films AND licenseurl:*publicdomain*",
        false,
    ),
    ("Classic cartoons", "collection:classic_cartoons", false),
    (
        "Old-time radio",
        "collection:oldtimeradio AND mediatype:audio",
        false,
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
pub(crate) async fn shelves(Newest(newest): Newest) -> Result<Answer, StatusCode> {
    guard()?;
    tell("archive/shelves", newest, || async {
        let mut asked = tokio::task::JoinSet::new();
        for (n, (_, question, whole)) in SHELVES.iter().enumerate() {
            asked.spawn(async move {
                let size = if *whole {
                    format!(" AND mediatype:movies AND item_size:[{WHOLE} TO 90000000000]")
                } else {
                    String::new()
                };
                (n, find(&format!("({question}){size}"), 60, 1, true).await)
            });
        }
        let mut rows: Vec<(usize, Value)> = Vec::new();
        let mut trouble = None;
        while let Some(done) = asked.join_next().await {
            let (n, found) = done.map_err(|_| BAD)?;
            let (name, _, whole) = SHELVES[n];
            match found {
                Err(why) => trouble = Some(why),
                Ok(found) => {
                    let mut had = std::collections::HashSet::new();
                    let items: Vec<_> = docs(&found)
                        .iter()
                        .filter_map(card)
                        .filter(|c| {
                            let t = c["title"].as_str().unwrap_or("");
                            !(whole && scraps(t)) && !grown(t)
                        })
                        .map(|mut c| {
                            c["title"] = json!(label(name, c["title"].as_str().unwrap_or("")));
                            c
                        })
                        // The same tape is often there twice.
                        .filter(|c| {
                            had.insert(words_all(c["title"].as_str().unwrap_or("")).join(" "))
                        })
                        .take(SHOWN)
                        .collect();
                    if !items.is_empty() {
                        rows.push((n, json!({"name":name,"taped":whole,"items":items})));
                    }
                }
            }
        }
        if let (true, Some(why)) = (rows.is_empty(), trouble) {
            return Err(why);
        }
        rows.sort_by_key(|(n, _)| *n);
        let rows: Vec<_> = rows.into_iter().map(|(_, r)| r).collect();
        // With one missing, another look in an hour.
        let fresh = if trouble.is_some() { HOUR } else { DAY };
        Ok((json!(rows), Span::of(fresh)))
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
    let only = match wanted.kind.as_str() {
        "" => "mediatype:(movies OR audio OR etree)",
        "video" => "mediatype:movies",
        "taped" => {
            "mediatype:movies AND (title:(broadcast OR recorded OR recording OR commercials OR aired OR airing OR woc OR tbs OR tnt OR nbc OR abc OR cbs OR hbo OR \"night movie\" OR monstervision OR \"up all night\") OR collection:(vhsmovies OR vhstvshows))"
        }
        "radio" => "mediatype:audio AND collection:(oldtimeradio OR radioprograms)",
        "audio" => "mediatype:(audio OR etree)",
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let size = if wanted.kind == "taped" {
        format!(" AND item_size:[{WHOLE} TO 90000000000]")
    } else {
        String::new()
    };
    let all = name.join(" AND ");
    // What is called that comes before what only mentions it.
    let question = format!("(title:({all})^20 OR ({all})) AND {only}{size}");
    let key = format!("archive/search/{}/{page}/{}", wanted.kind, name.join("-"));
    let tapes = wanted.kind == "taped";
    tell(&key, newest, move || async move {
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
    .await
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
/// One row for each thing to play. The Archive keeps several copies of most.
fn playable(id: &str, files: &[Value]) -> Vec<Value> {
    let open: Vec<_> = files.iter().filter(|f| f["private"] != "true").collect();
    let sound = !open.iter().any(|f| worth(f, false).is_some());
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
            Some((
                natural(source),
                json!({"file":name,"title":title.chars().take(160).collect::<String>(),"url":address(id, name)?,
                "bytes":number(&f["size"]).map(|n| n as u64),"seconds":seconds(&f["length"]),
                "height":number(&f["height"]).filter(|h| *h > 0.0).map(|h| h as u64),"browser":n > 5}),
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, r)| r).take(600).collect()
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
            .map_or(0, |(n, _)| if card["sound"] == true { 0 } else { n })
    );
    card["files"] = json!(files);
    Ok(card)
}
pub(crate) async fn look(id: &str, newest: bool) -> Result<Answer, StatusCode> {
    guard()?;
    if !valid(id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = id.to_owned();
    tell(&format!("archive/item/{id}"), newest, move || async move {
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
pub(crate) async fn picked(id: &str, file: &str) -> Result<String, StatusCode> {
    let card = look(id, false).await?.value;
    if card["sound"] == true {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    card["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["file"] == file)
        .and_then(|f| f["url"].as_str().map(str::to_owned))
        .ok_or(StatusCode::NOT_FOUND)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        ] {
            assert!(!taped(film, Some(year), title), "{film} is not {title}");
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
            json!({"name":"secret.mp4","format":"h.264","private":"true"}),
            json!({"name":"../up.mp4","format":"h.264"}),
            json!({"name":"Jaws.mp3","format":"MP3"}),
        ];
        let rows = playable("an-item", &files);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[1]["file"], "Jaws.mp4");
        assert_eq!(rows[1]["seconds"], 9223);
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
