//! Film blogs. Once a day Request looks at a blog's feed for new lists, reads those posts, and keeps
//! which titles are on them, never the writing. A blog whose robots.txt asks programs to stay away
//! is left alone, and nothing is asked twice.
use crate::{
    debrid::audio::{Reach, open},
    known::now,
};
use axum::http::StatusCode;
use regex::Regex;
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;
use sqlx::SqlitePool;
use std::{collections::HashSet, sync::OnceLock, time::Duration};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
/// Posts read on one visit, and titles looked up for one post.
const POSTS: i64 = 3;
const TITLES: usize = 60;
/// Between two questions to the same blog, unless it asks for longer.
const PAUSE: u64 = 2;
/// A list older than this makes room for newer ones.
const KEPT: i64 = 400 * 86_400;

#[derive(Deserialize)]
pub(crate) struct Blog {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) site: String,
    pub(crate) feed: Option<String>,
    /// Why it can't be read.
    pub(crate) why: Option<String>,
}
pub(crate) fn all() -> &'static [Blog] {
    static ALL: OnceLock<Vec<Blog>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("blogs.json")).expect("valid blogs"))
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        fn $name() -> &'static Regex {
            static P: OnceLock<Regex> = OnceLock::new();
            P.get_or_init(|| Regex::new($text).expect("valid pattern"))
        }
    };
}
const MANY: &str = r"(?:films|movies|shows|series|television|tv|documentaries|westerns|comedies|thrillers|noirs?|musicals|romances|animations|horror)";
fn praise() -> &'static Regex {
    static P: OnceLock<Regex> = OnceLock::new();
    P.get_or_init(|| {
        Regex::new(&format!(
            r"(?i)\b(?:best|greatest|essential|favou?rite|underrated|underseen|overlooked|must[- ]see|great|perfect|top\s+(?:\d+|ten|twenty))\b.{{0,60}}\b{MANY}\b|\b{MANY}\b.{{0,30}}\b(?:to watch|to see|you (?:should|need|must)|worth)\b|\b{MANY}\s+like\b"
        ))
        .expect("valid pattern")
    })
}
pattern!(
    other,
    r"(?i)\b(?:worst|one of|(?:his|her|its|their) best|flops?|disappoint\w*|overrated|unwatchable|pointless|dumb\w*|review(?:ed)?|trailers?|box office|podcast|quiz|deals?|casinos?|bett?ing|slots|vpn|games?|gaming|novels?|books?|comics?|albums?|songs?|soundtracks?|scores?|posters?|articles?|posts?|merch\w*|gifts?|performances?|characters?|monsters?|moments?|scenes?|episodes?|short films|shorts|video essays|actors?|actress\w*|directors? of|predictions?|nominat\w*|nominees?|awards?|oscars?|best picture|this week\w*|ratings|leaderboard|interview)\b"
);
pattern!(screen, r"(?i)\b(?:films?|movies?|cinema)\b");
pattern!(series, r"(?i)\b(?:tv|television|shows?|series)\b");
pattern!(one_year, r"\b(19[2-9]\d|20[0-4]\d)\b");
pattern!(
    span,
    r"\b(?:19|20)\d\d\s*[-–—/]\s*(?:(?:19|20)?\d\d)\b|(?i:decade)"
);
pattern!(
    dated,
    r"\((?:[^()]{0,60}?[ ,/])?((?:19|20)\d\d)(?:[-–—][^()]{0,8})?(?:[ ,/;][^()]{0,60})?\)"
);
pattern!(
    numbered,
    r"(?i)^(?:no\.?\s*|#)?\d{1,3}\s*[.):–—-]\s*(.{2,90})"
);
pattern!(
    after,
    r"(?i)\s[|–—-]\s|\s\(|,?\s+(?:dir\b|directed)|:\s+[a-z]{3,}\s+[a-z]"
);
pattern!(season, r"(?i)[:,]?\s*\(?(?:season|series)\s+\w+\)?$");

/// A headline that promises titles worth watching.
pub(crate) fn promising(title: &str) -> bool {
    praise().is_match(title) && !other().is_match(title)
}
fn about(title: &str) -> (Option<i64>, &'static str) {
    let mut years = one_year()
        .find_iter(title)
        .filter_map(|m| m.as_str().parse::<i64>().ok());
    let year = years
        .next()
        .filter(|_| years.next().is_none() && !span().is_match(title));
    let kind = if series().is_match(title) && !screen().is_match(title) {
        "tv"
    } else {
        "movie"
    };
    (year, kind)
}
fn plain_text(e: ElementRef) -> String {
    e.text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn clean(text: &str) -> String {
    let text = numbered()
        .captures(text)
        .map_or(text, |c| c.get(1).map_or(text, |m| m.as_str()));
    let text = season().replace(text, "");
    text.trim_matches(|c: char| c.is_whitespace() || "“”\"‘’'*:–—-.,".contains(c))
        .to_owned()
}

/// The titles on a page, in order, each with the year beside it. A list about one year rarely repeats
/// it, so there the names in headings, or that open a line, count too. TMDB has the last word.
pub(crate) fn titles(page: &str, headline: &str) -> Vec<(String, i64)> {
    let html = Html::parse_document(page);
    let pick = |s: &str| Selector::parse(s).expect("valid selector");
    let root = html
        .select(&pick("article"))
        .max_by_key(|a| a.text().map(str::len).sum::<usize>())
        .or_else(|| html.select(&pick("main")).next())
        .unwrap_or_else(|| html.root_element());
    let (year, _) = about(headline);
    let (mut out, mut loose, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    let mut add = |out: &mut Vec<(String, i64)>, text: &str, year: i64| {
        let text = clean(text);
        if (2..90).contains(&text.chars().count())
            && !text.starts_with(|c: char| c.is_lowercase())
            && text.split(' ').count() < 14
            && seen.insert((text.to_lowercase(), year))
        {
            out.push((text, year));
        }
    };
    for e in root.select(&pick("h2,h3,h4,h5,strong,b,em,i,li,p")) {
        if e.ancestors().filter_map(ElementRef::wrap).any(|a| {
            matches!(
                a.value().name(),
                "nav" | "header" | "footer" | "aside" | "form" | "script" | "style" | "figure"
            )
        }) {
            continue;
        }
        let text = plain_text(e);
        let name = e.value().name();
        let inline = matches!(name, "strong" | "b" | "em" | "i");
        let line = matches!(name, "p" | "li");
        let beside = e
            .next_sibling()
            .and_then(|n| n.value().as_text().map(|t| t.trim_start().to_owned()))
            .unwrap_or_default();
        let read = |c: regex::Captures| c[1].parse::<i64>().ok();
        if inline
            && let Some(c) = dated().captures(&beside)
            && c.get(0).is_some_and(|m| m.start() == 0)
            && let Some(y) = read(c)
        {
            add(&mut out, &text, y);
            continue;
        }
        if !(line && text.len() > 160)
            && let Some(c) = dated().captures(&text)
            && let Some(at) = c.get(0).map(|m| m.start()).filter(|n| *n > 1)
            && let Some(y) = read(c)
        {
            add(&mut out, &text[..at], y);
            continue;
        }
        if year.is_none() {
            continue;
        }
        let whole = |t: &str| after().find(t).map_or(t, |m| &t[..m.start()]).to_owned();
        if line {
            // A name in bold speaks for its own line.
            let marked = e
                .children()
                .filter_map(ElementRef::wrap)
                .any(|c| matches!(c.value().name(), "strong" | "b" | "em" | "i"));
            if text.len() < 200
                && !marked
                && let Some(c) = numbered().captures(&text)
            {
                loose.push(whole(&c[1]));
            }
        } else {
            let opens = || {
                e.parent().and_then(ElementRef::wrap).is_some_and(|p| {
                    matches!(p.value().name(), "p" | "li")
                        && plain_text(p).starts_with(text.as_str())
                })
            };
            if !inline || matches!(name, "em" | "i") || opens() {
                let text = numbered()
                    .captures(&text)
                    .map_or(text.clone(), |c| c[1].to_owned());
                loose.push(whole(&text));
            }
        }
    }
    if let Some(year) = year.filter(|_| out.len() < 4) {
        for text in loose {
            add(&mut out, &text, year);
        }
    }
    out.truncate(TITLES);
    out
}

#[derive(Debug, PartialEq)]
pub(crate) struct Post {
    title: String,
    url: String,
    body: String,
}
/// The posts in an RSS or Atom feed.
pub(crate) fn posts(feed: &str) -> Option<Vec<Post>> {
    // Some feeds use names for characters that only web pages have.
    let feed = feed.trim_start_matches('\u{feff}').trim_start();
    let feed = [
        ("&nbsp;", " "),
        ("&rsquo;", "’"),
        ("&ldquo;", "“"),
        ("&rdquo;", "”"),
        ("&ndash;", "–"),
        ("&mdash;", "—"),
        ("&hellip;", "…"),
    ]
    .iter()
    .fold(feed.to_owned(), |f, (a, b)| f.replace(a, b));
    let mut feed = feed;
    // A few have something pasted after the end, or use a prefix they never explain.
    if let Some(end) = ["</rss>", "</feed>", "</rdf:RDF>"]
        .iter()
        .find_map(|t| feed.rfind(t).map(|n| n + t.len()))
    {
        feed.truncate(end);
    }
    let options = || roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: 400_000,
    };
    for _ in 0..4 {
        let Err(roxmltree::Error::UnknownNamespace(prefix, _)) =
            roxmltree::Document::parse_with_options(&feed, options())
        else {
            break;
        };
        let at = ["<rss", "<feed"]
            .iter()
            .find_map(|t| feed.find(t).map(|n| n + t.len()))?;
        feed.insert_str(at, &format!(" xmlns:{prefix}=\"urn:{prefix}\""));
    }
    let doc = roxmltree::Document::parse_with_options(&feed, options()).ok()?;
    let text = |n: &roxmltree::Node, names: &[&str]| {
        names.iter().find_map(|name| {
            n.children()
                .find(|c| c.tag_name().name() == *name)
                .map(|c| {
                    c.descendants()
                        .filter(|d| d.is_text())
                        .filter_map(|d| d.text())
                        .collect::<String>()
                })
                .filter(|t| !t.trim().is_empty())
        })
    };
    Some(
        doc.descendants()
            .filter(|n| matches!(n.tag_name().name(), "item" | "entry"))
            .filter_map(|n| {
                let title = Html::parse_fragment(&text(&n, &["title"])?);
                let url = text(&n, &["link"]).or_else(|| {
                    n.children()
                        .filter(|c| c.tag_name().name() == "link")
                        .find(|c| matches!(c.attribute("rel"), None | Some("alternate")))
                        .and_then(|c| c.attribute("href").map(str::to_owned))
                })?;
                Some(Post {
                    title: plain_text(title.root_element()).chars().take(300).collect(),
                    url: url.trim().replacen("http://", "https://", 1),
                    body: text(&n, &["encoded", "content"]).unwrap_or_default(),
                })
            })
            .collect(),
    )
}

/// What a site's robots.txt says to everyone, or to Request by name.
#[derive(Default)]
pub(crate) struct Rules {
    lines: Vec<(bool, String)>,
    wait: u64,
}
impl Rules {
    pub(crate) fn read(text: &str) -> Self {
        let (mut mine, mut everyone) = (None, Rules::default());
        let (mut to_me, mut to_all, mut naming) = (false, false, false);
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("");
            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            let (field, value) = (field.trim().to_lowercase(), value.trim());
            if field == "user-agent" {
                if !naming {
                    (to_me, to_all) = (false, false);
                }
                naming = true;
                let who = value.to_lowercase();
                to_all |= who == "*";
                to_me |= who == "request";
                if to_me {
                    mine.get_or_insert_with(Rules::default);
                }
                continue;
            }
            naming = false;
            for rules in [
                mine.as_mut().filter(|_| to_me),
                to_all.then_some(&mut everyone),
            ]
            .into_iter()
            .flatten()
            {
                match field.as_str() {
                    "allow" | "disallow" if !value.is_empty() => {
                        rules.lines.push((field == "allow", value.to_owned()))
                    }
                    "crawl-delay" => rules.wait = value.parse::<f64>().unwrap_or(0.0) as u64,
                    _ => {}
                }
            }
        }
        mine.unwrap_or(everyone)
    }
    /// The longest rule that fits decides.
    pub(crate) fn allows(&self, url: &Url) -> bool {
        let path = match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_owned(),
        };
        let fits = |rule: &str| {
            let (rule, end) = match rule.strip_suffix('$') {
                Some(r) => (r, true),
                None => (rule, false),
            };
            let mut parts = rule.split('*');
            let Some(mut rest) = path.strip_prefix(parts.next().unwrap_or("")) else {
                return false;
            };
            let mut open = false;
            for part in parts {
                let Some(at) = rest.find(part) else {
                    return false;
                };
                rest = &rest[at + part.len()..];
                open = part.is_empty();
            }
            !end || rest.is_empty() || open
        };
        self.lines
            .iter()
            .filter(|(_, rule)| fits(rule))
            .max_by_key(|(allow, rule)| (rule.len(), *allow))
            .is_none_or(|(allow, _)| *allow)
    }
}

async fn text(url: &Url, limit: usize) -> Result<Option<String>, StatusCode> {
    let url = place(url)?;
    let work = async {
        let mut answer = open(url.clone(), None, Reach::Blogs).await?;
        match answer.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND | StatusCode::GONE => return Ok(None),
            StatusCode::TOO_MANY_REQUESTS => return Err(StatusCode::TOO_MANY_REQUESTS),
            s if s.is_client_error() => return Err(StatusCode::FORBIDDEN),
            _ => return Err(BAD),
        }
        let mut data = Vec::new();
        while let Some(part) = answer.chunk().await.map_err(|_| BAD)? {
            if data.len() + part.len() > limit {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            data.extend_from_slice(&part);
        }
        Ok(Some(String::from_utf8_lossy(&data).into_owned()))
    };
    tokio::time::timeout(Duration::from_secs(40), work)
        .await
        .map_err(|_| BAD)?
}
async fn rules(url: &Url) -> Result<Rules, StatusCode> {
    let at = url.join("/robots.txt").map_err(|_| BAD)?;
    match text(&at, 500_000).await {
        Ok(Some(t)) if !t.trim_start().starts_with('<') => Ok(Rules::read(&t)),
        // A site without rules has none. One that doesn't answer may well have some.
        Ok(_) | Err(StatusCode::FORBIDDEN) => Ok(Rules::default()),
        Err(e) => Err(e),
    }
}
/// A stand-in for every blog, for tests on this computer.
fn place(real: &Url) -> Result<Url, StatusCode> {
    let base = crate::cinema::provider("REQUEST_BLOGS_URL", "https://blogs.invalid/")?;
    if base.scheme() != "http" {
        return Ok(real.clone());
    }
    base.join(&format!(
        "{}{}",
        real.host_str().unwrap_or("blog"),
        real.path()
    ))
    .map_err(|_| BAD)
}
pub(crate) fn fixture(url: &Url) -> bool {
    crate::cinema::provider("REQUEST_BLOGS_URL", "https://blogs.invalid/").is_ok_and(|b| {
        b.scheme() == "http" && url.scheme() == "http" && b.host_str() == url.host_str()
    })
}

/// Looks for new lists on one blog and reads a few. Says what its newest list is called.
pub(crate) async fn visit(db: &SqlitePool, blog: &Blog) -> Result<Option<String>, StatusCode> {
    let err = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let feed = Url::parse(blog.feed.as_deref().ok_or(StatusCode::NOT_FOUND)?).map_err(|_| BAD)?;
    let mut law = rules(&feed).await?;
    let mut host = feed.host_str().map(str::to_owned);
    if !law.allows(&feed) {
        return Err(StatusCode::FORBIDDEN);
    }
    let wait = |law: &Rules| {
        let quick = if place(&feed).is_ok_and(|p| fixture(&p)) {
            0
        } else {
            PAUSE
        };
        tokio::time::sleep(Duration::from_secs(law.wait.clamp(quick, 20)))
    };
    wait(&law).await;
    let found = text(&feed, 12_000_000)
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    let found = tokio::task::spawn_blocking(move || posts(&found))
        .await
        .map_err(|_| BAD)?
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    for post in found.iter().filter(|p| promising(&p.title)) {
        sqlx::query("INSERT INTO blog_posts(url,blog,title,year,found) VALUES(?,?,?,?,?) ON CONFLICT(url) DO NOTHING")
            .bind(&post.url).bind(&blog.id).bind(&post.title).bind(about(&post.title).0).bind(now())
            .execute(db).await.map_err(err)?;
    }
    let new: Vec<(String, String)> = sqlx::query_as(
        "SELECT url,title FROM blog_posts WHERE blog=? AND done=0 ORDER BY found DESC,rowid LIMIT ?",
    )
    .bind(&blog.id)
    .bind(POSTS)
    .fetch_all(db)
    .await
    .map_err(err)?;
    for (url, title) in new {
        let body = found
            .iter()
            .find(|p| p.url == url)
            .map(|p| p.body.clone())
            .unwrap_or_default();
        let look = |page: String| {
            let title = title.clone();
            tokio::task::spawn_blocking(move || titles(&page, &title))
        };
        // Many feeds carry the whole post. Then its page is left alone.
        let mut names = look(body).await.unwrap_or_default();
        if names.len() < 5 {
            let Ok(page) = Url::parse(&url) else {
                continue;
            };
            if page.host_str().map(str::to_owned) != host {
                law = rules(&page).await?;
                host = page.host_str().map(str::to_owned);
            }
            wait(&law).await;
            match law.allows(&page) {
                false => {}
                true => match text(&page, 6_000_000).await {
                    Ok(Some(page)) => {
                        let more = look(page).await.unwrap_or_default();
                        if more.len() > names.len() {
                            names = more;
                        }
                    }
                    Ok(None) | Err(StatusCode::FORBIDDEN) => {}
                    Err(e) => {
                        // Trouble that lasts is not worth a fourth try.
                        sqlx::query(
                            "UPDATE blog_posts SET tries=tries+1,done=tries>=2 WHERE url=?",
                        )
                        .bind(&url)
                        .execute(db)
                        .await
                        .map_err(err)?;
                        if e == StatusCode::TOO_MANY_REQUESTS {
                            return Err(e);
                        }
                        continue;
                    }
                },
            }
        }
        let kind = about(&title).1;
        let mut ids = Vec::new();
        for (name, year) in names {
            if let Some(id) = crate::foryou::exact(db, kind, &name, year).await?
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        // One or two titles are a mention, not a list.
        if ids.len() > 2 {
            for id in &ids {
                crate::foryou::fill(db, kind, *id).await?;
            }
            for (place, id) in ids.iter().enumerate() {
                sqlx::query("INSERT OR REPLACE INTO blog_picks VALUES(?,?,?,?)")
                    .bind(&url)
                    .bind(place as i64)
                    .bind(kind)
                    .bind(id)
                    .execute(db)
                    .await
                    .map_err(err)?;
            }
        }
        sqlx::query("UPDATE blog_posts SET done=1 WHERE url=?")
            .bind(&url)
            .execute(db)
            .await
            .map_err(err)?;
    }
    sqlx::query("DELETE FROM blog_posts WHERE blog=? AND found<?")
        .bind(&blog.id)
        .bind(now() - KEPT)
        .execute(db)
        .await
        .map_err(err)?;
    sqlx::query_scalar("SELECT title FROM blog_posts b WHERE blog=? AND EXISTS (SELECT 1 FROM blog_picks p WHERE p.url=b.url) ORDER BY found DESC,rowid LIMIT 1")
        .bind(&blog.id).fetch_optional(db).await.map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headlines() {
        for good in [
            "The 30 Best Zombie Movies of All Time",
            "Best Films of 2026",
            "7 Great Volcano Movies That Bring the Heat",
            "The Best TV Shows Of 2026",
            "10 Films Like Heat",
            "24 films to watch on TV this Christmas",
        ] {
            assert!(promising(good), "{good}");
        }
        for no in [
            "Best VPN-Friendly Casinos 2027",
            "Look Back Review: Hirokazu Koreeda Delivers One of His Best Films",
            "The Best New Movies on Streaming This Weekend",
            "The 10 Best Horror Novels of 2026",
            "Dune: Part Three",
            "The Worst Movies of 2026",
        ] {
            assert!(!promising(no), "{no}");
        }
        assert_eq!(about("Best Films of 2026"), (Some(2026), "movie"));
        assert_eq!(about("The Best TV Shows of 2026").1, "tv");
        assert_eq!(about("The Best Movies of 2010-2019").0, None);
    }
    #[test]
    fn titles_by_year_or_place() {
        let page = "<nav><h3>Menu (1999)</h3></nav><article><h2>10. The Third Man (1949)</h2><p><em>Heat</em> (Michael Mann, 1995) is long.</p>
          <p>A long paragraph.</p><li>“Alien” (1979)</li></article>";
        assert_eq!(
            titles(page, "Great films"),
            [
                ("The Third Man".into(), 1949),
                ("Heat".into(), 1995),
                ("Alien".into(), 1979)
            ]
        );
        let page = "<article><p><strong>2. Paper Lions</strong> A joy.</p><h3>1. Salt Year – Ana Ruiz</h3><p>Then <strong>nothing</strong> else.</p></article>";
        assert_eq!(
            titles(page, "Best films of 2026"),
            [("Paper Lions".into(), 2026), ("Salt Year".into(), 2026)]
        );
        assert!(titles(page, "Best films ever").is_empty());
    }
    #[test]
    fn feeds_of_both_kinds() {
        let rss = "<rss xmlns:content='c'><channel><title>x</title><item><title>Best &amp;amp; Brightest</title><link> http://a.example/1 </link><content:encoded><![CDATA[<p>Hi&nbsp;</p>]]></content:encoded></item></channel></rss>";
        let got = posts(rss).unwrap();
        assert_eq!(
            (got[0].title.as_str(), got[0].url.as_str()),
            ("Best & Brightest", "https://a.example/1")
        );
        assert!(got[0].body.contains("<p>"));
        let atom = "<feed xmlns='http://www.w3.org/2005/Atom'><entry><title>One</title><link rel='edit' href='https://a.example/e'/><link rel='alternate' href='https://a.example/2'/></entry></feed>";
        assert_eq!(posts(atom).unwrap()[0].url, "https://a.example/2");
        assert!(posts("<html><p>no").is_none());
        let sloppy = "<rss><channel><item><title>A</title><link>https://a.example/3</link><media:x>1</media:x></item></channel></rss><script>let a=1&&2</script>";
        assert_eq!(posts(sloppy).unwrap()[0].url, "https://a.example/3");
    }
    #[test]
    fn robots() {
        let at = |p: &str| Url::parse(&format!("https://a.example{p}")).unwrap();
        let r = Rules::read(
            "User-agent: Other\nDisallow: /\n\nUser-agent: *\nCrawl-delay: 5\nDisallow: /private\nAllow: /private/open\nDisallow: /*.pdf$\nDisallow:",
        );
        assert!(
            r.allows(&at("/feed/"))
                && !r.allows(&at("/private/x"))
                && r.allows(&at("/private/open/1"))
        );
        assert!(!r.allows(&at("/a.pdf")) && r.allows(&at("/a.pdf?x")));
        assert_eq!(r.wait, 5);
        let r = Rules::read("User-agent: *\nAllow: /\nUser-agent: Request\nDisallow: /");
        assert!(!r.allows(&at("/feed/")));
        assert!(Rules::read("").allows(&at("/")));
    }
    #[test]
    fn every_blog_can_be_read_or_says_why() {
        let mut ids = HashSet::new();
        for b in all() {
            assert!(
                ids.insert(&b.id) && b.feed.is_some() != b.why.is_some(),
                "{}",
                b.id
            );
            assert!(b.feed.as_deref().is_none_or(|f| f.starts_with("https://")));
        }
    }
}
