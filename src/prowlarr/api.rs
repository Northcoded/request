//! Prowlarr status and test search for Settings. Never returns addresses, keys or raw errors.
use super::{AUDIOBOOKS, MOVIES, OVERALL, Prowlarr, Search, TV, Trouble, score, short};
use axum::{Json, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

fn offline(trouble: Trouble) -> Value {
    json!({"configured":trouble!=Trouble::NotSet,"connected":false,
        "message":trouble.message(),"indexers":[],"health":[]})
}

/// Health text is written by Prowlarr. Drop anything that carries an address or a key.
fn health(rows: &Value) -> Vec<Value> {
    rows.as_array()
        .into_iter()
        .flatten()
        .take(20)
        .map(|row| {
            let raw = short(row["message"].as_str().unwrap_or(""), 300);
            let low = raw.to_lowercase();
            let private = low.contains("://") || low.contains("apikey") || low.contains("passkey");
            let message = if raw.is_empty() || private {
                format!(
                    "{} needs attention. Open Prowlarr for details.",
                    short(row["source"].as_str().unwrap_or("Prowlarr"), 60)
                )
            } else {
                raw
            };
            json!({"level":if row["type"]=="error"{"error"}else{"warning"},"message":message})
        })
        .collect()
}

pub(crate) async fn status() -> Json<Value> {
    let client = match Prowlarr::new() {
        Ok(c) => c,
        Err(e) => return Json(offline(e)),
    };
    let checks = async {
        tokio::try_join!(
            client.json("api/v1/system/status", &[]),
            client.indexers(true),
            client.json("api/v1/health", &[]),
        )
    };
    let (system, indexers, problems) =
        match tokio::time::timeout(Duration::from_secs(12), checks).await {
            Ok(Ok(found)) => found,
            Ok(Err(e)) => return Json(offline(e)),
            Err(_) => return Json(offline(Trouble::Slow)),
        };
    let approved = crate::debrid::movies::approved_indexers().unwrap_or_default();
    let rows: Vec<_> = indexers
        .iter()
        .map(|i| {
            let state = if !i.enabled {
                "off"
            } else if i.paused.is_some() {
                "failing"
            } else {
                "ready"
            };
            let uses: Vec<_> = [("Movies", MOVIES), ("TV", TV), ("Audiobooks", AUDIOBOOKS)]
                .into_iter()
                .filter(|(_, c)| i.covers(*c))
                .map(|(name, _)| name)
                .collect();
            json!({"id":i.id,"name":i.name,"state":state,"until":i.paused,
                "kind":if i.torrent{"torrent"}else{"usenet"},"uses":uses,
                "by_id":i.by_id(),"approved":approved.contains(&i.id),
                "private":i.private,"redirects":i.torrent&&!i.private&&i.redirect})
        })
        .collect();
    Json(
        json!({"configured":true,"connected":true,"message":"Connected to Prowlarr.",
        "version":system["version"].as_str().map(|v|short(v,30)),
        "movies_ready":!approved.is_empty(),
        "indexers":rows,"health":health(&problems)}),
    )
}

/// Whether movies and shows can be searched for right now, in one sentence.
pub(crate) async fn check() -> (&'static str, String) {
    let approved = crate::debrid::movies::approved_indexers().unwrap_or_default();
    let client = match Prowlarr::new() {
        Ok(c) => c,
        Err(Trouble::NotSet) => return ("off", Trouble::NotSet.message().into()),
        Err(e) => return ("bad", e.message().into()),
    };
    let indexers = match tokio::time::timeout(Duration::from_secs(12), client.indexers(false)).await
    {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => return ("bad", e.message().into()),
        Err(_) => return ("bad", Trouble::Slow.message().into()),
    };
    if approved.is_empty() {
        let why = "Connected, but no indexer is approved for movies and shows. Add MOVIE_INDEXERS.";
        return ("off", why.into());
    }
    let mine: Vec<_> = indexers
        .iter()
        .filter(|i| approved.contains(&i.id))
        .collect();
    let fine = mine
        .iter()
        .filter(|i| i.enabled && i.paused.is_none())
        .count();
    match (fine, mine.len()) {
        (_, 0) => (
            "bad",
            "None of the indexers in MOVIE_INDEXERS exists in Prowlarr any more.".into(),
        ),
        (0, n) => (
            "bad",
            format!("Connected, but none of your {n} indexers answers. Open Prowlarr to see why."),
        ),
        (a, n) if a == n => (
            "ok",
            format!("Connected. All {n} of your indexers are ready."),
        ),
        (a, n) => (
            "ok",
            format!("Connected. {a} of your {n} indexers are ready, the rest are failing or off."),
        ),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Test {
    kind: String,
}
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) async fn test(Json(input): Json<Test>) -> Result<Json<Value>, StatusCode> {
    // Fixed public-domain titles, so this button can never become a free-form search.
    let (search, label) = match input.kind.as_str() {
        "movies" => (
            Search::Movie(score::Wanted {
                title: "Night of the Living Dead".into(),
                year: 1968,
                tmdb: Some(10331),
                imdb: Some(63350),
                minutes: Some(96),
                quality: None,
            }),
            "Night of the Living Dead (1968)",
        ),
        "tv" => (
            Search::Season(super::season::Season {
                titles: vec!["The Beverly Hillbillies".into()],
                season: 1,
                episodes: (1..=36).collect(),
                ..Default::default()
            }),
            "The Beverly Hillbillies, season 1",
        ),
        "audiobooks" => (
            Search::Audiobook("Alice in Wonderland".into()),
            "Alice in Wonderland",
        ),
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        *last = Some(Instant::now());
    }
    let approved = crate::debrid::movies::approved_indexers().unwrap_or_default();
    let only = (search.category() != AUDIOBOOKS).then_some(approved.as_slice());
    if only.is_some_and(<[u32]>::is_empty) {
        return Ok(Json(json!({"ok":false,"title":label,"indexers":[],
            "message":"No movie and TV indexers are approved yet. Add their IDs to MOVIE_INDEXERS."})));
    }
    let started = Instant::now();
    let result = match Prowlarr::new() {
        Ok(client) => client.search(search, only, OVERALL).await,
        Err(e) => Err(e),
    };
    Ok(Json(match result {
        Err(e) => json!({"ok":false,"title":label,"message":e.message(),"indexers":[]}),
        Ok(found) => {
            let rows: Vec<_> = found
                .reports
                .iter()
                .map(|r| json!({"name":r.name,"found":r.found,"problem":r.note()}))
                .collect();
            let message = if rows.is_empty() {
                "No enabled indexer covers this category.".to_owned()
            } else {
                format!(
                    "{} suitable result{} in {:.1} seconds.",
                    found.releases.len(),
                    if found.releases.len() == 1 { "" } else { "s" },
                    started.elapsed().as_secs_f32()
                )
            };
            json!({"ok":!rows.is_empty()&&found.reports.iter().any(|r|r.trouble.is_none()),
                "title":label,"message":message,"indexers":rows})
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn health_hides_addresses() {
        let rows = health(&json!([
            {"source":"IndexerStatusCheck","type":"warning","message":"Indexers unavailable: One"},
            {"source":"ProxyCheck","type":"error","message":"Failed http://h/?apikey=secret"}]));
        assert_eq!(rows[0]["message"], "Indexers unavailable: One");
        assert!(!rows[1].to_string().contains("secret"));
        assert_eq!(rows[1]["level"], "error");
    }
}
