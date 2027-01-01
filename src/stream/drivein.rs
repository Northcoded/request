//! An evening at the drive-in, in Jellyfin. The short films become extras of one entry called
//! "Drive-In Theatre", so they stay out of the movie list, and a playlist runs them before the film.
use super::{
    archived::{HANDS, STAGE, free, sha1, stamp, tidy},
    *,
};
use crate::{archive::drivein::clip, push, push::To};
use axum::http::HeaderMap;
use tokio::{io::AsyncWriteExt, sync::Notify};

const HOST: &str = "Drive-In Theatre";
/// Stands in the movie list for all of them.
const SIGN: &str = "Drive-inOurFeaturePresentation-colorSwirl";
const SPARE: u64 = 2_000_000_000;
static WAKE: Notify = Notify::const_new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Evening {
    tmdb: i64,
    title: String,
    pieces: Vec<String>,
}
type Night = (
    i64,
    i64,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);
const ALL: &str = "SELECT id,tmdb,title,pieces,state,why,playlist,device,tries FROM drive_ins";

fn ready() -> bool {
    enabled() && root("REQUEST_STREAM_MOVIES_DIR").is_ok() && Jellyfin::movies().is_ok()
}
/// A name people can read on the TV, and that no two clips share.
fn stem(item: &str) -> Option<String> {
    let c = clip(item)?;
    let kind = match c.kind.as_str() {
        "newsreel" => "Newsreel",
        "cartoon" => "Cartoon",
        "trailer" => "Trailer",
        _ => "Drive-in",
    };
    let twin = crate::archive::drivein::all()
        .iter()
        .filter(|o| o.title == c.title && o.kind == c.kind)
        .position(|o| o.item == c.item)
        .unwrap_or(0);
    let twin = if twin > 0 {
        format!(" {}", twin + 1)
    } else {
        String::new()
    };
    safe_name(&format!("{kind} - {}{twin}", c.title))
}

impl Jellyfin {
    async fn say(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value, StatusCode> {
        let url = self.base.join(path).map_err(|_| BAD_UPSTREAM)?;
        let mut ask = self
            .http
            .request(method, url)
            .header("Authorization", self.authorization.clone())
            .query(query);
        if let Some(body) = body {
            ask = ask.json(&body);
        }
        let answer = ask.send().await.map_err(|_| BAD_UPSTREAM)?;
        match answer.status().as_u16() {
            204 => Ok(Value::Null),
            404 => Err(StatusCode::NOT_FOUND),
            200..=299 => Ok(answer.json().await.unwrap_or(Value::Null)),
            _ => Err(BAD_UPSTREAM),
        }
    }
    /// Whoever runs the server. The playlist is theirs, and everyone at home sees it.
    async fn owner(&self) -> Result<String, StatusCode> {
        let people = self.say(reqwest::Method::GET, "Users", &[], None).await?;
        let people = people.as_array().ok_or(BAD_UPSTREAM)?;
        people
            .iter()
            .find(|p| p["Policy"]["IsAdministrator"] == true)
            .or(people.first())
            .and_then(|p| p["Id"].as_str().map(str::to_owned))
            .ok_or(BAD_UPSTREAM)
    }
    /// A film by its number at TMDB, wherever in the library it is.
    async fn film(&self, tmdb: i64) -> Result<Option<String>, StatusCode> {
        for page in 0..100 {
            let items = self.page("Movie", page, 200).await?;
            let found = items.iter().find(|i| {
                i["ProviderIds"]["Tmdb"]
                    .as_str()
                    .and_then(|v| v.parse::<i64>().ok())
                    == Some(tmdb)
            });
            if let Some(item) = found {
                return Ok(item["Id"].as_str().map(str::to_owned));
            }
            if items.len() < 200 {
                return Ok(None);
            }
        }
        Ok(None)
    }
}

/// Every evening that was made, where it can play, and whether any can be made.
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let rows: Vec<Night> = sqlx::query_as(&format!("{ALL} ORDER BY id DESC"))
        .fetch_all(&db)
        .await
        .map_err(|_| DB)?;
    let have: Vec<String> = sqlx::query_scalar("SELECT item FROM drive_in_clips")
        .fetch_all(&db)
        .await
        .map_err(|_| DB)?;
    let base = Jellyfin::movies()
        .map(|j| j.base.to_string())
        .unwrap_or_default();
    Ok(Json(
        json!({"ready":ready(),"evenings":rows.iter().map(|(id, tmdb, title, pieces, state, why, playlist, _, _)| {
        let pieces: Vec<String> = serde_json::from_str(pieces).unwrap_or_default();
        json!({"id":id,"tmdb":tmdb,"title":title,"state":state,"why":why,"pieces":pieces,"clips":pieces.iter().filter_map(|p| clip(p)).map(crate::archive::drivein::shown).collect::<Vec<_>>(),
            "done":pieces.iter().filter(|p| have.contains(p)).count(),
            "link":playlist.as_ref().map(|p| format!("{base}web/index.html#!/details?id={p}"))})
    }).collect::<Vec<_>>()}),
    ))
}
pub(crate) async fn make(
    State(db): State<SqlitePool>,
    headers: HeaderMap,
    Json(evening): Json<Evening>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    guard()?;
    crate::archive::guard()?;
    let mut had = std::collections::HashSet::new();
    if !ready() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    if evening.tmdb <= 0
        || safe_name(&evening.title).is_none()
        || evening.pieces.is_empty()
        || evening.pieces.len() > 20
        || !evening
            .pieces
            .iter()
            .all(|p| clip(p).is_some() && had.insert(p))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let Some(_) = Jellyfin::movies()?.film(evening.tmdb).await? else {
        // The film comes first. Saving or requesting it is one tap away.
        return Err(StatusCode::FAILED_DEPENDENCY);
    };
    let old: Option<(Option<String>,)> =
        sqlx::query_as("SELECT playlist FROM drive_ins WHERE tmdb=?")
            .bind(evening.tmdb)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?;
    if let Some((Some(playlist),)) = old {
        drop_list(&playlist).await?;
    }
    sqlx::query("INSERT INTO drive_ins(tmdb,title,pieces,device) VALUES(?,?,?,?) ON CONFLICT(tmdb) DO UPDATE SET pieces=excluded.pieces,device=excluded.device,state='copying',why=NULL,playlist=NULL,items=NULL,tries=0,due=0")
        .bind(evening.tmdb)
        .bind(evening.title.trim())
        .bind(json!(evening.pieces).to_string())
        .bind(push::device(&headers))
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    WAKE.notify_one();
    Ok((StatusCode::CREATED, Json(json!({"state":"copying"}))))
}
async fn drop_list(playlist: &str) -> Result<(), StatusCode> {
    let jelly = Jellyfin::movies()?;
    match jelly
        .say(
            reqwest::Method::DELETE,
            &format!("Items/{playlist}"),
            &[],
            None,
        )
        .await
    {
        // Somebody deleted it in Jellyfin already.
        Ok(_) | Err(StatusCode::NOT_FOUND) => Ok(()),
        Err(why) => Err(why),
    }
}
/// Takes the playlist away, and the short films no other evening needs.
pub(crate) async fn clear(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let _hands = HANDS.lock().await;
    let (playlist,): (Option<String>,) =
        sqlx::query_as("SELECT playlist FROM drive_ins WHERE id=?")
            .bind(id)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?
            .ok_or(StatusCode::NOT_FOUND)?;
    if let Some(playlist) = playlist {
        drop_list(&playlist).await?;
    }
    sqlx::query("DELETE FROM drive_ins WHERE id=?")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    sweep(&db).await?;
    if let Ok(jelly) = Jellyfin::movies() {
        let _ = jelly.refresh().await;
    }
    Ok(StatusCode::NO_CONTENT)
}
async fn sweep(db: &SqlitePool) -> Result<(), StatusCode> {
    let top = root("REQUEST_STREAM_MOVIES_DIR")?;
    let spare: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT item,path,stamp FROM drive_in_clips WHERE (item!=?1 AND item NOT IN (SELECT value FROM drive_ins,json_each(pieces)))
         OR (item=?1 AND NOT EXISTS(SELECT 1 FROM drive_ins)) ORDER BY item=?1",
    )
    .bind(SIGN)
    .fetch_all(db)
    .await
    .map_err(|_| DB)?;
    for (item, path, known) in spare {
        let path = PathBuf::from(path);
        // One that somebody changed stays, and Request forgets about it.
        if path.starts_with(top.join(HOST))
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && stamp(&m) == known)
        {
            fs::remove_file(&path).map_err(|_| DB)?;
            if let Some(folder) = path.parent() {
                tidy(&top, folder);
            }
        }
        sqlx::query("DELETE FROM drive_in_clips WHERE item=?")
            .bind(item)
            .execute(db)
            .await
            .map_err(|_| DB)?;
    }
    Ok(())
}

// ---- Playing it on a TV ----

/// Screens that Jellyfin can start something on.
pub(crate) async fn screens() -> Result<Json<Value>, StatusCode> {
    guard()?;
    let open = sessions().await?;
    Ok(Json(
        open.as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["SupportsRemoteControl"] == true && s["UserId"].is_string())
            .filter_map(|s| {
                Some(json!({"id":s["Id"].as_str()?,"name":s["DeviceName"],"app":s["Client"],"who":s["UserName"],"busy":s["NowPlayingItem"].is_object()}))
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Screen {
    screen: String,
}
pub(crate) async fn play(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
    Json(on): Json<Screen>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let items: Option<String> =
        sqlx::query_scalar("SELECT items FROM drive_ins WHERE id=? AND state='ready'")
            .bind(id)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?
            .flatten();
    let items: Vec<String> = items
        .and_then(|i| serde_json::from_str(&i).ok())
        .ok_or(StatusCode::NOT_FOUND)?;
    // Only a screen that is open right now, never an address from outside.
    let Json(open) = screens().await?;
    let screen = open
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str())
        .find(|s| *s == on.screen)
        .filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .ok_or(StatusCode::GONE)?;
    Jellyfin::movies()?
        .say(
            reqwest::Method::POST,
            &format!("Sessions/{screen}/Playing"),
            &[("playCommand", "PlayNow"), ("itemIds", &items.join(","))],
            None,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- Making it ----

/// Copies one short film and checks it. It appears under its name once it is whole.
async fn fetch(item: &str, to: &Path, stage: &Path) -> Result<(), &'static str> {
    const DISK: &str = "The disk can’t be written to.";
    const QUIET: &str = "archive.org isn’t answering.";
    let c = clip(item).ok_or("One of the pieces is gone.")?;
    seasons::folder(stage).map_err(|_| DISK)?;
    if free(stage).is_some_and(|f| f < c.bytes + SPARE) {
        return Err("There isn’t enough free space.");
    }
    let held = stage.join(format!("drive-in-{}.part", crate::known::now()));
    let copied = async {
        let url = c.url().ok_or(QUIET)?;
        let mut answer = crate::archive::stream(&url, 0, c.bytes)
            .await
            .map_err(|_| QUIET)?;
        let mut out = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&held)
            .await
            .map_err(|_| DISK)?;
        let mut have = 0u64;
        while let Some(chunk) = answer.chunk().await.map_err(|_| QUIET)? {
            have += chunk.len() as u64;
            if have > c.bytes {
                return Err(QUIET);
            }
            out.write_all(&chunk).await.map_err(|_| DISK)?;
        }
        out.sync_all().await.map_err(|_| DISK)?;
        let check = held.clone();
        let sum = tokio::task::spawn_blocking(move || sha1(&check)).await;
        if have != c.bytes || !sum.is_ok_and(|s| s.is_ok_and(|s| s.eq_ignore_ascii_case(&c.sha1))) {
            return Err("A copy didn’t match the Archive’s checksum.");
        }
        if to.symlink_metadata().is_ok() {
            return Err("Something else has that name in the Drive-In Theatre folder.");
        }
        fs::rename(&held, to).map_err(|_| DISK)
    }
    .await;
    if copied.is_err() {
        let _ = fs::remove_file(&held);
    }
    copied
}
/// The next piece that isn't here yet. True when there is nothing left to copy.
async fn copy(db: &SqlitePool, pieces: &[String]) -> Result<bool, &'static str> {
    const LATER: &str = "The library folder isn’t there.";
    let top = root("REQUEST_STREAM_MOVIES_DIR").map_err(|_| LATER)?;
    let have: Vec<(String, String)> = sqlx::query_as("SELECT item,path FROM drive_in_clips")
        .fetch_all(db)
        .await
        .map_err(|_| LATER)?;
    let there = |item: &str| {
        have.iter()
            .any(|h| h.0 == item && Path::new(&h.1).is_file())
    };
    let Some(item) = std::iter::once(SIGN)
        .chain(pieces.iter().map(String::as_str))
        .find(|i| !there(i))
    else {
        return Ok(true);
    };
    let _hands = HANDS.lock().await;
    let host = top.join(HOST);
    seasons::folder(&host).map_err(|_| LATER)?;
    let to = if item == SIGN {
        host.join(format!("{HOST}.mp4"))
    } else {
        let extras = host.join("extras");
        seasons::folder(&extras).map_err(|_| LATER)?;
        extras.join(format!(
            "{}.mp4",
            stem(item).ok_or("One of the pieces is gone.")?
        ))
    };
    // Put there just before a restart.
    let ours = to
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && Some(m.len()) == clip(item).map(|c| c.bytes));
    if !ours {
        fetch(item, &to, &top.join(STAGE)).await?;
    }
    let meta = to.symlink_metadata().map_err(|_| LATER)?;
    sqlx::query("INSERT INTO drive_in_clips VALUES(?,?,?) ON CONFLICT(item) DO UPDATE SET path=excluded.path,stamp=excluded.stamp")
        .bind(item)
        .bind(to.to_string_lossy().to_string())
        .bind(stamp(&meta))
        .execute(db)
        .await
        .map_err(|_| LATER)?;
    Ok(false)
}
/// Finds the pieces in Jellyfin and puts them on a playlist. Nothing when it hasn't seen them all.
async fn enlist(
    tmdb: i64,
    title: &str,
    pieces: &[String],
) -> Result<Option<(String, Vec<String>)>, StatusCode> {
    let jelly = Jellyfin::movies()?;
    let top = root("REQUEST_STREAM_MOVIES_DIR")?;
    let Some(film) = jelly.film(tmdb).await? else {
        return Err(StatusCode::NOT_FOUND);
    };
    let sign = top.join(HOST).join(format!("{HOST}.mp4"));
    let Some(host) = jelly.find(&sign, &top, None).await? else {
        return Ok(None);
    };
    let owner = jelly.owner().await?;
    let extras = jelly
        .say(
            reqwest::Method::GET,
            &format!("Items/{host}/SpecialFeatures"),
            &[("userId", &owner)],
            None,
        )
        .await?;
    let mut items = Vec::new();
    for piece in pieces {
        let found = if piece == SIGN {
            Some(host.clone())
        } else {
            let name = stem(piece).ok_or(DB)?;
            extras
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["Name"].as_str() == Some(&name))
                .and_then(|e| e["Id"].as_str().map(str::to_owned))
        };
        match found {
            Some(id) => items.push(id),
            None => return Ok(None),
        }
    }
    // "Please put the speaker back" comes when it's over.
    let over = pieces
        .iter()
        .rev()
        .take_while(|p| clip(p).is_some_and(|c| c.kind == "goodnight"))
        .count();
    items.insert(items.len() - over, film);
    let made = jelly
        .say(
            reqwest::Method::POST,
            "Playlists",
            &[],
            Some(json!({"Name":format!("Drive-in: {title}"),"Ids":items,"UserId":owner,"MediaType":"Video","IsPublic":true})),
        )
        .await?;
    let playlist = made["Id"].as_str().ok_or(BAD_UPSTREAM)?.to_owned();
    Ok(Some((playlist, items)))
}
async fn step(db: &SqlitePool) -> bool {
    let night: Option<Night> = sqlx::query_as(&format!(
        "{ALL} WHERE state IN ('copying','listing') AND due<=unixepoch() ORDER BY due,id LIMIT 1"
    ))
    .fetch_optional(db)
    .await
    .unwrap_or(None);
    let Some((id, tmdb, title, pieces, state, _, _, device, tries)) = night else {
        return false;
    };
    let pieces: Vec<String> = serde_json::from_str(&pieces).unwrap_or_default();
    let set = async |state: &str, why: Option<&str>, wait: i64, again: bool| {
        let _ = sqlx::query("UPDATE drive_ins SET state=?,why=?,due=unixepoch()+?,tries=CASE WHEN ? THEN tries+1 ELSE 0 END WHERE id=?")
            .bind(state)
            .bind(why)
            .bind(wait)
            .bind(again)
            .bind(id)
            .execute(db)
            .await;
    };
    if state == "copying" {
        match copy(db, &pieces).await {
            Ok(false) => set("copying", None, 0, false).await,
            Ok(true) => {
                if let Ok(jelly) = Jellyfin::movies() {
                    let _ = jelly.refresh().await;
                }
                set("listing", None, 4, false).await;
            }
            Err(why) if tries < 6 => set("copying", Some(why), 20 << tries, true).await,
            Err(why) => set("failed", Some(why), 0, true).await,
        }
        return true;
    }
    match enlist(tmdb, &title, &pieces).await {
        Ok(Some((playlist, items))) => {
            let saved = sqlx::query("UPDATE drive_ins SET state='ready',why=NULL,playlist=?,items=? WHERE id=?")
                .bind(&playlist)
                .bind(json!(items).to_string())
                .bind(id)
                .execute(db)
                .await
                .is_ok_and(|r| r.rows_affected() > 0);
            if !saved {
                // Cleared meanwhile.
                let _ = drop_list(&playlist).await;
                return true;
            }
            push::post(
                db,
                To::Asker(device.as_deref()),
                json!({"title":"The drive-in is open","body":format!("{title} is ready in Jellyfin, with everything before it."),"tag":format!("drive-in-{id}"),"url":format!("/drive-in/{tmdb}")}),
            );
        }
        Err(StatusCode::NOT_FOUND) => set("failed", Some("The film isn’t in Jellyfin any more."), 0, true).await,
        // Jellyfin is still looking through its folders, or didn't answer.
        _ if tries < 40 => set("listing", None, 5 + tries * 2, true).await,
        _ => set("failed", Some("Jellyfin hasn’t listed the short films. Check that the movies folder is in its library."), 0, true).await,
    }
    true
}
pub(crate) async fn work(db: SqlitePool, mut stop: crate::pipeline::Stop) {
    if guard().is_err() || crate::archive::guard().is_err() {
        return;
    }
    while !*stop.borrow() {
        if step(&db).await {
            continue;
        }
        tokio::select! {
            _ = WAKE.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(3)) => {}
            _ = stop.changed() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_piece_has_its_own_name() {
        assert!(clip(SIGN).is_some());
        let mut had = std::collections::HashSet::new();
        for c in crate::archive::drivein::all() {
            let name = stem(&c.item).unwrap_or_else(|| panic!("{}", c.item));
            assert!(had.insert(name.to_lowercase()), "{name}");
        }
    }
}
