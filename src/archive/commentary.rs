//! People talking all the way through a film: directors on old LaserDiscs, and podcasts.
use super::*;

/// What can stand between a film's name and the word itself.
const BETWEEN: &[&str] = &[
    "the",
    "a",
    "movie",
    "film",
    "full",
    "length",
    "dvd",
    "audio",
    "feature",
    "live",
    "fan",
    "laserdisc",
    "criterion",
    "ld",
    "special",
    "collector",
    "collectors",
    "edition",
    "disc",
    "blu",
    "ray",
    "bluray",
    "track",
    "director",
    "directors",
    "director's",
    "cut",
    "unrated",
    "extended",
    "uncut",
    "redux",
    "with",
    "cast",
    "s",
];
fn spoken(w: &str) -> bool {
    matches!(
        w,
        "commentary" | "commentaries" | "comomentary" | "commenary"
    )
}
/// Whether a title says it is a commentary on this very film, and who is talking as far as it tells.
fn on(film: &str, released: i64, title: &str) -> Option<String> {
    let bare = |s: &str| {
        let mut w = words_all(&s.replace('&', " and "));
        if w.len() > 1 && matches!(w[0].as_str(), "the" | "a" | "an") {
            w.remove(0);
        }
        w
    };
    let wanted = bare(film);
    let all = words_all(&title.replace('&', " and "));
    if wanted.is_empty() || !all.iter().any(|w| spoken(w)) {
        return None;
    }
    let near = |y: i64| (released - 1..=released + 1).contains(&y);
    let dated = |w: &String| w.parse::<i64>().ok().filter(|y| (1890..2100).contains(y));
    // A remake has its own year.
    if !wanted.iter().any(|w| dated(w).is_some())
        && all
            .iter()
            .filter_map(dated)
            .any(|y| !near(y) && y < released + 2)
    {
        return None;
    }
    let at = (0..all.len()).find(|&n| all[n..].starts_with(&wanted))?;
    let after = &all[at + wanted.len()..];
    let mut rest = after.iter().skip_while(|w| dated(w).is_some()).peekable();
    // "Jaws 2" is another film.
    if rest
        .peek()
        .is_some_and(|w| roman(w) || w.parse::<u32>().is_ok())
    {
        return None;
    }
    let follows = rest.by_ref().find(|w| !BETWEEN.contains(&w.as_str()));
    let mut before: Vec<&str> = all[..at].iter().map(String::as_str).collect();
    if before
        .last()
        .is_some_and(|w| matches!(*w, "the" | "a" | "an"))
    {
        before.pop();
    }
    // "Jaws Commentary", or "Commentary on Jaws" and nothing after it.
    let named = follows.is_some_and(|w| spoken(w));
    let told = follows.is_none()
        && before.iter().rposition(|w| spoken(w)).is_some_and(|n| {
            before[n + 1..].iter().all(|w| {
                matches!(
                    *w,
                    "for" | "on" | "of" | "track" | "to" | "the" | "movie" | "film"
                ) || w.parse::<u32>().is_ok()
            })
        });
    if !named && !told {
        return None;
    }
    // What comes before belongs to somebody's show, or to another film's longer name.
    if named && !before.is_empty() {
        let low = title.to_lowercase();
        let first = film.to_lowercase();
        let first = first.trim_start_matches("the ").trim_start_matches("a ");
        let split = low.find(first).is_some_and(|i| {
            let head = low[..i]
                .trim_end_matches("the ")
                .trim_end_matches("a ")
                .trim_end_matches(['\'', '"', '“', '‘', '(', ' ']);
            // The initials of a podcast.
            let initials = title
                .get(..head.len())
                .and_then(|h| h.rsplit(' ').next())
                .is_some_and(|w| {
                    (2..=5).contains(&w.len()) && w.chars().all(|c| c.is_ascii_uppercase())
                });
            initials
                || head.is_empty()
                || head.ends_with([':', '-', '–', '—', '|', '!', '#', ']', ')', ','])
                || head
                    .rsplit(' ')
                    .next()
                    .is_some_and(|w| w.trim_start_matches('#').parse::<u32>().is_ok())
        });
        if !split {
            return None;
        }
    }
    Some(who(film, title))
}
/// "F This Movie! 402", "Wes Anderson", "Criterion LaserDisc", or nothing.
fn who(film: &str, title: &str) -> String {
    let low = title.to_lowercase();
    for lead in [
        "commentary by ",
        "comomentary by ",
        "commentary with ",
        "commentary track by ",
    ] {
        if let Some(i) = low.find(lead)
            && title.is_char_boundary(i + lead.len())
        {
            return title[i + lead.len()..]
                .trim_matches([' ', ')', ']', '.'])
                .chars()
                .take(90)
                .collect();
        }
    }
    if low.contains("criterion") {
        return "Criterion LaserDisc".into();
    }
    if low.contains("laserdisc") {
        return "LaserDisc".into();
    }
    let first = film.to_lowercase();
    match low
        .find(&first)
        .filter(|i| *i > 3 && title.is_char_boundary(*i))
    {
        Some(i) if !low[..i].contains("commentary") => title[..i]
            .trim_matches([' ', '-', '–', ':', '|', '"', '\'', '('])
            .chars()
            .take(60)
            .collect(),
        _ => String::new(),
    }
}
pub(crate) async fn list(
    Query(film): Query<Film>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let name = words(&film.title);
    let (Some(released), false) = (film.year, name.is_empty() || film.title.len() > 160) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let key = format!("archive/commentary/{}/{released}", name.join("-"));
    tell(&key, newest, move || async move {
        let found = find(
            &format!("mediatype:(movies OR audio) AND title:(\"{}\") AND title:(commentary OR commentaries OR comomentary OR commenary)", name.join(" ")),
            150,
            1,
            true,
        )
        .await?;
        let mut rows: Vec<(u8, Value)> = docs(&found)
            .iter()
            .filter_map(|d| {
                let title = plain(&first(&d["title"])?);
                let mut said = on(&film.title, released, &title)?;
                let low = title.to_lowercase();
                // Those who made it, then everyone else.
                let rank = if low.contains("criterion") || low.contains("laserdisc") { 0 } else if low.contains("commentary by") || low.contains("comomentary by") { 1 } else { 2 };
                if said.is_empty() {
                    said = first(&d["creator"]).map(|c| plain(&c).chars().take(60).collect()).unwrap_or_default();
                }
                let mut c = card(d)?;
                c["what"] = json!("Commentary");
                c["who"] = json!(if said.is_empty() { "Commentary".into() } else { said });
                c["bytes"] = d["item_size"].clone();
                Some((rank, c))
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        let items: Vec<_> = rows.into_iter().map(|r| r.1).take(30).collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await
}
pub(crate) struct Track {
    pub(crate) url: String,
    pub(crate) bytes: u64,
    pub(crate) sha1: String,
}
/// The recording in an item that runs for as long as a film. Another one is a trailer or an intro.
pub(crate) async fn track(item: &str) -> Result<Track, StatusCode> {
    let card = look(item, true).await?.value;
    let long = |f: &&Value| f["seconds"].as_f64().unwrap_or(0.0) as i64;
    let files: Vec<_> = card["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["sha1"].is_string())
        .collect();
    let f = files
        .iter()
        .find(|f| long(f) >= 2400)
        .or_else(|| files.iter().max_by_key(|f| long(f)))
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Track {
        url: f["url"].as_str().ok_or(BAD)?.into(),
        bytes: f["bytes"].as_u64().filter(|b| *b > 0).ok_or(BAD)?,
        sha1: f["sha1"].as_str().ok_or(BAD)?.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Titles as they are at archive.org.
    #[test]
    fn commentaries_on_this_film_only() {
        for (film, year, title, said) in [
            ("Jaws", 1975, "Jaws Commentary", ""),
            ("Jaws", 1975, "BOP Jaws Commentary", "BOP"),
            ("Jaws", 1975, "Jaws (1975) audio commentary", ""),
            ("Jaws", 1975, "Jaws 2 (1978) audio commentary", "-"),
            ("Jaws", 1975, "Jaws: The Revenge: The Commentary Track", "-"),
            (
                "The Darjeeling Limited",
                2007,
                "The Darjeeling Limited (2007) commentary by Wes Anderson, Roman Coppola, and Jason Schwartzman",
                "Wes Anderson, Roman Coppola, and Jason Schwartzman",
            ),
            (
                "Goldfinger",
                1964,
                "Goldfinger - Criterion laserdisc commentary track",
                "Criterion LaserDisc",
            ),
            (
                "Pieces",
                1982,
                "F This Movie! - Pieces Commentary",
                "F This Movie!",
            ),
            (
                "Tourist Trap",
                1979,
                "JFD 446: Tourist Trap (Audio Commentary)",
                "JFD 446",
            ),
            (
                "The Princess Bride",
                1987,
                "VoK 124 - The Princess Bride - Full DVD Commentary",
                "VoK 124",
            ),
            (
                "American Beauty",
                1999,
                "Alternate Audio Commentary for 'American Beauty' (1999)",
                "",
            ),
            (
                "Apocalypse Now",
                1979,
                "Apocalypse Now (1979) Redux commentary by Francis Ford Coppola",
                "Francis Ford Coppola",
            ),
            (
                "The Thing",
                1982,
                "The Thing (PC) - Game Review - Commentary",
                "-",
            ),
            (
                "Halloween",
                1978,
                "F This Movie! - Halloween III Season of the Witch Commentary",
                "-",
            ),
            (
                "Alien",
                1979,
                "Professor Commentaries - In defense of an alien",
                "-",
            ),
            (
                "The Terminator",
                1984,
                "Adaptation Commentary #6: The Terminator (1984)",
                "",
            ),
            (
                "Halloween",
                1978,
                "F This Movie! - Tales of Halloween Commentary",
                "-",
            ),
            (
                "The Little Mermaid",
                2023,
                "The Little Mermaid (1989) Movie Commentary",
                "-",
            ),
        ] {
            let got = on(film, year, title);
            assert_eq!(got.as_deref().unwrap_or("-"), said, "{title}");
        }
    }
}
