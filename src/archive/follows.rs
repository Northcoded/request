//! What someone follows at the Internet Archive. Twice a day Request asks for uploads that are new
//! since then, shows them on the Archive page and tells whoever asked.
use super::*;
use crate::push::{self, To};
use axum::{Json, extract::State, http::HeaderMap};
use sqlx::SqlitePool;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MOST: i64 = 60;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Follow {
    q: String,
    #[serde(default)]
    kind: String,
}
/// The search behind it, and whether pieces of tapes are left out.
fn question_of(q: &str, kind: &str) -> Option<(String, bool)> {
    if kind != "shelf" {
        // It has to be called that. What only mentions the words somewhere isn't news.
        let named = words(q).join(" AND ");
        return super::question(q, kind)
            .map(|question| (format!("{question} AND title:({named})"), kind == "taped"));
    }
    let shelf = SHELVES.iter().find(|s| s.name == q)?;
    Some((asking(shelf.question, shelf.least), shelf.taped))
}
fn cut(q: &str) -> String {
    q.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let follows: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id,q,kind FROM archive_follows ORDER BY q")
            .fetch_all(&db)
            .await
            .map_err(|_| DB)?;
    let finds: Vec<String> = sqlx::query_scalar(
        "SELECT card FROM archive_finds WHERE at>unixepoch()-60*86400 GROUP BY item ORDER BY max(at) DESC,id DESC LIMIT 40",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(json!({
        "follows":follows.into_iter().map(|(id, q, kind)| json!({"id":id,"q":q,"kind":kind})).collect::<Vec<_>>(),
        "finds":finds.iter().filter_map(|c| serde_json::from_str::<Value>(c).ok()).collect::<Vec<_>>()
    })))
}
pub(crate) async fn add(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(input): Json<Follow>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let q = cut(&input.q);
    if q.len() > 200 || question_of(&q, &input.kind).is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let many: i64 = sqlx::query_scalar("SELECT count(*) FROM archive_follows")
        .fetch_one(&db)
        .await
        .map_err(|_| DB)?;
    if many >= MOST {
        return Err(StatusCode::CONFLICT);
    }
    // Everything that is there already is what the page shows now.
    sqlx::query("INSERT INTO archive_follows(q,kind,device,due) VALUES(?,?,?,unixepoch()+43200) ON CONFLICT DO NOTHING")
        .bind(q)
        .bind(&input.kind)
        .bind(push::device(&headers))
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    Ok(StatusCode::CREATED)
}
pub(crate) async fn remove(
    State(db): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let gone = sqlx::query("DELETE FROM archive_follows WHERE id=?")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    if gone.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Looks every now and then for as long as the app runs, one follow at a time.
pub(crate) async fn work(db: SqlitePool, mut stop: crate::pipeline::Stop) {
    if guard().is_err() {
        return;
    }
    while !*stop.borrow() {
        check(&db).await;
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            _ = stop.changed() => {}
        }
    }
}
/// Asks about one that is due.
pub(crate) async fn check(db: &SqlitePool) {
    type Due = (i64, String, String, Option<String>, String);
    let due: Option<Due> = sqlx::query_as(
        "SELECT id,q,kind,device,max(since,date('now','-10 days')) FROM archive_follows WHERE due<=unixepoch() ORDER BY due LIMIT 1",
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    let Some((id, q, kind, device, since)) = due else {
        return;
    };
    let wait = async |seconds: i64| {
        let _ = sqlx::query("UPDATE archive_follows SET due=unixepoch()+? WHERE id=?")
            .bind(seconds)
            .bind(id)
            .execute(db)
            .await;
    };
    // Written first, so nothing can turn this into a tight loop.
    wait(3600).await;
    let Some((question, tapes)) = question_of(&q, &kind) else {
        return wait(7 * 86_400).await;
    };
    let new = format!("({question}) AND publicdate:[{since} TO 2099-12-31]");
    let Ok(found) = find(&new, 60, 1, false).await else {
        return;
    };
    let mut fresh = Vec::new();
    for card in docs(&found).iter().filter_map(card) {
        let title = card["title"].as_str().unwrap_or("");
        if tapes && scraps(title) || kind == "shelf" && grown(title) {
            continue;
        }
        let item = card["id"].as_str().unwrap_or("").to_owned();
        let saved =
            sqlx::query("INSERT OR IGNORE INTO archive_finds(follow_id,item,card) VALUES(?,?,?)")
                .bind(id)
                .bind(&item)
                .bind(card.to_string())
                .execute(db)
                .await;
        if saved.is_ok_and(|r| r.rows_affected() == 1) {
            fresh.push(card);
        }
    }
    let _ = sqlx::query("DELETE FROM archive_finds WHERE at<unixepoch()-120*86400")
        .execute(db)
        .await;
    wait(43_200).await;
    let Some(first) = fresh.first() else {
        return;
    };
    let name = first["title"].as_str().unwrap_or("");
    let body = match fresh.len() {
        1 => name.to_owned(),
        n => format!("{name}, and {} more", n - 1),
    };
    let url = match fresh.len() {
        1 => format!(
            "/archive/{}",
            first["id"]
                .as_str()
                .unwrap_or("")
                .trim_start_matches("archive:")
        ),
        _ => "/archive".into(),
    };
    push::post(
        db,
        To::Asker(device.as_deref()),
        json!({"title":format!("New on the Archive: {q}"),"body":body,"tag":format!("archive-follow-{id}"),"url":url,"icon":first["poster"]}),
    );
}
