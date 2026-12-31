//! Free recordings from LibriVox, copied straight from archive.org. LibriVox says which files make
//! up a recording and in what order, archive.org how large they are and what they must add up to.
use super::*;
use crate::{
    cinema::provider,
    debrid::audio::{self, Reach},
};
use cloud::{Origin, Part};
use reqwest::Url;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) const NAME: &str = "LibriVox";
pub(super) const DOWN: &str = "archive.org isn’t responding";
pub(super) const QUIET: &str = "LibriVox isn’t responding";
pub(super) const GAPS: &str = "LibriVox has no complete set of files for this recording";
const MOST: i64 = 20_000_000_000;

/// On together with downloads, because it needs no key and no other service.
pub(super) fn configured() -> bool {
    env("ENABLE_LIBRIVOX") != "false"
}
pub(crate) fn enabled() -> bool {
    configured()
        && crate::acquisition::enabled()
        && env("ENABLE_ACQUISITION") == "true"
        && problem().is_none()
}
pub(crate) fn archive() -> Result<Url> {
    provider("REQUEST_ARCHIVE_URL", "https://archive.org/").map_err(|_| DOWN)
}
/// Tests may keep the files on loopback.
pub(crate) fn fixture(url: &Url) -> bool {
    archive().is_ok_and(|a| {
        a.scheme() == "http" && url.scheme() == "http" && url.host_str() == a.host_str()
    })
}

/// A JSON answer, or None when the other side doesn't know what was asked for.
async fn ask(url: Url, quiet: &'static str) -> Result<Option<Value>> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Request/0.1 (https://github.com/Northcoded/request)")
        .build()
        .map_err(|_| quiet)?;
    let mut answer = http.get(url).send().await.map_err(|_| quiet)?;
    if answer.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if answer.status() != StatusCode::OK {
        return Err(quiet);
    }
    crate::titles::json_within(&mut answer, 12_000_000)
        .await
        .map(Some)
        .map_err(|_| quiet)
}
fn books(answer: &Value) -> &[Value] {
    answer["books"].as_array().map(Vec::as_slice).unwrap_or(&[])
}
async fn look(query: &[(&str, &str)]) -> Result<Option<Value>> {
    let mut url = provider("REQUEST_LIBRIVOX_URL", "https://librivox.org/")
        .and_then(|u| {
            u.join("api/feed/audiobooks/")
                .map_err(|_| StatusCode::BAD_GATEWAY)
        })
        .map_err(|_| QUIET)?;
    url.query_pairs_mut()
        .extend_pairs(query)
        .extend_pairs([("format", "json"), ("extended", "1")]);
    ask(url, QUIET).await
}

/// One recording, as LibriVox lists it.
struct Recording {
    author: String,
    /// Its place at archive.org, and the path of each section there, in listening order.
    item: String,
    sections: Vec<String>,
}
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}
/// None unless every section has a file, all of them in one place.
fn recording(book: &Value) -> Option<Recording> {
    let mut rows: Vec<(u64, &str)> = book["sections"]
        .as_array()?
        .iter()
        .map(|s| Some((number(&s["section_number"])?, s["listen_url"].as_str()?)))
        .collect::<Option<_>>()?;
    rows.sort_unstable_by_key(|r| r.0);
    if rows.is_empty()
        || rows.len() > 500
        || number(&book["num_sections"]).is_some_and(|n| n != rows.len() as u64)
        || rows.windows(2).any(|w| w[0].0 == w[1].0)
    {
        return None;
    }
    let mut item = String::new();
    let mut sections = Vec::new();
    for (_, address) in rows {
        let url = Url::parse(address).ok()?;
        if !matches!(url.host_str(), Some("archive.org" | "www.archive.org")) {
            return None;
        }
        let mut parts = url.path_segments()?;
        let (Some("download"), Some(place), Some(file), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        if place.is_empty()
            || place.len() > 120
            || !place.bytes().all(plain)
            || place.starts_with('.')
            || !(item.is_empty() || item == place)
            || !file.to_ascii_lowercase().ends_with(".mp3")
        {
            return None;
        }
        item = place.into();
        sections.push(url.path().to_owned());
    }
    let author = book["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| named(a).trim().to_owned())
        .find(|a| !a.is_empty())
        .unwrap_or_default();
    Some(Recording {
        author,
        item,
        sections,
    })
}
fn named(author: &Value) -> String {
    let part = |key: &str| author[key].as_str().unwrap_or_default().trim().to_owned();
    format!("{} {}", part("first_name"), part("last_name"))
}

/// The same path archive.org uses for a file, so names compare however they are written.
fn path(item: &str, file: &str) -> Option<String> {
    let mut url = Url::parse("https://archive.org/").ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["download", item, file]);
    Some(url.path().to_owned())
}
/// The files to copy. The recording as it was uploaded when all of it is there, else the smaller
/// copies archive.org makes from it.
fn choose(found: &Recording, files: &Value) -> Result<Vec<Part>> {
    let rows = files["result"].as_array().ok_or(GAPS)?;
    let part = |f: &Value| {
        let name = f["name"].as_str().filter(|n| safe(n))?;
        let sha1 = f["sha1"].as_str().filter(|s| hex(s, 40))?;
        let bytes = i64::try_from(number(&f["size"])?).ok()?;
        (name.to_ascii_lowercase().ends_with(".mp3") && (1..=10_000_000_000).contains(&bytes)).then(
            || Part {
                bytes,
                ext: "mp3".into(),
                path: path(&found.item, name).unwrap_or_default(),
                sha1: sha1.to_ascii_lowercase(),
                ..Default::default()
            },
        )
    };
    let known: HashMap<String, (&Value, Part)> = rows
        .iter()
        .filter_map(|f| Some((path(&found.item, f["name"].as_str()?)?, (f, part(f)?))))
        .collect();
    let listed: Vec<_> = found
        .sections
        .iter()
        .map(|s| known.get(s))
        .collect::<Option<_>>()
        .ok_or(GAPS)?;
    let whole: Option<Vec<Part>> = listed
        .iter()
        .map(|(f, _)| {
            let source = path(&found.item, f["original"].as_str()?)?;
            Some(known.get(&source)?.1.clone())
        })
        .collect();
    let distinct = |list: &[Part]| {
        list.iter().map(|p| &p.path).collect::<HashSet<_>>().len() == list.len()
            && list.iter().map(|p| p.bytes).sum::<i64>() <= MOST
    };
    whole
        .filter(|w| distinct(w))
        .or_else(|| {
            let small: Vec<Part> = listed.into_iter().map(|(_, p)| p.clone()).collect();
            distinct(&small).then_some(small)
        })
        .ok_or(GAPS)
}
/// Opens one file at archive.org, which hands over to one of its own storage servers.
pub(super) async fn read(part: &Part, offset: u64) -> Result<reqwest::Response> {
    let url = archive()?.join(&part.path).map_err(|_| DOWN)?;
    audio::part(url, offset, part.bytes as u64, Reach::Archive)
        .await
        .map_err(|_| DOWN)
}

/// A title without its article, or what stands in brackets. LibriVox files "The Time Machine"
/// under "Time Machine", and adds "(version 3)" to later readings.
fn bare(title: &str) -> String {
    let mut depth = 0;
    let open: String = title
        .chars()
        .filter(|c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth -= 1;
                    return false;
                }
                _ => {}
            }
            depth <= 0
        })
        .collect();
    let all = soul::words(&open);
    match all.split_once(' ') {
        Some(("the" | "a" | "an", rest)) => rest.into(),
        _ => all,
    }
}
/// The part before a subtitle.
fn main_title(title: &str) -> &str {
    title.split([':', ';', '(', '[']).next().unwrap_or(title)
}
fn same_book(book: &Value, title: &str, author: &str) -> bool {
    let Some(theirs) = book["title"].as_str() else {
        return false;
    };
    let has = |s: &str| {
        let s = soul::words(s);
        s.split(' ').any(|w| {
            matches!(
                w,
                "volume"
                    | "vol"
                    | "part"
                    | "selections"
                    | "selection"
                    | "excerpt"
                    | "excerpts"
                    | "abridged"
                    | "sampler"
                    | "play"
            )
        })
    };
    // Only a piece of it, or something else made from it.
    if has(theirs) && !has(title) {
        return false;
    }
    let (a, b) = (bare(theirs), bare(title));
    let named_alike = a == b || bare(main_title(theirs)) == b || a == bare(main_title(title));
    if b.is_empty() || !named_alike {
        return false;
    }
    let author = soul::words(author);
    let wanted: Vec<_> = author.split(' ').collect();
    book["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|person| {
            let name = soul::words(&named(person));
            let theirs: Vec<_> = name.split(' ').collect();
            let (Some(first), Some(last)) = (wanted.first(), wanted.last()) else {
                return false;
            };
            // "Arthur Conan Doyle" is "Sir Arthur Conan Doyle" there, "H. G. Wells" may be spelled out.
            theirs.last() == Some(last)
                && (wanted.iter().all(|w| theirs.contains(w))
                    || theirs.first().and_then(|w| w.chars().next()) == first.chars().next())
        })
}
/// The best complete English reading of a book: one voice before many, a plain reading before a
/// staged one, and the newest of those.
fn pick(answer: &Value, title: &str, author: &str) -> Option<u64> {
    books(answer)
        .iter()
        .filter(|b| b["language"] == "English" && same_book(b, title, author))
        .filter(|b| recording(b).is_some())
        .filter_map(|b| {
            let voices: HashSet<_> = b["sections"]
                .as_array()?
                .iter()
                .flat_map(|s| s["readers"].as_array().into_iter().flatten())
                .map(|r| r["reader_id"].to_string())
                .collect();
            let staged = soul::words(b["title"].as_str()?).contains("dramatic");
            Some((!staged, voices.len() == 1, number(&b["id"])?))
        })
        .max()
        .map(|(_, _, id)| id)
}
/// Looks for a reading of a book by title and author.
pub(super) async fn find(title: &str, author: &str) -> Result<Option<u64>> {
    // Their search wants the start of the title as they write it, so the article goes.
    let start = main_title(title).replace('’', "'");
    let start = start.trim();
    let start = match start.split_once(' ') {
        Some((w, rest)) if matches!(w.to_lowercase().as_str(), "the" | "a" | "an") => rest.trim(),
        _ => start,
    };
    if start.is_empty() {
        return Ok(None);
    }
    let answer = look(&[("title", &format!("^{start}")), ("limit", "40")]).await?;
    Ok(answer.and_then(|a| pick(&a, title, author)))
}

pub(super) fn folder(stage: &Path, job: i64) -> PathBuf {
    stage.join(format!("librivox-{job}"))
}
/// Pausing keeps what is there. Anything else throws the partial copy away.
pub(super) fn stop(j: &Job) -> Result<bool> {
    if j.transport.is_some() {
        return Ok(true);
    }
    cloud::clear(&folder(Path::new(&env("STAGING_DIR")), j.id))?;
    Ok(false)
}

fn tidy(s: &str) -> String {
    let s: String = s
        .replace(['/', '\\'], " - ")
        .chars()
        .filter(|c| !c.is_control())
        .take(140)
        .collect();
    s.trim().trim_start_matches('.').trim().to_owned()
}
fn source(j: &Job, author: &str) -> Source {
    Source {
        key: j.key.clone(),
        title: tidy(&j.title),
        engine: "librivox".into(),
        rights: "LibriVox recordings are in the public domain in the USA".into(),
        tracks: vec![],
        priority: 0,
        hash: String::new(),
        peer: String::new(),
        asin: String::new(),
        audiobookbay: String::new(),
        author: tidy(author),
        narrator: String::new(),
        merge_m4b: false,
    }
}

impl Worker {
    pub(super) async fn librivox_step(&self, j: &Job) -> Result<()> {
        let id = j
            .key
            .strip_prefix("librivox:")
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .ok_or(GAPS)?;
        let mut s = source(j, j.book_author.as_deref().unwrap_or_default());
        let dir = folder(&self.stage, j.id);
        match j.state.as_str() {
            "requested" | "searching" | "queued" => self.librivox_start(j, id, &dir).await?,
            "transferring" => {
                let list = cloud::load(&dir)
                    .ok_or("The copied files are missing. Restart this download.")?;
                self.copy(j, &Origin::Archive, &dir, &list).await?;
            }
            "verifying" => self.import_copy(&mut s, j.id, &dir).await?,
            "importing" => {
                let item = self
                    .clients
                    .scan(&s.destination(), patience::rescan(j))
                    .await?;
                sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id=?,error=NULL,updated_at=unixepoch() WHERE id=?").bind(item).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
            }
            _ => return Err("Unsupported job state"),
        }
        Ok(())
    }

    /// Finds out what there is to copy, unless the library has it, and hands over to the copying lane.
    async fn librivox_start(&self, j: &Job, id: &str, dir: &Path) -> Result<()> {
        let answer = look(&[("id", id)]).await?.ok_or(GAPS)?;
        let book = books(&answer)
            .iter()
            .find(|b| number(&b["id"]) == id.parse().ok())
            .ok_or(GAPS)?;
        let found = recording(book).ok_or(GAPS)?;
        let author = match &j.book_author {
            Some(known) => known.clone(),
            None => found.author.clone(),
        };
        if j.book_author.is_none() && !author.is_empty() {
            sqlx::query("UPDATE media_requests SET book_author=? WHERE book_author IS NULL AND id=(SELECT request_id FROM acquisition_jobs WHERE id=?)")
                .bind(&author).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
        }
        let s = source(j, &author);
        // Someone who picked this very recording may well have another one of the same book.
        if j.state != "queued"
            && let Some(item) = self.clients.shelf().await?.holds(&s, j.one_click)?
        {
            sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id=?,source='Audiobookshelf',error=NULL,updated_at=unixepoch() WHERE id=? AND state IN ('requested','searching')").bind(item).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
            return Ok(());
        }
        let place = archive()?
            .join(&format!("metadata/{}/files", found.item))
            .map_err(|_| DOWN)?;
        let list = choose(&found, &ask(place, DOWN).await?.ok_or(GAPS)?)?;
        cloud::prepare(dir, &list)?;
        let claimed = sqlx::query("UPDATE acquisition_jobs SET source=?,fingerprint=?,sent=1,managed=1,state='transferring',client_state='copying',seed_count=NULL,peer_position=NULL,bytes_total=?,bytes_done=0,speed=NULL,progress_at=unixepoch(),failures=0,error=NULL,next_poll=unixepoch(),updated_at=unixepoch() WHERE id=? AND state=? AND command IS NULL AND transport IS NULL")
            .bind(NAME)
            .bind(format!("lv:{id}"))
            .bind(list.iter().map(|p| p.bytes).sum::<i64>())
            .bind(j.id)
            .bind(&j.state)
            .execute(&self.db)
            .await
            .map_err(|_| DB)?;
        if claimed.rows_affected() == 0 {
            // Cancelled in the meantime.
            cloud::clear(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn listed(id: u64, title: &str, readers: &[u64]) -> Value {
        let sections: Vec<_> = readers
            .iter()
            .enumerate()
            .rev()
            .map(|(n, r)| {
                json!({"section_number":(n + 1).to_string(),"readers":[{"reader_id":r.to_string(),"display_name":"Someone"}],
                    "listen_url":format!("https://www.archive.org/download/a_book_{id}/book_{:02}_64kb.mp3", n + 1)})
            })
            .collect();
        json!({"id":id.to_string(),"title":title,"language":"English","num_sections":readers.len().to_string(),
            "authors":[{"first_name":"H. G.","last_name":"Wells"}],"sections":sections})
    }
    fn file(name: &str, size: &str, original: Option<&str>) -> Value {
        json!({"name":name,"size":size,"sha1":"a".repeat(40),"original":original})
    }

    #[test]
    fn a_recording_has_every_section_in_order() {
        let book = listed(817, "Time Machine", &[1, 1, 1]);
        let found = recording(&book).unwrap();
        assert_eq!(
            (found.item.as_str(), found.author.as_str()),
            ("a_book_817", "H. G. Wells")
        );
        assert_eq!(found.sections[0], "/download/a_book_817/book_01_64kb.mp3");
        assert_eq!(found.sections[2], "/download/a_book_817/book_03_64kb.mp3");
        let changed = |key: &str, value: Value| {
            let mut b = book.clone();
            b[key] = value;
            recording(&b).is_some()
        };
        assert!(!changed("num_sections", json!("4")));
        assert!(!changed("sections", json!([])));
        for bad in [
            "https://example.com/download/a/b.mp3",
            "https://archive.org/download/../b.mp3",
            "https://archive.org/download/a/b/c.mp3",
            "https://archive.org/details/a",
            "https://archive.org/download/a/b.exe",
            "",
        ] {
            assert!(
                !changed("sections", json!([{"section_number":"1","listen_url":bad}])),
                "{bad}"
            );
        }
        // Two places for one recording.
        let mut split = book.clone();
        split["sections"][0]["listen_url"] = json!("https://archive.org/download/other/x.mp3");
        assert!(recording(&split).is_none());
    }

    #[test]
    fn takes_the_upload_when_all_of_it_is_there() {
        let found = recording(&listed(1, "X", &[1, 1])).unwrap();
        let whole = json!({"result":[file("book_01.mp3","200",None),file("book_02_128kb.mp3","300",None),file("cover.jpg","9",None),
            file("book_01_64kb.mp3","100",Some("book_01.mp3")),file("book_02_64kb.mp3","150",Some("book_02_128kb.mp3"))]});
        let list = choose(&found, &whole).unwrap();
        assert_eq!(list.iter().map(|p| p.bytes).collect::<Vec<_>>(), [200, 300]);
        assert_eq!(list[1].path, "/download/a_book_1/book_02_128kb.mp3");
        assert_eq!(list[0].file(0), "0001.mp3");
        // One upload is gone, so all of them come from the smaller set.
        let small = json!({"result":[file("book_01.mp3","200",None),
            file("book_01_64kb.mp3","100",Some("book_01.mp3")),file("book_02_64kb.mp3","150",Some("gone.mp3"))]});
        let list = choose(&found, &small).unwrap();
        assert_eq!(list.iter().map(|p| p.bytes).collect::<Vec<_>>(), [100, 150]);
        // A missing section, a missing checksum, or no list at all.
        for bad in [
            json!({"result":[file("book_01_64kb.mp3","100",None)]}),
            json!({"result":[file("book_01_64kb.mp3","100",None),{"name":"book_02_64kb.mp3","size":"5"}]}),
            json!({"error":"Couldn't locate item"}),
        ] {
            assert_eq!(choose(&found, &bad).unwrap_err(), GAPS);
        }
    }

    #[test]
    fn finds_the_right_reading_of_the_right_book() {
        let all = json!({"books":[
            listed(817, "Time Machine", &[1, 2]),
            listed(900, "Time Machine (version 2)", &[3, 3]),
            listed(950, "Time Machine (version 3 dramatic reading)", &[4, 4]),
            listed(990, "Time Machine, Volume 1", &[5, 5]),
            listed(991, "Time Machine Stories", &[5, 5])]});
        // One voice before a newer staged reading, and never a piece of it.
        assert_eq!(pick(&all, "The Time Machine", "H.G. Wells"), Some(900));
        assert_eq!(
            pick(&all, "The Time Machine", "Herbert George Wells"),
            Some(900)
        );
        assert_eq!(
            pick(&all, "The Time Machine: An Invention", "H. G. Wells"),
            Some(900)
        );
        assert_eq!(pick(&all, "The Time Machine", "Orson Welles"), None);
        assert_eq!(pick(&all, "The Time", "H. G. Wells"), None);
        let mut german = listed(5, "Time Machine", &[1]);
        german["language"] = json!("German");
        assert_eq!(
            pick(&json!({"books":[german]}), "Time Machine", "H G Wells"),
            None
        );
        assert_eq!(
            pick(&json!({"error":"Audiobooks could not be found"}), "X", "Y"),
            None
        );
        let doyle = json!({"title":"Study in Scarlet","authors":[{"first_name":"Sir Arthur Conan","last_name":"Doyle"}]});
        assert!(same_book(
            &doyle,
            "A Study in Scarlet",
            "Arthur Conan Doyle"
        ));
    }
}
