//! TorBox lets go of a file nobody has played for about 30 days. Request notices, and brings the
//! title back: the same copy the moment someone presses play, or another one when TorBox has that
//! copy nowhere any more.
//!
//! Nothing here plays or re-adds a file just to reset TorBox's clock. Its rules count that as abuse.
//! Keep is the honest way to hold on to something.
use super::*;
use crate::push::{self, To};
use std::{
    collections::hash_map::Entry,
    sync::{
        Mutex,
        atomic::{AtomicI64, Ordering},
    },
    time::Instant,
};

/// How often the whole list is read, in seconds.
const EVERY: i64 = 6 * 3600;
/// How long a file must be missing before another copy is looked for. TorBox has bad moments too.
const SURE: i64 = 900;
/// The shortest time between two titles replaced without being asked, so indexers never see a burst.
const GAP: i64 = 1800;
const NEWS: &str = "TorBox let this one go. Finding another copy…";
pub(super) const OURS: &str = "Brought back by Request";

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
/// Tests set this low. Under a minute it also shortens the waits.
fn every() -> i64 {
    env::var("REQUEST_LOST_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(EVERY)
        .max(1)
}
fn wait(usual: i64) -> i64 {
    if every() < 60 { 1 } else { usual }
}

/// At most so many in an hour. A scan of the whole library must not turn into a flood.
struct Hourly(Mutex<Vec<Instant>>, usize);
impl Hourly {
    fn spend(&self) -> bool {
        let mut spent = self.0.lock().unwrap_or_else(|e| e.into_inner());
        spent.retain(|at| at.elapsed() < Duration::from_secs(3600));
        let room = spent.len() < self.1;
        if room {
            spent.push(Instant::now());
        }
        room
    }
}
static REVIVALS: Hourly = Hourly(Mutex::new(Vec::new()), 12);
static WISHES: Hourly = Hourly(Mutex::new(Vec::new()), 6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Back {
    /// TorBox has the files and sends them.
    Here,
    /// The same copy can't come back.
    Gone,
    /// TorBox is having trouble, or Request has asked often enough. This says nothing.
    Unsure,
}

fn listed_files(item: &Value) -> Vec<(i64, String, u64)> {
    item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some((
                f["id"].as_i64()?,
                f["name"].as_str()?.to_owned(),
                f["size"].as_u64().unwrap_or(0),
            ))
        })
        .collect()
}
/// The files a transfer's titles play from.
async fn needed(db: &SqlitePool, transfer: i64) -> Result<HashSet<i64>, StatusCode> {
    Ok(sqlx::query_scalar(
        "SELECT file_id FROM stream_movies WHERE transfer_id=?1 AND state NOT IN ('removed','failed')
         UNION SELECT e.file_id FROM stream_episodes e JOIN stream_seasons s ON s.id=e.season_id
         WHERE s.transfer_id=?1 AND s.state NOT IN ('removed','failed')",
    )
    .bind(transfer)
    .fetch_all(db)
    .await
    .map_err(|_| DB)?
    .into_iter()
    .collect())
}
fn whole(item: &Value, files: &HashSet<i64>) -> bool {
    held(item) == Held::Here && files.is_subset(&super::super::numbers(item))
}

// Serialize requests for the same transfer (including different episodes).
// Waiters for that transfer do not take up other transfers' provider slots.
type Gate = tokio::sync::Mutex<()>;
fn gate(transfer: i64) -> std::sync::Arc<Gate> {
    use std::sync::{Arc, LazyLock, Weak};
    static GATES: LazyLock<Mutex<HashMap<i64, Weak<Gate>>>> = LazyLock::new(Default::default);
    let mut map = GATES.lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, v| v.strong_count() > 0);
    if let Some(g) = map.get(&transfer).and_then(Weak::upgrade) {
        return g;
    }
    let g = Arc::new(Gate::new(()));
    map.insert(transfer, Arc::downgrade(&g));
    g
}

/// Puts the very same copy back, when TorBox's shared cache still has it.
pub(super) async fn revive(db: &SqlitePool, transfer: i64) -> Back {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    static LAST: Mutex<Vec<(i64, Instant)>> = Mutex::new(Vec::new());
    let Ok((_turn, Ok(_slot))) = tokio::time::timeout(Duration::from_secs(40), async {
        let turn = gate(transfer).lock_owned().await;
        (turn, SLOTS.acquire().await)
    })
    .await
    else {
        return Back::Unsure;
    };
    let (Ok(client), Ok(row), Ok(files)) = (
        TorBox::new(),
        super::super::transfer(db, transfer).await,
        needed(db, transfer).await,
    ) else {
        return Back::Unsure;
    };
    let kind = kind_of(&row);
    let remote = row["remote_id"].as_i64();
    if let Some(id) = remote {
        match client.item(kind, id).await {
            Ok(item) if whole(&item, &files) => {
                let _ = settled(db, transfer, id).await;
                return Back::Here;
            }
            Ok(_) | Err(StatusCode::NOT_FOUND) => (),
            Err(_) => return Back::Unsure,
        }
    }
    // Usenet has to be downloaded from the start, which is a new request.
    let Some(hash) = row["fingerprint"]
        .as_str()
        .and_then(|f| f.strip_prefix("bt:"))
        .and_then(info_hash)
    else {
        return Back::Gone;
    };
    match client.cached(std::slice::from_ref(&hash), false).await {
        Ok(found) if found.contains_key(&hash) => (),
        Ok(_) => return Back::Gone,
        Err(_) => return Back::Unsure,
    }
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        last.retain(|(_, at)| at.elapsed() < Duration::from_secs(wait(600) as u64));
        if last.iter().any(|(id, _)| *id == transfer) || !REVIVALS.spend() {
            return Back::Unsure;
        }
        last.push((transfer, Instant::now()));
    }
    // The empty entry could stand in the way of the new one. Someone's own library is left alone.
    let rights: Option<String> =
        sqlx::query_scalar("SELECT rights FROM debrid_transfers WHERE id=?")
            .bind(transfer)
            .fetch_optional(db)
            .await
            .ok()
            .flatten();
    if let Some(id) = remote.filter(|_| rights.as_deref() != Some(CLOUD)) {
        let _ = client.remove(kind, id).await;
    }
    let id = match client.submit(&hash, &[], true).await {
        Ok(id) => id,
        Err(StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY) => return Back::Gone,
        Err(_) => return Back::Unsure,
    };
    let noted = sqlx::query(
        "UPDATE debrid_transfers SET remote_id=?,rights=?,state='transferring',error=NULL,
         updated_at=unixepoch() WHERE id=?",
    )
    .bind(id)
    .bind(OURS)
    .bind(transfer)
    .execute(db)
    .await;
    if noted.is_err() {
        return Back::Unsure;
    }
    // A cached copy is there within seconds.
    for _ in 0..9 {
        if let Ok(item) = client.item(kind, id).await
            && held(&item) == Held::Here
        {
            if !refit(db, transfer, &item).await || settled(db, transfer, id).await.is_err() {
                return Back::Gone;
            }
            eprintln!("Brought a title back that TorBox had let go of.");
            return Back::Here;
        }
        tokio::time::sleep(Duration::from_millis(1200)).await;
    }
    Back::Unsure
}
/// The files are there, so nothing that plays from them is lost.
async fn settled(db: &SqlitePool, transfer: i64, remote: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE debrid_transfers SET state='ready',error=NULL,updated_at=unixepoch()
         WHERE id=? AND remote_id=? AND state!='ready'",
    )
    .bind(transfer)
    .bind(remote)
    .execute(db)
    .await?;
    sqlx::query(
        "DELETE FROM lost WHERE wanted<>3 AND EXISTS(SELECT 1 FROM titles t
         WHERE t.kind=lost.kind AND t.id=lost.title_id AND t.transfer=?)",
    )
    .bind(transfer)
    .execute(db)
    .await?;
    // Presence in the account alone does not prove that the file plays.
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT kind,id FROM titles WHERE transfer=? AND state='repairing'
         AND item IS NOT NULL AND NOT lost",
    )
    .bind(transfer)
    .fetch_all(db)
    .await?;
    for (kind, id) in rows {
        recheck(db, &kind, id).await
    }
    Ok(())
}
/// The same release, but its files may have other numbers now.
async fn refit(db: &SqlitePool, transfer: i64, item: &Value) -> bool {
    let files = listed_files(item);
    let same = |id: i64, fits: &dyn Fn(&str) -> bool| {
        files
            .iter()
            .any(|(n, name, _)| *n == id && score::is_video(name) && fits(name))
    };
    let movies: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT id,title,release_year,file_id FROM stream_movies
         WHERE transfer_id=? AND state NOT IN ('removed','failed')",
    )
    .bind(transfer)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (id, title, year, file) in movies {
        if same(file, &|_| true) {
            continue;
        }
        let wanted = Wanted {
            title,
            year,
            ..Default::default()
        };
        let Some((_, file, _)) = choose(&wanted, &item["files"]) else {
            return false;
        };
        if sqlx::query("UPDATE stream_movies SET file_id=? WHERE id=?")
            .bind(file)
            .bind(id)
            .execute(db)
            .await
            .is_err()
        {
            return false;
        }
    }
    let episodes: Vec<(i64, i64, u32, u32)> = sqlx::query_as(
        "SELECT e.id,e.file_id,e.first,s.season FROM stream_episodes e
         JOIN stream_seasons s ON s.id=e.season_id
         WHERE s.transfer_id=? AND s.state NOT IN ('removed','failed')",
    )
    .bind(transfer)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (id, file, first, season) in episodes {
        let names =
            |name: &str| season::file_for(&[(0, name.to_owned(), 1)], season, first).is_some();
        if same(file, &names) {
            continue;
        }
        let Some(file) = season::file_for(&files, season, first) else {
            return false;
        };
        if sqlx::query("UPDATE stream_episodes SET file_id=? WHERE id=?")
            .bind(file)
            .bind(id)
            .execute(db)
            .await
            .is_err()
        {
            return false;
        }
    }
    true
}

/// Jellyfin asked for a file TorBox no longer has. True when it can be read now after all.
pub(crate) async fn played(db: &SqlitePool, kind: &str, id: i64, transfer: i64) -> bool {
    if !enabled() {
        return false;
    }
    match revive(db, transfer).await {
        Back::Here => true,
        Back::Unsure => false,
        Back::Gone => {
            // Someone is sitting in front of the TV, so this one goes first.
            if let Ok(title) = Title::one(db, kind, id).await
                && !busy(db, &title).await
                && WISHES.spend()
            {
                wish(db, &title, PLAYED, None).await;
            }
            false
        }
    }
}
// Distinct from an expired transfer. Account listings cannot cure a CDN refusal.
const REFUSED: i64 = 3;
pub(crate) async fn failed_source(db: &SqlitePool, kind: &str, id: i64, transfer: i64) {
    if !enabled() || (kind == "season" && !shows::enabled()) {
        return;
    }
    if let Ok(title) = Title::one(db, kind, id).await
        && title.transfer == transfer
        && !busy(db, &title).await
        && WISHES.spend()
    {
        wish(db, &title, REFUSED, None).await;
    }
}
/// Another copy is on its way, or was looked for not long ago.
async fn busy(db: &SqlitePool, title: &Title) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM lost WHERE kind=? AND title_id=?
         AND (wanted>0 OR tried_at>unixepoch()-21600))
         OR EXISTS(SELECT 1 FROM follows WHERE subject=?)",
    )
    .bind(&title.kind)
    .bind(title.id)
    .bind(&title.subject)
    .fetch_one(db)
    .await
    .unwrap_or(true)
}
/// Someone pressed play, perhaps on a TV. Nobody knows who.
const PLAYED: i64 = 1;
/// Someone asked for it in Request.
const ASKED: i64 = 2;
/// Someone wants it back.
async fn wish(db: &SqlitePool, title: &Title, how: i64, device: Option<&str>) {
    let _ = sqlx::query(
        "INSERT INTO lost(kind,title_id,subject,wanted,device) VALUES(?,?,?,?,?)
         ON CONFLICT(kind,title_id) DO UPDATE SET wanted=excluded.wanted,why=NULL,tried_at=NULL,
         device=coalesce(excluded.device,device)",
    )
    .bind(&title.kind)
    .bind(title.id)
    .bind(&title.subject)
    .bind(how)
    .bind(device)
    .execute(db)
    .await;
    crate::workers::REPAIR.notify_one();
}
/// "Get it again" on the Downloads page.
pub(crate) async fn again(
    State(db): State<SqlitePool>,
    headers: axum::http::HeaderMap,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<StatusCode, StatusCode> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN);
    }
    let title = Title::one(&db, &kind, id).await?;
    wish(&db, &title, ASKED, push::device(&headers).as_deref()).await;
    begin(&db, &title).await;
    Ok(StatusCode::ACCEPTED)
}
/// It can be played again, so it goes back on the shelf.
async fn cured(db: &SqlitePool, title: &Title) {
    if sqlx::query("DELETE FROM lost WHERE kind=? AND title_id=? AND wanted<>3 AND why IS NULL")
        .bind(&title.kind)
        .bind(title.id)
        .execute(db)
        .await
        .is_ok_and(|r| r.rows_affected() > 0)
    {
        recheck(db, &title.kind, title.id).await;
    }
}
async fn recheck(db: &SqlitePool, kind: &str, id: i64) {
    if kind == "movie" {
        let _ = stream::look(db, id).await;
    } else {
        let _ = stream::seasons::look(db, id).await;
    }
}
pub(super) async fn found(db: &SqlitePool, kind: &str, id: i64) {
    let _ = sqlx::query("DELETE FROM lost WHERE kind=? AND title_id=?")
        .bind(kind)
        .bind(id)
        .execute(db)
        .await;
}
/// The household cleared it out, so its past no longer matters.
pub(super) async fn forgotten(db: &SqlitePool, title: &Title) {
    found(db, &title.kind, title.id).await;
    let _ = sqlx::query("DELETE FROM returned WHERE subject=?")
        .bind(&title.subject)
        .execute(db)
        .await;
}

/// Set when nearly everything vanished at once: how many, and out of how many.
static VANISHED: Mutex<Option<(usize, usize)>> = Mutex::new(None);
pub(crate) fn vanished() -> Option<(usize, usize)> {
    *VANISHED.lock().unwrap_or_else(|e| e.into_inner())
}
/// A whole library doesn't expire in one night. This looks like another account or a TorBox problem.
fn suspicious(missing: usize, all: usize) -> bool {
    missing >= 5 && missing * 2 > all
}

pub(crate) async fn pass(db: &SqlitePool) -> u64 {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    if !enabled() {
        return 60;
    }
    if NEXT.load(Ordering::Relaxed) <= now() {
        NEXT.store(now() + every(), Ordering::Relaxed);
        if look(db).await.is_err() {
            NEXT.store(now() + wait(1200), Ordering::Relaxed);
        }
    }
    let pending: Option<bool> =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lost WHERE why IS NULL) FROM lost LIMIT 1")
            .fetch_optional(db)
            .await
            .unwrap_or_default();
    if pending.is_some() {
        act(db).await;
    }
    if pending == Some(true) || every() < 60 {
        3
    } else {
        30
    }
}

/// Reads TorBox's list once and compares it with what is in Jellyfin.
async fn look(db: &SqlitePool) -> Result<(), StatusCode> {
    let titles = Title::all(db).await?;
    if titles.is_empty() {
        *VANISHED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return Ok(());
    }
    let client = TorBox::new()?;
    let mut files: HashMap<i64, HashSet<i64>> = HashMap::new();
    for title in &titles {
        if let Entry::Vacant(room) = files.entry(title.transfer) {
            room.insert(needed(db, title.transfer).await?);
        }
    }
    let mut here: HashSet<i64> = HashSet::new();
    for kind in [Kind::Torrent, Kind::Usenet] {
        let mut left: HashMap<i64, i64> = titles
            .iter()
            .filter(|t| Kind::of(&t.fingerprint) == kind)
            .filter_map(|t| Some((t.remote?, t.transfer)))
            .collect();
        for page in 0..40 {
            if left.is_empty() {
                break;
            }
            let data = client
                .query(
                    &kind.path("mylist"),
                    &[("limit", "50".into()), ("offset", (page * 50).to_string())],
                )
                .await?;
            let rows = data.as_array().map(Vec::as_slice).unwrap_or(&[]);
            for item in rows {
                if let Some(id) = item["id"].as_i64()
                    && let Some(transfer) = left.remove(&id)
                    && whole(item, &files[&transfer])
                {
                    here.insert(transfer);
                }
            }
            if rows.len() < 50 {
                break;
            }
        }
    }
    // The list may be a little old. Ask about each missing one directly before believing it.
    for title in &titles {
        if here.contains(&title.transfer) {
            continue;
        }
        if let Some(remote) = title.remote {
            match client.item(Kind::of(&title.fingerprint), remote).await {
                Ok(item) if whole(&item, &files[&title.transfer]) => {
                    here.insert(title.transfer);
                }
                Ok(_) | Err(StatusCode::NOT_FOUND) => (),
                Err(status) => return Err(status),
            }
        }
    }
    let missing: Vec<&Title> = titles
        .iter()
        .filter(|t| !here.contains(&t.transfer))
        .collect();
    // Still in TorBox's shared cache: it comes back the moment someone presses play.
    let hashes: Vec<String> = missing
        .iter()
        .filter_map(|t| info_hash(t.fingerprint.strip_prefix("bt:")?))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let cached = client.cached(&hashes, false).await?;
    let gone: Vec<&&Title> = missing
        .iter()
        .filter(|t| {
            t.fingerprint
                .strip_prefix("bt:")
                .is_none_or(|h| !cached.contains_key(h))
        })
        .collect();
    let odd = suspicious(gone.len(), titles.len());
    *VANISHED.lock().unwrap_or_else(|e| e.into_inner()) = odd.then_some((gone.len(), titles.len()));
    if odd {
        eprintln!(
            "TorBox is missing {} of the {} titles Request added. Nothing was replaced. Check that the API key belongs to the same account.",
            gone.len(),
            titles.len()
        );
        return Ok(());
    }
    for title in &titles {
        if gone
            .iter()
            .any(|t| (&t.kind, t.id) == (&title.kind, title.id))
        {
            sqlx::query("INSERT OR IGNORE INTO lost(kind,title_id,subject) VALUES(?,?,?)")
                .bind(&title.kind)
                .bind(title.id)
                .bind(&title.subject)
                .execute(db)
                .await
                .map_err(|_| DB)?;
        } else if title.lost {
            cured(db, title).await;
        }
    }
    Ok(())
}

/// Deals with one lost title. What someone asked for goes first.
async fn act(db: &SqlitePool) {
    static AFTER: AtomicI64 = AtomicI64::new(0);
    // Gone from Jellyfin in the meantime, or already on its way.
    let _ = sqlx::query(
        "DELETE FROM lost WHERE NOT EXISTS(SELECT 1 FROM titles t WHERE t.kind=lost.kind AND t.id=lost.title_id)",
    )
    .execute(db)
    .await;
    let due: Option<(String, i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT kind,title_id,wanted,device FROM lost l WHERE why IS NULL AND (wanted>0 OR seen_at<=unixepoch()-?)
         AND (tried_at IS NULL OR tried_at<=unixepoch()-?)
         AND NOT EXISTS(SELECT 1 FROM follows f WHERE f.subject=l.subject)
         ORDER BY wanted=0,seen_at LIMIT 1",
    )
    .bind(wait(SURE))
    .bind(wait(600))
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    let Some((kind, id, wanted, device)) = due else {
        return;
    };
    let Ok(mut title) = Title::one(db, &kind, id).await else {
        return;
    };
    // Whoever wants it back now hears about it, and not whoever asked for it first.
    title.device = device.or(title.device);
    if let Ok(table) = table(&kind) {
        let _ = sqlx::query(&format!(
            "UPDATE {table} SET state='repairing' WHERE id=? AND state='available'"
        ))
        .bind(id)
        .execute(db)
        .await;
    }
    let hears = match wanted {
        PLAYED | REFUSED => "all",
        ASKED => "asker",
        _ => "nobody",
    };
    if wanted == 0 {
        if let Some(why) = enough(db, &title).await {
            return stop(db, &title, why).await;
        }
        if AFTER.load(Ordering::Relaxed) > now() {
            return;
        }
        AFTER.store(now() + wait(GAP), Ordering::Relaxed);
    }
    let _ = sqlx::query("UPDATE lost SET tried_at=unixepoch() WHERE kind=? AND title_id=?")
        .bind(&kind)
        .bind(id)
        .execute(db)
        .await;
    // Someone may have asked for it by hand, long after TorBox got it back from another person.
    if wanted != REFUSED && revive(db, title.transfer).await == Back::Here {
        asks::forget(db, &title.subject).await;
        if wanted > 0 {
            let mut message = news(&title, "is back").await;
            message["body"] = json!("TorBox has it again. Press play.");
            tell(db, &title, hears, message);
        }
        return;
    }
    begin(db, &title).await;
    if wanted == REFUSED {
        let _ = sqlx::query(
            "UPDATE asks SET message='Playback failed. Finding another copy…' WHERE subject=?",
        )
        .bind(&title.subject)
        .execute(db)
        .await;
    }
    let answer = search(db, &title, wanted > 0).await;
    match &answer {
        // Not a good moment. The title stays on the list, and the next try is in a while.
        Err(refusal) if follow::passing(refusal) => return asks::forget(db, &title.subject).await,
        _ => asks::settle(db, &title.subject, &answer).await,
    }
    match &answer {
        Ok(Json(v)) => {
            remember(db, &title, wanted > 0).await;
            if v["state"] != "available" {
                // From here on it is an ordinary request that finishes by itself.
                follow::take_over(db, &title, hears).await;
            } else if wanted > 0 {
                let message = follow::title_ready(&title, v).await;
                tell(db, &title, hears, back(message));
            }
        }
        Err(refusal) => {
            let why = refusal
                .message
                .clone()
                .unwrap_or_else(|| "No other copy is ready.".into());
            stop(db, &title, &why).await;
            let message = follow::title_trouble(&title, &why).await;
            tell(db, &title, hears, gone(message));
        }
    }
}
/// Why it isn't worth replacing without being asked.
async fn enough(db: &SqlitePool, title: &Title) -> Option<&'static str> {
    if title.kept {
        return None;
    }
    let (watched, before): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM watched WHERE kind=? AND title_id=? AND kept=0),
         EXISTS(SELECT 1 FROM returned WHERE subject=?)",
    )
    .bind(&title.kind)
    .bind(title.id)
    .bind(&title.subject)
    .fetch_one(db)
    .await
    .unwrap_or_default();
    if watched {
        Some("Someone here has already watched it.")
    } else if before {
        Some("Request already brought it back once.")
    } else {
        None
    }
}
async fn stop(db: &SqlitePool, title: &Title, why: &str) {
    gave_up(db, &title.subject, why).await;
}
/// The search for another copy ended without one.
pub(super) async fn gave_up(db: &SqlitePool, subject: &str, why: &str) {
    let _ = sqlx::query("UPDATE lost SET why=?,wanted=0 WHERE subject=?")
        .bind(why)
        .bind(subject)
        .execute(db)
        .await;
}
/// Counts what Request replaced unasked. A person asking starts the count again.
async fn remember(db: &SqlitePool, title: &Title, wanted: bool) {
    let _ = sqlx::query(if wanted {
        "DELETE FROM returned WHERE subject=?"
    } else {
        "INSERT OR REPLACE INTO returned(subject) VALUES(?)"
    })
    .bind(&title.subject)
    .execute(db)
    .await;
}
/// Shows it on the Downloads page.
async fn begin(db: &SqlitePool, title: &Title) {
    asks::begin(
        db,
        &title.subject,
        title.media(),
        &title.body(),
        &title.name,
        true,
    )
    .await;
    let art = title
        .item
        .as_ref()
        .filter(|_| title.tmdb.is_none())
        .map(|id| format!("/api/v1/cinema/art/{id}/Primary"));
    let _ = sqlx::query("UPDATE asks SET message=?,poster=coalesce(?,poster) WHERE subject=?")
        .bind(NEWS)
        .bind(art)
        .bind(&title.subject)
        .execute(db)
        .await;
}
/// `wanted`: someone waits for it, so TorBox may download a copy it doesn't have yet.
async fn search(db: &SqlitePool, title: &Title, wanted: bool) -> Result<Json<Value>, Refusal> {
    let mut body = title.body();
    body["next"] = json!(true);
    let state = State(db.clone());
    let bad = |_| Refusal::from(StatusCode::BAD_REQUEST);
    if title.kind == "movie" {
        let mut movie: Movie = serde_json::from_value(body).map_err(bad)?;
        movie.instant = !wanted;
        super::request(state, Json(movie)).await
    } else {
        let mut show: shows::Show = serde_json::from_value(body).map_err(bad)?;
        show.instant = !wanted;
        shows::request(state, Json(show)).await
    }
}
async fn news(title: &Title, words: &str) -> Value {
    let (mut message, name, _) = follow::dress(&title.subject, &title.body(), &title.name).await;
    message["title"] = json!(format!("{name} {words}"));
    message
}
/// "Casino is ready" reads oddly for a film that was there last month.
pub(super) fn back(mut message: Value) -> Value {
    if let Some(name) = message["title"]
        .as_str()
        .and_then(|t| t.strip_suffix(" is ready"))
    {
        message["title"] = json!(format!("{name} is back"));
        message["body"] = json!("Request found another copy. Press play to try it.");
    }
    message
}
pub(super) fn gone(mut message: Value) -> Value {
    if let Some(name) = message["title"]
        .as_str()
        .and_then(|t| t.strip_suffix(" needs a hand"))
    {
        message["title"] = json!(format!("{name} is gone for now"));
        message["body"] = json!(format!(
            "TorBox let it go. {}",
            message["body"].as_str().unwrap_or_default()
        ));
        message["url"] = json!("/?view=downloads");
    }
    message
}
/// Nobody knows who pressed play on the TV, so everyone hears about that one.
fn tell(db: &SqlitePool, title: &Title, hears: &str, message: Value) {
    let to = if hears == "all" {
        To::Everyone
    } else {
        To::Asker(title.device.as_deref())
    };
    push::post(db, to, message);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wrong_account_is_not_a_clean_up() {
        assert!(!suspicious(1, 1) && !suspicious(4, 4) && !suspicious(5, 40));
        assert!(suspicious(5, 6) && suspicious(30, 40));
    }
    #[test]
    fn says_what_happened() {
        let m = back(json!({"title":"Casino is ready","body":"x","play":"y"}));
        assert_eq!(
            (&m["title"], &m["play"]),
            (&json!("Casino is back"), &json!("y"))
        );
        let m = gone(json!({"title":"Casino needs a hand","body":"No other copy."}));
        assert_eq!(m["title"], "Casino is gone for now");
        assert_eq!(m["body"], "TorBox let it go. No other copy.");
    }
    #[test]
    fn an_hour_has_a_limit() {
        let two = Hourly(Mutex::new(Vec::new()), 2);
        assert!(two.spend() && two.spend() && !two.spend());
    }
    #[test]
    fn every_file_must_be_there() {
        let item = json!({"download_present":true,"files":[
            {"id":0,"name":"a.mkv","size":5},{"id":3,"name":"b.mkv","size":5}]});
        assert!(whole(&item, &HashSet::from([0, 3])));
        assert!(!whole(&item, &HashSet::from([0, 1])));
        let gone =
            json!({"download_present":false,"download_state":"expired","files":item["files"]});
        assert!(!whole(&gone, &HashSet::from([0])));
    }
}

#[tokio::test]
async fn separate_transfers_can_recover_together() {
    let held = gate(61).lock_owned().await;
    assert!(gate(61).try_lock_owned().is_err());
    let other = gate(62).try_lock_owned().unwrap();
    drop(held);
    assert!(gate(61).try_lock_owned().is_ok());
    assert!(gate(62).try_lock_owned().is_err());
    drop(other);
}
