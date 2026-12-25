//! Tells a phone when something Request depends on stops working, and when it works again.
use crate::push::{self, To};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::time::Duration;

/// How often to look, in seconds. Tests set it low.
fn every() -> u64 {
    std::env::var("REQUEST_ALARM_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600)
        .max(1)
}
/// A restart or an update takes a few minutes. Only what lasts longer is worth a message.
fn patience() -> i64 {
    if every() < 60 { 2 } else { 1800 }
}

/// Runs for as long as Request does.
pub(crate) async fn run(db: SqlitePool) {
    loop {
        tokio::time::sleep(Duration::from_secs(every())).await;
        if crate::debrid::movies::enabled() {
            look(&db).await;
        }
    }
}
async fn look(db: &SqlitePool) {
    let checks = crate::checks::vital().await;
    let mut better = Vec::new();
    for c in &checks {
        let name = c["name"].as_str().unwrap_or_default();
        if c["state"] == "bad" {
            let _ = sqlx::query(
                "INSERT INTO alarms(name,message) VALUES(?,?)
                 ON CONFLICT(name) DO UPDATE SET message=excluded.message",
            )
            .bind(name)
            .bind(c["message"].as_str().unwrap_or_default())
            .execute(db)
            .await;
            continue;
        }
        let told: Option<Option<i64>> =
            sqlx::query_scalar("DELETE FROM alarms WHERE name=? RETURNING told_at")
                .bind(name)
                .fetch_optional(db)
                .await
                .ok()
                .flatten();
        if told.flatten().is_some() && c["state"] == "ok" {
            better.push(name.to_owned());
        }
    }
    if !better.is_empty() {
        let words = format!("{} working again", are(&better));
        tell(
            db,
            &words,
            "Requests that were waiting carry on by themselves.",
        )
        .await;
    }
    let bad: Vec<(String, String)> = sqlx::query_as(
        "SELECT name,message FROM alarms WHERE told_at IS NULL AND since<=unixepoch()-? ORDER BY since,name",
    )
    .bind(patience())
    .fetch_all(db)
    .await
    .unwrap_or_default();
    let Some((_, why)) = bad.first() else {
        return;
    };
    let names: Vec<String> = bad.iter().map(|b| b.0.clone()).collect();
    // Without a way out to the internet nothing arrives, so it is tried again next time.
    if tell(db, &format!("{} not working", are(&names)), why).await > 0 {
        for name in names {
            let _ = sqlx::query("UPDATE alarms SET told_at=unixepoch() WHERE name=?")
                .bind(name)
                .execute(db)
                .await;
        }
    }
}
/// "TorBox and Jellyfin are"
fn are(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => format!("{one} is"),
        [most @ .., last] => format!("{} and {last} are", most.join(", ")),
    }
}
async fn tell(db: &SqlitePool, title: &str, body: &str) -> usize {
    let message: Value = json!({"title":title,"body":body,"tag":"alarm","url":"/settings"});
    push::send(db, To::Keepers, message).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_what_is_wrong() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(are(&names(&["TorBox"])), "TorBox is");
        assert_eq!(
            are(&names(&["TorBox", "Jellyfin", "TMDB"])),
            "TorBox, Jellyfin and TMDB are"
        );
    }
}
