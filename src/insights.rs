//! Household discovery and playback signals. No playback URLs or account credentials.
use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::collections::HashMap;

const ERROR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub async fn seen(
    State(db): State<SqlitePool>,
    Json(keys): Json<Vec<String>>,
) -> Result<StatusCode, StatusCode> {
    if keys.len() > 100
        || keys.iter().any(|k| {
            k.len() > 1600
                || !matches!(k.split_once(':'),Some(("movie"|"tv"|"book",v)) if !v.is_empty())
        })
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = db.begin().await.map_err(|_| ERROR)?;
    sqlx::query(
        "INSERT INTO impressions(key) SELECT DISTINCT value FROM json_each(?) WHERE true
    ON CONFLICT(key) DO UPDATE SET seen=unixepoch(),visits=min(visits+1,1000) WHERE seen<unixepoch()-3600",
    )
    .bind(json!(keys).to_string())
    .execute(&mut *tx)
    .await
    .map_err(|_| ERROR)?;
    sqlx::query(
        "DELETE FROM impressions WHERE seen<unixepoch()-7776000 OR rowid IN
    (SELECT rowid FROM impressions ORDER BY seen DESC LIMIT -1 OFFSET 10000)",
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| ERROR)?;
    tx.commit().await.map_err(|_| ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn feed(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let seen:Vec<String>=sqlx::query_scalar("SELECT key FROM impressions WHERE seen>=unixepoch()-7776000 ORDER BY seen DESC LIMIT 10000")
        .fetch_all(&db).await.map_err(|_|ERROR)?;
    let watched:Vec<String>=sqlx::query_scalar("SELECT DISTINCT CASE WHEN t.kind='movie' THEN 'movie' ELSE 'tv' END||':tmdb:'||t.tmdb
        FROM watched w JOIN titles t ON t.kind=w.kind AND t.id=w.title_id WHERE t.tmdb IS NOT NULL UNION SELECT 'movie:tmdb:'||tmdb FROM film_history")
        .fetch_all(&db).await.map_err(|_|ERROR)?;
    let uhd:Vec<String>=sqlx::query_scalar("SELECT CASE WHEN u.kind='movie' THEN 'movie' ELSE 'tv' END||':tmdb:'||u.tmdb
    FROM first_uhd u WHERE available>=unixepoch()-2592000 AND EXISTS
    (SELECT 1 FROM titles t WHERE t.kind=u.kind AND t.tmdb=u.tmdb AND state='available' AND NOT lost AND quality='2160p' AND item IS NOT NULL)
    ORDER BY available DESC LIMIT 60").fetch_all(&db).await.map_err(|_|ERROR)?;
    Ok(Json(
        json!({"watched":watched,"seen":seen,"uhd":uhd,"cards":crate::local::suggestions().await}),
    ))
}

pub async fn health(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let issues:Vec<(String,String,Option<i64>,Option<i64>)>=sqlx::query_as(
        "SELECT t.name,CASE WHEN t.lost THEN 'Source lost' WHEN t.state='repairing' THEN 'Repairing'
         WHEN p.worked=0 THEN 'Stream check failed' ELSE 'Waiting for Jellyfin' END,t.season,t.episode
         FROM titles t LEFT JOIN (SELECT transfer,min(worked) AS worked FROM playback_samples GROUP BY transfer) p ON p.transfer=t.transfer
         WHERE t.lost OR t.state='repairing' OR p.worked=0 OR (t.state='available' AND t.item IS NULL)
         UNION ALL SELECT s.name,'Missing episode',e.season,e.episode FROM subscription_episodes e
         JOIN show_subscriptions s ON s.id=e.subscription WHERE e.next_at IS NOT NULL
         UNION ALL SELECT f.name,'Missing episode',f.season,g.episode FROM season_gaps g
         JOIN finales f ON f.id=g.request WHERE g.next_at IS NOT NULL ORDER BY 1,3,4")
         .fetch_all(&db).await.map_err(|_|ERROR)?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM titles WHERE state='available' AND NOT lost AND item IS NOT NULL",
    )
    .fetch_one(&db)
    .await
    .map_err(|_| ERROR)?;
    Ok(Json(json!({"linked":count,"issues":issues})))
}

// Keep telemetry off the streaming path. A failed probe supersedes an earlier
// success until the next successful check. No extra weight for repeated seeks.
pub fn sample(db: &SqlitePool, transfer: i64, file: i64, worked: bool) {
    let db = db.clone();
    tokio::spawn(async move {
        let _=sqlx::query("INSERT INTO playback_samples(transfer,file,source,worked)
            SELECT d.id,?,coalesce((SELECT source FROM movie_choices WHERE hash=substr(d.fingerprint,4)
            ORDER BY updated_at DESC LIMIT 1),''),? FROM debrid_transfers d WHERE d.id=? AND d.media_type!='audiobook'
            ON CONFLICT(transfer,file) DO UPDATE SET worked=excluded.worked,checked=unixepoch(),source=excluded.source
            WHERE worked<>excluded.worked OR checked<unixepoch()-3600")
            .bind(file).bind(worked).bind(transfer).execute(&db).await;
    });
}
pub async fn reliability(db: &SqlitePool) -> HashMap<String, i64> {
    // Two virtual successes and one miss keep small samples close to neutral.
    sqlx::query_as::<_, (String, i64)>(
        "SELECT source, (sum(worked)+2)*100/(count(*)+3) FROM
        (SELECT source, min(worked) AS worked FROM playback_samples
         WHERE checked>unixepoch()-7776000 AND source<>'' GROUP BY source,transfer)
        GROUP BY source HAVING count(*)>=2",
    )
    .fetch_all(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .collect()
}

pub async fn pass(db: &SqlitePool) -> u64 {
    let _=sqlx::query("INSERT OR IGNORE INTO first_uhd(kind,tmdb,available)
       SELECT DISTINCT kind,tmdb,unixepoch() FROM titles WHERE state='available' AND item IS NOT NULL AND NOT lost
       AND quality='2160p' AND tmdb IS NOT NULL").execute(db).await;
    let _ = sqlx::query("DELETE FROM playback_samples WHERE checked<unixepoch()-7776000")
        .execute(db)
        .await;
    // Cycle through untested and oldest files first. Never initiate a repair
    // based solely on this check. Outages can affect many titles at once.
    if crate::debrid::movies::enabled() {
        let files:Vec<(i64,i64)>=sqlx::query_as("WITH files AS (
         SELECT transfer_id AS id,file_id AS file FROM stream_movies WHERE state='available'
         UNION ALL SELECT s.transfer_id,e.file_id FROM stream_seasons s
         JOIN stream_episodes e ON e.season_id=s.id WHERE s.state='available')
         SELECT f.id,f.file FROM files f LEFT JOIN playback_samples p ON p.transfer=f.id AND p.file=f.file
         WHERE p.checked IS NULL OR p.checked<unixepoch()-86400 ORDER BY p.checked LIMIT 3")
         .fetch_all(db).await.unwrap_or_default();
        for (id, file) in files {
            let _ = crate::debrid::relay::reachable(db, id, file).await;
        }
    }
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        crate::local::fill_details(db),
    )
    .await;
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        crate::deep::expand(db, false),
    )
    .await;
    900
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn counts_each_release_once_and_ages_out_bad_data() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE playback_samples(source,transfer,worked,checked);
 INSERT INTO playback_samples VALUES
 ('good',1,1,unixepoch()),('good',1,1,unixepoch()),('good',2,1,unixepoch()),
 ('bad',3,0,unixepoch()),('bad',4,0,unixepoch()),
 ('new',5,1,unixepoch()),('new',6,0,0);",
        )
        .execute(&db)
        .await
        .unwrap();
        let scores = reliability(&db).await;
        assert_eq!(scores["good"], 80);
        assert_eq!(scores["bad"], 40);
        assert!(!scores.contains_key("new"));
    }

    #[tokio::test]
    async fn newly_linked_uhd_does_not_reset_on_refresh() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE titles(kind,tmdb,state,item,lost,quality,at);
        CREATE TABLE movie_choices(hash);
        CREATE TABLE debrid_transfers(id INTEGER PRIMARY KEY);
        INSERT INTO titles VALUES ('movie',1,'available','old',0,'2160p',42),
        ('movie',2,'available',NULL,0,'2160p',42),('movie',3,'available','hd',0,'1080p',42);",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0033_discovery.sql"))
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("UPDATE titles SET item='new' WHERE tmdb=2")
            .execute(&db)
            .await
            .unwrap();
        pass(&db).await;
        let rows: Vec<(i64, i64)> =
            sqlx::query_as("SELECT tmdb,available FROM first_uhd ORDER BY tmdb")
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], (1, 42));
        assert!(rows[1].1 > 42);
    }
}
