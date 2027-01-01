//! What tools/finds.py picked out of the Internet Archive, and which film each thing goes with: films in the
//! middle of a tape, plays on the radio, reviews on TV, games, old websites, scripts, magazines, covers and records.
//! The lists come with the app and go into the catalogue's own database, where pages look things up.
use super::*;
use axum::Json;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MANY: i64 = 96;
/// Each kind, and its list.
const LISTS: &[(&str, &str)] = &[
    ("tape", include_str!("finds/tape.jsonl")),
    ("radio", include_str!("finds/radio.jsonl")),
    ("review", include_str!("finds/review.jsonl")),
    ("game", include_str!("finds/game.jsonl")),
    ("site", include_str!("finds/site.jsonl")),
    ("script", include_str!("finds/script.jsonl")),
    ("press", include_str!("finds/press.jsonl")),
    ("magazine", include_str!("finds/magazine.jsonl")),
    ("cover", include_str!("finds/cover.jsonl")),
    ("record", include_str!("finds/record.jsonl")),
    ("opening", include_str!("finds/opening.jsonl")),
    ("cut", include_str!("finds/cut.jsonl")),
];

/// What a line may say. The database reads the lines by itself, and a test holds them to this.
#[cfg(test)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Line {
    /// Its name at archive.org, or an address at web.archive.org.
    item: String,
    /// One file of several.
    #[serde(default)]
    file: String,
    title: String,
    /// The films it is or goes with, by their numbers at TMDB.
    #[serde(default)]
    films: Vec<i64>,
    #[serde(default)]
    year: Option<i64>,
    /// The line under its title, such as "TBS · September 21, 1997".
    #[serde(default)]
    what: String,
    /// The shelf it stands on.
    shelf: String,
    #[serde(default)]
    seen: i64,
    /// A picture in the item, when the item's own shows something else.
    #[serde(default)]
    art: String,
    /// Why somebody has to look at it first.
    #[serde(default)]
    ask: Option<String>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS finds_version(one INTEGER PRIMARY KEY CHECK(one=1), sum TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS finds(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, item TEXT NOT NULL, file TEXT NOT NULL, title TEXT NOT NULL,
  year INTEGER, what TEXT NOT NULL, shelf TEXT NOT NULL, seen INTEGER NOT NULL, art TEXT NOT NULL, ask TEXT,
  known INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS finds_shelf ON finds(kind,shelf,known DESC,seen DESC);
CREATE INDEX IF NOT EXISTS finds_item ON finds(item,file);
CREATE TABLE IF NOT EXISTS finds_films(film INTEGER NOT NULL, find INTEGER NOT NULL, PRIMARY KEY(film,find)) WITHOUT ROWID;
CREATE VIRTUAL TABLE IF NOT EXISTS finds_words USING fts5(title,what,tokenize='unicode61 remove_diacritics 2',prefix='2 3');
";

/// Fills the tables when the lists are newer than what is in them.
pub(crate) async fn fill(db: &SqlitePool) -> Result<usize, sqlx::Error> {
    let mut sum = Sha256::new();
    for (kind, list) in LISTS {
        sum.update(kind);
        sum.update(list);
    }
    sum.update(SCHEMA);
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let had: Option<String> = sqlx::query_scalar("SELECT sum FROM finds_version")
        .fetch_optional(db)
        .await?;
    if had.as_ref() == Some(&sum) {
        return Ok(0);
    }
    // Until the last step there is no version, so a fill that was cut short starts over.
    for old in [
        "DELETE FROM finds_version",
        "DELETE FROM finds",
        "DELETE FROM finds_films",
        "DELETE FROM finds_words",
    ] {
        sqlx::query(old).execute(db).await?;
    }
    let mut id = 0i64;
    for (kind, list) in LISTS {
        let lines: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
        for some in lines.chunks(400) {
            // Each step is short. The same database answers for everything else people look at.
            let rows = format!("[{}]", some.join(","));
            let mut tx = db.begin().await?;
            sqlx::query("INSERT INTO finds(id,kind,item,file,title,year,what,shelf,seen,art,ask,known)
                SELECT ?1+key,?2,value->>'item',coalesce(value->>'file',''),value->>'title',value->>'year',coalesce(value->>'what',''),
                value->>'shelf',coalesce(value->>'seen',0),coalesce(value->>'art',''),value->>'ask',value->'films' IS NOT NULL FROM json_each(?3)")
                .bind(id).bind(*kind).bind(rows.clone()).execute(&mut *tx).await?;
            sqlx::query("INSERT OR IGNORE INTO finds_films(film,find) SELECT f.value,?1+r.key FROM json_each(?2) r, json_each(r.value,'$.films') f")
                .bind(id).bind(rows).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO finds_words(rowid,title,what) SELECT id,title,shelf||' '||what FROM finds WHERE id>=?1 AND id<?1+?2")
                .bind(id).bind(some.len() as i64).execute(&mut *tx).await?;
            tx.commit().await?;
            id += some.len() as i64;
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
    sqlx::query("INSERT INTO finds_version(one,sum) VALUES(1,?)")
        .bind(sum)
        .execute(db)
        .await?;
    Ok(id as usize)
}
/// They have a file of their own, so filling it never keeps anything else waiting.
pub(super) static STORE: std::sync::OnceLock<SqlitePool> = std::sync::OnceLock::new();
async fn open_store(file: &std::path::Path) -> Result<SqlitePool, sqlx::Error> {
    use sqlx::sqlite::{
        SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
    };
    let db = SqlitePoolOptions::new()
        .max_connections(3)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(file)
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Normal),
        )
        .await?;
    sqlx::raw_sql(SCHEMA).execute(&db).await?;
    sqlx::raw_sql(super::inside::TABLE).execute(&db).await?;
    Ok(db)
}
pub(crate) async fn start(folder: &std::path::Path) {
    if !enabled() {
        return;
    }
    let db = match open_store(&folder.join("finds.db")).await {
        Ok(db) => db,
        Err(e) => {
            eprintln!("The finds from the Internet Archive have no place: {e}");
            return;
        }
    };
    let _ = STORE.set(db.clone());
    tokio::spawn(async move {
        match fill(&db).await {
            Ok(0) => {}
            Ok(n) => println!("{n} finds from the Internet Archive are ready"),
            Err(e) => eprintln!("The finds from the Internet Archive aren't there: {e}"),
        }
    });
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    kind: String,
    item: String,
    file: String,
    title: String,
    year: Option<i64>,
    what: String,
    shelf: String,
    art: String,
    ask: Option<String>,
    /// The first film it goes with.
    film: Option<i64>,
}
impl Row {
    /// The name a decision is kept under.
    fn name(&self) -> String {
        if self.file.is_empty() {
            self.item.clone()
        } else {
            format!("{}/{}", self.item, self.file)
        }
    }
    /// Radio and websites have no picture worth a look, so the film's poster stands in once it is known.
    fn wants(&self) -> Option<i64> {
        self.film
            .filter(|_| matches!(self.kind.as_str(), "radio" | "site"))
    }
    fn card(&self, faces: &Faces) -> Option<Value> {
        let site = self.kind == "site";
        if !site && !valid(&self.item) {
            return None;
        }
        let picture = if let Some(face) = self.wants().and_then(|f| faces.get(&f)) {
            Some(face.clone())
        } else if self.kind == "radio" {
            None
        } else if self.art.is_empty() {
            (!site).then(|| format!("https://archive.org/services/img/{}", self.item))
        } else {
            address(&self.item, &self.art)
        };
        Some(json!({
            "id":if self.file.is_empty() { format!("archive:{}", self.item) } else { format!("archive:{}#{}", self.item, self.id) },
            "kind":"archive","title":self.title,"year":self.year,"file":(!self.file.is_empty()).then_some(&self.file),
            "sound":matches!(self.kind.as_str(), "radio" | "record"),"rights":null,"poster":picture,
            "tag":self.what,"what":self.what,"shelf":self.shelf,"find":self.kind,
            "url":site.then_some(&self.item)
        }))
    }
}
const COLUMNS: &str = "f.id,f.kind,f.item,f.file,f.title,f.year,f.what,f.shelf,f.art,f.ask,(SELECT min(y.film) FROM finds_films y WHERE y.find=f.id) AS film";

type Faces = HashMap<i64, String>;
/// Posters from the catalogue of films people came across here.
async fn faces(rows: &[Row]) -> Faces {
    let films: std::collections::BTreeSet<i64> = rows.iter().filter_map(Row::wants).collect();
    let (false, Some(known)) = (films.is_empty(), crate::local::DB.get()) else {
        return Faces::new();
    };
    sqlx::query_as::<_, (i64, String)>("SELECT f.value,json_extract(m.card,'$.poster') FROM json_each(?) f JOIN media m ON m.id='tmdb:movie:'||f.value WHERE json_type(m.card,'$.poster')='text'")
        .bind(json!(films).to_string())
        .fetch_all(known)
        .await
        .unwrap_or_default()
        .into_iter()
        .collect()
}
async fn cards(rows: &[Row]) -> Vec<Value> {
    let faces = faces(rows).await;
    rows.iter().filter_map(|r| r.card(&faces)).collect()
}
/// What this house said yes and no to, as two lists the searches can use.
async fn said(db: &SqlitePool) -> Result<(String, String), StatusCode> {
    let rows: Vec<(String, bool)> = sqlx::query_as("SELECT item,allowed FROM archive_items_judged")
        .fetch_all(db)
        .await
        .map_err(|_| DB)?;
    let list = |want: bool| {
        json!(
            rows.iter()
                .filter(|r| r.1 == want)
                .map(|r| &r.0)
                .collect::<Vec<_>>()
        )
        .to_string()
    };
    Ok((list(true), list(false)))
}
const NAME: &str = "CASE f.file WHEN '' THEN f.item ELSE f.item||'/'||f.file END";
/// ?1 is what was allowed, ?2 what was left out.
fn open() -> String {
    format!(
        "(f.ask IS NULL OR {NAME} IN (SELECT value FROM json_each(?1))) AND {NAME} NOT IN (SELECT value FROM json_each(?2))"
    )
}
fn lists() -> Result<&'static SqlitePool, StatusCode> {
    STORE.get().ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

#[derive(Deserialize)]
pub(crate) struct Goes {
    tmdb: i64,
}
/// Everything that goes with one film, by kind.
pub(crate) async fn film(
    State(db): State<SqlitePool>,
    Query(Goes { tmdb }): Query<Goes>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let (yes, no) = said(&db).await?;
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM finds_films x JOIN finds f ON f.id=x.find WHERE x.film=?3 AND {} ORDER BY f.seen DESC,f.id LIMIT 400", open()
    ))
    .bind(yes)
    .bind(no)
    .bind(tmdb)
    .fetch_all(lists()?)
    .await
    .map_err(|_| DB)?;
    let faces = faces(&rows).await;
    let mut out = serde_json::Map::new();
    for r in &rows {
        let Some(card) = r.card(&faces) else { continue };
        if let Some(list) = out
            .entry(r.kind.clone())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .filter(|l| l.len() < 48)
        {
            list.push(card);
        }
    }
    Ok(Json(Value::Object(out)))
}

fn kind_of(kind: &str) -> Result<&'static str, StatusCode> {
    LISTS
        .iter()
        .map(|l| l.0)
        .find(|k| *k == kind)
        .ok_or(StatusCode::NOT_FOUND)
}
/// How much there is of each kind, with a few pictures.
pub(crate) async fn kinds(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let (yes, no) = said(&db).await?;
    let store = lists()?;
    let mut out = Vec::new();
    for (kind, _) in LISTS {
        let total: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM finds f WHERE f.kind=?3 AND {}",
            open()
        ))
        .bind(&yes)
        .bind(&no)
        .bind(*kind)
        .fetch_one(store)
        .await
        .map_err(|_| DB)?;
        if total == 0 {
            continue;
        }
        let best: Vec<Row> = sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM finds f WHERE f.kind=?3 AND f.known AND {} ORDER BY f.seen DESC LIMIT 12",
            open()
        ))
        .bind(&yes)
        .bind(&no)
        .bind(*kind)
        .fetch_all(store)
        .await
        .map_err(|_| DB)?;
        let mut art: Vec<_> = cards(&best)
            .await
            .iter()
            .filter_map(|c| c["poster"].as_str().map(str::to_owned))
            .collect();
        art.dedup();
        art.truncate(3);
        out.push(json!({"kind":kind,"total":total,"art":art}));
    }
    Ok(Json(json!(out)))
}
/// A shelf for each network, show or machine. What stands on it changes every day.
pub(crate) async fn shelves(
    State(db): State<SqlitePool>,
    Path(kind): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let kind = kind_of(&kind)?;
    let (yes, no) = said(&db).await?;
    let store = lists()?;
    let open = open();
    let names: Vec<(String, i64)> = sqlx::query_as(&format!(
        "SELECT f.shelf,count(*) FROM finds f WHERE f.kind=?3 AND {open} GROUP BY f.shelf ORDER BY f.shelf IN ('Other channels','Other tapes','More studios'),count(*) DESC,f.shelf"
    ))
    .bind(&yes).bind(&no).bind(kind).fetch_all(store).await.map_err(|_| DB)?;
    let day = crate::known::now() / 86_400;
    let mut rows = Vec::new();
    for (name, total) in &names {
        let best = (*total).min(SHOWN as i64 * 5);
        let turn = if best > SHOWN as i64 {
            day * SHOWN as i64 % best
        } else {
            0
        };
        let all: Vec<Row> = sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM finds f WHERE f.kind=?3 AND f.shelf=?4 AND {open} ORDER BY f.known DESC,f.seen DESC,f.id LIMIT ?5"
        ))
        .bind(&yes).bind(&no).bind(kind).bind(name).bind(best).fetch_all(store).await.map_err(|_| DB)?;
        let mut had = std::collections::HashSet::new();
        let faces = faces(&all).await;
        let items: Vec<_> = all
            .iter()
            .cycle()
            .skip(turn as usize)
            .take(all.len())
            .filter(|r| had.insert(words(&r.title)))
            .filter_map(|r| r.card(&faces))
            .take(SHOWN)
            .collect();
        rows.push(json!({"id":words(name).join("-"),"name":name,"total":total,"items":items}));
    }
    let waiting: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM finds f WHERE f.kind=?3 AND f.ask IS NOT NULL AND {NAME} NOT IN (SELECT value FROM json_each(?1)) AND {NAME} NOT IN (SELECT value FROM json_each(?2))"
    ))
    .bind(&yes).bind(&no).bind(kind).fetch_one(store).await.map_err(|_| DB)?;
    Ok(Json(json!({"rows":rows,"waiting":waiting})))
}
#[derive(Deserialize)]
pub(crate) struct Sheet {
    #[serde(default)]
    page: i64,
    #[serde(default)]
    q: String,
}
/// All of one shelf, or what somebody types.
pub(crate) async fn shelf(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, String)>,
    Query(Sheet { page, q }): Query<Sheet>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let kind = kind_of(&kind)?;
    if !(0..=500).contains(&page) || q.len() > 200 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let store = lists()?;
    let names: Vec<String> = sqlx::query_scalar("SELECT DISTINCT shelf FROM finds WHERE kind=?")
        .bind(kind)
        .fetch_all(store)
        .await
        .map_err(|_| DB)?;
    let name = names
        .into_iter()
        .find(|n| words(n).join("-") == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let (yes, no) = said(&db).await?;
    let asked = matching(&q);
    let where_ = format!(
        "f.kind=?3 AND f.shelf=?4 AND {} AND (?5='' OR f.id IN (SELECT rowid FROM finds_words WHERE finds_words MATCH ?5))",
        open()
    );
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM finds f WHERE {where_}"))
        .bind(&yes)
        .bind(&no)
        .bind(kind)
        .bind(&name)
        .bind(&asked)
        .fetch_one(store)
        .await
        .map_err(|_| DB)?;
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM finds f WHERE {where_} ORDER BY f.title COLLATE NOCASE,f.id LIMIT {MANY} OFFSET ?6"
    ))
    .bind(&yes)
    .bind(&no)
    .bind(kind)
    .bind(&name)
    .bind(&asked)
    .bind(page * MANY)
    .fetch_all(store)
    .await
    .map_err(|_| DB)?;
    Ok(Json(
        json!({"id":id,"name":name,"total":total,"more":total > (page + 1) * MANY,"items":cards(&rows).await}),
    ))
}
/// Words somebody typed, as a search for all of them.
fn matching(q: &str) -> String {
    words_all(q)
        .iter()
        .take(12)
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}
/// Tapes and plays that fit a search of the whole Archive, which only knows the names of whole items.
pub(super) async fn hidden(q: &str, sound: bool) -> Vec<Value> {
    let (Some(store), asked) = (STORE.get(), matching(q)) else {
        return vec![];
    };
    if asked.is_empty() {
        return vec![];
    }
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM finds_words w JOIN finds f ON f.id=w.rowid WHERE finds_words MATCH ?1 AND f.file<>'' AND f.ask IS NULL AND (f.kind='tape' AND NOT ?2 OR f.kind='radio' AND ?2) ORDER BY w.rank LIMIT 24"
    ))
    .bind(asked)
    .bind(sound)
    .fetch_all(store)
    .await
    .unwrap_or_default();
    cards(&rows).await
}
/// What an opening of a rental tape is called, and when the tape came out.
pub(super) async fn opening(item: &str) -> Option<(String, Option<i64>)> {
    let (title, what): (String, String) =
        sqlx::query_as("SELECT title,what FROM finds WHERE kind='opening' AND item=?")
            .bind(item)
            .fetch_optional(STORE.get()?)
            .await
            .ok()??;
    let year = what
        .split(' ')
        .find_map(|w| w.parse().ok().filter(|y| (1975..2100).contains(y)));
    Some((format!("{title} on {}", what.split(' ').next()?), year))
}
/// The openings for one film. Tapes come before discs.
pub(super) async fn openings(tmdb: i64) -> Vec<String> {
    let Some(store) = STORE.get() else {
        return vec![];
    };
    sqlx::query_scalar("SELECT f.item FROM finds_films x JOIN finds f ON f.id=x.find WHERE x.film=? AND f.kind='opening' ORDER BY f.shelf<>'VHS',f.seen DESC,f.id LIMIT 6")
        .bind(tmdb)
        .fetch_all(store)
        .await
        .unwrap_or_default()
}
/// Covers of the tapes people rented, by the film's number.
pub(crate) async fn covers(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let (yes, no) = said(&db).await?;
    let rows: Vec<(i64, String, String)> = sqlx::query_as(&format!(
        "SELECT x.film,f.item,f.art FROM finds f JOIN finds_films x ON x.find=f.id WHERE f.kind='cover' AND f.art<>'' AND {} ORDER BY f.seen", open()
    ))
    .bind(yes)
    .bind(no)
    .fetch_all(lists()?)
    .await
    .map_err(|_| DB)?;
    Ok(Json(Value::Object(
        rows.iter()
            .filter_map(|(film, item, art)| Some((film.to_string(), json!(address(item, art)?))))
            .collect(),
    )))
}
/// What somebody has to look at first, and what was decided.
pub(crate) async fn docket(
    State(db): State<SqlitePool>,
    Path(kind): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let kind = kind_of(&kind)?;
    let (yes, no) = said(&db).await?;
    let (yes, no): (Vec<String>, Vec<String>) = (
        serde_json::from_str(&yes).map_err(|_| DB)?,
        serde_json::from_str(&no).map_err(|_| DB)?,
    );
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM finds f WHERE f.kind=?1 AND (f.ask IS NOT NULL OR {NAME} IN (SELECT value FROM json_each(?2))) ORDER BY f.seen DESC,f.id LIMIT 4000"
    ))
    .bind(kind)
    .bind(json!(no).to_string())
    .fetch_all(lists()?)
    .await
    .map_err(|_| DB)?;
    let faces = faces(&rows).await;
    Ok(Json(
        rows.iter()
            .filter_map(|r| {
                let mut card = r.card(&faces)?;
                let name = r.name();
                card["ask"] = json!(r.ask);
                card["allowed"] = if yes.contains(&name) {
                    json!(true)
                } else if no.contains(&name) {
                    json!(false)
                } else {
                    Value::Null
                };
                card["item"] = json!(name);
                card["page"] = json!(if r.kind == "site" {
                    r.item.clone()
                } else {
                    format!("https://archive.org/details/{}", r.item)
                });
                Some(card)
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Judged {
    items: Vec<String>,
    /// Nothing takes the decision back.
    allowed: Option<bool>,
}
pub(crate) async fn judge(
    State(db): State<SqlitePool>,
    Json(input): Json<Judged>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let items = json!(input.items).to_string();
    let strangers: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM json_each(?) j WHERE NOT EXISTS(SELECT 1 FROM finds f WHERE {NAME}=j.value AND f.item=substr(j.value,1,length(f.item)))"
    ))
    .bind(&items)
    .fetch_one(lists()?)
    .await
    .map_err(|_| DB)?;
    if input.items.is_empty() || strangers > 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    super::hosts::keep(&db, items, input.allowed).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_line_can_be_used() {
        for (kind, list) in LISTS {
            let mut had = std::collections::HashSet::new();
            for line in list.lines() {
                let l: Line =
                    serde_json::from_str(line).unwrap_or_else(|e| panic!("{kind} {e}: {line}"));
                assert!(had.insert((l.item.clone(), l.file.clone())), "{line}");
                assert!(!l.title.is_empty() && !l.shelf.is_empty(), "{line}");
                if *kind == "site" {
                    let url = Url::parse(&l.item).unwrap();
                    assert!(url.scheme() == "https" && url.host_str() == Some("web.archive.org"));
                } else {
                    assert!(valid(&l.item), "{line}");
                    for f in [&l.file, &l.art] {
                        assert!(f.is_empty() || address(&l.item, f).is_some(), "{line}");
                    }
                }
            }
        }
    }
    #[tokio::test]
    async fn the_tables_fill_once() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(SCHEMA).execute(&db).await.unwrap();
        assert!(fill(&db).await.unwrap() > 100);
        assert_eq!(fill(&db).await.unwrap(), 0);
        let n: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finds_words WHERE finds_words MATCH ?")
                .bind(matching("dumb dumber"))
                .fetch_one(&db)
                .await
                .unwrap();
        assert!(n > 0);
    }
}
