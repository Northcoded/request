//! Household episode availability. A paused viewer takes precedence over a finished one.
//! Do not feed individual plays into the season cleanup worker.
use super::*;
use std::collections::BTreeMap;

fn position(people: &[Value], duration: Option<u64>) -> (&'static str, Option<f64>) {
    let mut best = 0f64;
    let mut paused = false;
    for p in people {
        let ticks = p["PlaybackPositionTicks"].as_u64().unwrap_or_default();
        let percent = p["PlayedPercentage"].as_f64().unwrap_or_default();
        if ticks > 0 || (p["Played"] != true && percent > 0. && percent < 100.) {
            paused = true;
            let fraction = match duration {
                Some(d) if d > 0 && ticks > 0 => ticks as f64 / d as f64,
                _ => percent / 100.,
            };
            if fraction < 1. {
                best = best.max(fraction)
            }
        }
    }
    if paused {
        ("resume", (best > 0.).then_some(best))
    } else if people.iter().any(|p| p["Played"] == true) {
        ("watched", None)
    } else if people.iter().any(|p| p["Played"] == false) {
        ("ready", None)
    } else {
        ("unknown", None)
    }
}

pub(super) async fn library(tmdb: i64, season: u32, name: &str) -> Result<Vec<Value>, StatusCode> {
    let matches = crate::cinema::look(crate::cinema::Search {
        q: name.into(),
        ..Default::default()
    })
    .await?;
    let mut rows = Vec::new();
    let key = tmdb.to_string();
    for item in crate::titles::list(&matches["items"]) {
        if item["kind"] == "tv"
            && item["tmdb"] == key
            && let Some(series) = item["id"].as_str().and_then(|s| s.strip_prefix("jf:"))
        {
            rows.extend(stream::seasons::numbered(series, season).await?);
        }
    }
    Ok(rows)
}

pub(super) fn numbers(item: &Value) -> Option<std::ops::RangeInclusive<u32>> {
    let n = u32::try_from(item["IndexNumber"].as_u64()?).ok()?;
    let end = u32::try_from(item["IndexNumberEnd"].as_u64().unwrap_or(n.into())).ok()?;
    (n > 0 && n <= end && end <= 999).then_some(n..=end)
}

pub(crate) async fn read(
    State(db): State<SqlitePool>,
    Path((tmdb, season)): Path<(i64, u32)>,
) -> Result<Json<Value>, StatusCode> {
    if !shows::enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    if tmdb <= 0 || !(1..=100).contains(&season) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let name:Option<String>=sqlx::query_scalar("SELECT name FROM show_subscriptions WHERE tmdb=?1 UNION ALL SELECT name FROM titles WHERE kind='season' AND tmdb=?1 LIMIT 1")
        .bind(tmdb).fetch_optional(&db).await.map_err(|_|DB)?;
    let name = match name {
        Some(n) => n,
        None => crate::titles::facts("tv", tmdb as u64).await?["card"]["title"]
            .as_str()
            .ok_or(UPSTREAM)?
            .to_owned(),
    };
    let mut result = BTreeMap::<u32, Value>::new();
    let mut incomplete = false;
    match library(tmdb, season, &name).await {
        Err(_) => incomplete = true,
        Ok(items) => {
            incomplete |= items.iter().any(|i| numbers(i).is_none());
            let ids: Vec<_> = items
                .iter()
                .filter_map(|i| i["Id"].as_str())
                .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                .collect();
            let history = stream::history(&ids, true).await.unwrap_or_default();
            for i in &items {
                let Some(id) = i["Id"].as_str() else { continue };
                let Some(range) = numbers(i) else { continue };
                let Json(v) = ready(id, true)?;
                let (state, progress) = position(
                    history.get(id).map_or(&[], |k| k.people.as_slice()),
                    i["RunTimeTicks"].as_u64(),
                );
                incomplete |= state == "unknown";
                for ep in range {
                    result.insert(ep,json!({"state":state,"progress":progress,"link":v["link"],"name":crate::titles::text(&i["Name"],140)}));
                }
            }
        }
    }
    let pending:Vec<(u32,i64)>=sqlx::query_as("SELECT e.episode,e.next_at FROM subscription_episodes e JOIN show_subscriptions s ON e.subscription=s.id WHERE s.tmdb=? AND e.season=? AND e.next_at IS NOT NULL UNION ALL SELECT g.episode,g.next_at FROM season_gaps g JOIN finales f ON f.id=g.request WHERE f.tmdb=?1 AND f.season=?2")
        .bind(tmdb).bind(season).fetch_all(&db).await.map_err(|_|DB)?;
    for (n, at) in pending {
        result
            .entry(n)
            .or_insert(json!({"state":"searching","retry":at}));
    }
    let prefix = format!("tv:{tmdb}:{season}:");
    // A long-running series can have more requests than the Downloads page displays.
    type Attempt = (i64, String, String, String, bool, bool);
    let attempts: Vec<Attempt> = sqlx::query_as(
        "SELECT a.id,a.subject,a.state,a.message,a.other,
            a.state='working' AND a.updated_at<unixepoch()-?2 AND f.id IS NULL
         FROM asks a LEFT JOIN follows f ON f.subject=a.subject WHERE a.subject GLOB ?1",
    )
    .bind(format!("{prefix}*"))
    .bind(asks::LOST)
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    for (id, key, state, message, other, interrupted) in attempts {
        if let Some(n) = key
            .strip_prefix(&prefix)
            .and_then(|s| s.parse::<u32>().ok())
        {
            let row = json!({"state":if interrupted {"failed"} else {&state},
                "message":if interrupted {"This one was interrupted."} else {&message},
                "other":other&&!interrupted,"ask":id});
            result.entry(n).or_insert(row);
        }
    }
    let lost:Vec<(u32,i64)>=sqlx::query_as("SELECT episode,id FROM titles WHERE kind='season' AND tmdb=? AND season=? AND episode IS NOT NULL AND lost")
        .bind(tmdb).bind(season).fetch_all(&db).await.map_err(|_|DB)?;
    for (n, id) in lost {
        if result.get(&n).is_none_or(|r| r["ask"].is_null()) {
            result.insert(n, json!({"state":"lost","lost":id}));
        }
    }
    Ok(Json(json!({"episodes":result,"incomplete":incomplete})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn household_progress() {
        let watched = json!({"Played":true});
        assert_eq!(position(&[], None), ("unknown", None));
        assert_eq!(
            position(std::slice::from_ref(&watched), None),
            ("watched", None)
        );
        assert_eq!(
            position(
                &[watched, json!({"Played":false,"PlaybackPositionTicks":10})],
                Some(40)
            ),
            ("resume", Some(0.25))
        );
        assert_eq!(
            numbers(&json!({"IndexNumber":2,"IndexNumberEnd":4})),
            Some(2..=4)
        );
        assert_eq!(numbers(&json!({"IndexNumber":2,"IndexNumberEnd":1})), None);
    }
}
