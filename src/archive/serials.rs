//! Cliffhanger serials the way they were meant: a chapter every Saturday. tools/serials.py found the
//! ones that are at the Internet Archive chapter by chapter.
use super::*;
use crate::push::{self, To};
use axum::{Json, http::HeaderMap};
use sqlx::SqlitePool;
use tokio::sync::Notify;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const WEEK: i64 = 7 * 86_400;
/// Saturday at 13:00 UTC, counted from a Thursday in 1970. That is breakfast in Toronto.
const SATURDAY: i64 = 2 * 86_400 + 13 * 3600;

static WAKE: Notify = Notify::const_new();

#[derive(Deserialize)]
struct Chapter {
    /// Its number in the serial. One can be missing.
    n: u32,
    name: Option<String>,
    item: String,
    file: String,
    seconds: u64,
}
#[derive(Deserialize)]
struct Serial {
    id: String,
    title: String,
    year: i64,
    /// How many chapters it had in the theatre.
    of: u32,
    chapters: Vec<Chapter>,
}
fn all() -> &'static [Serial] {
    static ALL: LazyLock<Vec<Serial>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("serials.json")).expect("valid serials")
    });
    &ALL
}
fn serial(id: &str) -> Result<&'static Serial, StatusCode> {
    all()
        .iter()
        .find(|s| s.id == id)
        .ok_or(StatusCode::NOT_FOUND)
}
#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    open: i64,
    due: Option<i64>,
    seen: i64,
    jellyfin: bool,
    device: Option<String>,
}
impl Serial {
    fn card(&self) -> Value {
        json!({"id":self.id,"title":self.title,"year":self.year,"of":self.of,"have":self.chapters.len(),
            "poster":format!("https://archive.org/services/img/{}", self.chapters[0].item)})
    }
    fn whole(&self, row: Option<&Row>) -> Value {
        let mut card = self.card();
        let (open, seen) = row.map_or((0, 0), |r| (r.open, r.seen));
        card["chapters"] = self
            .chapters
            .iter()
            .enumerate()
            .map(|(at, c)| {
                let here = (at as i64) < open;
                json!({"n":c.n,"name":c.name,"seconds":c.seconds,"open":here,"seen":seen >> at & 1 == 1,"item":c.item,
                    // One that is still closed says when, and not where.
                    "url":here.then(|| address(&c.item, &c.file)),
                    "opens":row.and_then(|r| r.due).filter(|_| !here).map(|d| d + (at as i64 - open) * WEEK)})
            })
            .collect();
        if let Some(r) = row {
            card["watching"] = json!({"open":r.open,"due":r.due,"jellyfin":r.jellyfin});
        }
        card
    }
}
/// The next Saturday morning that isn't almost here already.
fn saturday(now: i64) -> i64 {
    let from = now + 3 * 86_400;
    from + (SATURDAY - from).rem_euclid(WEEK)
}
async fn row(db: &SqlitePool, id: &str) -> Result<Option<Row>, StatusCode> {
    sqlx::query_as("SELECT id,open,due,seen,jellyfin,device FROM serials WHERE id=?")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|_| DB)
}
/// What this house is in the middle of, and everything there is.
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id,open,due,seen,jellyfin,device FROM serials ORDER BY started_at DESC",
    )
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let mine: Vec<_> = rows
        .iter()
        .filter_map(|r| Some(serial(&r.id).ok()?.whole(Some(r))))
        .collect();
    Ok(Json(
        json!({"watching":mine,"all":all().iter().map(Serial::card).collect::<Vec<_>>(),
        "jellyfin":crate::stream::archived::shows()}),
    ))
}
pub(crate) async fn one(
    State(db): State<SqlitePool>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let s = serial(&id)?;
    let mut card = s.whole(row(&db, &id).await?.as_ref());
    card["jellyfin"] = json!(crate::stream::archived::shows());
    Ok(Json(card))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    /// Start it, or change where its chapters go.
    jellyfin: Option<bool>,
    /// Nobody can wait.
    #[serde(default)]
    everything: bool,
    /// This chapter was seen, or wasn't.
    chapter: Option<u32>,
    #[serde(default)]
    seen: bool,
}
pub(crate) async fn change(
    State(db): State<SqlitePool>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<Change>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let s = serial(&id)?;
    let now = crate::known::now();
    if let Some(jellyfin) = input.jellyfin {
        if jellyfin && !crate::stream::archived::shows() {
            return Err(StatusCode::CONFLICT);
        }
        let due = (s.chapters.len() > 1).then(|| saturday(now));
        sqlx::query("INSERT INTO serials(id,due,jellyfin,device) VALUES(?,?,?,?) ON CONFLICT(id) DO UPDATE SET jellyfin=excluded.jellyfin")
            .bind(&id)
            .bind(due)
            .bind(jellyfin)
            .bind(push::device(&headers))
            .execute(&db)
            .await
            .map_err(|_| DB)?;
    }
    let before = row(&db, &id).await?.ok_or(StatusCode::NOT_FOUND)?;
    if input.everything {
        sqlx::query("UPDATE serials SET open=?,due=NULL WHERE id=?")
            .bind(s.chapters.len() as i64)
            .bind(&id)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
    }
    if let Some(n) = input.chapter {
        let at = s
            .chapters
            .iter()
            .position(|c| c.n == n)
            .filter(|at| (*at as i64) < before.open)
            .ok_or(StatusCode::BAD_REQUEST)?;
        sqlx::query(
            "UPDATE serials SET seen=CASE WHEN ? THEN seen|(1<<?) ELSE seen&~(1<<?) END WHERE id=?",
        )
        .bind(input.seen)
        .bind(at as i64)
        .bind(at as i64)
        .bind(&id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    }
    let after = row(&db, &id).await?.ok_or(StatusCode::NOT_FOUND)?;
    let mut card = s.whole(Some(&after));
    card["jellyfin"] = json!(crate::stream::archived::shows());
    // Those that are open already go to Jellyfin now.
    WAKE.notify_one();
    Ok(Json(card))
}
/// What went to Jellyfin stays there, among what was saved from the Archive.
pub(crate) async fn stop(
    State(db): State<SqlitePool>,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    sqlx::query("DELETE FROM serials WHERE id=?")
        .bind(&id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    Ok(StatusCode::NO_CONTENT)
}
/// Chapters become episodes of one season, so Jellyfin knows which one is next. Says whether all
/// of them are there.
async fn send(db: &SqlitePool) -> bool {
    let waiting: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT id,sent,open FROM serials WHERE jellyfin=1 AND sent<open")
            .fetch_all(db)
            .await
            .unwrap_or_default();
    let mut fine = true;
    for (id, sent, open) in waiting {
        let Ok(s) = serial(&id) else { continue };
        for (at, c) in s
            .chapters
            .iter()
            .enumerate()
            .take(open as usize)
            .skip(sent as usize)
        {
            use crate::stream::archived::chapter;
            let gone = chapter(db, &s.title, s.year, &c.item, &c.file, c.n).await;
            // Something else can be in its place, or the Archive took it away. Asking again won't help.
            if let Err(why) = gone {
                eprintln!("{} chapter {} didn't go to Jellyfin: {why}", s.title, c.n);
                if !why.is_client_error() {
                    fine = false;
                    break;
                }
            }
            let _ = sqlx::query("UPDATE serials SET sent=? WHERE id=? AND sent=?")
                .bind(at as i64 + 1)
                .bind(&id)
                .bind(at as i64)
                .execute(db)
                .await;
        }
    }
    fine
}
/// Opens the next chapter when its Saturday is here, for as long as the app runs.
pub(crate) async fn work(db: SqlitePool, mut stop: crate::pipeline::Stop) {
    if guard().is_err() {
        return;
    }
    while !*stop.borrow() {
        while next(&db, crate::known::now()).await.is_some() {}
        // When the Archive or Jellyfin doesn't answer, there is no hurry.
        let pause = if send(&db).await { 20 } else { 600 };
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
            _ = WAKE.notified() => {}
            _ = stop.changed() => {}
        }
    }
}
async fn next(db: &SqlitePool, now: i64) -> Option<()> {
    let row: Row = sqlx::query_as(
        "SELECT id,open,due,seen,jellyfin,device FROM serials WHERE due<=? ORDER BY due LIMIT 1",
    )
    .bind(now)
    .fetch_optional(db)
    .await
    .ok()??;
    let found = serial(&row.id).ok();
    let more = found.is_some_and(|s| row.open + 1 < s.chapters.len() as i64);
    // One at a time. A server that slept for a month doesn't open four at once.
    let due = more.then(|| saturday(now));
    // Only the one that changes this row may tell about it.
    let changed = sqlx::query("UPDATE serials SET open=open+1,due=? WHERE id=? AND open=?")
        .bind(due)
        .bind(&row.id)
        .bind(row.open)
        .execute(db)
        .await
        .ok()?
        .rows_affected();
    let (s, 1) = (found?, changed) else {
        return None;
    };
    let c = s.chapters.get(row.open as usize)?;
    let name = match &c.name {
        Some(name) => format!("Chapter {}: {name}", c.n),
        None => format!("Chapter {}", c.n),
    };
    push::post(
        db,
        To::Asker(row.device.as_deref()),
        json!({"title":s.title,"body":if more { name } else { format!("{name}. The last one.") },"tag":format!("serial-{}", s.id),
            "url":format!("/archive?type=serials&lists={}", s.id),"icon":format!("https://archive.org/services/img/{}", c.item)}),
    );
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_serials_in_order() {
        let mut had = std::collections::HashSet::new();
        for s in all() {
            assert!(
                had.insert(&s.id) && words(&s.id).join("-") == s.id,
                "{}",
                s.id
            );
            assert!(s.chapters.windows(2).all(|p| p[0].n < p[1].n), "{}", s.id);
            assert!(!s.chapters.is_empty() && s.chapters.last().unwrap().n <= s.of);
            assert!(
                s.chapters
                    .iter()
                    .all(|c| address(&c.item, &c.file).is_some() && valid(&c.item))
            );
        }
        assert!(all().len() > 60, "{}", all().len());
    }
    #[test]
    fn saturday_morning() {
        // 2026-12-31 is a Thursday, and 2027-01-02 is too soon after it.
        let day = |d: &str| crate::titles::days(d).unwrap() * 86_400;
        let noon = day("2026-12-31") + 43_200;
        assert_eq!(saturday(noon), day("2027-01-09") + 13 * 3600);
        assert_eq!(
            saturday(day("2027-01-02") + 50_000),
            day("2027-01-09") + 13 * 3600
        );
        assert_eq!(
            saturday(day("2027-01-09") + 13 * 3600),
            day("2027-01-16") + 13 * 3600
        );
    }
}
