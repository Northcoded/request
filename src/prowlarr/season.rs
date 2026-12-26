//! Decides which releases hold one TV season, and which file is which episode.
use super::score::{self, Quality, Rank};
use std::{cmp::Reverse, collections::BTreeMap, collections::BTreeSet};

/// What TMDB knows about one season.
#[derive(Clone, Debug, Default)]
pub(crate) struct Season {
    /// The usual name first, then the original one.
    pub(crate) titles: Vec<String>,
    /// The year the series began.
    pub(crate) year: Option<i64>,
    /// The year this season began.
    pub(crate) season_year: Option<i64>,
    /// "us", "uk" and so on. Some releases carry it: "The Office US S01".
    pub(crate) countries: Vec<String>,
    pub(crate) season: u32,
    /// A subscription requests exactly this episode. None still requires a season pack.
    pub(crate) single: Option<u32>,
    pub(crate) tvdb: Option<u64>,
    pub(crate) minutes: Option<u64>,
    /// Episodes that have aired.
    pub(crate) episodes: BTreeSet<u32>,
    /// The picture quality to look for first.
    pub(crate) quality: Option<Quality>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    /// This season alone.
    Season,
    /// Several seasons, this one among them.
    Several,
}

/// One playable episode. Two-part episodes sometimes share a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Episode {
    pub(crate) first: u32,
    pub(crate) last: u32,
    /// Position in the file list that was read.
    pub(crate) at: usize,
}

/// Never wanted. Bonus material is fine here, because each episode is picked by its number.
const JUNK: &[&str] = &[
    "sample",
    "trailer",
    "preview",
    "teaser",
    "cam",
    "hdcam",
    "camrip",
    "password",
    "passworded",
    "soundtrack",
    "ost",
    "3d",
];

fn number(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())?
}
/// "s02" is Some(2).
fn season_word(w: &str) -> Option<u32> {
    number(w.strip_prefix('s')?)
}
/// "s02e05" and "s02e05e06".
fn numbered(w: &str) -> Option<(u32, u32, u32)> {
    let (season, rest) = w.strip_prefix('s')?.split_once('e')?;
    let mut parts = rest.split('e').map(number);
    let first = parts.next()??;
    let mut last = first;
    for n in parts {
        last = n?;
    }
    (last >= first && last - first <= 3).then_some((number(season)?, first, last))
}

/// How a release title relates to the requested season or individual episode.
pub(crate) fn fit(wanted: &Season, raw: &str) -> Option<Fit> {
    if score::dangerous(raw) && !raw.to_ascii_lowercase().ends_with(".com") {
        return None;
    }
    let parts = score::words(score::untagged(raw));
    let mut best = None;
    for title in &wanted.titles {
        let title = score::words(title);
        if title.is_empty() || !parts.starts_with(&title) {
            continue;
        }
        let found = after_title(wanted, &parts[title.len()..]);
        if found == Some(Fit::Season) {
            return found;
        }
        best = best.or(found);
    }
    best
}
fn after_title(wanted: &Season, mut rest: &[String]) -> Option<Fit> {
    if rest.iter().any(|w| JUNK.contains(&w.as_str())) {
        return None;
    }
    while let Some(w) = rest.first() {
        let year = (w.len() == 4).then(|| w.parse::<i64>().ok()).flatten();
        if let Some(y) = year.filter(|y| (1900..=2100).contains(y)) {
            // Another year means a remake with the same name.
            if wanted.year.is_some_and(|w| w != y) && wanted.season_year != Some(y) {
                return None;
            }
        } else if matches!(w.as_str(), "us" | "uk" | "au" | "nz" | "ca") {
            if !wanted.countries.is_empty() && !wanted.countries.contains(w) {
                return None;
            }
        } else if w != "the" && w != "tv" {
            break;
        }
        rest = &rest[1..];
    }
    let first = rest.first()?;
    if let Some(n) = wanted.single {
        // Require an explicit, unambiguous episode number directly after the series identity.
        let tail = if numbered(first) == Some((wanted.season, n, n))
            || first
                .split_once('x')
                .is_some_and(|(s, e)| number(s) == Some(wanted.season) && number(e) == Some(n))
        {
            &rest[1..]
        } else if season_word(first) == Some(wanted.season)
            && number(rest.get(1)?.strip_prefix('e')?) == Some(n)
        {
            &rest[2..]
        } else {
            return None;
        };
        return (!tail.iter().any(|w| {
            numbered(w).is_some()
                || w.strip_prefix('e').and_then(number).is_some()
                || matches!(w.as_str(), "pack" | "complete")
        }))
        .then_some(Fit::Season);
    }
    if first == "complete" || (first == "series" && rest.get(1).is_some_and(|w| w == "complete")) {
        // "Complete Season 2" is one season. "Complete Series" is all of them.
        let named = rest
            .iter()
            .take(3)
            .position(|w| season_word(w).is_some() || matches!(w.as_str(), "season" | "seasons"));
        return match named {
            Some(at) => seasons(wanted.season, &rest[at..]),
            None => Some(Fit::Several),
        };
    }
    seasons(wanted.season, rest)
}
fn seasons(wanted: u32, rest: &[String]) -> Option<Fit> {
    let first = rest.first()?;
    // "S02E01-E10" lists a run of episodes. The file list shows whether it is all of them.
    if let Some((season, start, _)) = numbered(first) {
        let run = rest
            .get(1)
            .and_then(|w| number(w.strip_prefix('e')?))
            .is_some_and(|end| end > start);
        return (season == wanted && start == 1 && run).then_some(Fit::Season);
    }
    let (start, after) = if matches!(first.as_str(), "season" | "seasons") {
        (number(rest.get(1)?)?, &rest[2..])
    } else {
        (season_word(first)?, &rest[1..])
    };
    let mut end = start;
    let mut after = after;
    // "S01-S05", "S01-05", "Season 1 to 5" and "Season 1 2 3".
    while let Some(w) = after.first() {
        if matches!(w.as_str(), "to" | "and" | "season") {
            after = &after[1..];
            continue;
        }
        let next = season_word(w).or_else(|| number(w).filter(|_| w.len() <= 2));
        let Some(n) = next.filter(|n| *n > end) else {
            break;
        };
        end = n;
        after = &after[1..];
    }
    let single = after.first().is_some_and(|w| {
        matches!(w.as_str(), "episode" | "ep")
            || (w
                .strip_prefix('e')
                .is_some_and(|n| number(n).is_some_and(|n| n != 1))
                || (w == "e01"
                    && !after
                        .get(1)
                        .is_some_and(|w| w.strip_prefix('e').is_some_and(|n| number(n).is_some()))))
    });
    if single || !(start..=end).contains(&wanted) {
        return None;
    }
    Some(if end > start {
        Fit::Several
    } else {
        Fit::Season
    })
}

/// Season and episode numbers in one file name.
fn episode_of(path: &str) -> Option<(u32, u32, u32)> {
    let name = path.rsplit(['/', '\\']).next()?;
    let words = score::words(name.rsplit_once('.')?.0);
    for (at, w) in words.iter().enumerate() {
        let next = words.get(at + 1).map(String::as_str);
        if let Some((season, first, mut last)) = numbered(w) {
            // "S01E01-E02"
            if let Some(n) = next.and_then(|n| number(n.strip_prefix('e')?))
                && n > last
                && n - first <= 3
            {
                last = n;
            }
            return Some((season, first, last));
        }
        if let Some(season) = season_word(w)
            && let Some(n) = next.and_then(|n| number(n.strip_prefix('e')?))
        {
            return Some((season, n, n));
        }
        if let Some((season, n)) = w.split_once('x')
            && let (Some(season), Some(n)) = (number(season), number(n))
            && season <= 60
        {
            return Some((season, n, n));
        }
    }
    None
}

/// The wanted season's episodes in a file list, and the numbers that are missing.
/// None when the list is unsafe or too much is missing to call it the season.
pub(crate) fn episodes(
    wanted: &Season,
    files: &[(String, u64)],
) -> Option<(Vec<Episode>, Vec<u32>)> {
    if score::unsafe_files(files).is_some() || wanted.episodes.is_empty() {
        return None;
    }
    let seconds = wanted.minutes.unwrap_or(22).clamp(1, 600) * 60;
    // 0.15 megabits per second is below any watchable copy.
    let smallest = (seconds * 150_000 / 8).max(10_000_000);
    let mut found: BTreeMap<u32, (u64, Episode)> = BTreeMap::new();
    for (at, (name, size)) in files.iter().enumerate() {
        if !score::is_video(name) || *size < smallest {
            continue;
        }
        let sample = score::words(name)
            .iter()
            .any(|w| matches!(w.as_str(), "sample" | "trailer"));
        if sample {
            continue;
        }
        let parsed = episode_of(name);
        if let Some(n) = wanted.single {
            // Some releases use a bare S01E02 filename. When a show is named it must agree too.
            let file = score::untagged(name.rsplit(['/', '\\']).next()?);
            let words = score::words(file);
            if parsed != Some((wanted.season, n, n))
                || !found.is_empty()
                || (fit(wanted, file).is_none() && after_title(wanted, &words).is_none())
            {
                return None;
            }
        }
        let Some((season, first, last)) = parsed else {
            continue;
        };
        if season != wanted.season || first == 0 {
            continue;
        }
        let row = (*size, Episode { first, last, at });
        match found.get(&first) {
            Some((bigger, _)) if *bigger >= *size => (),
            _ => {
                found.insert(first, row);
            }
        }
    }
    let list: Vec<_> = found.into_values().map(|(_, e)| e).collect();
    let missing: Vec<_> = wanted
        .episodes
        .iter()
        .copied()
        .filter(|n| !list.iter().any(|e| (e.first..=e.last).contains(n)))
        .collect();
    // TMDB sometimes splits an episode that was released as one, so allow a small gap.
    (!list.is_empty() && missing.len() * 8 <= wanted.episodes.len()).then_some((list, missing))
}

/// The file for one episode in a list of numbers, names and sizes. The biggest one wins.
pub(crate) fn file_for(files: &[(i64, String, u64)], season: u32, first: u32) -> Option<i64> {
    files
        .iter()
        .filter(|(_, name, _)| {
            score::is_video(name)
                && episode_of(name).is_some_and(|(s, f, _)| (s, f) == (season, first))
        })
        .max_by_key(|(_, _, size)| *size)
        .map(|(id, ..)| *id)
}

pub(crate) fn rank(wanted: &Season, title: &str, bytes: u64, popular: u64) -> Option<Rank> {
    let fit = fit(wanted, title)?;
    let tags = score::words(title);
    let quality = score::quality(&tags);
    let each = bytes / wanted.episodes.len().max(1) as u64;
    let minutes = Some(wanted.minutes.unwrap_or(40));
    let rate = score::megabits(minutes, each);
    if fit == Fit::Season && bytes > 0 && rate < 0.15 {
        return None;
    }
    let ideal = match quality {
        Quality::Hd1080 => 5.0,
        Quality::Uhd => 15.0,
        Quality::Hd720 => 3.0,
        Quality::Other => 2.0,
    };
    Some(Rank {
        language: score::english(&tags),
        whole: true,
        favourite: wanted.quality == Some(quality),
        quality,
        true_colours: score::true_colours(&tags),
        exact: fit == Fit::Season,
        sensible_size: fit == Fit::Season
            && bytes > 0
            && rate >= ideal / 5.0
            && rate <= ideal * 3.0,
        seeders: u64::from(64 - popular.leading_zeros()),
        smaller: Reverse(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show() -> Season {
        Season {
            titles: vec!["Our Show".into(), "Notre Série".into()],
            year: Some(2019),
            season_year: Some(2021),
            countries: vec!["us".into()],
            season: 2,
            single: None,
            tvdb: None,
            minutes: Some(45),
            episodes: (1..=8).collect(),
            quality: None,
        }
    }
    #[test]
    fn whole_seasons_only() {
        for good in [
            "Our.Show.S02.1080p.BluRay",
            "Our Show 2019 S02 COMPLETE",
            "Our Show US S02 720p",
            "Our Show Season 2 1080p",
            "Our.Show.S02E01-E08.1080p",
            "Our Show (2021) S02 1080p + Extras",
            "[Group] Our Show Complete Season 2",
            "Notre.Serie.S02.MULTI.1080p",
            "Our.Show.S02.1080p.DDP5.1",
        ] {
            assert_eq!(fit(&show(), good), Some(Fit::Season), "{good}");
        }
        for wide in [
            "Our.Show.S01-S05.1080p",
            "Our Show S01-03 720p",
            "Our Show Season 1 to 3",
            "Our Show Seasons 1-3 Complete",
            "Our Show The Complete Series 1080p",
        ] {
            assert_eq!(fit(&show(), wide), Some(Fit::Several), "{wide}");
        }
        for bad in [
            "Our.Show.S02E01.1080p",
            "Our.Show.S02.E05",
            "Our.Show.S02 Episode 4",
            "Our.Show.S03.1080p",
            "Our.Show.S03-S05.1080p",
            "Our.Show.2.S02",
            "Our Show UK S02",
            "Our Show 1988 S02",
            "Our.Show.S02.1080p.exe",
            "Our.Show.S02.PASSWORDED",
            "Our.Show",
        ] {
            assert_eq!(fit(&show(), bad), None, "{bad}");
        }
    }
    #[test]
    fn subscriptions_require_the_exact_episode_in_both_the_release_and_files() {
        let wanted = Season {
            single: Some(5),
            episodes: [5].into(),
            ..show()
        };
        for good in [
            "Our.Show.S02E05.1080p",
            "Our Show 2x05",
            "Our Show US S02 E05",
        ] {
            assert!(fit(&wanted, good).is_some(), "{good}");
        }
        for bad in [
            "Our Show S02",
            "Our Show S02E04",
            "Our Show UK S02E05",
            "Our Show 1988 S02E05",
            "Our Show S02E05E06",
            "Our Show S02E05-E06",
            "Our Show S02E05 sample",
            "Other S02E05",
        ] {
            assert_eq!(fit(&wanted, bad), None, "{bad}");
        }
        let file = |name: &str| (name.to_owned(), 900_000_000);
        let one = file("Our.Show.S02E05.mkv");
        assert!(episodes(&wanted, std::slice::from_ref(&one)).is_some());
        for bad in [
            "Wrong.Show.S02E05.mkv",
            "S02E06.mkv",
            "S02E05-E06.mkv",
            "S02E05.sample.mkv",
            "S02E05.exe",
        ] {
            assert!(episodes(&wanted, &[file(bad)]).is_none());
        }
        assert!(episodes(&wanted, &[one.clone(), file("codec.exe")]).is_none());
        assert!(episodes(&wanted, &[one, file("S02E06.mkv")]).is_none());
    }
    #[test]
    fn reads_episode_numbers() {
        for (name, want) in [
            ("a/Our.Show.S02E05.1080p.mkv", Some((2, 5, 5))),
            ("Our.Show.S02E05E06.mkv", Some((2, 5, 6))),
            ("Our.Show.S02E05-E06.mkv", Some((2, 5, 6))),
            ("Our Show 2x05 Title.mkv", Some((2, 5, 5))),
            ("s02 e05 title.avi", Some((2, 5, 5))),
            ("Our.Show.S02E05.24.Hours.mkv", Some((2, 5, 5))),
            ("Our.Show.1920x1080.mkv", None),
            ("05 - Title.mkv", None),
        ] {
            assert_eq!(episode_of(name), want, "{name}");
        }
    }
    #[test]
    fn a_season_must_be_nearly_complete_and_safe() {
        const MB: u64 = 1_000_000;
        let list = |numbers: &[u32]| -> Vec<(String, u64)> {
            numbers
                .iter()
                .map(|n| (format!("Our Show/Season 2/S02E{n:02}.mkv"), 900 * MB))
                .collect()
        };
        let all: Vec<u32> = (1..=8).collect();
        let (found, missing) = episodes(&show(), &list(&all)).unwrap();
        assert!(found.len() == 8 && missing.is_empty() && found[4].first == 5);
        let (_, missing) = episodes(&show(), &list(&[1, 2, 3, 4, 5, 6, 8])).unwrap();
        assert_eq!(missing, [7]);
        assert!(episodes(&show(), &list(&[1, 2, 3, 4])).is_none());
        // Other seasons, samples and small files do not count. The best duplicate wins.
        let mut mixed = list(&all);
        mixed.insert(0, ("Our Show/Season 1/S01E01.mkv".into(), 900 * MB));
        mixed.push(("sample/S02E01.sample.mkv".into(), 990 * MB));
        mixed.push(("low/S02E02.mkv".into(), 300 * MB));
        mixed.push(("Our Show/S02E09.mkv".into(), 2 * MB));
        let (found, _) = episodes(&show(), &mixed).unwrap();
        assert_eq!((found.len(), found[0].at, found[1].at), (8, 1, 2));
        mixed.push(("Our Show/codec.exe".into(), 5));
        assert!(episodes(&show(), &mixed).is_none());
    }
    #[test]
    fn order_of_preference() {
        const GB: u64 = 1_000_000_000;
        let get = |t: &str, gb: u64, n: u64| rank(&show(), t, gb * GB, n).unwrap();
        let order = [
            get("Our.Show.S02.1080p.WEB", 12, 50),
            get("Our.Show.S01-S05.1080p.WEB", 60, 900),
            get("Our.Show.S02.720p.WEB", 6, 900),
            get("Our.Show.S02.FRENCH.1080p.WEB", 12, 900),
        ];
        assert!(order.windows(2).all(|p| p[0] > p[1]), "{order:?}");
        assert!(rank(&show(), "Our.Show.S02.1080p", 200_000_000, 9).is_none());
        let sharp = Season {
            quality: Some(Quality::Uhd),
            ..show()
        };
        let get = |t: &str, gb: u64| rank(&sharp, t, gb * GB, 9).unwrap();
        assert!(get("Our.Show.S02.2160p.WEB", 40) > get("Our.Show.S02.1080p.WEB", 12));
    }
    #[test]
    fn finds_an_episode_again() {
        let row = |id: i64, name: &str, size: u64| (id, name.to_owned(), size);
        let files = [
            row(4, "Our Show/S02E01.nfo", 9),
            row(5, "Our Show/S02E01.720p.mkv", 5),
            row(6, "Our Show/S02E01.1080p.mkv", 8),
            row(7, "Our Show/S01E01.mkv", 90),
        ];
        assert_eq!(file_for(&files, 2, 1), Some(6));
        assert_eq!(file_for(&files, 2, 2), None);
    }
}
