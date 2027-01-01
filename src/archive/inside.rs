//! What is on a tape, in a line under its picture. It comes from what the uploader wrote. An Ollama at home may say
//! it shorter and better, but a name, a number or a story that isn't in those notes throws its line away again.
use super::*;
use axum::Json;
use sqlx::SqlitePool;
use tokio::sync::Notify;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const PROMPT: &str = include_str!("inside.txt");
/// Raise this after changing the prompt or the checks. Tapes are written about again when someone sees them.
const TAKE: i64 = 1;
const LONGEST: usize = 190;
pub(super) const TABLE: &str = "
CREATE TABLE IF NOT EXISTS inside(
  item TEXT PRIMARY KEY, name TEXT NOT NULL, tags TEXT NOT NULL, notes TEXT NOT NULL, year INTEGER,
  title TEXT, text TEXT, own INTEGER NOT NULL DEFAULT 1, take INTEGER NOT NULL DEFAULT 0, tries INTEGER NOT NULL DEFAULT 0,
  asked INTEGER NOT NULL, looked INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS inside_asked ON inside(asked DESC);
";
static WAKE: Notify = Notify::const_new();
/// One look at the Archive at a time.
static LOOK: Mutex<()> = Mutex::const_new(());

fn pattern(p: &str) -> Regex {
    Regex::new(p).expect("a pattern")
}
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)https?://\S+|www\.\S+|[#@]\w+|\b\d{1,2}:\d\d(:\d\d)?\b( *[-–] *\d{1,2}:\d\d(:\d\d)?\b)?|\bw/?o/?c\b",
    )
});
/// Sentences about the copy rather than about what is on it.
static CHATTER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)credit|copyright|©|\bupload|re-?upload|\bnot mine\b|\bown (nothing|none|any|absolutely)|\bdo not own\b|rights reserved|subscri|follow[- ]|donat|\bplease\b|\bthank|archival|wikipedia|download|\bmkv\b|codec|aspect ratio|dolby|resolution|check out|visit (my|our|me|us)|video size|recording chain|(recorded|captured|digiti[sz]ed|transferred|supplied) (by|from|with|using)|medium type|^(collection|length|runtime|total runtime|source|studio|region|format|title|uploaded format):|\bvcr\b|audio|\b\d{3,4}x\d{3,4}\b|\bpixel|quality|tracking|interlaced|\breception\b|\btba\b|available here|upscale|\bfps\b",
    )
});
fn tokens(s: &str) -> Vec<String> {
    s.replace(['’', '\''], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}
/// The notes without what every uploader writes around them.
fn clean(raw: &str) -> String {
    let bare = NOISE.replace_all(raw, " ");
    let mut kept = String::new();
    for part in bare.split_inclusive(['.', '!', '?', '\n']) {
        // "Sgt. Bilko" and "No. 5" aren't ends of sentences, and a lone piece says nothing.
        if CHATTER.is_match(part) {
            continue;
        }
        kept.push_str(part);
    }
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    kept.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '"' | '“' | '.' | ')' | '!'))
        .to_owned()
}
/// Whether the notes say anything the title doesn't.
fn says_more(name: &str, notes: &str, least: usize) -> bool {
    const PLAIN: &str = " with this that from the and for recording recorded broadcast original commercials aired episode full complete tape video some other part film movie television channel recorded includes including features contains rare great complete clips ";
    let had = tokens(name);
    let mut new: Vec<_> = tokens(notes)
        .into_iter()
        .filter(|w| w.chars().count() > 3 && !PLAIN.contains(&format!(" {w} ")) && !had.contains(w))
        .collect();
    new.sort();
    new.dedup();
    new.len() >= least
}
/// The first sentences that fit under a picture.
fn opening(name: &str, notes: &str) -> String {
    // What the uploader thought or did is for the page of the tape.
    static OWN: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?i)\b(i|i'm|i’m|i've|my|me|we|you|your)\b|self.explanatory|^\W*$")
    });
    let bare: String = notes
        .split_inclusive(". ")
        .filter(|part| !OWN.is_match(part))
        .collect();
    let notes = if bare.trim().chars().count() < 25 || !says_more(name, &bare, 2) {
        notes
    } else {
        bare.as_str()
    };
    let mut told = String::new();
    for part in notes.split_inclusive(". ") {
        if told.chars().count() + part.trim_end().chars().count() > 200 {
            break;
        }
        told.push_str(part);
    }
    if told.trim().chars().count() >= 25 {
        return told.trim().to_owned();
    }
    let mut short = String::new();
    for word in notes.split(' ') {
        if short.chars().count() + word.chars().count() > 190 {
            return short
                .trim_end_matches([' ', ',', ';', '-', '–', ':'])
                .to_owned()
                + "…";
        }
        short.push_str(word);
        short.push(' ');
    }
    short.trim().to_owned()
}
/// What a name like "Good Will Hunting ABC WOC 2001 02 19" says: the film, and how it was on TV.
fn aired(name: &str) -> Option<(String, String)> {
    static WRITTEN: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^(.{3,}?)[ ,:(-]+(?:on )?(abc|nbc|cbs|fox|tbs|tnt|usa|hbo|showtime|cinemax|amc|upn|the wb|wb|cbc|ctv|city ?tv|global|mtv|vh1|muchmusic|comedy central|sci-?fi channel|sci-?fi|disney channel|nickelodeon|cartoon network|encore|starz|pbs)\b([^0-9]*)\bwoc\b\D*(?:((?:19|20)\d\d)[ ._-](\d\d)(?:[ ._-](\d\d))?)?\b",
        )
    });
    let found = WRITTEN.captures(name)?;
    let channel = match found[2].to_lowercase().replace(['-', ' '], "").as_str() {
        "fox" => "Fox".into(),
        "showtime" | "cinemax" | "encore" | "starz" | "nickelodeon" | "global" => {
            let c = found[2].to_lowercase();
            c[..1].to_uppercase() + &c[1..]
        }
        "thewb" | "wb" => "The WB".into(),
        "citytv" => "Citytv".into(),
        "muchmusic" => "MuchMusic".into(),
        "comedycentral" => "Comedy Central".into(),
        "scifichannel" | "scifi" => "the Sci-Fi Channel".into(),
        "disneychannel" => "the Disney Channel".into(),
        "cartoonnetwork" => "Cartoon Network".into(),
        c => c.to_uppercase(),
    };
    let when = found.get(4).map(|y| {
        let name = found[5]
            .parse::<usize>()
            .ok()
            .and_then(|m| MONTHS.get(m.checked_sub(1)?).filter(|_| m <= 12))
            .map(|m| m[..1].to_uppercase() + &m[1..]);
        let day = found.get(6).and_then(|d| d.as_str().parse::<u8>().ok());
        match (name, day) {
            (Some(m), Some(d)) if (1..=31).contains(&d) => format!("on {m} {d}, {}", y.as_str()),
            (Some(m), _) => format!("in {m} {}", y.as_str()),
            _ => format!("in {}", y.as_str()),
        }
    });
    Some((
        found[1].trim().to_owned(),
        format!(
            "As {channel} showed it{}, commercials and all.",
            when.map(|w| format!(" {w}")).unwrap_or_default()
        ),
    ))
}
/// Every name and number has to be in the notes, and so does most of the story.
fn grounded(said: &str, from: &[String], share: f64) -> bool {
    let near = |w: &str| {
        from.iter().any(|f| {
            f == w
                || (w.chars().count().min(f.chars().count()) >= 3
                    && !w.bytes().any(|b| b.is_ascii_digit())
                    && (f.starts_with(&w.chars().take(5).collect::<String>())
                        || w.starts_with(f.as_str())))
        })
    };
    let (mut story, mut known) = (0, 0);
    let mut starts = true;
    for word in said.split_whitespace() {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
        let named = bare.chars().next().is_some_and(char::is_uppercase) && !starts;
        starts = word.ends_with(['.', '!', '?', ':']);
        for w in tokens(bare) {
            let (known_here, number) = (near(&w), w.bytes().any(|b| b.is_ascii_digit()));
            // Decades and centuries may be written out either way.
            if !known_here && (number || named && w.len() > 2) {
                return false;
            }
            if w.chars().count() > 3 {
                story += 1;
                known += i32::from(known_here);
            }
        }
    }
    story == 0 || f64::from(known) / f64::from(story) >= share
}
/// What a model made of it, if it may be shown.
fn accept(name: &str, source: &[String], answer: &Value) -> (Option<String>, Option<String>) {
    static EMPTY: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^(it |this |the (tape|recording|video) )?(features?|includes?|contains?) |\b(nostalgi|iconic|unforgettable|dive into|step back|journey|must-see|classic)\w*|^full (broadcast|recording)",
        )
    });
    let tidy = |v: &Value| {
        v.as_str()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (title, text) = (tidy(&answer["title"]), tidy(&answer["text"]));
    // A good name stays. One that shouts or goes on and on is worth replacing.
    let letters = name.chars().filter(|c| c.is_alphabetic()).count();
    let loud = letters > 8 && name.chars().filter(|c| c.is_uppercase()).count() * 10 > letters * 6;
    let messy = loud || name.chars().count() > 60;
    let title =
        (messy && (4..=60).contains(&title.chars().count()) && grounded(&title, source, 0.6))
            .then_some(title);
    let text = ((20..=LONGEST).contains(&text.chars().count())
        && !text.contains('!')
        && !EMPTY.is_match(&text)
        && says_more(name, &text, 2)
        && grounded(&text, source, 0.6))
    .then_some(text);
    (title, text)
}

#[derive(Deserialize)]
pub(crate) struct Wanted {
    items: Vec<String>,
}
type Line = (String, Option<String>, Option<String>, bool);
async fn lines(db: &SqlitePool, asked: &str) -> Result<Vec<Line>, StatusCode> {
    sqlx::query_as("SELECT item,title,text,own=1 AND notes<>'' AND take<>? AND tries<2 FROM inside WHERE item IN (SELECT value FROM json_each(?))")
        .bind(TAKE).bind(asked).fetch_all(db).await.map_err(|_| DB)
}
/// The lines for what is on screen. `writing` says that better ones are being made.
pub(crate) async fn lookup(
    Json(Wanted { mut items }): Json<Wanted>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    items.sort();
    items.dedup();
    if items.len() > 60 || items.iter().any(|i| !valid(i)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let db = finds::STORE.get().ok_or(DB)?;
    let asked = json!(items).to_string();
    sqlx::query(
        "UPDATE inside SET asked=unixepoch() WHERE item IN (SELECT value FROM json_each(?))",
    )
    .bind(&asked)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    let mut rows = lines(db, &asked).await?;
    if rows.len() < items.len() {
        let _one = LOOK.lock().await;
        rows = lines(db, &asked).await?;
        let missing: Vec<_> = items
            .iter()
            .filter(|i| !rows.iter().any(|r| &r.0 == *i))
            .cloned()
            .collect();
        // The Archive refuses a question that is too long. Without an answer there is no line this time, and the page
        // is fine without.
        let mut from = 0;
        while from < missing.len() {
            let mut long = 0;
            let some = missing[from..]
                .iter()
                .take_while(|i| {
                    long += i.len() + 6;
                    long < 1300
                })
                .count();
            if learn(db, &missing[from..from + some]).await.is_err() {
                break;
            }
            from += some;
        }
        if from > 0 {
            rows = lines(db, &asked).await?;
        }
    }
    let writing = on() && rows.iter().any(|r| r.3);
    if writing {
        WAKE.notify_one();
    }
    let told: serde_json::Map<_, _> = rows
        .into_iter()
        .map(|(item, title, text, _)| (item, json!({"title":title,"text":text})))
        .collect();
    Ok(Json(json!({"items":told,"writing":writing})))
}
/// One question for all of them, and their notes are kept.
async fn learn(db: &SqlitePool, missing: &[String]) -> Result<(), StatusCode> {
    let mut url = base()?.join("advancedsearch.php").map_err(|_| BAD)?;
    {
        let names: Vec<_> = missing.iter().map(|i| format!("\"{i}\"")).collect();
        let mut q = url.query_pairs_mut();
        q.append_pair("q", &format!("identifier:({})", names.join(" OR ")))
            .append_pair("rows", "60")
            .append_pair("output", "json");
        for field in [
            "identifier",
            "title",
            "description",
            "subject",
            "date",
            "year",
        ] {
            q.append_pair("fl[]", field);
        }
    }
    let found = ask(url).await?;
    let found = found["response"]["docs"].as_array().ok_or(BAD)?;
    for item in missing {
        let row = found.iter().find(|r| r["identifier"] == item.as_str());
        let empty = Value::Null;
        let row = row.unwrap_or(&empty);
        let name = plain(&first(&row["title"]).unwrap_or_default());
        let raw = all(&row["description"]).join("\n");
        let raw: String = raw.chars().take(20_000).collect();
        // A line of a list ends where it ends.
        let raw = raw
            .replace("<br", ". <br")
            .replace("</div>", ". </div>")
            .replace("</p>", ". </p>")
            .replace("</li>", ", </li>");
        let notes: String = clean(&tidied(&plain(&raw))).chars().take(1500).collect();
        let notes = if says_more(&name, &notes, 3) {
            notes
        } else {
            String::new()
        };
        let tags: String = all(&row["subject"]).join(", ").chars().take(300).collect();
        let text = Some(opening(&name, &notes)).filter(|t| says_more(&name, t, 2));
        let (title, aired) = aired(&name).unzip();
        let (title, text) = match text {
            Some(text) => (None, Some(text)),
            None => (title, aired),
        };
        sqlx::query("INSERT OR REPLACE INTO inside(item,name,tags,notes,year,title,text,asked,looked) VALUES(?,?,?,?,?,?,?,unixepoch(),unixepoch())")
            .bind(item).bind(name).bind(tags).bind(notes).bind(year(row)).bind(title).bind(text)
            .execute(db).await.map_err(|_| DB)?;
    }
    Ok(())
}
/// Full stops that were put there twice.
fn tidied(s: &str) -> String {
    static TWICE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*([.!?:,;-])(\s*\.)+"));
    TWICE.replace_all(s, "$1").replace(" ,", ",")
}

fn on() -> bool {
    std::env::var("REQUEST_ENABLE_TAPE_NOTES").as_deref() != Ok("false")
        && std::env::var("REQUEST_OLLAMA_URL").is_ok_and(|u| !u.trim().is_empty())
}
/// The model that was set, or else the first one there that can write.
async fn model() -> Option<String> {
    let set = std::env::var("REQUEST_OLLAMA_MODEL").unwrap_or_default();
    if !set.trim().is_empty() {
        return Some(set.trim().to_owned());
    }
    let there = crate::discovery::ollama("/api/tags", None).await.ok()?;
    there["models"]
        .as_array()?
        .iter()
        .filter_map(|m| m["name"].as_str())
        .find(|n| {
            !["embed", "bge", "minilm", "rerank", "vision", "ocr"]
                .iter()
                .any(|w| n.to_lowercase().contains(w))
        })
        .map(str::to_owned)
}
#[derive(sqlx::FromRow)]
struct Tape {
    item: String,
    name: String,
    tags: String,
    notes: String,
    year: Option<i64>,
    tries: i64,
}
/// Writes about what someone looked at lately, the latest first, and about nothing else. The same graphics card may
/// be busy with a game.
pub(crate) async fn work(mut stop: crate::pipeline::Stop) {
    if guard().is_err() || !on() {
        return;
    }
    let mut using = None;
    let mut rest = Duration::from_secs(1);
    loop {
        tokio::select! {
            _ = stop.wait_for(|s| *s) => return,
            () = tokio::time::sleep(rest) => {}
        }
        rest = Duration::from_millis(300);
        let Some(db) = finds::STORE.get() else {
            rest = Duration::from_secs(30);
            continue;
        };
        let next: Option<Tape> = sqlx::query_as(
            "SELECT item,name,tags,notes,year,tries FROM inside WHERE asked>unixepoch()-1200 AND own=1 AND notes<>'' AND take<>? AND tries<2 ORDER BY asked DESC,item LIMIT 1",
        )
        .bind(TAKE)
        .fetch_optional(db)
        .await
        .ok()
        .flatten();
        let Some(tape) = next else {
            tokio::select! {
                _ = stop.wait_for(|s| *s) => return,
                () = WAKE.notified() => {}
            }
            continue;
        };
        if using.is_none() {
            using = model().await;
        }
        let Some(name) = &using else {
            rest = Duration::from_secs(300);
            continue;
        };
        let Ok(answer) = write(name, &tape).await else {
            // It is off, or busy. The notes stay until it is back.
            using = None;
            rest = Duration::from_secs(60);
            continue;
        };
        let source = tokens(&format!(
            "{} {} {} {}",
            tape.name,
            tape.tags,
            tape.notes,
            tape.year.unwrap_or(0)
        ));
        let (title, text) = accept(&tape.name, &source, &answer);
        let _ = sqlx::query("UPDATE inside SET title=coalesce(?,title),text=coalesce(?2,text),take=iif(?2 IS NULL,take,?3),tries=tries+(?2 IS NULL) WHERE item=?4")
            .bind(title).bind(text).bind(TAKE).bind(&tape.item).execute(db).await;
    }
}
async fn write(model: &str, tape: &Tape) -> Result<Value, StatusCode> {
    let notes: String = tape.notes.chars().take(1400).collect();
    let facts = format!(
        "Title: {}\nYear: {}\nTags: {}\nNotes: {notes}",
        tape.name,
        tape.year.map(|y| y.to_string()).unwrap_or_default(),
        tape.tags
    );
    let asked = json!({"model":model,"stream":false,"think":false,
        "format":{"type":"object","properties":{"title":{"type":"string"},"text":{"type":"string"}},"required":["title","text"]},
        // The same question gets the same answer, so a second one leaves more room.
        "options":{"temperature":tape.tries as f64*0.6,"num_predict":160,"num_ctx":2048},
        "messages":[{"role":"system","content":PROMPT},{"role":"user","content":facts}]});
    let reply = crate::discovery::ollama("/api/chat", Some(&asked))
        .await
        .map_err(|_| BAD)?;
    Ok(
        serde_json::from_str(reply["message"]["content"].as_str().unwrap_or(""))
            .unwrap_or(Value::Null),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(s: &str) -> Vec<String> {
        tokens(s)
    }
    #[test]
    fn the_copy_is_not_the_story() {
        let notes = clean(
            "2 promo breaks, ident, and sign off. Credit to OP and tape creator as always. Size is 720x480. Visit my page https://a.b/c #tunein",
        );
        assert_eq!(notes, "2 promo breaks, ident, and sign off.");
        assert!(!says_more(
            "Karate Kid NBC Monday Night Movie March 2 1987",
            "original broadcast recording of The Karate Kid with commercials",
            3
        ));
        assert!(says_more(
            "You Can’t Do That on Television",
            "The last minutes of Pop Music with Alanis Morissette in Montreal",
            3
        ));
    }
    #[test]
    fn nothing_that_the_notes_do_not_say() {
        let from = source(
            "MTV DisMissed 1997 Randy \"Macho Man\" Savage stopped by to co-host a screening of Rocky III and cook up some TKO Antipasto Nov. 1981",
        );
        for good in [
            "Randy Savage co-hosts Rocky III and cooks TKO Antipasto.",
            "Macho Man Randy Savage cooks TKO Antipasto.",
            "Cooking with Randy Savage in November 1981.",
        ] {
            assert!(grounded(good, &from, 0.6), "{good}");
        }
        for bad in [
            "Randy Savage and Hulk Hogan cook TKO Antipasto.",
            "Randy Savage cooks TKO Antipasto in 1996.",
            "A continuation of the saga with another family of killers.",
        ] {
            assert!(!grounded(bad, &from, 0.6), "{bad}");
        }
    }
    #[test]
    fn a_sentence_with_the_story_counts_even_if_it_says_i() {
        let notes = "This recording I thrifted yesterday has Race For Your Life, Charlie Brown and the first minutes of The Land Before Time II. All from January 1, 2001 and with commercials!";
        assert!(
            opening("Toon Disney WOC VHS Recording (January 1, 2001)", notes)
                .contains("Charlie Brown")
        );
    }
    #[test]
    fn the_name_tells_how_it_aired() {
        for (name, title, text) in [
            (
                "The Texas Chainsaw Massacre 2 FOX WOC 1992 10 13",
                "The Texas Chainsaw Massacre 2",
                "As Fox showed it on October 13, 1992, commercials and all.",
            ),
            (
                "Arabian Nights ABC Movie WOC 2000 05",
                "Arabian Nights",
                "As ABC showed it in May 2000, commercials and all.",
            ),
            (
                "Robot Carnival on Sci-Fi Channel woc 1997",
                "Robot Carnival",
                "As the Sci-Fi Channel showed it, commercials and all.",
            ),
        ] {
            assert_eq!(aired(name), Some((title.into(), text.into())));
        }
        assert_eq!(aired("They Live (1988)"), None);
    }
    #[test]
    fn a_good_name_stays() {
        let say = |t: &str, x: &str| json!({"title":t,"text":x});
        let from =
            source("MTV NOV. 1981 W/ ELO CONCERT SPECIAL PLUS VIDEOS Wembley Stadium 1978 live");
        let (title, text) = accept(
            "MTV NOV. 1981 W/ ELO CONCERT SPECIAL PLUS VIDEOS",
            &from,
            &say(
                "MTV November 1981 with ELO",
                "ELO live at Wembley Stadium in 1978, plus videos.",
            ),
        );
        assert_eq!(title.as_deref(), Some("MTV November 1981 with ELO"));
        assert!(text.is_some());
        let (title, text) = accept(
            "Jeopardy 2001-10-15",
            &from,
            &say("Jeopardy", "Features ELO live at Wembley Stadium."),
        );
        assert_eq!((title, text), (None, None));
    }
    #[test]
    fn a_short_opening() {
        let long = "word ".repeat(60);
        assert!(opening("", &long).chars().count() <= 192 && opening("", &long).ends_with('…'));
        assert_eq!(
            opening(
                "The Simpsons",
                "From a tape labeled Woodstock 94 comes this. Both episodes."
            ),
            "From a tape labeled Woodstock 94 comes this. Both episodes."
        );
    }
}
