//! Cast, trailers, related titles and scores for one movie, series or person.
//! Shaped on the server, so the page gets a few kilobytes and never a key.
use crate::{
    cinema::{bounded, client, secret, tmdb_titles},
    known::{self, Answer, DAY, HOUR, Newest, Span, keep, recall, tell},
};
use axum::{Json, extract::Path, http::StatusCode};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
async fn tmdb(path: String, more: &str) -> Result<Value, StatusCode> {
    let token = secret("REQUEST_TMDB_TOKEN")?;
    let request = client()?
        .get(crate::cinema::tmdb(&path)?)
        .bearer_auth(token.trim())
        .query(&[
            ("language", "en-CA"),
            ("include_video_language", "en"),
            ("include_image_language", "en,null"),
            ("append_to_response", more),
        ]);
    serde_json::from_slice(&bounded(request, 3_000_000).await?).map_err(|_| BAD)
}

pub(crate) fn text(v: &Value, max: usize) -> Option<String> {
    let s: String = v.as_str()?.trim().chars().take(max).collect();
    (!s.is_empty()).then_some(s)
}
pub(crate) fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
/// TMDB image paths are a slash and a plain file name. Anything else is dropped.
fn picture(path: &Value, size: &str) -> Option<String> {
    let p = path.as_str()?;
    let plain = p.strip_prefix('/')?;
    plain
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        .then(|| format!("https://image.tmdb.org/t/p/{size}{p}"))
}

/// Where a title is from. The list of countries that helped pay for it is alphabetical, so its own country is looked up in there.
fn country(data: &Value) -> Option<String> {
    let home = &data["origin_country"][0];
    list(&data["production_countries"])
        .find(|c| home.is_string() && c["iso_3166_1"] == *home)
        .or_else(|| list(&data["production_countries"]).next())
        .and_then(|c| text(&c["name"], 60))
}
fn certificate(data: &Value) -> Option<String> {
    ["CA", "US"].iter().find_map(|country| {
        let movie = list(&data["release_dates"]["results"])
            .filter(|r| r["iso_3166_1"] == *country)
            .flat_map(|r| list(&r["release_dates"]))
            .find_map(|d| text(&d["certification"], 12));
        movie.or_else(|| {
            list(&data["content_ratings"]["results"])
                .filter(|r| r["iso_3166_1"] == *country)
                .find_map(|r| text(&r["rating"], 12))
        })
    })
}
/// The film's own title lettering. Vector files only exist at full size, so PNG is used.
fn logo(data: &Value) -> Option<Value> {
    let best = list(&data["images"]["logos"])
        .filter(|l| {
            l["file_path"].as_str().is_some_and(|p| p.ends_with(".png"))
                && l["aspect_ratio"]
                    .as_f64()
                    .is_some_and(|r| (0.6..12.0).contains(&r))
        })
        .max_by_key(|l| {
            let votes = l["vote_average"].as_f64().unwrap_or(0.0) * 100.0;
            (l["iso_639_1"] == "en", votes as u64)
        })?;
    Some(
        json!({"src":picture(&best["file_path"],"original")?,"small":picture(&best["file_path"],"w300"),"ratio":best["aspect_ratio"]}),
    )
}
fn plays(v: &Value) -> bool {
    v["site"] == "YouTube"
        && v["key"].as_str().is_some_and(|k| {
            k.len() == 11
                && k.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}
/// The people behind the camera, one line each even when they had several jobs.
fn crew(data: &Value) -> Vec<Value> {
    const JOBS: &[(&str, &str)] = &[
        ("Director", "Director"),
        ("Screenplay", "Writer"),
        ("Writer", "Writer"),
        ("Novel", "Novel"),
        ("Director of Photography", "Cinematography"),
        ("Original Music Composer", "Music"),
        ("Editor", "Editing"),
        ("Production Design", "Production design"),
        ("Costume Design", "Costumes"),
    ];
    let mut out: Vec<(u64, String, Vec<&str>, Option<String>)> = Vec::new();
    for person in list(&data["created_by"]) {
        if let (Some(id), Some(name)) = (person["id"].as_u64(), text(&person["name"], 90)) {
            out.push((
                id,
                name,
                vec!["Creator"],
                picture(&person["profile_path"], "w185"),
            ));
        }
    }
    for (job, label) in JOBS {
        for p in list(&data["credits"]["crew"]).filter(|p| p["job"] == *job) {
            let (Some(id), Some(name)) = (p["id"].as_u64(), text(&p["name"], 90)) else {
                continue;
            };
            match out.iter_mut().find(|o| o.0 == id) {
                Some(known) if !known.2.contains(label) => known.2.push(label),
                Some(_) => (),
                None => out.push((id, name, vec![label], picture(&p["profile_path"], "w185"))),
            }
        }
    }
    out.truncate(8);
    out.into_iter()
        .map(|(id, name, jobs, photo)| json!({"id":id,"name":name,"jobs":jobs.join(", "),"photo":photo}))
        .collect()
}
fn trailer(data: &Value) -> Option<Value> {
    let score = |v: &Value| {
        (
            v["type"] == "Trailer",
            v["official"] == true,
            v["size"].as_u64().unwrap_or(0),
        )
    };
    let best = list(&data["videos"]["results"])
        .filter(|v| plays(v) && matches!(v["type"].as_str(), Some("Trailer" | "Teaser")))
        .max_by_key(|v| score(v))?;
    Some(json!({"key":best["key"],"name":text(&best["name"],120)}))
}
fn shape(data: &Value, kind: &str) -> Value {
    let credits = if data["aggregate_credits"].is_object() {
        &data["aggregate_credits"]
    } else {
        &data["credits"]
    };
    let cast: Vec<_> = list(&credits["cast"])
        .filter_map(|p| {
            let role = text(&p["character"], 90).or_else(|| text(&p["roles"][0]["character"], 90));
            Some(
                json!({"id":p["id"].as_u64()?,"name":text(&p["name"],90)?,"role":role,
                "photo":picture(&p["profile_path"],"w185")}),
            )
        })
        .take(16)
        .collect();
    let mut makers: Vec<String> = if kind == "tv" {
        list(&data["created_by"])
            .filter_map(|p| text(&p["name"], 90))
            .collect()
    } else {
        list(&credits["crew"])
            .filter(|p| p["job"] == "Director")
            .filter_map(|p| text(&p["name"], 90))
            .collect()
    };
    makers.dedup();
    makers.truncate(3);
    let related = tmdb_titles(&with_kind(&data["recommendations"], kind))
        .map(|Json(v)| v)
        .unwrap_or_else(|_| json!([]));
    let votes = data["vote_count"].as_u64().unwrap_or(0);
    json!({
        // Enough to open the page from a notification, where nothing else is known yet.
        "card":{"title":text(&data["title"],160).or_else(||text(&data["name"],160)),
            "year":year_of(&data["release_date"]).or_else(||year_of(&data["first_air_date"])),
            "overview":text(&data["overview"],1200),
            "poster":picture(&data["poster_path"],"w500"),"backdrop":picture(&data["backdrop_path"],"w1280")},
        "theatrical":list(&data["release_dates"]["results"]).flat_map(|d|list(&d["release_dates"])).any(|r|r["type"]==2||r["type"]==3),
        "languageCode":text(&data["original_language"],4),
        "originCodes":list(&data["production_countries"]).filter_map(|c|text(&c["iso_3166_1"],2)).take(6).collect::<Vec<_>>(),
        "genreIds":list(&data["genres"]).filter_map(|g|g["id"].as_u64()).take(8).collect::<Vec<_>>(),
        "tagline":text(&data["tagline"],200),
        "logo":logo(data),
        "crew":crew(data),"original":text(&data["original_title"],180),
        "keywords":list(&data["keywords"]["keywords"]).chain(list(&data["keywords"]["results"]))
            .filter_map(|v|Some(json!({"id":v["id"].as_u64()?,"name":text(&v["name"],60)?}))).take(16).collect::<Vec<_>>(),
        "collection":Some(&data["belongs_to_collection"])
            .and_then(|c|Some(json!({"id":c["id"].as_u64()?,"name":text(&c["name"],120)?}))),
        "facts":{
            "released":text(&data["release_date"],10).or_else(||text(&data["first_air_date"],10)),
            "ended":text(&data["last_air_date"],10).filter(|_|data["status"]=="Ended"||data["status"]=="Canceled"),
            "studio":list(&data["production_companies"]).find_map(|c|text(&c["name"],80)),
            "network":list(&data["networks"]).find_map(|c|text(&c["name"],80)),
            "language":list(&data["spoken_languages"]).find(|l|l["iso_639_1"]==data["original_language"])
                .and_then(|l|text(&l["english_name"],40)),
            "country":country(data),
            "budget":data["budget"].as_u64().filter(|n|*n>=10_000),
            "takings":data["revenue"].as_u64().filter(|n|*n>=10_000),
            "episodes":data["number_of_episodes"].as_u64().filter(|n|*n>0),
            "airing":if kind=="tv" {airing(data)} else {Value::Null},
        },
        "minutes":data["runtime"].as_u64().filter(|n|*n>0),
        "seasons":data["number_of_seasons"].as_u64().filter(|n|*n>0),
        "season_list":season_list(data, &today()),
        "subscribe_from":if kind=="tv" { subscribe_from(data,&today()) } else {None},
        "genres":list(&data["genres"]).filter_map(|g|text(&g["name"],40)).take(3).collect::<Vec<_>>(),
        "home":if kind=="movie" {dates_of(data)} else {Value::Null},
        "certificate":certificate(data),
        "makers":makers,
        "cast":cast,
        "trailer":trailer(data),
        "related":related,
        "imdb":text(&data["imdb_id"],12).or_else(||text(&data["external_ids"]["imdb_id"],12)),
        "tvdb":data["external_ids"]["tvdb_id"].as_u64(),
        // A handful of votes says little, so leave the score out.
        "score":data["vote_average"].as_f64().filter(|n|*n>0. && votes>=20).map(|n|(n*10.).round()/10.),
        "votes":votes,
    })
}
/// Today in UTC as "2026-12-22", which compares like TMDB's dates.
pub(crate) fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86400) as i64;
    date(days)
}
/// Days since 1970 as a calendar date.
pub(crate) fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
/// A calendar date as days since 1970.
pub(crate) fn days(date: &str) -> Option<i64> {
    let mut parts = date
        .get(..10)?
        .splitn(3, '-')
        .map(|n| n.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}
/// "February 10", with the year when it isn't this one.
pub(crate) fn spoken(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let part =
        |range: std::ops::Range<usize>| date.get(range).and_then(|n| n.parse::<usize>().ok());
    let (Some(month), Some(day)) = (part(5..7), part(8..10)) else {
        return date.into();
    };
    let Some(name) = month.checked_sub(1).and_then(|m| MONTHS.get(m)) else {
        return date.into();
    };
    if date.get(..4) == today().get(..4) {
        format!("{name} {day}")
    } else {
        format!("{name} {day}, {}", date.get(..4).unwrap_or_default())
    }
}
/// When a movie can be watched at home.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Home {
    /// The day, when TMDB knows it.
    pub(crate) on: Option<String>,
    /// Days until then. Negative once it has passed.
    pub(crate) days: Option<i64>,
    /// It is out at home, as far as anyone can tell.
    pub(crate) out: bool,
    /// Worth looking for. Earlier copies come from a cinema or are fakes.
    pub(crate) ripe: bool,
}
/// TMDB lists the day of the first digital, disc or TV release in many countries.
fn dates_of(data: &Value) -> Value {
    let on = |kinds: &'static [u64]| {
        list(&data["release_dates"]["results"])
            .flat_map(|r| list(&r["release_dates"]))
            .filter(move |d| d["type"].as_u64().is_some_and(|t| kinds.contains(&t)))
            .filter_map(|d| text(&d["release_date"], 10))
            .filter(|d| days(d).is_some())
    };
    let cinema = on(&[2, 3])
        .min()
        .or_else(|| text(&data["release_date"], 10).filter(|d| days(d).is_some()));
    // A day before the cinemas is a mistake or a festival.
    let home = on(&[4, 5, 6])
        .filter(|d| cinema.as_ref().is_none_or(|c| d >= c))
        .min();
    json!({"on":home,"cinema":cinema,"released":data["status"]=="Released"})
}
/// A good copy is around once the first day at home has passed. The dates are kept, so this is
/// worked out whenever someone looks.
fn stand(dates: &Value, today: &str) -> Home {
    let on = text(&dates["on"], 10);
    let cinema = text(&dates["cinema"], 10);
    let now = days(today).unwrap_or(0);
    let until = on.as_deref().and_then(days).map(|d| d - now);
    let since = cinema.as_deref().and_then(days).map(|d| now - d);
    let old = |enough: i64| match (until, since) {
        (Some(left), _) => left <= 0,
        (None, Some(since)) => since >= enough,
        (None, None) => dates["released"] == true,
    };
    Home {
        out: old(120),
        ripe: old(30),
        on,
        days: until,
    }
}
/// MDBList often knows a day at home before TMDB does. The first one counts, as long as it isn't
/// from before the cinemas.
fn sooner(dates: &mut Value, more: &Value) {
    let cinema = text(&dates["cinema"], 10);
    let first = [&dates["on"], &more["on"], &more["disc"]["on"]]
        .into_iter()
        .filter_map(|d| text(d, 10))
        .filter(|d| cinema.as_ref().is_none_or(|c| d >= c))
        .min();
    dates["on"] = json!(first);
}
/// Where a movie stands today, from the newest dates there are. None when TMDB can't be asked.
pub(crate) async fn home(id: u64) -> Option<Home> {
    known::doubt(&format!("movie/{id}")).await;
    let found = about("movie", id, true).await.ok()?.value;
    let mut dates = found["home"].clone();
    if let Some(imdb) = text(&found["imdb"], 12).filter(|i| is_imdb(i))
        && let Ok(more) = crate::mdblist::about(&imdb, true).await
    {
        sooner(&mut dates, &more.value["home"]);
    }
    Some(stand(&dates, &today()))
}
/// Where a series stands: what is out, what comes next, or how it ended.
fn airing(data: &Value) -> Value {
    let next = &data["next_episode_to_air"];
    let last = &data["last_episode_to_air"];
    let of = |season: &Value| {
        list(&data["seasons"])
            .find(|s| season.is_u64() && s["season_number"] == *season)
            .and_then(|s| s["episode_count"].as_u64())
            .filter(|n| *n > 0)
    };
    // A new season's first episode follows the last one of the season before.
    let out = if next["season_number"] == last["season_number"] {
        last["episode_number"].as_u64()
    } else {
        Some(0)
    };
    json!({
        "state":match data["status"].as_str() {
            Some("Ended") => "ended",
            Some("Canceled") => "cancelled",
            Some("Planned" | "In Production" | "Pilot") if !last.is_object() => "coming",
            _ if next.is_object() => "airing",
            _ => "between",
        },
        "next":text(&next["air_date"],10),
        "season":next["season_number"].as_u64(),
        "episode":next["episode_number"].as_u64(),
        "out":out,"of":of(&next["season_number"]),
        "last":text(&last["air_date"],10),
    })
}
/// Start with the season on air, or the next one between seasons. Never backfill the series.
fn subscribe_from(data: &Value, today: &str) -> Option<u32> {
    if matches!(data["status"].as_str(), Some("Ended" | "Canceled")) {
        return None;
    }
    let next = data["next_episode_to_air"]["season_number"]
        .as_u64()
        .filter(|n| *n > 0);
    let last = list(&data["seasons"])
        .filter(|s| air_date(s).is_some_and(|d| d <= today))
        .filter_map(|s| s["season_number"].as_u64().filter(|n| *n > 0))
        .max();
    // During a mid-season break the next air date may be unknown.
    let ongoing = last.filter(|&n| {
        let aired = &data["last_episode_to_air"];
        aired["season_number"] == n
            && aired["episode_number"].as_u64().is_some_and(|out| {
                list(&data["seasons"]).any(|s| {
                    s["season_number"] == n
                        && s["episode_count"].as_u64().is_some_and(|count| count > out)
                })
            })
    });
    let n = next
        .or(ongoing)
        .or_else(|| last?.checked_add(1))
        .or_else(|| (data["seasons"].is_array() && last.is_none()).then_some(1))?;
    (n <= 100).then_some(n as u32)
}
/// Regular seasons that have begun. Specials are left out.
fn season_list(data: &Value, today: &str) -> Vec<Value> {
    let airing = subscribe_from(data, today).map(u64::from);
    list(&data["seasons"])
        .filter_map(|s| {
            let n = s["season_number"].as_u64().filter(|n| *n > 0)?;
            let start = s["air_date"]
                .as_str()
                .filter(|d| !d.is_empty() && *d <= today)?;
            Some(
                json!({"season":n,"episodes":s["episode_count"],"year":start.get(..4),
                "finished":airing.is_none_or(|a|a!=n)}),
            )
        })
        .collect()
}
fn year_of(date: &Value) -> Option<i64> {
    date.as_str()?.get(..4)?.parse().ok()
}
/// Asks TMDB again the next time, instead of repeating what it said earlier.
pub(crate) fn forget_season(id: i64, number: u32) {
    known::forget(&format!("season/{id}/{number}"));
}
/// The day the last listed episode of a season is due, from what `season` just read. Asks nobody.
pub(crate) fn last_night(id: i64, number: u32) -> Option<String> {
    let data = recall(&format!("season/{id}/{number}"))?;
    list(&data[&format!("season/{number}")]["episodes"])
        .filter_map(|e| text(&e["air_date"], 10))
        .max()
        .filter(|d| *d > today())
}
pub(crate) const AIRING: &str =
    "This season is still airing. Request it once the last episode is out.";
/// Everything needed to find one season, or a plain reason why it cannot be requested.
pub(crate) async fn season(
    id: i64,
    number: u32,
) -> Result<crate::prowlarr::season::Season, &'static str> {
    let data = season_data(id, number).await?;
    let part = format!("season/{number}");
    season_of(&data, &data[&part], number, &today())
}
async fn season_data(id: i64, number: u32) -> Result<Value, &'static str> {
    let key = format!("season/{id}/{number}");
    let part = format!("season/{number}");
    Ok(match recall(&key) {
        Some(found) => found,
        None => {
            let found = tmdb(format!("tv/{id}"), &format!("external_ids,{part}"))
                .await
                .map_err(|e| {
                    if e == StatusCode::SERVICE_UNAVAILABLE {
                        "TV requests need a TMDB token. Set TMDB_READ_TOKEN."
                    } else {
                        "TMDB can't be reached right now. Try again shortly."
                    }
                })?;
            keep(key, &found, HOUR);
            found
        }
    })
}

/// An individually requested episode must have a real air date, even when retried from Downloads.
pub(crate) async fn episode(
    id: i64,
    number: u32,
    episode: u32,
) -> Result<crate::prowlarr::season::Season, &'static str> {
    let data = season_data(id, number).await?;
    let season = &data[&format!("season/{number}")];
    let mut wanted = season_details(&data, season, number)?;
    if !aired(season, &today()).contains(&episode) {
        return Err("This episode has no confirmed air date yet or hasn't aired.");
    }
    wanted.single = Some(episode);
    wanted.episodes = [episode].into();
    Ok(wanted)
}

fn air_date(row: &Value) -> Option<&str> {
    let day = row["air_date"].as_str()?;
    (day.len() == 10 && date(days(day)?) == day).then_some(day)
}
fn aired(part: &Value, today: &str) -> std::collections::BTreeSet<u32> {
    list(&part["episodes"])
        .filter_map(|e| {
            let n = u32::try_from(e["episode_number"].as_u64()?).ok()?;
            ((1..=999).contains(&n) && air_date(e)? <= today).then_some(n)
        })
        .collect()
}

pub(crate) struct Schedule {
    pub calendar: Value,
    pub aired: std::collections::BTreeSet<u32>,
    pub next_on: Option<String>,
    pub following: Option<u32>,
    pub ended: bool,
}
/// Refresh only this season. A season break never means the show has ended.
pub(crate) async fn schedule(id: i64, number: u32) -> Result<Schedule, &'static str> {
    forget_season(id, number);
    let show = season_data(id, number).await?;
    let part = &show[&format!("season/{number}")];
    let today = today();
    let aired = aired(part, &today);
    let next_on = list(&part["episodes"])
        .chain([&show["next_episode_to_air"]])
        .filter_map(air_date)
        .filter(|d| *d > today.as_str())
        .min()
        .map(str::to_owned);
    let following = list(&show["seasons"])
        .filter_map(|s| {
            let n = u32::try_from(s["season_number"].as_u64()?).ok()?;
            (n > number && n <= 100 && air_date(s)? <= today.as_str()).then_some(n)
        })
        .min();
    let ended = matches!(show["status"].as_str(), Some("Ended" | "Canceled"))
        && following.is_none()
        && next_on.is_none()
        && !show["next_episode_to_air"].is_object()
        && !aired.is_empty()
        && aired.len() == list(&part["episodes"]).count();
    // Tonight may still be yesterday in UTC for viewers west of Greenwich.
    let earliest = date(days(&today).unwrap_or_default() - 1);
    let mut dates = std::collections::BTreeMap::new();
    for e in list(&part["episodes"]).chain([&show["next_episode_to_air"]]) {
        if let Some(day) = air_date(e).filter(|day| *day >= earliest.as_str())
            && let Some(n) = e["episode_number"]
                .as_u64()
                .filter(|n| (1..=999).contains(n))
        {
            let s = e["season_number"].as_u64().unwrap_or(number.into());
            if s > 0 {
                dates.insert((s, n), json!({"day":day,"season":s,"episode":n}));
            }
        }
    }
    Ok(Schedule {
        calendar: json!(dates.into_values().take(100).collect::<Vec<_>>()),
        aired,
        next_on,
        following,
        ended,
    })
}

fn season_of(
    show: &Value,
    season: &Value,
    number: u32,
    today: &str,
) -> Result<crate::prowlarr::season::Season, &'static str> {
    let rows: Vec<_> = list(&season["episodes"]).collect();
    if rows.is_empty() {
        return Err("TMDB has no episode list for this season.");
    }
    // TMDB may list only the episodes so far, so its next air date counts as well.
    let more = subscribe_from(show, today) == Some(number)
        && list(&show["seasons"]).any(|s| s["season_number"] == number)
        || show["next_episode_to_air"]["season_number"] == number;
    if more || !rows.iter().all(|e| air_date(e).is_some_and(|d| d <= today)) {
        return Err(AIRING);
    }
    season_details(show, season, number)
}
fn season_details(
    show: &Value,
    season: &Value,
    number: u32,
) -> Result<crate::prowlarr::season::Season, &'static str> {
    let mut titles: Vec<String> = [&show["name"], &show["original_name"]]
        .into_iter()
        .filter_map(|t| text(t, 160))
        .collect();
    titles.dedup();
    let rows: Vec<_> = list(&season["episodes"]).collect();
    if titles.is_empty() || rows.is_empty() {
        return Err("TMDB has no episode list for this season.");
    }
    let mut lengths: Vec<u64> = rows
        .iter()
        .filter_map(|e| e["runtime"].as_u64().filter(|n| *n > 0))
        .collect();
    lengths.sort_unstable();
    Ok(crate::prowlarr::season::Season {
        titles,
        year: year_of(&show["first_air_date"]),
        season_year: year_of(&season["air_date"]).or_else(|| year_of(&rows[0]["air_date"])),
        countries: list(&show["origin_country"])
            .filter_map(|c| Some(c.as_str()?.to_ascii_lowercase()))
            .map(|c| if c == "gb" { "uk".into() } else { c })
            .collect(),
        season: number,
        single: None,
        tvdb: show["external_ids"]["tvdb_id"].as_u64(),
        minutes: lengths.get(lengths.len() / 2).copied(),
        episodes: rows
            .iter()
            .filter_map(|e| u32::try_from(e["episode_number"].as_u64()?).ok())
            .collect(),
        quality: None,
    })
}
/// Recommendations usually name their own type. Fill it in when they do not.
pub(crate) fn with_kind(list: &Value, kind: &str) -> Value {
    let mut list = list.clone();
    for row in list["results"].as_array_mut().into_iter().flatten() {
        if !row["media_type"].is_string() {
            row["media_type"] = json!(kind);
        }
    }
    list
}

/// Old films hardly change. One still in the cinema gets new dates, and a running show new episodes.
fn lasts(found: &Value, today: &str) -> Duration {
    let now = days(today).unwrap_or(0);
    let since = |date: &Value| date.as_str().and_then(days).map(|d| now - d);
    let facts = &found["facts"];
    match facts["airing"]["state"].as_str() {
        Some("ended" | "cancelled") if since(&facts["airing"]["last"]).is_none_or(|n| n > 60) => {
            30 * DAY
        }
        Some("airing") => 6 * HOUR,
        Some(_) => DAY,
        None if !stand(&found["home"], today).out => 6 * HOUR,
        None => match since(&facts["released"]) {
            Some(n) if n > 365 => 30 * DAY,
            Some(_) => 2 * DAY,
            None => DAY,
        },
    }
}
async fn about(kind: &str, id: u64, newest: bool) -> Result<Answer, StatusCode> {
    let more = match kind {
        "movie" => "credits,videos,release_dates,recommendations,images,keywords",
        "tv" => {
            "aggregate_credits,credits,videos,content_ratings,recommendations,external_ids,images,keywords"
        }
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let (key, kind) = (format!("{kind}/{id}"), kind.to_owned());
    let path = key.clone();
    let mut answer = tell(&key, newest, move || async move {
        let found = shape(&tmdb(path, more).await?, &kind);
        let span = Span::of(lasts(&found, &today()));
        Ok((found, span))
    })
    .await?;
    let found = &mut answer.value;
    if found["home"].is_object() {
        let home = stand(&found["home"], &today());
        found["home"]["days"] = json!(home.days);
        found["home"]["out"] = json!(home.out);
        found["home"]["ripe"] = json!(home.ripe);
    }
    // The page asks for it separately, so the rest of it doesn't wait.
    found["lettering"] = json!(found["logo"].is_null() && crate::lettering::configured());
    Ok(answer)
}
pub async fn title(
    Path((kind, id)): Path<(String, u64)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    about(&kind, id, newest).await
}
/// The same for the rest of Request.
pub(crate) async fn facts(kind: &str, id: u64) -> Result<Value, StatusCode> {
    Ok(about(kind, id, false).await?.value)
}

/// An explicit full-series order can come just after a season premiere, while
/// the title page still has yesterday's season list. Keep the offline fallback.
pub(crate) async fn order_seasons(id: u64) -> Result<Value, StatusCode> {
    known::doubt(&format!("tv/{id}")).await;
    Ok(about("tv", id, true).await?.value)
}
/// Every film of a series, in the order they came out.
pub async fn collection(Path(id): Path<u64>, Newest(newest): Newest) -> Result<Answer, StatusCode> {
    let key = format!("collection/{id}");
    let path = key.clone();
    tell(&key, newest, move || async move {
        let mut data = tmdb(path, "").await?;
        if let Some(parts) = data["parts"].as_array_mut() {
            // Announced films have no date yet and come last.
            parts.sort_by_key(|p| {
                let date = p["release_date"].as_str().unwrap_or("").to_owned();
                (date.is_empty(), date)
            });
        }
        let Json(titles) = tmdb_titles(&with_kind(&json!({"results":data["parts"]}), "movie"))?;
        let found = json!({"name":text(&data["name"],120),"titles":titles});
        Ok((found, Span::of(7 * DAY)))
    })
    .await
}
/// Fills in the posters MDBList left out, with TMDB's. The page they come from is kept, so opening
/// one of these later takes no time.
async fn with_posters(titles: &mut Value) {
    let mut open: Vec<(usize, String, u64)> = list(titles)
        .enumerate()
        .filter(|(_, t)| t["poster"].is_null())
        .filter_map(|(n, t)| Some((n, text(&t["kind"], 9)?, t["tmdb"].as_str()?.parse().ok()?)))
        .take(60)
        .collect();
    let mut asked = tokio::task::JoinSet::new();
    loop {
        while asked.len() < 8
            && let Some((n, kind, id)) = open.pop()
        {
            asked.spawn(async move { (n, card(&kind, id).await) });
        }
        let Some(done) = asked.join_next().await else {
            break;
        };
        if let Ok((n, card)) = done {
            for part in ["poster", "backdrop"] {
                titles[n][part] = card[part].clone();
            }
        }
    }
}
/// The rest of a title's family: the worlds it belongs to, its spin-offs, sequels and originals.
pub async fn saga(Path(imdb): Path<String>, Newest(newest): Newest) -> Result<Answer, StatusCode> {
    if !is_imdb(&imdb) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut answer = crate::mdblist::about(&imdb, newest).await?;
    let mut found = answer.value["family"].take();
    with_posters(&mut found["kin"]).await;
    for world in found["worlds"].as_array_mut().into_iter().flatten() {
        with_posters(&mut world["titles"]).await;
    }
    answer.value = found;
    Ok(answer)
}
pub async fn world(Path(id): Path<u64>, Newest(newest): Newest) -> Result<Answer, StatusCode> {
    let mut answer = crate::mdblist::world(id, newest).await?;
    with_posters(&mut answer.value).await;
    Ok(answer)
}
/// One season's episodes, with a picture each.
pub async fn episodes(
    Path((id, season)): Path<(u64, u32)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    tell(&format!("episodes/{id}/{season}"), newest, move || async move {
        let data = tmdb(format!("tv/{id}/season/{season}"), "").await?;
        let found: Vec<_> = list(&data["episodes"])
            .filter_map(|e| {
                Some(
                    json!({"number":e["episode_number"].as_u64()?,"name":text(&e["name"],160),
                    "date":text(&e["air_date"],10),"minutes":e["runtime"].as_u64().filter(|n|*n>0),
                    "overview":text(&e["overview"],400),"still":picture(&e["still_path"],"w300"),
                    // A few early votes say little.
                    "score":e["vote_average"].as_f64().filter(|n|*n>0. && e["vote_count"].as_u64().unwrap_or(0)>=5)
                        .map(|n|(n*10.).round()/10.)}),
                )
            })
            .take(999)
            .collect();
        // Pictures and scores follow in the weeks after an episode.
        let now = days(&today()).unwrap_or(0);
        let settled = !found.is_empty()
            && found
                .iter()
                .all(|e| e["date"].as_str().and_then(days).is_some_and(|d| now - d > 60));
        let span = Span::of(if settled { 30 * DAY } else { 6 * HOUR });
        Ok((json!(found), span))
    })
    .await
}
/// Name, year and artwork for a notification. Null when TMDB is off or silent.
pub(crate) async fn card(kind: &str, id: u64) -> Value {
    match facts(kind, id).await {
        Ok(v) => v["card"].clone(),
        Err(_) => Value::Null,
    }
}
fn person_shape(data: &Value) -> Value {
    let mut work: Vec<_> = list(&data["combined_credits"]["cast"])
        .chain(list(&data["combined_credits"]["crew"]).filter(|c| c["job"] == "Director"))
        .filter(|c| {
            // Talk shows and news would otherwise crowd out the actual work.
            let chat = list(&c["genre_ids"]).any(|g| matches!(g.as_u64(), Some(10763 | 10767)));
            let own = c["character"].as_str().is_some_and(|r| {
                r.starts_with("Self") || r.starts_with("Himself") || r.starts_with("Herself")
            });
            !chat && !own
        })
        .cloned()
        .collect();
    work.sort_by_key(|c| std::cmp::Reverse(c["vote_count"].as_u64().unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    work.retain(|c| seen.insert((c["media_type"].to_string(), c["id"].as_u64())));
    work.truncate(30);
    let titles = tmdb_titles(&json!({"results":work}))
        .map(|Json(v)| v)
        .unwrap_or_else(|_| json!([]));
    json!({"name":text(&data["name"],90),"photo":picture(&data["profile_path"],"w342"),
        "born":text(&data["birthday"],10),"died":text(&data["deathday"],10),
        "place":text(&data["place_of_birth"],120),"about":text(&data["biography"],700),
        "titles":titles})
}
pub async fn person(Path(id): Path<u64>, Newest(newest): Newest) -> Result<Answer, StatusCode> {
    let key = format!("person/{id}");
    let path = key.clone();
    tell(&key, newest, move || async move {
        let found = person_shape(&tmdb(path, "combined_credits").await?);
        Ok((found, Span::of(7 * DAY)))
    })
    .await
}

fn scores(data: &Value) -> Value {
    let real = |v: &Value, max: usize| text(v, max).filter(|s| s != "N/A");
    let from = |source: &str| {
        list(&data["Ratings"])
            .find(|r| r["Source"] == source)
            .and_then(|r| real(&r["Value"], 12))
    };
    let whole = |s: Option<String>, end: &str| {
        s.and_then(|s| s.strip_suffix(end)?.parse::<u64>().ok())
            .filter(|n| *n <= 100)
    };
    json!({
        "imdb":real(&data["imdbRating"],4).and_then(|s|s.parse::<f64>().ok()).filter(|n|(0.0..=10.0).contains(n)),
        "imdb_votes":real(&data["imdbVotes"],16).and_then(|s|s.replace(',',"").parse::<u64>().ok()),
        "critics":whole(from("Rotten Tomatoes"),"%"),
        "metacritic":whole(from("Metacritic"),"/100"),
        "awards":real(&data["Awards"],160),
        "box_office":real(&data["BoxOffice"],20),
    })
}
fn is_imdb(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|d| (7..=10).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))
}
fn omdb_key() -> Result<String, StatusCode> {
    secret("REQUEST_OMDB_API_KEY").or_else(|_| secret("OMDB_API_KEY"))
}
/// OMDb knows awards and box office, MDBList has more and fresher scores. Either works alone.
pub async fn ratings(
    Path(imdb): Path<String>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    if !is_imdb(&imdb) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let (said, scored) = tokio::join!(omdb(&imdb, newest), crate::mdblist::about(&imdb, newest));
    match (said, scored) {
        (Err(why), Err(_)) if omdb_key().is_ok() => Err(why),
        (Err(_), Err(why)) => Err(why),
        (said, scored) => {
            let old = |a: &Result<Answer, StatusCode>| a.as_ref().is_ok_and(|a| a.old);
            let old = old(&said) || old(&scored);
            let part = |a: Result<Answer, StatusCode>| a.map(|a| a.value).unwrap_or_default();
            let mut scored = part(scored);
            let mut value = together(part(said), scored["scores"].take());
            for name in ["age", "home"] {
                value[name] = scored[name].take();
            }
            Ok(Answer { value, old })
        }
    }
}
/// MDBList's score counts where both have one. OMDb fills in the rest.
fn together(mut said: Value, scored: Value) -> Value {
    if !said.is_object() {
        said = scores(&Value::Null);
    }
    said["letterboxd"] = Value::Null;
    for (name, score) in scored.as_object().into_iter().flatten() {
        if !score.is_null() {
            said[name] = score.clone();
        }
    }
    said
}
async fn omdb(imdb: &str, newest: bool) -> Result<Answer, StatusCode> {
    let token = omdb_key()?;
    let imdb = imdb.to_owned();
    tell(&format!("omdb/{imdb}"), newest, move || async move {
        // A refused key or a used-up daily allowance is not worth asking about again right away.
        if recall("omdb/rest").is_some() {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        // OMDb only accepts its key in the address, so this request must never be logged.
        let mut response = client()?
            .get(crate::cinema::provider(
                "REQUEST_OMDB_API_URL",
                "https://www.omdbapi.com/",
            )?)
            .query(&[("i", imdb.as_str()), ("apikey", token.trim())])
            .send()
            .await
            .map_err(|_| BAD)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            keep("omdb/rest".into(), &Value::Null, HOUR / 4);
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        if !response.status().is_success() {
            return Err(BAD);
        }
        let data = small_json(&mut response).await?;
        // "2008", or "2019–2023" for a show.
        let year = |s: &str| s.get(s.len().checked_sub(4)?..)?.parse::<i64>().ok();
        let this: i64 = today()[..4].parse().unwrap_or(0);
        let fresh = if data["Response"] != "True" {
            HOUR
        } else if data["Year"]
            .as_str()
            .and_then(year)
            .is_some_and(|y| y + 1 < this)
        {
            30 * DAY
        } else {
            DAY
        };
        Ok((scores(&data), Span::of(fresh)))
    })
    .await
}

/// How long to leave a service alone after it said it had enough.
pub(crate) fn pause(headers: &axum::http::HeaderMap) -> Duration {
    let seconds = headers
        .get(axum::http::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok()?.trim().parse::<u64>().ok())
        .unwrap_or(900);
    Duration::from_secs(seconds.clamp(60, 86_400))
}
async fn small_json(response: &mut reqwest::Response) -> Result<Value, StatusCode> {
    json_within(response, 200_000).await
}
pub(crate) async fn json_within(
    response: &mut reqwest::Response,
    most: usize,
) -> Result<Value, StatusCode> {
    let mut raw = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| BAD)? {
        if raw.len() + chunk.len() > most {
            return Err(BAD);
        }
        raw.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&raw).map_err(|_| BAD)
}

/// What an award is usually called, most famous first.
const PRIZES: &[(&str, &str)] = &[
    ("Academy Award", "Oscar"),
    ("Primetime Emmy Award", "Emmy"),
    ("Creative Arts Emmy Award", "Emmy"),
    ("Palme d'Or", "Palme d’Or"),
    ("Golden Globe Award", "Golden Globe"),
    ("Golden Globe", "Golden Globe"),
    ("BAFTA Award", "BAFTA"),
    ("BAFTA Film Award", "BAFTA"),
    ("British Academy Film Award", "BAFTA"),
    ("BAFTA TV Award", "BAFTA"),
    ("British Academy Television Award", "BAFTA"),
    ("Golden Lion", "Golden Lion"),
    ("Golden Bear", "Golden Bear"),
    ("Grand Prix", "Grand Prix"),
    ("Screen Actors Guild Award", "SAG Award"),
    ("Actor Award", "SAG Award"),
    ("Critics' Choice Movie Award", "Critics’ Choice"),
    ("Critics' Choice Television Award", "Critics’ Choice"),
    ("Canadian Screen Award", "Canadian Screen Award"),
    ("Saturn Award", "Saturn Award"),
    ("Annie Award", "Annie Award"),
    ("Hugo Award", "Hugo Award"),
    ("Independent Spirit Award", "Spirit Award"),
    ("Pulitzer Prize", "Pulitzer"),
    ("Booker Prize", "Booker Prize"),
    ("International Booker Prize", "Intl. Booker Prize"),
    ("National Book Award", "National Book Award"),
    ("Women's Prize", "Women’s Prize"),
    ("Nebula Award", "Nebula Award"),
    ("Edgar Award", "Edgar Award"),
    ("Newbery Medal", "Newbery Medal"),
    ("Newbery Honor", "Newbery Honor"),
    ("Arthur C. Clarke Award", "Clarke Award"),
    ("Audie Award", "Audie Award"),
    ("Goodreads Choice Awards", "Goodreads Choice"),
];
/// "Academy Award for Best Picture" is an Oscar, for Best Picture. Its place in the list says how famous it is.
fn giver(name: &str) -> (usize, String, Option<&str>) {
    let (giver, category) = match name.split_once(" for ") {
        Some((giver, category)) => (giver.trim(), Some(category.trim())),
        None => (name, None),
    };
    let known = PRIZES.iter().position(|(long, _)| *long == giver);
    let body = known.map_or(giver, |n| PRIZES[n].1).to_owned();
    (known.unwrap_or(PRIZES.len()), body, category)
}
/// The award OMDb leads with: "Nominated for 1 Oscar. 71 wins & 132 nominations total".
pub(crate) struct Headline {
    rank: usize,
    body: &'static str,
    won: bool,
    count: u64,
}
fn headline(said: &str) -> Option<Headline> {
    let first = said.split('.').next()?.trim();
    let (won, rest) = match first.strip_prefix("Won ") {
        Some(rest) => (true, rest),
        None => (false, first.strip_prefix("Nominated for ")?),
    };
    let (count, name) = rest.split_once(' ')?;
    let count = count.parse::<u64>().ok()?.clamp(1, 60);
    let rank = PRIZES.iter().position(|(_, short)| name.contains(short))?;
    Some(Headline {
        rank,
        body: PRIZES[rank].1,
        won,
        count,
    })
}
/// Groups Wikidata's awards, such as "Academy Award for Best Picture", by who gives them.
/// Each prize is whether it was won, and its name.
pub(crate) fn honours(given: &[(bool, String)], lead: Option<&Headline>) -> Vec<Value> {
    struct Prize {
        rank: usize,
        body: String,
        won: u64,
        nominated: u64,
        // Whether it was won, how much the category says, and its name.
        best: Option<(bool, usize, String)>,
    }
    let mut prizes: Vec<Prize> = Vec::new();
    for (won, name) in given {
        let won = *won;
        let name = name.replace('’', "'");
        let (rank, body, category) = giver(&name);
        let at = prizes
            .iter()
            .position(|p| p.body == body)
            .unwrap_or_else(|| {
                prizes.push(Prize {
                    rank,
                    body,
                    won: 0,
                    nominated: 0,
                    best: None,
                });
                prizes.len() - 1
            });
        let prize = &mut prizes[at];
        if won {
            prize.won += 1;
        } else {
            prize.nominated += 1;
        }
        if let Some(category) = category {
            let lower = category.to_lowercase();
            let weight = if lower.starts_with("best picture")
                || lower == "best film"
                || lower.starts_with("best motion picture")
                || lower.starts_with("outstanding") && lower.ends_with("series")
            {
                3
            } else if lower.contains("direct") {
                2
            } else {
                usize::from(lower.contains("actor") || lower.contains("actress"))
            };
            let mut short = category.chars();
            let first = short.next().map(|c| c.to_uppercase().to_string());
            let short = first.unwrap_or_default() + short.as_str();
            let this = (won, weight, short);
            if prize
                .best
                .as_ref()
                .is_none_or(|b| (this.0, this.1) > (b.0, b.1))
            {
                prize.best = Some(this);
            }
        }
    }
    // OMDb counts its leading award in full, and Wikidata may have missed some or all of it.
    if let Some(lead) = lead {
        let at = prizes
            .iter()
            .position(|p| p.body == lead.body)
            .unwrap_or_else(|| {
                prizes.push(Prize {
                    rank: lead.rank,
                    body: lead.body.to_owned(),
                    won: 0,
                    nominated: 0,
                    best: None,
                });
                prizes.len() - 1
            });
        let count = if lead.won {
            &mut prizes[at].won
        } else {
            &mut prizes[at].nominated
        };
        *count = lead.count.max(*count);
    }
    // Beside an award that everyone knows, the small ones are left to the total.
    if prizes.iter().any(|p| p.rank < PRIZES.len()) {
        prizes.retain(|p| p.rank < PRIZES.len());
    }
    // Wins matter most within an award that everyone knows, and a known award beats an obscure one.
    prizes.sort_by_key(|p| (p.rank, std::cmp::Reverse((p.won, p.nominated))));
    prizes
        .iter()
        .take(4)
        .map(|p| {
            json!({"body":p.body,"won":p.won,"nominated":p.nominated.max(p.won),
                "best":p.best.as_ref().map(|b|&b.2)})
        })
        .collect()
}
/// One question for Wikidata's ordinary API. Its query service is slower and often overloaded.
async fn wikidata(ask: &[(&str, &str)]) -> Result<Value, StatusCode> {
    let mut url = crate::cinema::provider("REQUEST_WIKIDATA_API_URL", "https://www.wikidata.org/")?;
    url.set_path("w/api.php");
    let failed = |e: reqwest::Error| {
        if e.is_timeout() {
            StatusCode::GATEWAY_TIMEOUT
        } else {
            BAD
        }
    };
    let mut response = client()?
        .get(url)
        .query(&[("format", "json")])
        .query(ask)
        // Wikidata asks every program to say what it is.
        .header(
            "User-Agent",
            "Request/0.1 (https://github.com/Northcoded/request)",
        )
        .send()
        .await
        .map_err(failed)?;
    match response.status().as_u16() {
        200 => (),
        // Only a refusal is worth waiting out. Anything else can simply be asked again.
        403 | 429 => {
            keep("awards/rest".into(), &Value::Null, HOUR / 6);
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    // A famous actor's page comes to a few hundred kilobytes, and there may be eight.
    let mut raw = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if raw.len() + chunk.len() > 16_000_000 {
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
        raw.extend_from_slice(&chunk);
    }
    let data: Value =
        serde_json::from_slice(&raw).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if data["error"].is_object() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(data)
}
/// Wikidata's own identifiers are a Q and a number.
pub(crate) fn item(v: &Value) -> Option<&str> {
    v.as_str().filter(|id| {
        id.len() < 14
            && id
                .strip_prefix('Q')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}
const LISTS: [(bool, &str); 2] = [(true, "P166"), (false, "P1411")];

/// Everything written on the pages a search finds, in one request.
pub(crate) async fn pages(what: &str, most: &str) -> Result<Vec<Value>, StatusCode> {
    let found = wikidata(&[
        ("action", "query"),
        ("formatversion", "2"),
        ("generator", "search"),
        ("gsrlimit", most),
        ("gsrsearch", what),
        ("prop", "revisions"),
        ("rvprop", "content"),
        ("rvslots", "main"),
    ])
    .await?;
    Ok(list(&found["query"]["pages"])
        .filter_map(|p| p["revisions"][0]["slots"]["main"]["content"].as_str())
        .filter_map(|page| serde_json::from_str::<Value>(page).ok())
        .filter(|page| item(&page["id"]).is_some())
        .collect())
}
/// The awards on a page. On a person's page, only those that were for this title.
pub(crate) fn listed(page: &Value, work: Option<&str>) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    for (won, list_of) in LISTS {
        out.extend(
            list(&page["claims"][list_of])
                .filter(|c| c["rank"] != "deprecated")
                .filter(|c| {
                    work.is_none_or(|w| {
                        list(&c["qualifiers"]["P1686"]).any(|q| q["datavalue"]["value"]["id"] == w)
                    })
                })
                .filter_map(|c| item(&c["mainsnak"]["datavalue"]["value"]["id"]))
                .take(200)
                .map(|id| (won, id.to_owned())),
        );
    }
    out
}
/// Puts a name to each award.
pub(crate) async fn named(given: Vec<(bool, String)>) -> Result<Vec<(bool, String)>, StatusCode> {
    let mut ids: Vec<&str> = given.iter().map(|(_, id)| id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut names: HashMap<String, String> = HashMap::new();
    // Fifty is the most Wikidata names at once.
    for some in ids.chunks(50) {
        let data = wikidata(&[
            ("action", "wbgetentities"),
            ("ids", &some.join("|")),
            ("props", "labels"),
            ("languages", "en"),
            ("languagefallback", "1"),
        ])
        .await?;
        for id in some {
            if let Some(name) = text(&data["entities"][*id]["labels"]["en"]["value"], 120) {
                names.insert((*id).to_owned(), name);
            }
        }
    }
    Ok(given
        .into_iter()
        .filter_map(|(won, id)| Some((won, names.get(&id)?.clone())))
        .collect())
}
/// The prizes listed for a title, and whether that is all of them. When the award it is best known
/// for isn't on its own page, the people who were up for it are asked: theirs say which film it was for.
async fn prizes(
    imdb: &str,
    lead: Option<&Headline>,
) -> Result<(Vec<(bool, String)>, bool), StatusCode> {
    // A re-release can carry the same IMDb number. The original was written down first.
    let hits = pages(&format!("haswbstatement:P345={imdb}"), "3").await?;
    let Some((title, page)) = hits
        .iter()
        .filter_map(|p| Some((item(&p["id"])?, p)))
        .min_by_key(|(id, _)| id[1..].parse::<u64>().unwrap_or(u64::MAX))
    else {
        return Ok((Vec::new(), true));
    };
    let mut out = named(listed(page, None)).await?;
    let Some(lead) = lead.filter(|l| !out.iter().any(|(_, name)| giver(name).1 == l.body)) else {
        return Ok((out, true));
    };
    let from_people = async {
        let who = format!("linksto:{title} haswbstatement:P1411|P166 haswbstatement:P31=Q5");
        let mut more: Vec<(bool, String)> = Vec::new();
        for person in pages(&who, "8").await? {
            for prize in listed(&person, Some(title)) {
                // Shared by several people, it is still one award.
                if !more.contains(&prize) {
                    more.push(prize);
                }
            }
        }
        named(more).await
    };
    // What the film's own page says still counts when this part fails.
    let found = from_people.await;
    let all = found.is_ok();
    // Only the missing award is taken from there. An actor's own prizes aren't the film's.
    out.extend(
        found
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, name)| giver(name).1 == lead.body),
    );
    Ok((out, all))
}
/// Which awards a title won or was nominated for. Wikidata needs no key.
pub async fn awards(
    Path(imdb): Path<String>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    if !is_imdb(&imdb) {
        return Err(StatusCode::BAD_REQUEST);
    }
    // Off together with the other lookups, so an install without them stays silent.
    if !crate::mdblist::configured() {
        omdb_key()?;
    }
    tell(&format!("awards/{imdb}"), newest, move || async move {
        if recall("awards/rest").is_some() {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let said = omdb(&imdb, false).await.ok();
        let lead = said.and_then(|v| headline(v.value["awards"].as_str()?));
        let (given, all) = prizes(&imdb, lead.as_ref()).await?;
        let found = json!(honours(&given, lead.as_ref()));
        Ok((found, Span::of(if all { 7 * DAY } else { HOUR / 6 })))
    })
    .await
}

/// Whether TMDB accepts the token.
pub(crate) async fn test_tmdb() -> bool {
    tmdb("configuration".into(), "").await.is_ok()
}
/// Looks up one public-domain film, for the checks in Settings.
pub(crate) async fn test_scores() -> (bool, &'static str) {
    known::forget("omdb/rest");
    // A real question every time, or the check would only show that an old answer is still there.
    known::drop("omdb/tt0063350").await;
    match omdb("tt0063350", true).await {
        Ok(v) if v.value["imdb"].is_number() => (true, "OMDb scores are working."),
        Ok(_) => (false, "OMDb answered without a score. Try again later."),
        Err(StatusCode::SERVICE_UNAVAILABLE) => (
            false,
            "No key reached Request. Save it as OMDB_API_KEY in Arcane, then recreate the container.",
        ),
        Err(StatusCode::TOO_MANY_REQUESTS) => (
            false,
            "OMDb refused the key. Check it, activate it from OMDb's email, or wait if the daily limit is used up.",
        ),
        Err(_) => (false, "OMDb can't be reached from the container."),
    }
}

/// Asks what one film was up for, for the checks in Settings. Its Oscar nomination is only on the
/// pages of the people who were nominated, so this tries every step.
pub(crate) async fn test_awards() -> (bool, &'static str) {
    known::forget("awards/rest");
    known::drop("awards/tt4154796").await;
    match awards(Path("tt4154796".into()), Newest(true)).await {
        Ok(v) if list(&v.value).any(|a| a["body"] == "Oscar" && a["best"].is_string()) => {
            (true, "Wikidata names who gave each award.")
        }
        Ok(_) => (
            false,
            if recall("awards/rest").is_some() {
                "Wikidata allowed the first lookup and refused the next. Try again in a few minutes."
            } else {
                "Wikidata answered, but without what a film was nominated for."
            },
        ),
        Err(StatusCode::TOO_MANY_REQUESTS) => (false, "Wikidata refused the request."),
        Err(StatusCode::GATEWAY_TIMEOUT) => (false, "Wikidata didn't answer in time."),
        Err(BAD) => (
            false,
            "www.wikidata.org can't be reached from the container. Check its DNS and any ad blocker.",
        ),
        Err(_) => (false, "Wikidata answered with an error. Try again later."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_a_movie() {
        let v = shape(
            &json!({"runtime":109,"tagline":"A new kind.","vote_average":8.43,"vote_count":9000,"imdb_id":"tt0054215",
                "genres":[{"name":"Horror"}],
                "credits":{"cast":[{"id":7301,"name":"Anthony Perkins","character":"Norman Bates","profile_path":"/a.jpg"},
                                   {"id":2,"name":"","character":"x"},{"id":3,"name":"No Photo","profile_path":"/../x"}],
                           "crew":[{"id":1,"job":"Director","name":"Alfred Hitchcock"},{"id":1,"job":"Editor","name":"Alfred Hitchcock"},{"id":4,"job":"Writer","name":"W"}]},
                "budget":806947,"backdrop_path":"/main.jpg","belongs_to_collection":{"id":9,"name":"Psycho Collection"},
                "images":{"logos":[{"file_path":"/x.svg","aspect_ratio":2.0,"iso_639_1":"en"},{"file_path":"/en.png","aspect_ratio":2.0,"iso_639_1":"en"},
                        {"file_path":"/none.png","aspect_ratio":2.0,"vote_average":9.0}],
                    "backdrops":[{"file_path":"/main.jpg"},{"file_path":"/a.jpg"},{"file_path":"/words.jpg","iso_639_1":"en"}]},
                "videos":{"results":[{"site":"YouTube","type":"Trailer","key":"bad key","official":true},
                    {"site":"YouTube","type":"Teaser","key":"aaaaaaaaaaa","official":true,"size":1080},
                    {"site":"YouTube","type":"Trailer","key":"bbbbbbbbbbb","official":false,"size":480},
                    {"site":"Vimeo","type":"Trailer","key":"ccccccccccc"}]},
                "release_dates":{"results":[{"iso_3166_1":"US","release_dates":[{"certification":""},{"certification":"R"}]}]},
                "recommendations":{"results":[{"id":5,"title":"The Birds","release_date":"1963-03-28"}]}}),
            "movie",
        );
        assert_eq!(v["cast"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["cast"][0]["photo"],
            "https://image.tmdb.org/t/p/w185/a.jpg"
        );
        assert!(v["cast"][1]["photo"].is_null());
        assert_eq!(v["makers"], json!(["Alfred Hitchcock"]));
        assert_eq!(v["trailer"]["key"], "bbbbbbbbbbb");
        assert_eq!((&v["certificate"], &v["score"]), (&json!("R"), &json!(8.4)));
        assert_eq!(v["related"][0]["id"], "tmdb:movie:5");
        // The unusable key and the other site are left out, and the trailer comes first.
        assert_eq!(
            (&v["crew"][0]["jobs"], list(&v["crew"]).count()),
            (&json!("Director, Editing"), 2)
        );
        assert_eq!(
            v["logo"]["src"],
            "https://image.tmdb.org/t/p/original/en.png"
        );
        assert_eq!(
            (&v["collection"]["id"], &v["facts"]["budget"]),
            (&json!(9), &json!(806_947))
        );
        assert!(shape(&json!({"vote_average":10.0,"vote_count":2}), "movie")["score"].is_null());
    }
    #[test]
    fn series_use_their_own_fields() {
        let v = shape(
            &json!({"number_of_seasons":3,"created_by":[{"name":"Jo"}],"external_ids":{"imdb_id":"tt1"},
                "aggregate_credits":{"cast":[{"id":1,"name":"A","roles":[{"character":"B"}]}]},
                "content_ratings":{"results":[{"iso_3166_1":"US","rating":"TV-MA"},{"iso_3166_1":"CA","rating":"14+"}]}}),
            "tv",
        );
        assert_eq!(v["cast"][0]["role"], "B");
        assert_eq!(
            (&v["certificate"], &v["imdb"]),
            (&json!("14+"), &json!("tt1"))
        );
    }
    #[test]
    fn subscription_dates_and_season_breaks() {
        let today = "2026-12-26";
        let mut show = json!({"seasons":[{"season_number":2,"air_date":"2026-12-01"}],
            "next_episode_to_air":{"season_number":2}});
        assert_eq!(subscribe_from(&show, today), Some(2));
        show["next_episode_to_air"] = Value::Null;
        assert_eq!(subscribe_from(&show, today), Some(3));
        show["last_episode_to_air"] = json!({"season_number":2,"episode_number":5});
        show["seasons"][0]["episode_count"] = json!(8);
        assert_eq!(subscribe_from(&show, today), Some(2));
        assert_eq!(season_list(&show, today)[0]["finished"], false);
        show["status"] = json!("Ended");
        assert_eq!(subscribe_from(&show, today), None);
        let part = json!({"episodes":[{"episode_number":0,"air_date":today},{"episode_number":1,"air_date":today},
            {"episode_number":2,"air_date":"2026-12-27"},{"episode_number":3,"air_date":null},
            {"episode_number":4,"air_date":"2026-02-31"},{"episode_number":5,"air_date":"bad"}]});
        assert_eq!(aired(&part, today), [1].into());
    }
    #[test]
    fn seasons_must_be_finished() {
        assert_eq!(
            [date(0), date(19_782), date(20_809)],
            ["1970-01-01", "2024-02-29", "2026-12-22"]
        );
        let show = json!({"name":"Our Show","original_name":"Our Show","first_air_date":"2019-03-01",
            "origin_country":["GB"],"external_ids":{"tvdb_id":5},"next_episode_to_air":{"season_number":3},
            "seasons":[{"season_number":0,"air_date":"2019-01-01"},{"season_number":2,"episode_count":2,"air_date":"2021-01-01"},
                {"season_number":3,"episode_count":9,"air_date":"2026-12-01"},{"season_number":4,"air_date":null}]});
        let list = season_list(&show, "2026-12-22");
        assert_eq!(list.len(), 2);
        assert!(list[0]["finished"] == true && list[1]["finished"] == false);
        let mut part = json!({"air_date":"2021-01-01","episodes":[{"episode_number":1,"air_date":"2021-01-01","runtime":45},
            {"episode_number":2,"air_date":"2021-01-08"}]});
        let s = season_of(&show, &part, 2, "2026-12-22").unwrap();
        assert_eq!(
            (s.titles.len(), s.tvdb, s.minutes, s.episodes.len()),
            (1, Some(5), Some(45), 2)
        );
        assert_eq!((s.countries[0].as_str(), s.season_year), ("uk", Some(2021)));
        part["episodes"][1]["air_date"] = json!("2027-01-01");
        assert!(
            season_of(&show, &part, 2, "2026-12-22")
                .unwrap_err()
                .contains("still airing")
        );
        part["episodes"][1]["air_date"] = json!("2021-01-08");
        assert_eq!(
            season_of(&show, &part, 3, "2026-12-22").unwrap_err(),
            AIRING
        );
        assert!(season_of(&show, &Value::Null, 2, "2026-12-22").is_err());
    }
    #[test]
    fn knows_when_a_film_can_be_watched_at_home() {
        for d in ["1970-01-01", "2000-02-29", "2026-12-25", "2027-03-01"] {
            assert_eq!(date(days(d).unwrap()), d);
        }
        assert_eq!(
            (days("2026-13-01"), days("soon"), days("")),
            (None, None, None)
        );
        assert_eq!(spoken("2031-02-10"), "February 10, 2031");
        let film = |kinds: &[(u64, &str)], first: &str| {
            let rows: Vec<_> = kinds
                .iter()
                .map(|(t, d)| json!({"type":t,"release_date":format!("{d}T00:00:00.000Z")}))
                .collect();
            json!({"release_date":first,"release_dates":{"results":[{"iso_3166_1":"CA","release_dates":rows}]}})
        };
        let today = "2026-12-25";
        // In theatres, with a day for home.
        let h = stand(
            &dates_of(&film(
                &[(3, "2026-12-18"), (4, "2027-02-02"), (5, "2027-03-09")],
                "2026-12-18",
            )),
            today,
        );
        assert_eq!((h.on.as_deref(), h.days), (Some("2027-02-02"), Some(39)));
        assert!(!h.out && !h.ripe);
        // Out on the day itself.
        assert!(
            stand(
                &dates_of(&film(&[(3, "2026-11-01"), (4, today)], "2026-11-01")),
                today
            )
            .out
        );
        // No day known: worth a look after a month, and surely out after four.
        let h = stand(&dates_of(&film(&[(3, "2026-11-20")], "2026-11-20")), today);
        assert!(!h.out && h.ripe && h.on.is_none());
        assert!(stand(&dates_of(&film(&[], "1942-11-26")), today).out);
        // A digital date before the cinemas is a mistake, and a festival isn't a release.
        let h = stand(
            &dates_of(&film(
                &[(1, "2026-05-01"), (4, "2026-01-01"), (3, "2026-12-20")],
                "2026-12-20",
            )),
            today,
        );
        assert!(!h.out && !h.ripe && h.on.is_none());
        assert!(!stand(&dates_of(&json!({"status":"Post Production"})), today).ripe);
    }
    #[test]
    fn the_first_day_at_home_counts() {
        let of = |on: Value, more: Value| {
            let mut dates = json!({"on":on,"cinema":"2026-10-02","released":true});
            sooner(&mut dates, &more);
            dates["on"].clone()
        };
        let disc = json!({"on":null,"disc":{"on":"2027-01-19"}});
        assert_eq!(of(Value::Null, disc.clone()), "2027-01-19");
        assert_eq!(of(json!("2027-02-02"), disc.clone()), "2027-01-19");
        assert_eq!(of(json!("2026-12-01"), disc), "2026-12-01");
        assert!(of(Value::Null, json!({"on":"2026-09-01"})).is_null());
        assert!(of(Value::Null, Value::Null).is_null());
    }
    #[test]
    fn old_answers_last_longer() {
        let today = "2026-12-25";
        let film = |on: Option<&str>, cinema: &str| json!({"home":{"on":on,"cinema":cinema,"released":true},"facts":{"released":cinema}});
        assert_eq!(lasts(&film(None, "2026-12-18"), today), 6 * HOUR);
        assert_eq!(
            lasts(&film(Some("2027-02-01"), "2026-10-02"), today),
            6 * HOUR
        );
        assert_eq!(
            lasts(&film(Some("2026-11-20"), "2026-08-02"), today),
            2 * DAY
        );
        assert_eq!(lasts(&film(None, "1994-09-23"), today), 30 * DAY);
        let show =
            |state: &str, last: &str| json!({"facts":{"airing":{"state":state,"last":last}}});
        assert_eq!(lasts(&show("airing", "2026-12-20"), today), 6 * HOUR);
        assert_eq!(lasts(&show("between", "2026-06-20"), today), DAY);
        assert_eq!(lasts(&show("ended", "2026-12-20"), today), DAY);
        assert_eq!(lasts(&show("ended", "2013-09-29"), today), 30 * DAY);
    }
    #[test]
    fn a_film_is_from_its_own_country() {
        let mut film = json!({"origin_country":["US"],"production_countries":[
            {"iso_3166_1":"FR","name":"France"},{"iso_3166_1":"US","name":"United States of America"}]});
        assert_eq!(country(&film).unwrap(), "United States of America");
        film["origin_country"] = json!([]);
        assert_eq!(country(&film).unwrap(), "France");
    }
    #[test]
    fn awards_are_grouped_by_who_gives_them() {
        let v = honours(
            &[
                (false, "Some Festival Prize"),
                (false, "BAFTA Award for Best Film"),
                (false, "BAFTA Award for Best Direction"),
                (false, "Academy Award for Best Picture"),
                (false, "Academy Award for Best Film Editing"),
                (true, "Academy Award for Best Director"),
                (false, "Academy Award for Best Supporting Actress"),
                (false, "Academy Award for Best Supporting Actress"),
                (false, "Academy Award for Best Director"),
                (true, "Palme d'Or"),
            ]
            .map(|(won, name)| (won, name.to_owned())),
            None,
        );
        // The category shown is one that was won, even when a bigger one was only nominated.
        assert_eq!(
            v[0],
            json!({"body":"Oscar","won":1,"nominated":5,"best":"Best Director"})
        );
        assert_eq!(
            v[1],
            json!({"body":"Palme d’Or","won":1,"nominated":1,"best":null})
        );
        assert_eq!(
            v[2],
            json!({"body":"BAFTA","won":0,"nominated":2,"best":"Best Film"})
        );
        assert_eq!(v.len(), 3, "a small prize beside famous ones");
        let small = [(true, "MTV Movie Award for Best Villain".to_owned())];
        assert_eq!(honours(&small, None)[0]["body"], "MTV Movie Award");
        let lead = headline("Nominated for 1 Oscar. 71 wins & 132 nominations total");
        assert_eq!(
            honours(&small, lead.as_ref()),
            [json!({"body":"Oscar","won":0,"nominated":1,"best":null})]
        );
        let lead = headline("Won 3 Primetime Emmys. 9 wins total").unwrap();
        assert_eq!((lead.body, lead.won, lead.count), ("Emmy", true, 3));
        assert_eq!(
            headline("Nominated for 2 BAFTA Film Awards").unwrap().body,
            "BAFTA"
        );
        assert!(headline("4 wins & 2 nominations total").is_none());
        assert!(honours(&[], None).is_empty());
        assert!(item(&json!("Q42")).is_some() && item(&json!("Q4|Q5")).is_none());
        assert!(is_imdb("tt0054215") && !is_imdb("tt00\" }") && !is_imdb("nm0054215"));
    }
    #[test]
    fn missing_scores_stay_missing() {
        let v = scores(
            &json!({"imdbRating":"8.5","imdbVotes":"740,123","Awards":"N/A",
            "Ratings":[{"Source":"Rotten Tomatoes","Value":"97%"},{"Source":"Metacritic","Value":"N/A"}]}),
        );
        assert_eq!(
            (&v["imdb"], &v["critics"], &v["imdb_votes"]),
            (&json!(8.5), &json!(97), &json!(740123))
        );
        assert!(v["metacritic"].is_null() && v["awards"].is_null());
        assert!(scores(&json!({"Response":"False"}))["imdb"].is_null());
    }
    #[test]
    fn a_person_is_their_work_not_their_interviews() {
        let v = person_shape(&json!({"name":"Janet","combined_credits":{"cast":[
            {"id":1,"media_type":"tv","name":"Late Talk","genre_ids":[10767],"vote_count":999},
            {"id":2,"media_type":"movie","title":"Self Portrait","character":"Self","vote_count":999},
            {"id":3,"media_type":"movie","title":"Small","character":"A","vote_count":5},
            {"id":4,"media_type":"movie","title":"Big","character":"B","vote_count":500},
            {"id":4,"media_type":"movie","title":"Big","character":"C","vote_count":500}]}}));
        let names: Vec<_> = v["titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["title"].clone())
            .collect();
        assert_eq!(names, ["Big", "Small"]);
    }
}
