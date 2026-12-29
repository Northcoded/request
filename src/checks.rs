//! One look at every connection movies, TV and ratings need, in words a person can act on.
//! Reads only. Addresses and keys never appear in an answer.
use axum::{Json, http::StatusCode};
use serde_json::{Value, json};

use std::{sync::Mutex, time::Instant};
static LAST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
fn remember(rows: &[Value]) {
    let names = rows
        .iter()
        .filter(|v| v["state"] == "bad")
        .filter_map(|v| v["name"].as_str().map(str::to_owned))
        .collect();
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), names));
}
pub(crate) fn last() -> (Option<u64>, Vec<String>) {
    LAST.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|(at, names)| (Some(at.elapsed().as_secs()), names.clone()))
        .unwrap_or_default()
}

fn row(name: &str, state: &str, message: impl Into<String>) -> Value {
    json!({"name":name,"state":state,"message":message.into()})
}
fn set(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| !v.trim().is_empty())
}

async fn torbox() -> Value {
    let name = "TorBox";
    if !crate::debrid::enabled() {
        return row(name, "off", "Turned off. Set ENABLE_TORBOX to true.");
    }
    if !crate::debrid::configured() {
        return row(name, "bad", "No key reached Request. Set TORBOX_API_KEY.");
    }
    match crate::debrid::reachable().await {
        Ok(()) => match crate::debrid::movies::lost::vanished() {
            None => row(name, "ok", "Connected."),
            Some((missing, all)) => row(
                name,
                "bad",
                format!(
                    "Connected, but {missing} of the {all} titles Request added aren't in this account. Is this the right API key?"
                ),
            ),
        },
        Err(StatusCode::TOO_MANY_REQUESTS) => row(
            name,
            "bad",
            "TorBox is limiting requests. Wait a few minutes.",
        ),
        Err(StatusCode::SERVICE_UNAVAILABLE | StatusCode::FAILED_DEPENDENCY) => {
            row(name, "bad", "TorBox refused the key, or is down right now.")
        }
        Err(_) => row(name, "bad", "TorBox can't be reached."),
    }
}

async fn tmdb() -> Value {
    let name = "TMDB";
    if !set("REQUEST_TMDB_TOKEN") {
        return row(
            name,
            "bad",
            "No token reached Request. Titles, posters and TV seasons need it.",
        );
    }
    if crate::titles::test_tmdb().await {
        row(name, "ok", "Titles, posters and cast are working.")
    } else {
        row(name, "bad", "TMDB refused the token, or can't be reached.")
    }
}

async fn omdb() -> Value {
    let (ok, message) = crate::titles::test_scores().await;
    row("OMDb ratings", if ok { "ok" } else { "bad" }, message)
}

async fn scores() -> Value {
    let name = "MDBList scores and ages";
    if !crate::mdblist::configured() {
        return row(
            name,
            "off",
            "Add a free MDBList key for Common Sense Media ages, Letterboxd, and Rotten Tomatoes on shows.",
        );
    }
    let (ok, message) = crate::mdblist::test().await;
    row(name, if ok { "ok" } else { "bad" }, message)
}

async fn lettering() -> Value {
    let name = "fanart.tv pictures";
    if !crate::lettering::configured() {
        return row(
            name,
            "off",
            "Add a free fanart.tv key for title lettering TMDB doesn't have, real discs and season pictures.",
        );
    }
    let (ok, message) = crate::lettering::test().await;
    row(name, if ok { "ok" } else { "bad" }, message)
}

async fn awards() -> Value {
    let name = "Award names";
    if !set("REQUEST_OMDB_API_KEY") && !set("OMDB_API_KEY") && !crate::mdblist::configured() {
        return row(name, "off", "Looked up along with the scores.");
    }
    let (ok, message) = crate::titles::test_awards().await;
    row(name, if ok { "ok" } else { "bad" }, message)
}

async fn reviews() -> Value {
    let name = "Guardian reviews";
    if !set("REQUEST_GUARDIAN_API_KEY") && !set("GUARDIAN_API_KEY") {
        return row(name, "off", "Add a free Guardian key to show its reviews.");
    }
    let (ok, message) = crate::reviews::test().await;
    row(name, if ok { "ok" } else { "bad" }, message)
}

async fn books() -> Value {
    let (ok, message) = crate::books::test().await;
    row("Book details", if ok { "ok" } else { "bad" }, message)
}

async fn prowlarr() -> Value {
    let (state, message) = crate::prowlarr::api::check().await;
    row("Prowlarr", state, message)
}
/// What nothing works without. Alerts look at these.
pub(crate) async fn vital() -> Vec<Value> {
    let (torbox, jellyfin, prowlarr, tmdb) =
        tokio::join!(torbox(), crate::stream::checks(), prowlarr(), tmdb());
    let mut rows = vec![torbox];
    let jellyfin = jellyfin
        .into_iter()
        .map(|(name, state, message)| row(name, state, message));
    // Its folders can't be judged while Jellyfin itself is silent.
    let silent = jellyfin.clone().next().is_some_and(|r| r["state"] == "bad");
    rows.extend(jellyfin.take(if silent { 1 } else { usize::MAX }));
    rows.extend([prowlarr, tmdb]);
    remember(&rows);
    rows
}

pub(crate) async fn all() -> Json<Vec<Value>> {
    let (torbox, jellyfin, prowlarr, tmdb, omdb, scores, lettering, awards, reviews, books) = tokio::join!(
        torbox(),
        crate::stream::checks(),
        prowlarr(),
        tmdb(),
        omdb(),
        scores(),
        lettering(),
        awards(),
        reviews(),
        books()
    );
    let mut rows = vec![torbox];
    rows.extend(
        jellyfin
            .into_iter()
            .map(|(name, state, message)| row(name, state, message)),
    );
    rows.extend([
        prowlarr, tmdb, omdb, scores, lettering, awards, reviews, books,
    ]);
    remember(&rows);
    Json(rows)
}
