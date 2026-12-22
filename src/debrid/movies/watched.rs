//! Notices when something Request added has been watched, and offers to clear it out. Never clears it by itself.
use super::*;
use crate::push::{self, To};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicI64, Ordering},
};

/// Jellyfin calls a film watched with ten minutes left. Let the credits roll first.
const SETTLE: i64 = 45 * 60;
/// How often Jellyfin is asked, in seconds.
const EVERY: i64 = 600;

type Id = (&'static str, i64);
/// Everything ready to play that Jellyfin has an ID for: Request's own number, title, season and TMDB ID.
struct Title {
    id: Id,
    item: String,
    name: String,
    show: Option<(i64, u32)>,
}
async fn titles(db: &SqlitePool) -> Result<Vec<Title>, sqlx::Error> {
    let movies: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id,title,jellyfin_item_id FROM stream_movies WHERE state='available' AND jellyfin_item_id IS NOT NULL",
    )
    .fetch_all(db)
    .await?;
    let seasons: Vec<(i64, String, String, i64, u32)> = sqlx::query_as(
        "SELECT id,title,jellyfin_item_id,tmdb,season FROM stream_seasons WHERE state='available' AND jellyfin_item_id IS NOT NULL",
    )
    .fetch_all(db)
    .await?;
    Ok(movies
        .into_iter()
        .map(|(id, name, item)| Title {
            id: ("movie", id),
            item,
            name,
            show: None,
        })
        .chain(seasons.into_iter().map(|(id, name, item, tmdb, n)| Title {
            id: ("season", id),
            item,
            name,
            show: Some((tmdb, n)),
        }))
        .collect())
}

/// Watched by someone, and nobody else is partway through.
fn finished(people: &[&Value]) -> bool {
    let partway = |d: &Value| {
        d["PlaybackPositionTicks"].as_i64().unwrap_or_default() > 0
            || (d["Played"] != true
                && d["PlayedPercentage"]
                    .as_f64()
                    .is_some_and(|p| p > 0.0 && p < 100.0))
    };
    people.iter().any(|d| d["Played"] == true) && !people.iter().any(|d| partway(d))
}

/// Called from the loop that follows requests.
pub(super) async fn check(db: &SqlitePool) {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    if NEXT.load(Ordering::Relaxed) > now {
        return;
    }
    let every = std::env::var("REQUEST_WATCHED_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(EVERY)
        .max(1);
    NEXT.store(now + every, Ordering::Relaxed);
    mend(db).await;
    let Ok(all) = titles(db).await else { return };
    // An answer with gaps says nothing, so everything stays as it was.
    let mut data: HashMap<String, Vec<Value>> = HashMap::new();
    if !all.is_empty() {
        let items: Vec<&str> = all.iter().map(|t| t.item.as_str()).collect();
        match stream::watched(&items).await {
            Ok(found) => data = found,
            Err(_) => return,
        }
    }
    let done: HashSet<Id> = all
        .iter()
        .filter(|t| {
            data.get(&t.item)
                .is_some_and(|d| finished(&d.iter().collect::<Vec<_>>()))
        })
        .map(|t| t.id)
        .collect();
    // Jellyfin may leave one out while it scans. That says nothing about it.
    let judged: HashSet<Id> = all
        .iter()
        .filter(|t| data.contains_key(&t.item))
        .map(|t| t.id)
        .collect();
    if note(db, &all, &judged, &done).await.is_err() {
        return;
    }
    let settle = if every < 60 { every } else { SETTLE };
    let ready: Vec<(String, i64)> = sqlx::query_as(
        "UPDATE watched SET offered_at=unixepoch() WHERE offered_at IS NULL AND kept=0 AND seen_at<=unixepoch()-?
         RETURNING kind,title_id",
    )
    .bind(settle)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    let ready: Vec<&Title> = all
        .iter()
        .filter(|t| ready.iter().any(|(k, id)| (k.as_str(), *id) == t.id))
        .collect();
    if let Some(message) = message(&ready).await {
        push::post(db, To::Everyone, message);
    }
}
/// Looks again at a few titles that had trouble. One bad moment at Jellyfin or TorBox must not
/// leave a title marked as broken until someone happens to ask for it.
async fn mend(db: &SqlitePool) {
    let due: Vec<(String, i64)> = sqlx::query_as(
        "SELECT * FROM (SELECT 'movie',id,updated_at AS at FROM stream_movies WHERE state IN ('preparing','repairing')
         UNION ALL SELECT 'season',id,updated_at FROM stream_seasons WHERE state IN ('preparing','repairing'))
         WHERE at<unixepoch()-300 ORDER BY at LIMIT 4",
    )
    .fetch_all(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(kind, id, _): (String, i64, i64)| (kind, id))
    .collect();
    for (kind, id) in due {
        // Each look records what it found.
        if kind == "movie" {
            let _ = stream::look(db, id).await;
        } else {
            let _ = stream::seasons::look(db, id).await;
        }
    }
}
/// Remembers what is newly watched, and forgets what was set back to unwatched or cleared out.
async fn note(
    db: &SqlitePool,
    all: &[Title],
    judged: &HashSet<Id>,
    done: &HashSet<Id>,
) -> Result<(), sqlx::Error> {
    let known: Vec<(String, i64)> = sqlx::query_as("SELECT kind,title_id FROM watched")
        .fetch_all(db)
        .await?;
    for (kind, id) in known {
        // A title being repaired is missing from the list for a while. That changes nothing.
        let unwatched = all.iter().any(|t| {
            t.id.0 == kind && t.id.1 == id && judged.contains(&t.id) && !done.contains(&t.id)
        });
        if unwatched {
            sqlx::query("DELETE FROM watched WHERE kind=? AND title_id=?")
                .bind(kind)
                .bind(id)
                .execute(db)
                .await?;
        }
    }
    for (kind, id) in done {
        sqlx::query("INSERT OR IGNORE INTO watched(kind,title_id) VALUES(?,?)")
            .bind(kind)
            .bind(id)
            .execute(db)
            .await?;
    }
    Ok(())
}
async fn message(ready: &[&Title]) -> Option<Value> {
    let url = "/?open=finished";
    match ready {
        [] => None,
        [one] => {
            let (name, card) = match one.show {
                Some((tmdb, n)) => (
                    format!("{}, season {n}", one.name),
                    crate::titles::card("tv", tmdb as u64).await,
                ),
                None => (one.name.clone(), Value::Null),
            };
            Some(json!({"title":format!("Finished with {name}?"),
                "body":"Tap to clear it out, or keep it.",
                "tag":format!("watched:{}:{}", one.id.0, one.id.1),"url":url,
                "icon":card["poster"],"image":card["backdrop"]}))
        }
        many => Some(
            json!({"title":format!("Finished with these {}?", many.len()),
            "body":many.iter().take(3).map(|t|t.name.as_str()).collect::<Vec<_>>().join(", "),
            "tag":"watched","url":url}),
        ),
    }
}

/// What has been offered and not yet answered.
pub(super) async fn offered(db: &SqlitePool) -> Result<HashSet<(String, i64)>, StatusCode> {
    Ok(
        sqlx::query_as("SELECT kind,title_id FROM watched WHERE offered_at IS NOT NULL AND kept=0")
            .fetch_all(db)
            .await
            .map_err(|_| DB)?
            .into_iter()
            .collect(),
    )
}
pub(super) async fn forget(db: &SqlitePool, kind: &str, id: i64) {
    let _ = sqlx::query("DELETE FROM watched WHERE kind=? AND title_id=?")
        .bind(kind)
        .bind(id)
        .execute(db)
        .await;
}
pub(crate) async fn keep(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, StatusCode> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let kept = sqlx::query("UPDATE watched SET kept=1 WHERE kind=? AND title_id=?")
        .bind(kind)
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    if kept.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({"message":"Kept."})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_everyone_who_started() {
        let done = json!({"Played":true,"PlaybackPositionTicks":0});
        let never = json!({"Played":false,"PlaybackPositionTicks":0});
        let midfilm = json!({"Played":false,"PlaybackPositionTicks":9000});
        let midseason = json!({"Played":false,"PlayedPercentage":40.0});
        let again = json!({"Played":true,"PlaybackPositionTicks":9000});
        assert!(finished(&[&done]) && finished(&[&never, &done]));
        for people in [
            vec![&never],
            vec![&done, &midfilm],
            vec![&done, &midseason],
            vec![&again],
            vec![],
        ] {
            assert!(!finished(&people), "{people:?}");
        }
    }
}
