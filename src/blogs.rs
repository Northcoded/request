//! Film blogs. Once a day Request looks at a blog's feed for new lists, reads those posts, and keeps
//! which titles are on them, never the writing. A blog whose robots.txt asks programs to stay away
//! is left alone, and nothing is asked twice.
//!
//! A few sites keep years of lists. When nothing else is due, Request digs through those, one page
//! every few seconds, until it has them all.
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
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
/// Posts read on one visit, and titles looked up for one post.
const POSTS: i64 = 3;
const TITLES: usize = 60;
pub(crate) const LONG: usize = 500;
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
    pub(crate) group: Option<String>,
    pub(crate) dig: Option<Dig>,
}
/// How to find a site's older lists. `{year}` stands for every year since the first.
#[derive(Deserialize)]
pub(crate) struct Dig {
    index: Vec<Seed>,
    link: String,
    next: String,
    since: Option<i64>,
    /// Every list there is someone else's.
    #[serde(default)]
    many: bool,
    /// Everything it links to is a list, whatever it is called.
    #[serde(default)]
    trust: bool,
    /// Links outside headings count too.
    #[serde(default)]
    loose: bool,
}
#[derive(Deserialize)]
struct Seed {
    url: String,
    kind: Option<String>,
}
impl Blog {
    pub(crate) fn many(&self) -> bool {
        self.dig.as_ref().is_some_and(|d| d.many)
    }
    pub(crate) fn open(&self) -> bool {
        self.feed.is_some() || self.dig.is_some()
    }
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
pattern!(count, r"^#?\d{1,3}\s*[.):]?$");
pattern!(gallery, r#""title":"([^"]{2,120}?)\s*\(((?:19|20)\d\d)\)""#);
pattern!(
    by,
    r"^(?:[^:]{0,20} pick: )?(.{2,90}?) by ([A-Z][^,.(]{2,60}?)(?: and [A-Z][^,.(]*)?(?:,.*)?$"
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
pub(crate) fn titles(page: &str, year: Option<i64>, most: usize) -> Vec<(String, i64)> {
    let html = Html::parse_document(page);
    let pick = |s: &str| Selector::parse(s).expect("valid selector");
    let root = html
        .select(&pick("article"))
        .max_by_key(|a| a.text().map(str::len).sum::<usize>())
        .or_else(|| html.select(&pick("main")).next())
        .unwrap_or_else(|| html.root_element());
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
    // Tables and plain lines: the name, then the year in a piece of its own.
    if out.len() < 4 {
        let mut before = String::new();
        for piece in root.text() {
            let piece = piece.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(c) = dated().captures(&piece)
                && c.get(0).is_some_and(|m| m.start() == 0)
                && let Ok(y) = c[1].parse::<i64>()
            {
                add(&mut out, &before, y);
                before.clear();
            } else if piece.chars().any(char::is_alphanumeric) && !count().is_match(&piece) {
                before = piece;
            }
        }
    }
    // A gallery that shows its pages one by one has all of them in its script.
    let shown: Vec<_> = gallery()
        .captures_iter(page)
        .filter_map(|c| {
            let name = Html::parse_fragment(&c[1].replace("\\u2019", "’").replace("\\/", "/"));
            Some((plain_text(name.root_element()), c[2].parse::<i64>().ok()?))
        })
        .collect();
    if shown.len() > out.len() {
        for (name, y) in shown {
            add(&mut out, &name, y);
        }
    }
    if let Some(year) = year.filter(|_| out.len() < 4) {
        for text in loose {
            add(&mut out, &text, year);
        }
    }
    out.truncate(most);
    out
}

/// A page that marks each entry and who made it. Those need no guessing.
fn entries(page: &str) -> Vec<(String, String)> {
    let html = Html::parse_document(page);
    let pick = |s: &str| Selector::parse(s).expect("valid selector");
    let (title, by) = (pick(".entry-title"), pick(".book-author"));
    html.select(&pick("li .entry-work"))
        .filter_map(|e| {
            let who = e.select(&by).next().map(plain_text).unwrap_or_default();
            Some((plain_text(e.select(&title).next()?), who))
        })
        .take(200)
        .collect()
}
/// "Title by Author" on lines of their own, for pages about books.
fn written(page: &str) -> Vec<(String, String)> {
    let html = Html::parse_document(page);
    let pick = Selector::parse("p,li,h2,h3,h4").expect("valid selector");
    let mut seen = HashSet::new();
    html.select(&pick)
        .filter_map(|e| {
            let text = plain_text(e);
            let c = by().captures(&text).filter(|_| text.len() < 160)?;
            Some((clean(&c[1]), c[2].trim().to_owned()))
        })
        .filter(|b| seen.insert(b.0.to_lowercase()))
        .take(200)
        .collect()
}
/// The books on a page that is a list by itself, each with who wrote it.
pub(crate) async fn books(url: &str) -> Result<Vec<(String, String)>, StatusCode> {
    let at = Url::parse(url).map_err(|_| BAD)?;
    let found = page(&at, 6_000_000).await?.ok_or(StatusCode::NOT_FOUND)?;
    tokio::task::spawn_blocking(move || written(&found))
        .await
        .map_err(|_| BAD)
}
/// Links on a page of links, with what each is called.
fn links(page: &str, at: &Url, loose: bool) -> Vec<(Url, String)> {
    let html = Html::parse_document(page);
    let heading = |n: &str| matches!(n, "h1" | "h2" | "h3" | "h4");
    let pick = |s: &str| Selector::parse(s).expect("valid selector");
    html.select(&pick("a[href]"))
        .filter_map(|a| {
            let mut url = at.join(a.value().attr("href")?).ok()?;
            url.set_fragment(None);
            let near = loose
                || a.ancestors()
                    .filter_map(ElementRef::wrap)
                    .any(|e| heading(e.value().name()))
                || a.descendants()
                    .filter_map(ElementRef::wrap)
                    .any(|e| heading(e.value().name()));
            Some((url, if near { plain_text(a) } else { String::new() }))
        })
        .collect()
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
type Known = std::collections::HashMap<String, (i64, Arc<Rules>)>;
async fn rules(url: &Url) -> Result<Arc<Rules>, StatusCode> {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let host = url.host_str().unwrap_or_default().to_owned();
    if let Some((at, rules)) = KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|k| k.get(&host))
        && *at > now() - 43_200
    {
        return Ok(rules.clone());
    }
    let at = url.join("/robots.txt").map_err(|_| BAD)?;
    let rules = Arc::new(match text(&at, 500_000).await {
        Ok(Some(t)) if !t.trim_start().starts_with('<') => Rules::read(&t),
        // A site without rules has none. One that doesn't answer may well have some.
        Ok(_) | Err(StatusCode::FORBIDDEN) => Rules::default(),
        Err(e) => return Err(e),
    });
    KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .insert(host, (now(), rules.clone()));
    Ok(rules)
}
/// One page, when its site allows it, after the pause it asks for.
async fn page(url: &Url, limit: usize) -> Result<Option<String>, StatusCode> {
    let law = rules(url).await?;
    if !law.allows(url) {
        return Err(StatusCode::FORBIDDEN);
    }
    let quick = if place(url).is_ok_and(|p| fixture(&p)) {
        0
    } else {
        PAUSE
    };
    tokio::time::sleep(Duration::from_secs(law.wait.clamp(quick, 20))).await;
    text(url, limit).await
}
/// The titles on one page that is a list by itself.
pub(crate) async fn list(url: &str, name: &str) -> Result<Vec<(String, i64)>, StatusCode> {
    let at = Url::parse(url).map_err(|_| BAD)?;
    let found = page(&at, 6_000_000).await?.ok_or(StatusCode::NOT_FOUND)?;
    let year = about(name).0;
    tokio::task::spawn_blocking(move || titles(&found, year, LONG))
        .await
        .map_err(|_| BAD)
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
/// Tests don't have to wait for blogs that aren't there.
pub(crate) fn hurry() -> bool {
    crate::cinema::provider("REQUEST_BLOGS_URL", "https://blogs.invalid/")
        .is_ok_and(|b| b.scheme() == "http")
}
pub(crate) fn fixture(url: &Url) -> bool {
    crate::cinema::provider("REQUEST_BLOGS_URL", "https://blogs.invalid/").is_ok_and(|b| {
        b.scheme() == "http" && url.scheme() == "http" && b.host_str() == url.host_str()
    })
}

fn lost(_: sqlx::Error) -> StatusCode {
    StatusCode::INTERNAL_SERVER_ERROR
}
struct Open {
    url: String,
    title: String,
    kind: Option<String>,
    year: Option<i64>,
}
async fn next_posts(db: &SqlitePool, blog: &str, most: i64) -> Result<Vec<Open>, StatusCode> {
    let rows: Vec<(String, String, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT url,title,kind,year FROM blog_posts WHERE blog=? AND done=0 ORDER BY tries,year DESC,found DESC,rowid LIMIT ?",
    )
    .bind(blog).bind(most).fetch_all(db).await.map_err(lost)?;
    Ok(rows
        .into_iter()
        .map(|(url, title, kind, year)| Open {
            url,
            title,
            kind,
            year,
        })
        .collect())
}
/// Reads one list and keeps which titles are on it. A feed that carried the whole post spares its page.
async fn read(db: &SqlitePool, post: &Open, body: String, most: usize) -> Result<(), StatusCode> {
    let (said, guess) = about(&post.title);
    let year = post.year.or(said);
    let kind = post.kind.as_deref().unwrap_or(guess).to_owned();
    let look = move |page: String| {
        tokio::task::spawn_blocking(move || {
            let marked = entries(&page);
            let loose = if marked.is_empty() {
                titles(&page, year, most)
            } else {
                Vec::new()
            };
            (marked, loose)
        })
    };
    let (mut marked, mut names) = look(body).await.unwrap_or_default();
    if marked.is_empty() && names.len() < 5 {
        let Ok(at) = Url::parse(&post.url) else {
            return done(db, &post.url).await;
        };
        // A long list may be spread over a few pages.
        let (mut next, mut more) = (Some(at.clone()), 2);
        while let Some(url) = next.take() {
            match page(&url, 6_000_000).await {
                Ok(Some(text)) => {
                    let follow = at.join(&format!("{more}/")).ok().filter(|u| {
                        more < 7 && at.path().ends_with('/') && text.contains(u.as_str())
                    });
                    let (m, n) = look(text).await.unwrap_or_default();
                    marked.extend(m);
                    names.extend(n);
                    next = follow;
                    more += 1;
                }
                Ok(None) | Err(StatusCode::FORBIDDEN) => {}
                Err(_) if more > 2 => {}
                Err(e) => {
                    // Trouble that lasts is not worth a fourth try.
                    sqlx::query("UPDATE blog_posts SET done=tries>=2,tries=tries+1 WHERE url=?")
                        .bind(&post.url)
                        .execute(db)
                        .await
                        .map_err(lost)?;
                    return Err(e);
                }
            }
        }
    }
    let mut ids = Vec::new();
    if kind == "book" {
        for (name, by) in &marked {
            if let Some(id) = crate::foryou::book(db, name, by).await? {
                ids.push(id);
            }
        }
    } else {
        let marked = marked
            .iter()
            .filter_map(|(n, _)| Some((season().replace(n, "").into_owned(), year?)));
        for (name, year) in marked.chain(names) {
            if let Some(id) = crate::foryou::exact(db, &kind, &name, year).await? {
                ids.push(id);
            }
        }
    }
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(*id));
    // One or two titles are a mention, not a list.
    if ids.len() > 2 {
        for id in ids.iter().filter(|_| kind != "book") {
            crate::foryou::fill(db, &kind, *id).await?;
        }
        sqlx::query("INSERT OR REPLACE INTO blog_picks SELECT ?,key,?,value FROM json_each(?)")
            .bind(&post.url)
            .bind(&kind)
            .bind(serde_json::json!(ids).to_string())
            .execute(db)
            .await
            .map_err(lost)?;
    }
    done(db, &post.url).await
}
async fn done(db: &SqlitePool, url: &str) -> Result<(), StatusCode> {
    sqlx::query("UPDATE blog_posts SET done=1 WHERE url=?")
        .bind(url)
        .execute(db)
        .await
        .map(|_| ())
        .map_err(lost)
}

/// Looks for new lists on one blog and reads a few. Says what its newest list is called.
pub(crate) async fn visit(db: &SqlitePool, blog: &Blog) -> Result<Option<String>, StatusCode> {
    let feed = Url::parse(blog.feed.as_deref().ok_or(StatusCode::NOT_FOUND)?).map_err(|_| BAD)?;
    let found = page(&feed, 12_000_000)
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    let found = tokio::task::spawn_blocking(move || posts(&found))
        .await
        .map_err(|_| BAD)?
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    for post in found.iter().filter(|p| promising(&p.title)) {
        sqlx::query("INSERT INTO blog_posts(url,blog,title,year,found,voice) VALUES(?1,?2,?3,?4,?5,?2) ON CONFLICT(url) DO NOTHING")
            .bind(&post.url).bind(&blog.id).bind(&post.title).bind(about(&post.title).0).bind(now())
            .execute(db).await.map_err(lost)?;
    }
    for post in next_posts(db, &blog.id, POSTS).await? {
        let body = found.iter().find(|p| p.url == post.url);
        let body = body.map(|p| p.body.clone()).unwrap_or_default();
        if let Err(StatusCode::TOO_MANY_REQUESTS) = read(db, &post, body, TITLES).await {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
    }
    if blog.dig.is_none() {
        sqlx::query("DELETE FROM blog_posts WHERE blog=? AND found<?")
            .bind(&blog.id)
            .bind(now() - KEPT)
            .execute(db)
            .await
            .map_err(lost)?;
    }
    sqlx::query_scalar("SELECT title FROM blog_posts b WHERE blog=? AND EXISTS (SELECT 1 FROM blog_picks p WHERE p.url=b.url) ORDER BY found DESC,rowid LIMIT 1")
        .bind(&blog.id).fetch_optional(db).await.map_err(lost)
}

fn this_year() -> i64 {
    crate::titles::today()
        .get(..4)
        .and_then(|y| y.parse().ok())
        .unwrap_or(2026)
}
/// Turns one page of an archive. False when there is nothing left to do for now.
pub(crate) async fn dig(db: &SqlitePool, blog: &Blog) -> Result<bool, StatusCode> {
    let Some(way) = &blog.dig else {
        return Ok(false);
    };
    let last = this_year();
    for year in (way.since.unwrap_or(last)..=last).rev() {
        for seed in &way.index {
            sqlx::query("INSERT INTO blog_indexes(url,blog,kind,year) VALUES(?,?,?,?) ON CONFLICT(url) DO NOTHING")
                .bind(seed.url.replace("{year}", &year.to_string())).bind(&blog.id).bind(&seed.kind)
                .bind(way.since.map(|_| year)).execute(db).await.map_err(lost)?;
        }
    }
    // New lists turn up on the pages for this year and the last, so those are read again each week.
    let index: Option<(String, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT url,kind,year FROM blog_indexes WHERE blog=? AND (read IS NULL OR read<? AND coalesce(year,9999)>=?) ORDER BY read IS NOT NULL,year DESC,rowid LIMIT 1",
    )
    .bind(&blog.id).bind(now() - 7 * 86_400).bind(last - 1).fetch_optional(db).await.map_err(lost)?;
    // A few lists for every page of links, so there is something to show from the start.
    static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let turn = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let post = next_posts(db, &blog.id, 1).await?.into_iter().next();
    let Some((url, kind, year)) = index.filter(|_| post.is_none() || turn.is_multiple_of(4)) else {
        return match post {
            Some(post) => read(db, &post, String::new(), LONG).await.map(|_| true),
            None => Ok(false),
        };
    };
    let at = Url::parse(&url).map_err(|_| BAD)?;
    let text = page(&at, 6_000_000).await;
    if let Err(e) = text
        && e != StatusCode::FORBIDDEN
    {
        return Err(e);
    }
    let whole = |p: &str| {
        let y = year.map(|y| y.to_string()).unwrap_or_default();
        Regex::new(&p.replace("{year}", &y)).map_err(|_| BAD)
    };
    let (link, next, loose) = (whole(&way.link)?, whole(&way.next)?, way.loose);
    if let Ok(Some(text)) = text {
        let found = tokio::task::spawn_blocking(move || links(&text, &at, loose))
            .await
            .map_err(|_| BAD)?;
        for (to, name) in found {
            if next.is_match(to.as_str()) {
                sqlx::query("INSERT INTO blog_indexes(url,blog,kind,year) VALUES(?,?,?,?) ON CONFLICT(url) DO NOTHING")
                    .bind(to.as_str()).bind(&blog.id).bind(&kind).bind(year).execute(db).await.map_err(lost)?;
            } else if link.is_match(to.as_str())
                && !name.is_empty()
                && (way.trust || promising(&name))
            {
                sqlx::query("INSERT INTO blog_posts(url,blog,title,year,found,kind,voice) VALUES(?,?,?,?,?,?,?) ON CONFLICT(url) DO NOTHING")
                    .bind(to.as_str()).bind(&blog.id).bind(name.chars().take(300).collect::<String>()).bind(year.or(about(&name).0)).bind(now())
                    .bind(&kind).bind(if way.many { to.as_str() } else { &blog.id }).execute(db).await.map_err(lost)?;
            }
        }
    }
    sqlx::query("UPDATE blog_indexes SET read=? WHERE url=?")
        .bind(now())
        .bind(&url)
        .execute(db)
        .await
        .map_err(lost)?;
    Ok(true)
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
            titles(page, None, 60),
            [
                ("The Third Man".into(), 1949),
                ("Heat".into(), 1995),
                ("Alien".into(), 1979)
            ]
        );
        let page = "<article><p><strong>2. Paper Lions</strong> A joy.</p><h3>1. Salt Year – Ana Ruiz</h3><p>Then <strong>nothing</strong> else.</p></article>";
        assert_eq!(
            titles(page, Some(2026), 60),
            [("Paper Lions".into(), 2026), ("Salt Year".into(), 2026)]
        );
        assert!(titles(page, None, 60).is_empty());
    }
    #[test]
    fn tables_galleries_and_marked_lists() {
        let page = "<div><span>1.</span> Pulp Fiction<br><span> (1994, Quentin Tarantino)</span><hr><span>2.</span> Heat<br><span> (1995, Michael Mann)</span></div>";
        assert_eq!(
            titles(page, None, 60),
            [("Pulp Fiction".into(), 1994), ("Heat".into(), 1995)]
        );
        let page =
            "<table><td><a class=t href=x>L.A. Confidential</a> <span>(1997)</span></td></table>";
        assert_eq!(titles(page, None, 60), [("L.A. Confidential".into(), 1997)]);
        let page = r#"<script>var g={"gallery":[{"title":"&#8216;Margaret&#8217; (2011)"},{"title":"Winter&#8217;s Bone (2010)"}]}</script>"#;
        assert_eq!(
            titles(page, None, 60),
            [("Margaret".into(), 2011), ("Winter’s Bone".into(), 2010)]
        );
        let page = "<ol><li><a class='entry-work'><span class='entry-title'>Room</span><div class='book-author'>Lenny Abrahamson</div></a></li></ol>";
        assert_eq!(entries(page), [("Room".into(), "Lenny Abrahamson".into())]);
    }
    #[test]
    fn books_with_their_authors() {
        let page = "<p>Our top pick: End Times by Naomi Klein and Astra Taylor</p><p>End Times by Naomi Klein and Astra Taylor</p><p>My Person is a novel by Téa Mutonji. (House)</p><li>The Garage by Melanie Florence, illustrated by Nadia Alam</li>";
        assert_eq!(
            written(page),
            [
                ("End Times".into(), "Naomi Klein".into()),
                ("The Garage".into(), "Melanie Florence".into())
            ]
        );
    }
    #[test]
    fn links_in_headings() {
        let at = Url::parse("https://a.example/b/").unwrap();
        let page =
            "<h2><a href='/1'>One</a></h2><a href='2#x'><h2>Two</h2></a><a href='/3'>Three</a>";
        let got: Vec<_> = links(page, &at, false)
            .into_iter()
            .map(|(u, n)| (u.to_string(), n))
            .collect();
        assert_eq!(
            got,
            [
                ("https://a.example/1".into(), "One".into()),
                ("https://a.example/b/2".into(), "Two".into()),
                ("https://a.example/3".into(), String::new())
            ]
        );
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
            assert!(ids.insert(&b.id) && b.open() != b.why.is_some(), "{}", b.id);
            assert!(b.feed.as_deref().is_none_or(|f| f.starts_with("https://")));
            if let Some(d) = &b.dig {
                assert!(
                    [&d.link, &d.next]
                        .iter()
                        .all(|p| Regex::new(&p.replace("{year}", "2020")).is_ok())
                );
            }
        }
    }
}
