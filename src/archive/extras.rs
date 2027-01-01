//! What goes with a film at the Internet Archive: its trailers, how it was made, commentary tracks,
//! the critics on TV, and the hosts who showed it late at night.
use super::*;

#[derive(Deserialize)]
struct Recording {
    item: String,
    /// One video of a set.
    file: Option<String>,
    title: Option<String>,
    year: i64,
    films: Vec<String>,
}
/// Siskel & Ebert recordings with the films they talk about, from tools/reviews.py.
fn recordings() -> &'static [Recording] {
    static ALL: LazyLock<Vec<Recording>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("reviews.json")).expect("valid reviews")
    });
    &ALL
}
/// Who showed films at night, and what people call them in a title.
pub(crate) const HOSTS: &[(&str, &[&str])] = &[
    ("Svengoolie", &["svengoolie"]),
    ("Elvira", &["elvira", "movie macabre"]),
    (
        "Mystery Science Theater 3000",
        &[
            "mst3k",
            "mystery science theater 3000",
            "mystery science theater",
        ],
    ),
    (
        "Joe Bob Briggs",
        &[
            "joe bob briggs",
            "monstervision",
            "monster vision",
            "joe bob",
        ],
    ),
    (
        "USA Up All Night",
        &["up all night", "rhonda shear", "gilbert gottfried"],
    ),
    ("Creature Features", &["creature features"]),
    (
        "Commander USA",
        &["commander usa", "commander usas", "cusa"],
    ),
    ("Chiller Theatre", &["chiller theatre", "chiller theater"]),
    ("Son of Ghoul", &["son of ghoul"]),
    ("Zacherley", &["zacherley", "zacherle"]),
];
/// Words that may stand around a film's name without making it something else.
const PLAIN: &[&str] = &[
    "original",
    "theatrical",
    "official",
    "movie",
    "film",
    "the",
    "a",
    "of",
    "and",
    "on",
    "for",
    "from",
    "in",
    "with",
    "w",
    "hd",
    "vhs",
    "dvd",
    "tv",
    "full",
    "complete",
    "rare",
    "1080p",
    "720p",
    "480p",
    "35mm",
    "16mm",
    "4k",
    "laserdisc",
    "ld",
    "criterion",
    "cav",
    "clv",
    "side",
    "track",
    "audio",
    "part",
    "woc",
    "commercials",
    "broadcast",
    "recording",
    "episode",
    "show",
    "special",
    "hosted",
    "by",
    "house",
    "me",
    "metv",
    "restored",
    "quality",
    "ntsc",
    "version",
    "disney",
    "abc",
    "cbs",
    "nbc",
    "hbo",
    "tnt",
    "usa",
    "uncut",
    "commentary",
    "trailer",
    "trailers",
    "teaser",
    "spot",
    "making",
    "behind",
    "scenes",
    "deleted",
    "featurette",
    "documentary",
    "supplemental",
    "material",
    "bonus",
    "features",
    "supplement",
    "supplements",
    "cc",
    "comedy",
    "central",
    "sci",
    "fi",
    "syfy",
    "channel",
    "presents",
    "press",
    "kit",
    "epk",
    "scan",
    "outtakes",
    "bloopers",
    "no",
    "ads",
];
fn starts(rest: &[String], at: usize, words: &str) -> usize {
    let words: Vec<_> = words.split(' ').collect();
    let here =
        rest.len() >= at + words.len() && words.iter().enumerate().all(|(n, w)| rest[at + n] == *w);
    if here { words.len() } else { 0 }
}
/// Which extra of this very film a title names, if any.
fn kind(film: &str, released: i64, title: &str) -> Option<(&'static str, u8)> {
    let mut wanted = words_all(&film.replace('&', " and "));
    let mut all = words_all(&title.replace('&', " and "));
    if wanted.len() > 1 && matches!(wanted[0].as_str(), "the" | "a" | "an") {
        wanted.remove(0);
    }
    let at = (0..all.len())
        .find(|&n| all.len() >= n + wanted.len() && all[n..n + wanted.len()] == wanted[..])?;
    all.drain(at..at + wanted.len());
    // "Jaws 2" is another film.
    if all
        .get(at)
        .and_then(|w| w.parse::<u32>().ok())
        .is_some_and(|n| (2..=13).contains(&n))
    {
        return None;
    }
    let has = |w: &str| all.iter().any(|x| x == w);
    let both = |a: &str, b: &str| all.windows(2).any(|p| p[0] == a && p[1] == b);
    let mut host = None;
    let mut rest = Vec::new();
    let mut n = 0;
    while n < all.len() {
        let found = HOSTS.iter().find_map(|(name, said)| {
            said.iter()
                .map(|s| starts(&all, n, s))
                .find(|l| *l > 0)
                .map(|l| (*name, l))
        });
        match found {
            Some((name, long)) => {
                host = Some(name);
                n += long;
            }
            None => {
                rest.push(all[n].clone());
                n += 1;
            }
        }
    }
    let found = if let Some(host) = host {
        (host, 2)
    } else if both("deleted", "scenes") || has("outtakes") || has("bloopers") {
        ("Deleted scenes", 3)
    } else if has("making")
        || both("behind", "scenes")
        || all.windows(3).any(|p| p[0] == "behind" && p[2] == "scenes")
        || has("featurette")
    {
        ("How it was made", 1)
    } else if has("commentary") {
        ("Commentary", 4)
    } else if has("supplemental")
        || has("supplement")
        || has("supplements")
        || both("bonus", "features")
    {
        ("LaserDisc extras", 3)
    } else if has("trailer") || has("teaser") || both("tv", "spot") {
        ("Trailer", 5)
    } else {
        return None;
    };
    let long_name = wanted.len() > 1;
    let mut odd = 0;
    for w in &rest {
        match w.parse::<i64>() {
            // A remake has its own year. Who made it or showed it can be from much later.
            Ok(y) if (1890..2100).contains(&y) => {
                let later = matches!(found.1, 1..=3) && y >= released;
                if !(released - 1..=released + 1).contains(&y) && !later {
                    return None;
                }
            }
            Ok(_) => {}
            Err(_) if PLAIN.contains(&w.as_str()) || MONTHS.contains(&w.as_str()) => {}
            // Sequels.
            Err(_) if roman(w) => return None,
            Err(_) => odd += 1,
        }
    }
    // A short name turns up everywhere, so nothing else may be said there.
    (odd == 0 || long_name && odd <= 1 && found.1 == 2).then_some(found)
}
fn reviewed(film: &str, released: i64) -> Vec<Value> {
    let bare = |s: &str| {
        let mut w = words_all(&s.replace('&', " and "));
        if w.len() > 1 && matches!(w[0].as_str(), "the" | "a" | "an") {
            w.remove(0);
        }
        w.join(" ")
    };
    let wanted = bare(film);
    let mut rows: Vec<_> = recordings()
        .iter()
        .filter(|r| {
            (released - 1..=released + 1).contains(&r.year)
                && r.films.iter().any(|f| bare(f) == wanted)
        })
        // The film alone, before a whole episode.
        .collect();
    rows.sort_by_key(|r| (r.films.len(), r.year));
    rows.iter()
        .take(3)
        .map(|r| {
            json!({"id":format!("archive:{}", r.item),"kind":"archive","title":r.title.clone().unwrap_or_else(|| format!("Siskel & Ebert, {}", r.year)),
            "year":r.year,"poster":format!("https://archive.org/services/img/{}", r.item),"sound":false,"rights":null,"file":r.file,"what":"Siskel & Ebert"})
        })
        .collect()
}
pub(crate) async fn extras(
    Query(film): Query<Film>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    guard()?;
    let name = words(&film.title);
    let (Some(released), false) = (film.year, name.is_empty() || film.title.len() > 160) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let key = format!("archive/extras/{}/{released}", name.join("-"));
    tell(&key, newest, move || async move {
        let hosts = HOSTS.iter().flat_map(|h| h.1).map(|h| format!("\"{h}\"")).collect::<Vec<_>>().join(" OR ");
        let found = find(
            &format!(
                "mediatype:(movies OR audio) AND title:(\"{}\") AND title:(trailer OR teaser OR \"tv spot\" OR \"making of\" OR \"behind the scenes\" OR featurette OR commentary OR \"deleted scenes\" OR outtakes OR bloopers OR supplemental OR supplements OR \"bonus features\" OR {hosts}) AND NOT collection:(twitchstreams OR community_media OR g4video-web OR gamefootage OR mirrortube)",
                name.join(" ")
            ),
            150,
            1,
            true,
        )
        .await?;
        let mut rows: Vec<(u8, Value)> = docs(&found)
            .iter()
            .filter_map(|d| {
                let title = plain(&first(&d["title"])?);
                let (what, rank) = kind(&film.title, released, &title)?;
                let size = d["item_size"].as_u64().unwrap_or(0);
                // A host shows the whole film. A trailer of a gigabyte is something else.
                if rank == 2 && size < WHOLE || rank == 5 && size > 900_000_000 {
                    return None;
                }
                let mut c = card(d)?;
                c["what"] = json!(what);
                Some((rank, c))
            })
            .collect();
        // These are surely this film, so they come before what a search thinks.
        let sure = hosts::of(&film.title, released);
        rows.retain(|(_, c)| !sure.iter().any(|s| s["id"] == c["id"]));
        rows.splice(0..0, sure.into_iter().map(|c| (2, c)));
        rows.extend(reviewed(&film.title, released).into_iter().map(|c| (0, c)));
        rows.sort_by_key(|r| r.0);
        // Two of a kind will do. Most films have a dozen uploads of one trailer.
        let mut had: HashMap<String, usize> = HashMap::new();
        rows.retain(|(_, c)| {
            let n = had.entry(c["what"].to_string()).or_default();
            *n += 1;
            *n <= 2
        });
        let items: Vec<_> = rows.into_iter().map(|r| r.1).take(18).collect();
        Ok((json!(items), Span::of(7 * DAY)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Titles as they are at archive.org.
    #[test]
    fn extras_of_this_film_only() {
        for (film, year, title, what) in [
            ("Jaws", 1975, "JAWS Theatrical Trailer (1975)", "Trailer"),
            (
                "The Lion King",
                1994,
                "The Making of The Lion King (1994)",
                "How it was made",
            ),
            (
                "The Lion King",
                1994,
                "The Lion King (CAV Laserdisc Supplemental Material)",
                "LaserDisc extras",
            ),
            (
                "Night of the Living Dead",
                1968,
                "Night Of The Living Dead 1968 Svengoolie",
                "Svengoolie",
            ),
            (
                "Manos: The Hands of Fate",
                1966,
                "MST3K Manos The Hands Of Fate CC WOC 1994 06",
                "Mystery Science Theater 3000",
            ),
            (
                "Goldfinger",
                1964,
                "Goldfinger Criterion Laserdisc Commentary Track",
                "Commentary",
            ),
            (
                "Blade Runner",
                1982,
                "Blade Runner (1982) | Behind the Scenes",
                "How it was made",
            ),
            (
                "Back to the Future",
                1985,
                "'Back To The Future' Deleted Scenes",
                "Deleted scenes",
            ),
            (
                "Aliens",
                1986,
                "Aliens (1986) Teaser Trailer - LaserDisc",
                "Trailer",
            ),
        ] {
            assert_eq!(kind(film, year, title).map(|k| k.0), Some(what), "{title}");
        }
        for (film, year, title) in [
            ("Jaws", 1975, "Jaws: The Revenge (1987) Trailer HD 1080p"),
            ("Jaws", 1975, "Jaws Of The Dragon (1974) Trailer"),
            ("Jaws", 1975, "MonsterVision Jaws 2 (1978)"),
            (
                "Back to the Future",
                1985,
                "Back to the Future 2 Commentary",
            ),
            ("The Thing", 1982, "The Thing With Two Heads Svengoolie"),
            (
                "The Thing",
                1982,
                "The Thing (PC) - Game Review - Commentary",
            ),
            (
                "Blade Runner",
                1982,
                "Blade Runner 2049 | Official Trailer #2 [ProRes]",
            ),
            (
                "Back to the Future",
                1985,
                "Back To The Future Part III (1990) Trailer",
            ),
            (
                "Night of the Living Dead",
                1968,
                "NIGHT OF THE LIVING DEAD 1990 trailer",
            ),
            ("The Lion King", 1994, "The Lion King (1995 Laserdisc)"),
            (
                "Ghostbusters",
                1984,
                "Ghostbusters: Afterlife - Official Trailer (2021) Paul Rudd",
            ),
        ] {
            assert_eq!(kind(film, year, title), None, "{title}");
        }
    }
    #[test]
    fn the_critics_had_a_word() {
        assert!(recordings().len() > 80);
        assert!(!reviewed("Alien", 1979).is_empty());
        assert!(reviewed("Alien", 1950).is_empty());
    }
}
