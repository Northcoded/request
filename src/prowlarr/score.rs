//! Decides which releases are the right title, plausible and safe. Pure functions only.
use std::cmp::Reverse;

/// Anything here means the whole release is refused, not just the file.
const DANGEROUS: &[&str] = &[
    "exe", "lnk", "scr", "bat", "cmd", "com", "pif", "msi", "msp", "dll", "vbs", "vbe", "js",
    "jse", "wsf", "wsh", "hta", "ps1", "psm1", "jar", "apk", "dmg", "pkg", "app", "deb", "rpm",
    "sh", "reg", "cpl", "desktop", "chm",
];
const VIDEO: &[&str] = &["mkv", "mp4", "m4v", "avi", "webm", "ts"];
const ARCHIVE: &[&str] = &["rar", "zip", "7z", "tar", "gz", "ace", "cab", "iso", "img"];
/// Recordings from a cinema, unfinished copies, extras and formats a normal TV shows badly.
const JUNK: &[&str] = &[
    "sample",
    "trailer",
    "extras",
    "extra",
    "featurette",
    "bonus",
    "preview",
    "interview",
    "deleted",
    "teaser",
    "cam",
    "hdcam",
    "camrip",
    "ts",
    "hdts",
    "telesync",
    "tc",
    "hdtc",
    "telecine",
    "scr",
    "screener",
    "dvdscr",
    "bdscr",
    "workprint",
    "part",
    "cd1",
    "cd2",
    "disc1",
    "disc2",
    "3d",
    "hsbs",
    "htab",
    "password",
    "passworded",
    "trilogy",
    "duology",
    "quadrilogy",
    "soundtrack",
    "ost",
];
const FOREIGN: &[&str] = &[
    "french",
    "truefrench",
    "vostfr",
    "vff",
    "german",
    "italian",
    "ita",
    "spanish",
    "castellano",
    "latino",
    "hindi",
    "tamil",
    "telugu",
    "russian",
    "rus",
    "polish",
    "korean",
    "dubbed",
];
const ENGLISH: &[&str] = &["english", "eng", "multi", "dual"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Quality {
    Other,
    Hd720,
    Uhd,
    Hd1080,
}
impl Quality {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Hd1080 => "1080p",
            Self::Uhd => "2160p",
            Self::Hd720 => "720p",
            Self::Other => "Unknown quality",
        }
    }
    /// Lowest believable, preferred and highest believable average megabits per second.
    fn rates(self) -> (f64, f64, f64) {
        match self {
            Self::Hd1080 => (0.6, 8.0, 60.0),
            Self::Uhd => (2.0, 20.0, 140.0),
            Self::Hd720 => (0.4, 4.0, 30.0),
            Self::Other => (0.2, 3.0, 140.0),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Wanted {
    pub(crate) title: String,
    pub(crate) year: i64,
    pub(crate) tmdb: Option<u64>,
    pub(crate) imdb: Option<u64>,
    pub(crate) minutes: Option<u64>,
}

/// Compared field by field, so an earlier field always outweighs a later one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Rank {
    language: bool,
    pub(crate) quality: Quality,
    sensible_size: bool,
    seeders: u64,
    smaller: Reverse<u64>,
}

impl Rank {
    /// What a person notices: the right language, then picture quality.
    pub(crate) fn level(&self) -> (bool, Quality) {
        (self.language, self.quality)
    }
}

fn fold(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => "a",
        'ç' | 'č' | 'ć' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'ñ' | 'ń' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => "u",
        'ý' | 'ÿ' => "y",
        'š' | 'ś' => "s",
        'ž' | 'ź' | 'ż' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'ł' => "l",
        '&' => " and ",
        _ => "",
    }
}

pub(crate) fn words(raw: &str) -> Vec<String> {
    let mut plain = String::with_capacity(raw.len());
    for c in raw.chars().flat_map(char::to_lowercase) {
        if matches!(c, '\'' | '’' | '‘' | '`') {
            continue;
        }
        match fold(c) {
            "" => plain.push(c),
            other => plain.push_str(other),
        }
    }
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn extension(name: &str) -> String {
    name.trim()
        .rsplit(['/', '\\'])
        .next()
        .and_then(|n| n.rsplit_once('.'))
        .map(|(_, e)| e.trim().to_ascii_lowercase())
        .unwrap_or_default()
}
pub(crate) fn is_video(name: &str) -> bool {
    VIDEO.contains(&extension(name).as_str())
}
pub(crate) fn dangerous(name: &str) -> bool {
    DANGEROUS.contains(&extension(name).as_str())
}

/// Site tags such as "[Group]" or "www.example.org - " come before many real titles.
fn untagged(raw: &str) -> &str {
    let mut rest = raw.trim();
    while let Some((_, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
        rest = after.trim_start_matches([' ', '.', '-', '_']);
    }
    if rest.to_ascii_lowercase().starts_with("www.")
        && let Some((_, after)) = rest.split_once(" - ")
    {
        rest = after.trim_start();
    }
    rest
}

fn episode(word: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    word.strip_prefix('s').is_some_and(|rest| {
        digits(rest)
            || rest
                .split_once('e')
                .is_some_and(|(s, e)| digits(s) && e.starts_with(|c: char| c.is_ascii_digit()))
    })
}

fn quality(tags: &[String]) -> Quality {
    let has = |names: &[&str]| tags.iter().any(|t| names.contains(&t.as_str()));
    if has(&["1080p", "1080i"]) {
        Quality::Hd1080
    } else if has(&["2160p", "4k", "uhd"]) {
        Quality::Uhd
    } else if has(&["720p"]) {
        Quality::Hd720
    } else {
        Quality::Other
    }
}

/// Usenet posts often hide file names. When the release itself matched, accept its only full-length
/// video, unless the name plainly belongs to another year.
pub(crate) fn sole_video(wanted: &Wanted, files: &[(String, u64)]) -> Option<usize> {
    if unsafe_files(files).is_some() {
        return None;
    }
    let year =
        |w: &String| w.len() == 4 && w.parse::<i64>().is_ok_and(|y| (1900..=2100).contains(&y));
    let mut big = files
        .iter()
        .enumerate()
        .filter(|(_, (n, size))| is_video(n) && *size >= 150_000_000);
    let (at, (name, size)) = big.next()?;
    if big.next().is_some() || !plausible_size(Quality::Other, wanted.minutes, *size) {
        return None;
    }
    let parts = words(name.rsplit(['/', '\\']).next()?);
    let title = words(&wanted.title);
    let years: Vec<_> = parts
        .iter()
        .filter(|w| year(w) && !title.contains(w))
        .collect();
    let right = years.is_empty() || years.iter().any(|y| **y == wanted.year.to_string());
    (right
        && !parts
            .iter()
            .any(|w| JUNK.contains(&w.as_str()) && w != "ts"))
    .then_some(at)
}

/// The words after a matching "Title Year", or None for another movie or an unwanted copy.
fn tags(wanted: &Wanted, raw: &str) -> Option<Vec<String>> {
    let parts = words(raw);
    let title = words(&wanted.title);
    if title.is_empty()
        || !parts.starts_with(&title)
        || parts.get(title.len())? != &wanted.year.to_string()
    {
        return None;
    }
    let tags = parts[title.len() + 1..].to_vec();
    (!tags
        .iter()
        .any(|w| JUNK.contains(&w.as_str()) || episode(w)))
    .then_some(tags)
}

/// Quality of one file inside a release, when its name is the wanted feature.
pub(crate) fn file_quality(wanted: &Wanted, path: &str) -> Option<Quality> {
    let name = path.rsplit(['/', '\\']).next()?;
    // Drop the extension first: ".ts" is a container, while "TS" is a cinema recording.
    let stem = if is_video(name) {
        name.rsplit_once('.')?.0
    } else {
        name
    };
    Some(quality(&tags(wanted, untagged(stem))?))
}

pub(crate) fn plausible_size(quality: Quality, minutes: Option<u64>, bytes: u64) -> bool {
    let (low, _, high) = quality.rates();
    // Without a known runtime, stay loose rather than reject a short or very long film.
    let (low, high) = if minutes.is_some() {
        (low, high)
    } else {
        (low * 0.5, high * 2.0)
    };
    let rate = megabits(minutes, bytes);
    (low..=high).contains(&rate)
}
fn megabits(minutes: Option<u64>, bytes: u64) -> f64 {
    bytes as f64 * 8.0 / 1e6 / (minutes.unwrap_or(110).clamp(1, 1000) * 60) as f64
}

pub(crate) fn rank(
    wanted: &Wanted,
    title: &str,
    bytes: u64,
    seeders: u64,
    tmdb: u64,
    imdb: u64,
) -> Option<Rank> {
    // An indexer that names a different movie is right about that more often than its title is.
    let differs = |ours: Option<u64>, theirs: u64| theirs > 0 && ours.is_some_and(|n| n != theirs);
    let ext = extension(title);
    if differs(wanted.tmdb, tmdb)
        || differs(wanted.imdb, imdb)
        // ".com" ends plenty of honest titles that credit a site. As a file it is a program.
        || (dangerous(title) && ext != "com")
        || ARCHIVE.contains(&ext.as_str())
    {
        return None;
    }
    let stem = if is_video(title) {
        title.rsplit_once('.')?.0
    } else {
        title
    };
    let tags = tags(wanted, untagged(stem))?;
    let quality = quality(&tags);
    if bytes > 0 && !plausible_size(quality, wanted.minutes, bytes) {
        return None;
    }
    let has = |names: &[&str]| tags.iter().any(|t| names.contains(&t.as_str()));
    let ideal = quality.rates().1;
    let rate = megabits(wanted.minutes, bytes);
    Some(Rank {
        language: !has(FOREIGN) || has(ENGLISH),
        quality,
        sensible_size: bytes > 0 && rate >= ideal / 4.0 && rate <= ideal * 2.0,
        // Exact counts are noisy and easily faked. Doubling is the smallest useful difference.
        seeders: u64::from(64 - seeders.leading_zeros()),
        smaller: Reverse(bytes),
    })
}

/// Why a release's file list cannot be trusted, in words for the person asking.
pub(crate) fn unsafe_files(files: &[(String, u64)]) -> Option<&'static str> {
    if files.iter().any(|(n, _)| dangerous(n)) {
        return Some("It contains a program or shortcut, which no movie needs.");
    }
    if files.iter().any(|(n, _)| is_video(n)) {
        let locked = |n: &str| {
            let name = n.rsplit('/').next().unwrap_or(n).to_lowercase();
            !is_video(n) && name.contains("password")
        };
        return files
            .iter()
            .any(|(n, _)| locked(n))
            .then_some("It asks for a password.");
    }
    Some(
        if files
            .iter()
            .any(|(n, _)| ARCHIVE.contains(&extension(n).as_str()))
        {
            "It is only an archive, which often hides a password or a fake."
        } else {
            "It contains no video."
        },
    )
}

/// A whole-season torrent, for the TV flow that comes later. Single episodes do not count.
pub(crate) fn season_pack(show: &str, season: u32, raw: &str) -> bool {
    let parts = words(untagged(raw));
    let title = words(show);
    if title.is_empty() || !parts.starts_with(&title) || dangerous(raw) {
        return false;
    }
    let mut rest = &parts[title.len()..];
    if rest
        .first()
        .is_some_and(|w| w.len() == 4 && w.parse::<u32>().is_ok())
    {
        rest = &rest[1..];
    }
    let Some(first) = rest.first() else {
        return false;
    };
    let number = |s: &str| s.parse::<u32>().ok();
    let (matched, after) = if first == "season" {
        (
            rest.get(1).and_then(|w| number(w)),
            rest.get(2..).unwrap_or(&[]),
        )
    } else {
        (first.strip_prefix('s').and_then(number), &rest[1..])
    };
    let single = |w: &String| {
        w == "episode"
            || w.strip_prefix('e')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    // "S01-S05" is a different, much larger request.
    matched == Some(season)
        && !after.first().is_some_and(|w| episode(w) || single(w))
        && !after.iter().any(|w| JUNK.contains(&w.as_str()))
}

/// Audiobook titles vary too much for a strict match. Only refuse what is clearly wrong.
pub(crate) fn audiobook(title: &str, bytes: u64) -> bool {
    !dangerous(title)
        && !words(title)
            .iter()
            .any(|w| matches!(w.as_str(), "password" | "passworded"))
        && (bytes == 0 || (3_000_000..=40_000_000_000).contains(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    const GB: u64 = 1_000_000_000;

    fn film(title: &str) -> Wanted {
        Wanted {
            title: title.into(),
            year: 2024,
            tmdb: Some(7),
            imdb: Some(70),
            minutes: Some(110),
        }
    }
    fn get(title: &str, bytes: u64, seeders: u64) -> Option<Rank> {
        rank(&film("Test Story"), title, bytes, seeders, 0, 0)
    }

    #[test]
    fn right_movie_only() {
        for good in [
            "Test.Story.2024.1080p.WEB-DL.x264-GRP",
            "[Group] Test Story (2024) [1080p]",
            "www.example.org - Test Story 2024 720p",
            "Test Story 2024 1080p.ts",
            "Test.Story.2024.Criterion.Collection.1080p",
            "Test.Story.2024.1080p.WEB.example.com",
        ] {
            assert!(get(good, 4 * GB, 1).is_some(), "{good}");
        }
        for bad in [
            "Test.Story.2.2024.1080p",
            "Another.Test.Story.2024.1080p",
            "Test.Story.2023.1080p",
            "Test.Story.2024.S01E02.1080p",
            "Test.Story.2024.S01.1080p",
            "Test.Story.2024.HDCAM.1080p",
            "Test.Story.2024.TS.1080p",
            "Test.Story.2024.1080p.Trailer",
            "Test.Story.2024.Trilogy.1080p",
            "Test.Story.2024.1080p.mkv.exe",
            "Test.Story.2024.1080p.lnk",
            "Test.Story.2024.1080p.zip",
            "Test.Story.2024.1080p.PASSWORDED",
        ] {
            assert!(get(bad, 4 * GB, 900).is_none(), "{bad}");
        }
    }
    #[test]
    fn punctuation_and_accents() {
        for (wanted, release) in [
            ("Ocean's Story", "Oceans.Story.2024.1080p"),
            ("Amélie & Co", "Amelie.and.Co.2024.1080p"),
            ("Dune: Part Two", "Dune.Part.Two.2024.1080p"),
        ] {
            assert!(
                rank(&film(wanted), release, 4 * GB, 1, 0, 0).is_some(),
                "{release}"
            );
        }
    }
    #[test]
    fn another_id_loses() {
        let name = "Test.Story.2024.1080p";
        assert!(rank(&film("Test Story"), name, 4 * GB, 1, 7, 70).is_some());
        assert!(rank(&film("Test Story"), name, 4 * GB, 1, 8, 0).is_none());
        assert!(rank(&film("Test Story"), name, 4 * GB, 1, 0, 71).is_none());
    }
    #[test]
    fn impossible_sizes() {
        assert!(get("Test.Story.2024.1080p", 40_000_000, 5000).is_none());
        assert!(get("Test.Story.2024.2160p", GB, 5000).is_none());
        assert!(get("Test.Story.2024.720p", 90 * GB, 5000).is_none());
        assert!(get("Test.Story.2024.1080p", 0, 1).is_some());
        assert!(!plausible_size(Quality::Hd1080, None, 40_000_000));
        assert!(plausible_size(Quality::Hd1080, None, 300_000_000));
    }
    #[test]
    fn order_of_preference() {
        let full = |t: &str, gb: u64, s: u64| get(&format!("Test.Story.2024.{t}"), gb * GB, s);
        let order = [
            full("1080p", 6, 100),
            full("1080p", 6, 2),
            full("1080p", 40, 900),
            full("2160p", 16, 900),
            full("720p", 3, 900),
            full("DVDRip", 2, 900),
            full("ITA.1080p", 6, 900),
        ];
        assert!(order.windows(2).all(|p| p[0] > p[1]), "{order:?}");
        assert!(full("ITA.ENG.1080p", 6, 100) == full("1080p", 6, 100));
    }
    #[test]
    fn file_lists() {
        let list = |names: &[&str]| {
            unsafe_files(
                &names
                    .iter()
                    .map(|n| (n.to_string(), GB))
                    .collect::<Vec<_>>(),
            )
        };
        assert!(list(&["a/film.mkv", "a/film.srt", "a/info.nfo"]).is_none());
        for bad in [
            &["film.mkv", "codec.exe"][..],
            &["film.mkv", "Play.LNK"],
            &["film.mkv.scr"],
            &["film.rar", "film.r00"],
            &["film.mkv", "Password.txt"],
            &["readme.txt"],
            &[],
        ] {
            assert!(list(bad).is_some(), "{bad:?}");
        }
    }
    #[test]
    fn hidden_names_still_need_one_real_video() {
        let film = film("Test Story");
        let pick = |rows: &[(&str, u64)]| {
            sole_video(
                &film,
                &rows
                    .iter()
                    .map(|(n, s)| (n.to_string(), *s))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            pick(&[("a/readme.nfo", 9), ("a/8f3kd9.mkv", 5 * GB)]),
            Some(1)
        );
        assert_eq!(
            pick(&[("a/8f3kd9.mkv", 5 * GB), ("a/s.mkv", 30_000_000)]),
            Some(0)
        );
        assert_eq!(pick(&[("a/one.mkv", 5 * GB), ("a/two.mkv", 5 * GB)]), None);
        assert_eq!(pick(&[("a/Other.Film.1999.mkv", 5 * GB)]), None);
        assert_eq!(pick(&[("a/8f3kd9.mkv", 5 * GB), ("a/x.exe", 1)]), None);
        assert_eq!(pick(&[("a/8f3kd9.rar", 5 * GB)]), None);
    }
    #[test]
    fn season_packs() {
        for good in [
            "Our.Show.S02.1080p.BluRay",
            "Our Show 2019 S02 COMPLETE",
            "Our Show Season 2 1080p",
        ] {
            assert!(season_pack("Our Show", 2, good), "{good}");
        }
        for bad in [
            "Our.Show.S02E01.1080p",
            "Our.Show.S02.E01",
            "Our.Show.S03.1080p",
            "Our.Show.S02-S05.1080p",
            "Our.Show.2.S02",
            "Our.Show",
        ] {
            assert!(!season_pack("Our Show", 2, bad), "{bad}");
        }
    }
}
