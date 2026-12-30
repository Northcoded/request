//! A rebuildable full-text catalogue of public cards, independent of availability.
use axum::{Json, extract::Query, http::StatusCode};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::sync::OnceLock;
static DB: OnceLock<SqlitePool> = OnceLock::new();
const BAD: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

async fn schema(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(
        "
    CREATE TABLE IF NOT EXISTS home_dates(id TEXT PRIMARY KEY,day TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS media (
      id TEXT PRIMARY KEY, title TEXT NOT NULL, people TEXT NOT NULL, card TEXT NOT NULL,
      gone INTEGER NOT NULL, detailed INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS media_expiry ON media(gone);
    CREATE VIRTUAL TABLE IF NOT EXISTS media_search USING fts5(title,people,
        tokenize='unicode61 remove_diacritics 2',prefix='2 3');
    CREATE TRIGGER IF NOT EXISTS media_insert AFTER INSERT ON media BEGIN
        INSERT INTO media_search(rowid,title,people) VALUES(new.rowid,new.title,new.people);
    END;
    CREATE TRIGGER IF NOT EXISTS media_change AFTER UPDATE OF title,people ON media
      WHEN old.title<>new.title OR old.people<>new.people BEGIN
        UPDATE media_search SET title=new.title,people=new.people WHERE rowid=new.rowid;
    END;
    CREATE TRIGGER IF NOT EXISTS media_delete AFTER DELETE ON media BEGIN
        DELETE FROM media_search WHERE rowid=old.rowid;
    END;",
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn start(db: &SqlitePool) {
    if let Err(e) = schema(db).await {
        eprintln!("Local search unavailable: {e}");
        return;
    }
    let _ = DB.set(db.clone());
    let db = db.clone();
    tokio::spawn(async move {
        if let Err(e) = seed(&db).await {
            eprintln!("Local search backfill interrupted: {e}")
        }
    });
}

async fn seed(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut after = 0i64;
    loop {
        let rows:Vec<(i64,String,String,i64)>=sqlx::query_as(
            "SELECT rowid,key,value,gone FROM answers WHERE rowid>? AND gone>unixepoch()
             AND (key GLOB 'movie/[0-9]*' OR key GLOB 'tv/[0-9]*' OR key IN ('shelf/movies','shelf/series','shelf/comedy','shelf/classics'))
             ORDER BY rowid LIMIT 64").bind(after).fetch_all(db).await?;
        if rows.is_empty() {
            break;
        }
        let mut batch = vec![];
        for (n, key, text, gone) in rows {
            after = n;
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(card) = detail(&key, &v) {
                    batch.push((card, gone, true));
                } else if key.starts_with("shelf/")
                    && let Value::Array(cards) = v
                {
                    batch.extend(cards.into_iter().map(|c| (c, gone, false)));
                }
            }
        }
        save(db, batch).await?;
        tokio::task::yield_now().await;
    }
    tidy(db).await
}
async fn tidy(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM media WHERE gone<=unixepoch() OR rowid IN
       (SELECT rowid FROM media ORDER BY gone DESC LIMIT -1 OFFSET 50000)",
    )
    .execute(db)
    .await?;
    Ok(())
}
pub(crate) fn detail(key: &str, v: &Value) -> Option<Value> {
    let (kind, id) = key.split_once('/')?;
    if !matches!(kind, "movie" | "tv") || id.parse::<u64>().is_err() || !v["card"].is_object() {
        return None;
    }
    let mut card = v["card"].clone();
    card["kind"] = json!(kind);
    card["id"] = json!(format!("tmdb:{kind}:{id}"));
    card["tmdb"] = json!(id);
    for field in ["votes", "minutes", "seasons", "imdb"] {
        card[field] = v[field].clone()
    }
    card["ended"] = json!(v["facts"]["ended"].is_string());
    card["home"] = v["home"]["on"].clone();
    if kind == "movie" {
        card["language"] = v["languageCode"].clone();
        card["countries"] = v["originCodes"].clone();
        card["genreIds"] = v["genreIds"].clone();
        card["theatrical"] = json!(v["theatrical"].is_boolean() && v["theatrical"] == true);
        card["released"] = v["facts"]["released"].clone();
        card["budget"] = v["facts"]["budget"].clone();
        card["keywords"] = v["keywords"].clone();
        card["people"] = json!(
            crate::titles::list(&v["cast"])
                .take(8)
                .map(|p| json!([p["id"], p["name"], "Cast"]))
                .chain(
                    crate::titles::list(&v["crew"]).map(|p| json!([p["id"], p["name"], p["jobs"]]))
                )
                .collect::<Vec<_>>()
        );
    }
    card["rating"] = v["score"].clone();
    card["genres"] = v["genres"].clone();
    let credits: Vec<_> = crate::titles::list(&v["cast"])
        .chain(crate::titles::list(&v["crew"]))
        .filter_map(|p| p["name"].as_str())
        .collect();
    card["credits"] = json!(credits);
    Some(card)
}
pub fn remember(key: &str, v: &Value, gone: i64) {
    if let Some(c) = detail(key, v) {
        enqueue(vec![(c, gone, true)])
    }
}
pub fn cards(cards: &[Value]) {
    if DB.get().is_none() {
        return;
    }
    let gone = crate::known::now() + 180 * 86400;
    enqueue(
        cards
            .iter()
            .take(100)
            .cloned()
            .map(|c| (c, gone, false))
            .collect(),
    )
}
fn enqueue(rows: Vec<(Value, i64, bool)>) {
    let Some(db) = DB.get() else { return };
    if rows.is_empty() {
        return;
    }
    tokio::spawn(async move {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static WRITES: AtomicUsize = AtomicUsize::new(0);
        if let Err(e) = save(db, rows).await {
            eprintln!("Local search update failed: {e}")
        }
        if WRITES.fetch_add(1, Ordering::Relaxed).is_multiple_of(250) {
            let _ = tidy(db).await;
        }
    });
}
async fn save(db: &SqlitePool, rows: Vec<(Value, i64, bool)>) -> Result<(), sqlx::Error> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    for (card, gone, detailed) in rows {
        let (Some(id), Some(title)) = (card["id"].as_str(), card["title"].as_str()) else {
            continue;
        };
        if title.trim().is_empty()
            || !matches!(card["kind"].as_str(), Some("tv" | "movie" | "book"))
        {
            continue;
        }
        if let Some(day) = card["home"]
            .as_str()
            .filter(|d| crate::titles::days(d).is_some() && *d <= crate::titles::today().as_str())
        {
            sqlx::query("INSERT INTO home_dates VALUES (?,?) ON CONFLICT(id) DO UPDATE SET day=min(day,excluded.day)").bind(id).bind(day).execute(&mut *tx).await?;
        }
        let people = crate::titles::list(&card["credits"])
            .filter_map(Value::as_str)
            .chain(card["author"].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        sqlx::query(
            "INSERT INTO media(id,title,people,card,gone,detailed) VALUES(?,?,?,?,?,?)
           ON CONFLICT(id) DO UPDATE SET title=excluded.title,people=excluded.people,
            card=excluded.card,gone=excluded.gone,detailed=excluded.detailed
            WHERE media.gone<=unixepoch() OR excluded.detailed>media.detailed OR
             (excluded.detailed=media.detailed AND (excluded.gone>media.gone OR (excluded.detailed=1 AND json_type(media.card,'$.people') IS NULL AND json_type(excluded.card,'$.people') IS NOT NULL)))",
        )
        .bind(id)
        .bind(title)
        .bind(people)
        .bind(card.to_string())
        .bind(gone)
        .bind(detailed)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
async fn lookup(db: &SqlitePool, q: &str) -> Result<Vec<Value>, sqlx::Error> {
    let words = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|word| format!("\"{word}\"*"))
        .collect::<Vec<_>>()
        .join(" AND ");
    if words.is_empty() {
        return Ok(vec![]);
    }
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT m.card FROM media_search JOIN media m ON m.rowid=media_search.rowid
      WHERE media_search MATCH ? AND m.gone>unixepoch()
      ORDER BY bm25(media_search,5.0,1.0),m.id LIMIT 60",
    )
    .bind(words)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect())
}
pub async fn search(
    Query(q): Query<crate::cinema::Search>,
) -> Result<Json<Vec<Value>>, StatusCode> {
    if !(2..=120).contains(&q.q.trim().chars().count()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    lookup(DB.get().ok_or(BAD)?, &q.q)
        .await
        .map(Json)
        .map_err(|_| BAD)
}

/// Prefer recent detail pages and retain room for books and fresh releases.
pub async fn suggestions() -> Vec<Value> {
    let Some(db) = DB.get() else { return vec![] };
    let rows:Vec<(String,Option<String>,Option<i64>)>=sqlx::query_as(
 "WITH picks AS (
 SELECT * FROM (SELECT id,card FROM media WHERE detailed=1 AND gone>unixepoch() ORDER BY gone DESC LIMIT 160)
 UNION SELECT * FROM (SELECT m.id,m.card FROM home_dates h JOIN media m ON m.id=h.id WHERE day>=date('now','start of month','-1 month') AND gone>unixepoch() ORDER BY day DESC LIMIT 80)
 UNION SELECT * FROM (SELECT id,card FROM media WHERE id LIKE '/works/%' AND gone>unixepoch() ORDER BY gone DESC LIMIT 60))
 SELECT p.card,h.day,coalesce(json_extract(a.value,'$.scores.critics'),json_extract(o.value,'$.critics')) FROM picks p LEFT JOIN home_dates h ON h.id=p.id
 LEFT JOIN answers a ON a.key='mdblist/'||json_extract(p.card,'$.imdb') AND a.gone>unixepoch()
 LEFT JOIN answers o ON o.key='omdb/'||json_extract(p.card,'$.imdb') AND o.gone>unixepoch()")
 .fetch_all(db).await.unwrap_or_default();
    rows.into_iter()
        .filter_map(|(s, day, critics)| {
            let mut v: Value = serde_json::from_str(&s).ok()?;
            v["home"] = json!(day);
            v["critics"] = json!(critics);
            v.as_object_mut()?.remove("credits");
            Some(v)
        })
        .collect()
}

pub async fn fill_details() {
    let Some(db) = DB.get() else { return };
    if crate::cinema::secret("REQUEST_TMDB_TOKEN").is_err() {
        return;
    }
    let ids:Vec<String>=sqlx::query_scalar("SELECT id FROM media WHERE detailed=0 AND gone>unixepoch() AND id LIKE 'tmdb:%' ORDER BY gone DESC LIMIT 80")
 .fetch_all(db).await.unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    let offset = (crate::known::now() as usize / 900 * 6) % ids.len();
    for key in ids.iter().cycle().skip(offset).take(ids.len().min(6)) {
        let mut parts = key.split(':').skip(1);
        if let (Some(kind), Some(id)) = (parts.next(), parts.next().and_then(|n| n.parse().ok()))
            && let Ok(v) = crate::titles::facts(kind, id).await
            && let Some(imdb) = v["imdb"].as_str()
        {
            let _ = crate::titles::ratings(
                axum::extract::Path(imdb.to_owned()),
                crate::known::Newest(false),
            )
            .await;
        }
    }
}
/// Use compact cards for browsing thousands of films. Load plots and full
/// credits through the existing detail route only when a title is opened.
pub async fn films() -> Vec<Value> {
    let Some(db) = DB.get() else { return vec![] };
    let rows:Vec<String>=sqlx::query_scalar(
    "SELECT json_remove(card,'$.overview','$.backdrop','$.credits') FROM media WHERE id GLOB 'tmdb:movie:*'
     AND gone>unixepoch() AND json_type(card,'$.poster')='text'
     ORDER BY detailed DESC,gone DESC,id LIMIT 5000")
     .fetch_all(db).await.unwrap_or_default();
    rows.into_iter()
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect()
}
pub async fn save_films(cards: Vec<Value>) -> Result<(), StatusCode> {
    let gone = crate::known::now() + 180 * 86400;
    save(
        DB.get().ok_or(BAD)?,
        cards.into_iter().map(|c| (c, gone, false)).collect(),
    )
    .await
    .map_err(|_| BAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn accent_prefix_updates_and_expiry() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        schema(&db).await.unwrap();
        let time = crate::known::now() + 60;
        let book = json!({"kind":"book","id":"/works/OL99W","title":"A Hole in the Sky","author":"Zoë Birch"});
        let movie = json!({"kind":"movie","id":"tmdb:movie:99","title":"A Hole in the Sky"});
        save(&db, vec![(book.clone(), time, false), (movie, time, false)])
            .await
            .unwrap();
        assert_eq!(lookup(&db, "hole sky").await.unwrap().len(), 2);
        assert_eq!(lookup(&db, "zoe bir").await.unwrap(), [book]);
        let card = detail(
            "movie/99",
            &json!({"card":{"title":"A Hole in the Sky"},"crew":[{"name":"Jules Adams"}]}),
        )
        .unwrap();
        save(&db, vec![(card, time, true)]).await.unwrap();
        assert_eq!(lookup(&db, "jul sky").await.unwrap().len(), 1);
        assert!(lookup(&db, "*()!").await.unwrap().is_empty());
        sqlx::query("UPDATE media SET gone=0")
            .execute(&db)
            .await
            .unwrap();
        tidy(&db).await.unwrap();
        assert!(lookup(&db, "hole").await.unwrap().is_empty());
    }
}
