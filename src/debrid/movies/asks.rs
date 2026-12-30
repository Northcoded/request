//! What the Downloads page shows for movies and shows: requests on their way, and why one stopped.
use super::*;
use axum::http::HeaderMap;

/// A request that nothing follows any more was cut off, by a restart for example.
pub(super) const LOST: i64 = 240;

/// Written before the search begins, so it shows up right away. `fresh` is a new wish, and not only
/// a look at how the last one is doing.
pub(super) async fn begin(
    db: &SqlitePool,
    key: &str,
    kind: &str,
    body: &Value,
    name: &str,
    fresh: bool,
) {
    let _ = sqlx::query(
        "INSERT INTO asks(subject,kind,body,title,state,message) VALUES(?1,?2,?3,?4,'working','Looking for a good copy…')
         ON CONFLICT(subject) DO UPDATE SET body=CASE WHEN ?5 THEN excluded.body ELSE body END,updated_at=unixepoch(),
         created_at=CASE WHEN state='failed' THEN unixepoch() ELSE created_at END,
         message=CASE WHEN state='failed' THEN excluded.message ELSE message END,
         progress=CASE WHEN state='failed' THEN NULL ELSE progress END,state='working'",
    )
    .bind(key)
    .bind(kind)
    .bind(body.to_string())
    .bind(name)
    .bind(fresh)
    .execute(db)
    .await;
    let bare: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM asks WHERE subject=? AND poster IS NULL)")
            .bind(key)
            .fetch_one(db)
            .await
            .unwrap_or(false);
    let Some(id) = body["tmdb"].as_u64().filter(|_| bare) else {
        return;
    };
    // The artwork may take a moment, and nothing waits for it.
    let (db, key, kind) = (db.clone(), key.to_owned(), kind.to_owned());
    tokio::spawn(async move {
        let card = crate::titles::card(&kind, id).await;
        let _ = sqlx::query("UPDATE asks SET title=coalesce(?,title),poster=? WHERE subject=?")
            .bind(card["title"].as_str())
            // Empty means it was looked up and there is none.
            .bind(card["poster"].as_str().unwrap_or_default())
            .bind(key)
            .execute(&db)
            .await;
    });
}

pub(super) async fn forget(db: &SqlitePool, key: &str) {
    let _ = sqlx::query("DELETE FROM asks WHERE subject=?")
        .bind(key)
        .execute(db)
        .await;
}

/// "About 12 minutes left."
fn left(seconds: i64) -> String {
    let some =
        |n: i64, unit: &str| format!("About {n} {unit}{} left.", if n == 1 { "" } else { "s" });
    match seconds {
        ..=90 => "Almost there.".into(),
        91..=5400 => some((seconds + 30) / 60, "minute"),
        _ => some((seconds + 1800) / 3600, "hour"),
    }
}
/// How far along it is, in words and as a share of the whole.
pub(super) fn standing(v: &Value) -> (String, Option<f64>) {
    let progress = v["progress"].as_f64().filter(|p| *p > 0. && *p <= 1.);
    match v["phase"].as_str() {
        Some("watching") => {
            let why =
                "The new copy is ready. It takes over as soon as nobody is watching the old one.";
            return (why.into(), None);
        }
        Some("line") => {
            let why =
                "TorBox is busy with your other downloads. This one starts when there's room.";
            return (why.into(), None);
        }
        _ => (),
    }
    if v["state"] == "scanning" {
        return match (v["listed"].as_f64(), v["total"].as_f64()) {
            (Some(n), Some(of)) if n > 0. && of > 0. => (
                format!("Jellyfin has added {n} of {of} episodes."),
                Some((n / of).min(1.)),
            ),
            _ => ("Jellyfin is adding it to the library.".into(), None),
        };
    }
    if v["choice"]["via"] == "usenet" {
        return ("TorBox is downloading it from Usenet.".into(), progress);
    }
    if v["choice"]["wait"] != true {
        return ("TorBox is getting it ready.".into(), progress);
    }
    let words = match v["phase"].as_str() {
        Some("metadata") => {
            "TorBox doesn't have it yet. It's looking for people who share it.".into()
        }
        Some("queued") => "TorBox doesn't have it yet. It's next in line there.".into(),
        Some("stalled") => "TorBox is downloading it, but nobody shares the rest right now.".into(),
        Some("checking") => "TorBox is checking what it downloaded.".into(),
        _ if progress == Some(1.) => "TorBox has all of it and is putting it away.".into(),
        _ => match v["eta"].as_i64() {
            Some(eta) => format!("TorBox is downloading it. {}", left(eta)),
            None => "TorBox doesn't have it yet, so it's downloading it first.".into(),
        },
    };
    (words, progress)
}
fn reason(refusal: &Refusal) -> String {
    refusal.message.clone().unwrap_or_else(|| {
        match refusal.status.as_u16() {
            404 => "No good copy was found. Try again later.",
            409 => "An existing transfer is in the way.",
            422 => "No copy could be confirmed as the right one.",
            423 => "Another title was being checked at the time.",
            429 => "The provider was busy.",
            503 => "Prowlarr, TorBox or Jellyfin isn't set up or didn't answer.",
            _ => "A provider couldn't be reached.",
        }
        .into()
    })
}

/// Keeps what the last answer said.
pub(super) async fn settle(db: &SqlitePool, key: &str, answer: &Result<Json<Value>, Refusal>) {
    match answer {
        Ok(Json(v)) if v["state"] == "available" => forget(db, key).await,
        Ok(Json(v)) => {
            let (message, progress) = standing(v);
            let _ = sqlx::query(
                "UPDATE asks SET state='working',message=?,progress=?,other=0,updated_at=unixepoch() WHERE subject=?",
            )
            .bind(message)
            .bind(progress)
            .bind(key)
            .execute(db)
            .await;
        }
        // Nothing was asked for: requests are off, or the title made no sense.
        Err(refusal) if matches!(refusal.status.as_u16(), 400 | 403) => forget(db, key).await,
        // The copy that works is still there, and the person was told.
        Err(refusal) if refusal.unchanged => forget(db, key).await,
        Err(refusal) => {
            let other = refusal.replaceable || refusal.next.is_some();
            stop(db, key, &reason(refusal), other).await;
        }
    }
}
pub(super) async fn stop(db: &SqlitePool, key: &str, why: &str, other: bool) {
    let _ = sqlx::query(
        "UPDATE asks SET state='failed',message=?,progress=NULL,other=?,updated_at=unixepoch() WHERE subject=?",
    )
    .bind(why)
    .bind(other)
    .bind(key)
    .execute(db)
    .await;
}

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Vec<Value>>, StatusCode> {
    if !enabled() {
        return Ok(Json(vec![]));
    }
    type Row = (
        i64,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
        String,
        Option<f64>,
        bool,
        i64,
        bool,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT a.id,a.subject,a.kind,a.body,a.title,a.poster,a.state,a.message,a.progress,a.other,a.updated_at,
         a.state='working' AND a.updated_at<unixepoch()-?1 AND f.id IS NULL
         FROM asks a LEFT JOIN follows f ON f.subject=a.subject ORDER BY a.created_at DESC,a.id DESC LIMIT 200",
    )
    .bind(LOST)
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, subject, kind, body, title, poster, state, message, progress, other, at, lost)| {
                    let body: Value = serde_json::from_str(&body).unwrap_or_default();
                    json!({"id":id,"kind":kind,"title":title,"poster":poster.filter(|p| !p.is_empty()),"year":body["year"],
                    "tmdb":body["tmdb"].as_u64().map(|n| n.to_string()),"season":body["season"],"episode":body["episode"],
                    "quality":body["quality"],"subject":subject,
                    "state":if lost {"failed"} else {&state},
                    "message":if lost {"This one was interrupted."} else {&message},
                    "progress":progress,"other":other && !lost,"at":at})
                },
            )
            .collect(),
    ))
}

/// Tries a stopped request once more. The next copy is used when this one was the problem.
pub(crate) async fn again(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let (kind, body, other): (String, String, bool) =
        sqlx::query_as("SELECT kind,body,other FROM asks WHERE id=?")
            .bind(id)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?
            .ok_or(StatusCode::NOT_FOUND)?;
    let mut body: Value = serde_json::from_str(&body).map_err(|_| DB)?;
    let switch = body["switch"] == true;
    body["poll"] = json!(false);
    body["next"] = json!(other || switch);
    body["switch"] = json!(switch);
    let state = State(db.clone());
    // It carries on when the page closes.
    if kind == "tv" {
        let show = serde_json::from_value(body).map_err(|_| DB)?;
        tokio::spawn(async move { follow::show(state, headers, Json(show)).await.is_ok() });
    } else {
        let movie = serde_json::from_value(body).map_err(|_| DB)?;
        tokio::spawn(async move { follow::movie(state, headers, Json(movie)).await.is_ok() });
    }
    Ok(StatusCode::ACCEPTED)
}

/// Someone changed their mind. What TorBox was getting is dropped, and a copy in Jellyfin stays.
pub(crate) async fn stop_it(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, StatusCode> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let (subject, kind): (String, String) =
        sqlx::query_as("SELECT subject,kind FROM asks WHERE id=?")
            .bind(id)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?
            .ok_or(StatusCode::NOT_FOUND)?;
    // Nothing may publish it in the meantime.
    let _lock = turn().await?;
    call_off(&db, &subject, if kind == "tv" { "tv" } else { "movie" }).await?;
    forget(&db, &subject).await;
    Ok(Json(json!({"message":"Stopped."})))
}

/// Takes a stopped request off the page. One that is still running stays.
pub(crate) async fn dismiss(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    sqlx::query(
        "DELETE FROM asks WHERE id=?1 AND (state='failed' OR (updated_at<unixepoch()-?2
         AND NOT EXISTS(SELECT 1 FROM follows f WHERE f.subject=asks.subject)))",
    )
    .bind(id)
    .bind(LOST)
    .execute(&db)
    .await
    .map_err(|_| DB)?
    .rows_affected()
    .eq(&1)
    .then_some(StatusCode::NO_CONTENT)
    .ok_or(StatusCode::NOT_FOUND)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_how_far_along() {
        let v = json!({"state":"scanning","listed":4,"total":8});
        assert_eq!(
            standing(&v),
            ("Jellyfin has added 4 of 8 episodes.".into(), Some(0.5))
        );
        let v = json!({"state":"waiting","progress":0.4,"choice":{"via":"usenet"}});
        assert_eq!(standing(&v).1, Some(0.4));
        assert_eq!(standing(&json!({"state":"waiting"})).1, None);
        let v = json!({"state":"waiting","progress":0.5,"eta":700,"phase":"cloud","choice":{"via":"torrent","wait":true}});
        let (words, share) = standing(&v);
        assert_eq!(words, "TorBox is downloading it. About 12 minutes left.");
        assert_eq!(share, Some(0.5));
        let v = json!({"state":"waiting","progress":0,"phase":"metadata","choice":{"wait":true}});
        assert!(standing(&v).0.contains("looking for people"));
        assert!(
            standing(&json!({"phase":"watching"}))
                .0
                .contains("nobody is watching")
        );
        assert_eq!(left(60), "Almost there.");
        assert_eq!(left(3 * 3600), "About 3 hours left.");
        assert!(reason(&StatusCode::NOT_FOUND.into()).starts_with("No good copy"));
        assert_eq!(reason(&refuse(StatusCode::CONFLICT, "Why")), "Why");
    }
}
