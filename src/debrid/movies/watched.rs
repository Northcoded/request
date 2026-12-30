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
        "SELECT id,title,jellyfin_item_id,tmdb,season FROM stream_seasons WHERE episode=0 AND state='available' AND jellyfin_item_id IS NOT NULL",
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
    synchronize(db).await;
    let Ok(all) = titles(db).await else { return };
    // An answer with gaps says nothing, so everything stays as it was.
    let mut data: HashMap<String, stream::Known> = HashMap::new();
    if !all.is_empty() {
        let items: Vec<&str> = all.iter().map(|t| t.item.as_str()).collect();
        match stream::watched(&items).await {
            Ok(found) => data = found,
            Err(_) => return,
        }
    }
    introduce(db, &all, &data).await;
    let done: HashSet<Id> = all
        .iter()
        .filter(|t| {
            data.get(&t.item)
                .is_some_and(|d| finished(&d.people.iter().collect::<Vec<_>>()))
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
         AND NOT EXISTS(SELECT 1 FROM titles t WHERE t.kind=watched.kind AND t.id=watched.title_id AND t.kept=1)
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
    // A finished season may have another one after it.
    let next = match ready.as_slice() {
        [one] => match super::Title::one(db, one.id.0, one.id.1).await {
            Ok(title) => done::following(db, &title).await.map(|n| n.season),
            Err(_) => None,
        },
        _ => None,
    };
    if let Some(message) = message(&ready, next).await {
        push::post(db, To::Everyone, message);
    }
}
/// Movies from before Request kept their real name and TMDB number learn them from Jellyfin.
async fn introduce(db: &SqlitePool, all: &[Title], data: &HashMap<String, stream::Known>) {
    for title in all.iter().filter(|t| t.id.0 == "movie") {
        if let Some(known) = data.get(&title.item)
            && let (Some(name), Some(tmdb)) = (&known.name, known.tmdb)
        {
            let _ = sqlx::query(
                "UPDATE stream_movies SET name=coalesce(name,?),tmdb=? WHERE id=? AND tmdb IS NULL",
            )
            .bind(name)
            .bind(tmdb)
            .bind(title.id.1)
            .execute(db)
            .await;
        }
    }
}
/// Rotate through older ready links without playing anything or renewing TorBox files.
async fn synchronize(db: &SqlitePool) {
    let due:Vec<(String,i64)>=sqlx::query_as(
        "SELECT kind,id FROM (SELECT 'movie' kind,id,updated_at FROM stream_movies WHERE state='available'
         UNION ALL SELECT 'season',id,updated_at FROM stream_seasons WHERE state='available') t
         WHERE updated_at<unixepoch()-3600 AND NOT EXISTS (SELECT 1 FROM lost l WHERE l.kind=t.kind AND l.title_id=t.id)
         ORDER BY updated_at,kind,id LIMIT 4")
        .fetch_all(db).await.unwrap_or_default();
    for (kind, id) in due {
        if kind == "movie" {
            let _ = stream::inspect(db, id, true).await;
        } else if shows::enabled() {
            let _ = stream::seasons::inspect(db, id, true).await;
        }
    }
}
/// Looks again at a few titles that had trouble. One bad moment at Jellyfin or TorBox must not
/// leave a title marked as broken until someone happens to ask for it.
async fn mend(db: &SqlitePool) {
    let due: Vec<(String, i64)> = sqlx::query_as(
        "SELECT * FROM (SELECT 'movie' AS kind,id,updated_at AS at FROM stream_movies WHERE state IN ('preparing','repairing')
         UNION ALL SELECT 'season',id,updated_at FROM stream_seasons WHERE state IN ('preparing','repairing')) due
         WHERE at<unixepoch()-300 AND NOT EXISTS(SELECT 1 FROM lost l WHERE l.kind=due.kind AND l.title_id=due.id)
         ORDER BY at LIMIT 4",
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
async fn message(ready: &[&Title], next: Option<u32>) -> Option<Value> {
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
                "body":match next {
                    Some(n) => format!("Tap to go on to season {n}, clear it out or keep it."),
                    None => "Tap to clear it out, or keep it.".into(),
                },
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
        sqlx::query_as(
            "SELECT kind,title_id FROM watched WHERE offered_at IS NOT NULL AND kept=0
             AND NOT EXISTS(SELECT 1 FROM titles t WHERE t.kind=watched.kind AND t.id=watched.title_id AND t.kept=1)",
        )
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
/// Ends the offer to clear it out. True when there was one.
pub(super) async fn keep(db: &SqlitePool, kind: &str, id: i64) -> Result<bool, StatusCode> {
    let offered: Option<bool> = sqlx::query_scalar(
        "UPDATE watched SET kept=1 WHERE kind=? AND title_id=? RETURNING offered_at IS NOT NULL",
    )
    .bind(kind)
    .bind(id)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    Ok(offered.unwrap_or(false))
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
