//! A rebuildable full-text catalogue of public cards, independent of availability.
use axum::{Json, extract::Query, http::StatusCode};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::sync::OnceLock;
pub(crate) static DB: OnceLock<SqlitePool> = OnceLock::new();
const BAD: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

async fn schema(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(
        "
    CREATE TABLE IF NOT EXISTS home_dates(id TEXT PRIMARY KEY,day TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS media (
      id TEXT PRIMARY KEY, title TEXT NOT NULL, people TEXT NOT NULL, card TEXT NOT NULL,
      gone INTEGER NOT NULL, detailed INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS film_order ON media(detailed DESC,gone DESC,id) WHERE id GLOB 'tmdb:movie:*';
    CREATE INDEX IF NOT EXISTS story_order ON media(detailed DESC,gone DESC,id);
    CREATE TABLE IF NOT EXISTS story_style(id TEXT PRIMARY KEY, model TEXT NOT NULL, labels TEXT NOT NULL);
    CREATE TRIGGER IF NOT EXISTS style_delete AFTER DELETE ON media BEGIN
        DELETE FROM story_style WHERE id=old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS style_refresh AFTER UPDATE OF card ON media
    WHEN json_extract(old.card,'$.overview','$.keywords') IS NOT json_extract(new.card,'$.overview','$.keywords') BEGIN
        DELETE FROM story_style WHERE id=old.id;
    END;
    CREATE TABLE IF NOT EXISTS plot_vectors(id TEXT PRIMARY KEY, model TEXT NOT NULL, code TEXT NOT NULL);
    CREATE TRIGGER IF NOT EXISTS plot_delete AFTER DELETE ON media BEGIN
        DELETE FROM plot_vectors WHERE id=old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS plot_refresh AFTER UPDATE OF card ON media
    WHEN json_extract(old.card,'$.overview','$.keywords') IS NOT json_extract(new.card,'$.overview','$.keywords') BEGIN
        DELETE FROM plot_vectors WHERE id=old.id;
    END;
    CREATE TABLE IF NOT EXISTS enrichment(id TEXT PRIMARY KEY, checked INTEGER NOT NULL);
    CREATE TRIGGER IF NOT EXISTS enrichment_delete AFTER DELETE ON media BEGIN
        DELETE FROM enrichment WHERE id=old.id;
    END;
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
    {
        card["studio"] = v["facts"]["studio"].clone();
        card["original"] = v["original"].clone();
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
    for (mut card, gone, detailed) in rows {
        // Provider IDs, never title similarity, establish identity. Normalise list variants.
        if matches!(card["kind"].as_str(), Some("movie" | "tv"))
            && let Some(n) = card["tmdb"]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0)
        {
            card["id"] = json!(format!(
                "tmdb:{}:{n}",
                card["kind"].as_str().unwrap_or_default()
            ));
            card["tmdb"] = json!(n.to_string());
            if let Some(obj) = card.as_object_mut() {
                obj.retain(|_, v| {
                    !v.is_null()
                        && !v.as_str().is_some_and(|s| s.trim().is_empty())
                        && !v.as_array().is_some_and(Vec::is_empty)
                });
            }
        }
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
            .chain(card["studio"].as_str())
            .chain(card["original"].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        sqlx::query(
            "INSERT INTO media(id,title,people,card,gone,detailed) VALUES(?,?,?,?,?,?)
           ON CONFLICT(id) DO UPDATE SET title=excluded.title,
            people=CASE WHEN excluded.people='' AND media.gone>unixepoch() THEN media.people ELSE excluded.people END,
            card=CASE WHEN media.gone>unixepoch()
                THEN json_patch(media.card,excluded.card) ELSE excluded.card END,
            gone=max(media.gone,excluded.gone),detailed=excluded.detailed
            WHERE media.gone<=unixepoch() OR excluded.detailed>media.detailed OR
             (excluded.detailed=media.detailed AND (excluded.gone>=media.gone OR (excluded.detailed=1 AND json_type(media.card,'$.people') IS NULL AND json_type(excluded.card,'$.people') IS NOT NULL)))",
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

// Keep attempted IDs across restarts. A failed provider lookup must yield its
// place to older films. A few places are reserved for household ratings.
pub async fn fill_details(house: &SqlitePool) {
    let Some(db) = DB.get() else { return };
    if crate::cinema::secret("REQUEST_TMDB_TOKEN").is_err() {
        return;
    }
    let rated: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM (SELECT 'tmdb:movie:'||tmdb AS id,updated FROM movie_ratings
         UNION ALL SELECT 'tmdb:movie:'||substr(key,12),updated FROM opinions
         WHERE action='rating' AND key GLOB 'movie:tmdb:*' UNION ALL SELECT 'tmdb:tv:'||substr(key,9),updated FROM opinions WHERE action='rating' AND key GLOB 'tv:tmdb:*') GROUP BY id ORDER BY max(updated) DESC LIMIT 5000",
    )
    .fetch_all(house)
    .await
    .unwrap_or_default();
    let mut ids: Vec<String> = sqlx::query_scalar(
        "SELECT r.value FROM json_each(?) r LEFT JOIN enrichment e ON e.id=r.value
        LEFT JOIN media m ON m.id=r.value
        WHERE e.checked IS NULL OR e.checked<unixepoch()-CASE WHEN m.detailed THEN 2592000 ELSE 86400 END ORDER BY e.checked,r.key LIMIT 3",
    )
    .bind(json!(rated).to_string())
    .fetch_all(db)
    .await
    .unwrap_or_default();
    let rest:Vec<String>=sqlx::query_scalar("SELECT m.id FROM media m LEFT JOIN enrichment e ON m.id=e.id
        WHERE m.gone>unixepoch() AND m.id GLOB 'tmdb:*'
        AND (e.checked IS NULL OR e.checked<unixepoch()-CASE WHEN m.detailed THEN 2592000 ELSE 86400 END)
        ORDER BY e.checked,m.detailed,m.rowid LIMIT 15").fetch_all(db).await.unwrap_or_default();
    for id in rest {
        if !ids.contains(&id) {
            ids.push(id)
        }
    }
    for key in ids.into_iter().take(12) {
        let mut parts = key.split(':').skip(1);
        let (Some(kind @ ("movie" | "tv")), Some(id)) = (
            parts.next(),
            parts.next().and_then(|s| s.parse::<u64>().ok()),
        ) else {
            continue;
        };
        let _ = sqlx::query("INSERT OR REPLACE INTO enrichment VALUES(?,unixepoch())")
            .bind(&key)
            .execute(db)
            .await;
        if let Ok(v) = crate::titles::facts(kind, id).await {
            // Cache hits need indexing too, including records from earlier versions.
            if let Some(card) = detail(&format!("{kind}/{id}"), &v) {
                let _ = save(db, vec![(card, crate::known::now() + 180 * 86400, true)]).await;
            }
            if let Some(imdb) = v["imdb"].as_str() {
                let _ = crate::titles::ratings(
                    axum::extract::Path(imdb.to_owned()),
                    crate::known::Newest(false),
                )
                .await;
            }
        }
    }
    let _ = tidy(db).await;
}
/// Use compact cards for browsing thousands of films. Load plots and full
/// credits through the existing detail route only when a title is opened.
pub async fn films() -> Vec<Value> {
    let Some(db) = DB.get() else { return vec![] };
    let rows:Vec<String>=sqlx::query_scalar(
    "SELECT json_patch(json_remove(card,'$.overview','$.backdrop','$.credits'),json_object('plotCode',v.code))
     FROM media m LEFT JOIN plot_vectors v ON v.id=m.id AND v.model=? WHERE m.id GLOB 'tmdb:movie:*'
     AND gone>unixepoch() AND json_type(card,'$.poster')='text'
     ORDER BY detailed DESC,gone DESC,m.id LIMIT 5000").bind(crate::discovery::semantic::model())
     .fetch_all(db).await.unwrap_or_default();
    rows.into_iter()
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect()
}
/// Keep each medium represented. The client joins these public cards to its active profile.
pub async fn connections() -> Result<Json<Value>, StatusCode> {
    let db = DB.get().ok_or(BAD)?;
    let mut items = Vec::<Value>::new();
    for pattern in ["tmdb:movie:*", "tmdb:tv:*", "/works/*"] {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT json_patch(json_remove(m.card,'$.overview','$.backdrop','$.credits'),
           json_object('plotCode',v.code,'style',json(s.labels)))
         FROM media m LEFT JOIN plot_vectors v ON v.id=m.id AND v.model=?
         LEFT JOIN story_style s ON s.id=m.id AND s.model=?
         WHERE m.id GLOB ? AND m.gone>unixepoch() AND json_type(m.card,'$.poster')='text'
         ORDER BY m.detailed DESC,m.gone DESC,m.id LIMIT 1200",
        )
        .bind(crate::discovery::semantic::model())
        .bind(crate::discovery::style::model())
        .bind(pattern)
        .fetch_all(db)
        .await
        .map_err(|_| BAD)?;
        items.extend(
            rows.into_iter()
                .filter_map(|s| serde_json::from_str::<Value>(&s).ok()),
        );
    }
    Ok(Json(
        json!({"items":items,"style":crate::discovery::style::status(),"semantic":crate::discovery::semantic::status()}),
    ))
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
    async fn corrections_keep_art_and_remakes_separate() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        schema(&db).await.unwrap();
        let time = crate::known::now() + 3600;
        let old = json!({"kind":"movie","tmdb":"0099","id":"other","title":"Wrong","poster":"art","minutes":112});
        let fixed=detail("movie/99",&json!({"card":{"title":"Fixed","poster":null},"original":"Rêve","facts":{"studio":"Sunrise"},"crew":[{"id":1,"name":"Jules","jobs":"Writer"}]})).unwrap();
        let remake = json!({"kind":"movie","tmdb":"100","title":"Fixed","year":2010});
        save(
            &db,
            vec![
                (old, time, false),
                (fixed, time, true),
                (remake, time, false),
            ],
        )
        .await
        .unwrap();
        assert!(lookup(&db, "wrong").await.unwrap().is_empty());
        assert_eq!(lookup(&db, "fixed").await.unwrap().len(), 2);
        let hits = lookup(&db, "reve sun jul").await.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["poster"], "art");
        assert_eq!(hits[0]["minutes"], 112);
    }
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
