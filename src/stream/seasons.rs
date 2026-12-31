//! Publishes one TV season as a folder of .strm files: "Show (2019) [tmdbid-1]/Season 02/…".
use super::*;
use std::collections::HashSet;

/// TV needs its own folder, because Jellyfin keeps movies and shows in separate libraries.
pub(crate) fn enabled() -> bool {
    let set = |name: &str| std::env::var(name).is_ok_and(|v| !v.trim().is_empty());
    super::enabled() && set("REQUEST_STREAM_SHOWS_DIR") && set("REQUEST_JELLYFIN_SHOWS_PATH")
}
pub(crate) fn preflight() -> Result<(), StatusCode> {
    playback_base()?;
    root("REQUEST_STREAM_SHOWS_DIR")?;
    jellyfin()?;
    Ok(())
}
pub(super) fn jellyfin() -> Result<Jellyfin, StatusCode> {
    Jellyfin::new(mapped("REQUEST_JELLYFIN_SHOWS_PATH")?)
}

pub(crate) struct Publish {
    pub(crate) transfer_id: i64,
    pub(crate) tmdb: i64,
    pub(crate) season: u32,
    pub(crate) episode: Option<u32>,
    pub(crate) title: String,
    pub(crate) year: Option<i64>,
    /// First episode, last episode and the TorBox file that holds them.
    pub(crate) episodes: Vec<(u32, u32, i64)>,
}

fn plain_dir(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
        && path.canonicalize().ok().as_deref() == Some(path)
}
fn plain_file(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
}
/// Several seasons share the show's folder, so it may exist already. A link never counts.
pub(super) fn folder(path: &Path) -> Result<(), StatusCode> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && plain_dir(path) => Ok(()),
        Err(_) => Err(StatusCode::CONFLICT),
    }
}

pub(crate) async fn create(db: &SqlitePool, input: &Publish) -> Result<i64, StatusCode> {
    let name = safe_name(&input.title).ok_or(StatusCode::BAD_REQUEST)?;
    let shows = root("REQUEST_STREAM_SHOWS_DIR")?;
    let base = playback_base()?;
    let client = jellyfin()?;
    let year = input.year.map(|y| format!(" ({y})")).unwrap_or_default();
    let show = shows.join(format!("{name}{year} [tmdbid-{}]", input.tmdb));
    let season = show.join(format!("Season {:02}", input.season));
    let id = match sqlx::query(
        "INSERT INTO stream_seasons(transfer_id,tmdb,season,episode,title,folder,state) VALUES(?,?,?,?,?,?,'preparing')",
    )
    .bind(input.transfer_id)
    .bind(input.tmdb)
    .bind(input.season)
    .bind(input.episode.unwrap_or(0))
    .bind(&input.title)
    .bind(season.to_string_lossy().to_string())
    .execute(db)
    .await
    {
        Ok(row) => row.last_insert_rowid(),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(StatusCode::CONFLICT);
        }
        Err(_) => return Err(DB),
    };
    let mut written: Vec<PathBuf> = Vec::new();
    let saved = async {
        folder(&show)?;
        folder(&season)?;
        for (first, last, file_id) in &input.episodes {
            let end = if last > first {
                format!("-E{last:02}")
            } else {
                String::new()
            };
            let path = season.join(format!("{name} S{:02}E{first:02}{end}.strm", input.season));
            let token = new_token()?;
            // The row comes first, so Jellyfin never meets a file whose token is unknown.
            sqlx::query(
                "INSERT INTO stream_episodes(season_id,first,last,file_id,token_hash,file_path) VALUES(?,?,?,?,?,?)",
            )
            .bind(id)
            .bind(first)
            .bind(last)
            .bind(file_id)
            .bind(token_hash(&token))
            .bind(path.to_string_lossy().to_string())
            .execute(db)
            .await
            .map_err(|_| DB)?;
            let url = base
                .join(&format!("stream/{token}"))
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|_| StatusCode::CONFLICT)?;
            written.push(path);
            file.write_all(format!("{url}\n").as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|_| DB)?;
        }
        File::open(&season)
            .and_then(|f| f.sync_all())
            .map_err(|_| DB)
    }
    .await;
    if let Err(status) = saved {
        for path in written {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&season);
        let _ = fs::remove_dir(&show);
        retire(db, id, "failed").await?;
        return Err(status);
    }
    scanned((true, id));
    // look() asks again when this fails, so a restart of Jellyfin does not lose the season.
    if client.refresh().await.is_err() {
        scans().remove(&(true, id));
    }
    Ok(id)
}
async fn retire(db: &SqlitePool, id: i64, state: &str) -> Result<(), StatusCode> {
    sqlx::query("UPDATE stream_episodes SET token_hash=NULL WHERE season_id=?")
        .bind(id)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    sqlx::query(
        "UPDATE stream_seasons SET state=?,jellyfin_item_id=NULL,updated_at=unixepoch() WHERE id=?",
    )
    .bind(state)
    .bind(id)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    Ok(())
}

type Row = (i64, i64, u32, String, Option<String>);
async fn files(db: &SqlitePool, id: i64) -> Result<Vec<Row>, StatusCode> {
    sqlx::query_as(
        "SELECT id,file_id,first,file_path,token_hash FROM stream_episodes WHERE season_id=? ORDER BY first",
    )
    .bind(id)
    .fetch_all(db)
    .await
    .map_err(|_| DB)
}

pub(crate) struct Seen {
    /// The season's own page in Jellyfin, once every episode is listed there.
    pub(crate) item: Option<String>,
    /// The first episode, which stands for all of them when playback is checked.
    pub(crate) episode: Option<String>,
    pub(crate) listed: usize,
    pub(crate) total: usize,
    pub(crate) transfer: i64,
}

pub(crate) async fn look(db: &SqlitePool, id: i64) -> Result<(Seen, Option<Problem>), StatusCode> {
    inspect(db, id, false).await
}
pub(crate) async fn inspect(
    db: &SqlitePool,
    id: i64,
    sync: bool,
) -> Result<(Seen, Option<Problem>), StatusCode> {
    let (transfer, season_dir, single,number): (i64, String, bool,u32) = sqlx::query_as(
        "SELECT transfer_id,folder,episode>0,season FROM stream_seasons WHERE id=? AND state NOT IN ('removed','failed')",
    )
    .bind(id)
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?
    .ok_or(StatusCode::GONE)?;
    let rows = files(db, id).await?;
    let shows = root("REQUEST_STREAM_SHOWS_DIR")?;
    let mut seen = Seen {
        item: None,
        episode: None,
        listed: 0,
        total: rows.len(),
        transfer,
    };
    let intact = !rows.is_empty()
        && plain_dir(Path::new(&season_dir))
        && rows
            .iter()
            .all(|r| plain_file(Path::new(&r.3)) && owns(Path::new(&r.3), r.4.as_deref()));
    let problem = if !intact {
        Some(Problem::File)
    } else {
        let client = jellyfin()?;
        let paths: Vec<_> = rows.iter().map(|r| PathBuf::from(&r.3)).collect();
        match client.find_episodes(&paths, &shows, number, &rows).await {
            Err(_) => Some(Problem::Jellyfin),
            Ok(found) => {
                seen.listed = found.len();
                if found.len() == rows.len() {
                    seen.episode = found.get(&paths[0]).map(|f| f.0.clone());
                    // Older servers may leave the season out. The episode's page works too.
                    seen.item = if single {
                        seen.episode.clone()
                    } else {
                        found
                            .get(&paths[0])
                            .and_then(|f| f.1.clone())
                            .or_else(|| seen.episode.clone())
                    };
                    None
                } else {
                    waiting(&client, (true, id)).await
                }
            }
        }
    };
    let problem = match problem {
        None if seen.item.is_some() && !sync => {
            let ids: HashSet<i64> = rows.iter().map(|r| r.1).collect();
            match crate::debrid::holds(db, transfer, &ids).await {
                Ok(true) => probe_files(db, transfer, ids)
                    .await
                    .err()
                    .map(Problem::Bytes),
                Ok(false) => Some(Problem::TorBox),
                Err(status) => return Err(status),
            }
        }
        other => other,
    };
    if sync && problem == Some(Problem::Jellyfin) {
        return Err(BAD_UPSTREAM);
    }
    let state = match (&problem, &seen.item) {
        (Some(_), _) => "repairing",
        (None, Some(_)) => "available",
        (None, None) => "preparing",
    };
    sqlx::query("UPDATE stream_seasons SET state=?,jellyfin_item_id=?,updated_at=unixepoch() WHERE id=? AND state NOT IN ('removed','failed') AND transfer_id=? AND (NOT ? OR state='available')")
        .bind(state)
        .bind(seen.item.as_ref())
        .bind(id).bind(transfer).bind(sync)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    Ok((seen, problem))
}

impl Jellyfin {
    /// Jellyfin's episode and season IDs for these files, newest episodes first.
    async fn find_episodes(
        &self,
        paths: &[PathBuf],
        root: &Path,
        number: u32,
        rows: &[Row],
    ) -> Result<HashMap<PathBuf, (String, Option<String>)>, StatusCode> {
        let mut wanted: Vec<(String, &PathBuf)> = Vec::new();
        for path in paths {
            let relative = path.strip_prefix(root).map_err(|_| DB)?;
            wanted.push((format!("/{}", relative.to_string_lossy()), path));
        }
        let mut found = HashMap::new();
        let mut last = 100;
        for page in index::order("Episode", &wanted[0].0, 100) {
            if page > last {
                return Ok(found);
            }
            let items = self.page("Episode", page, 200).await?;
            for item in &items {
                let Some(path) = item["Path"].as_str().map(|p| p.replace('\\', "/")) else {
                    continue;
                };
                if let Some((i, (_, ours))) = wanted
                    .iter()
                    .enumerate()
                    .find(|(_, (tail, _))| path.ends_with(tail))
                {
                    if item["ParentIndexNumber"]
                        .as_u64()
                        .is_some_and(|n| n != number as u64)
                        || item["IndexNumber"]
                            .as_u64()
                            .is_some_and(|n| n != rows[i].2 as u64)
                        || item["LocationType"] == "Virtual"
                    {
                        continue;
                    }
                    let id = item["Id"].as_str().ok_or(BAD_UPSTREAM)?.to_owned();
                    let season = item["SeasonId"].as_str().map(str::to_owned);
                    found.insert((*ours).clone(), (id, season));
                }
            }
            if items.len() < 200 {
                last = last.min(page)
            }
            if found.len() == paths.len() || (page == 0 && last == 0) {
                return Ok(found);
            }
        }
        // A bounded scan is inconclusive on a large library.
        if last < 100 {
            Ok(found)
        } else {
            Err(BAD_UPSTREAM)
        }
    }
}

/// Whether Jellyfin already has this season from somewhere else, such as Sonarr.
pub(crate) async fn elsewhere(
    series: &str,
    season: u32,
    wanted: usize,
    episode: Option<u32>,
) -> Result<Option<String>, StatusCode> {
    let data = numbered(series, season).await?;
    let real: Vec<_> = data.iter().collect();
    if let Some(n) = episode {
        return Ok(real.iter().find_map(|i| {
            let first = i["IndexNumber"].as_u64()?;
            let last = i["IndexNumberEnd"].as_u64().unwrap_or(first);
            if i["ParentIndexNumber"]
                .as_u64()
                .is_some_and(|s| s != u64::from(season))
                || !(first..=last).contains(&u64::from(n))
            {
                return None;
            }
            i["Id"].as_str().map(str::to_owned)
        }));
    }
    Ok((real.len() >= wanted.max(1))
        .then(|| real[0]["SeasonId"].as_str().unwrap_or(series).to_owned()))
}

pub(crate) async fn numbered(series: &str, season: u32) -> Result<Vec<Value>, StatusCode> {
    if series.len() != 32 || !series.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(BAD_UPSTREAM);
    }
    let client = jellyfin()?;
    let url = client
        .base
        .join(&format!("Shows/{series}/Episodes"))
        .map_err(|_| BAD_UPSTREAM)?;
    let response = client
        .http
        .get(url)
        .header("Authorization", client.authorization.clone())
        .query(&[
            ("season", season.to_string()),
            ("isMissing", "false".into()),
        ])
        .send()
        .await
        .map_err(|_| BAD_UPSTREAM)?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(vec![]);
    }
    if !response.status().is_success() {
        return Err(BAD_UPSTREAM);
    }
    let data: Value = response.json().await.map_err(|_| BAD_UPSTREAM)?;
    let rows = data["Items"].as_array().ok_or(BAD_UPSTREAM)?;
    if data["TotalRecordCount"]
        .as_u64()
        .is_some_and(|n| n > rows.len() as u64)
    {
        return Err(BAD_UPSTREAM);
    }
    Ok(rows
        .iter()
        .filter(|i| {
            i["LocationType"] != "Virtual"
                && i["IsMissing"] != true
                && i["ParentIndexNumber"]
                    .as_u64()
                    .is_none_or(|n| n == u64::from(season))
        })
        .cloned()
        .collect())
}

/// Removes only files Request wrote for this season, then the folders if nothing else is left.
pub(crate) async fn remove(db: &SqlitePool, id: i64) -> Result<(), StatusCode> {
    let state: Option<(String, String)> =
        sqlx::query_as("SELECT state,folder FROM stream_seasons WHERE id=?")
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(|_| DB)?;
    let (state, season) = state.ok_or(StatusCode::NOT_FOUND)?;
    if state == "removed" || state == "failed" {
        return Ok(());
    }
    let shows = root("REQUEST_STREAM_SHOWS_DIR")?;
    let season = PathBuf::from(season);
    let show = season.parent().ok_or(StatusCode::CONFLICT)?.to_owned();
    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT file_path,token_hash FROM stream_episodes WHERE season_id=?")
            .bind(id)
            .fetch_all(db)
            .await
            .map_err(|_| DB)?;
    if season.exists() {
        if show.parent() != Some(shows.as_path()) || !plain_dir(&show) || !plain_dir(&season) {
            return Err(StatusCode::CONFLICT);
        }
        // Look at every file before removing any.
        let mut ours = Vec::new();
        for (path, hash) in rows {
            let path = PathBuf::from(path);
            if path.symlink_metadata().is_err() {
                continue;
            }
            if path.parent() != Some(season.as_path())
                || !plain_file(&path)
                || !owns(&path, hash.as_deref())
            {
                return Err(StatusCode::CONFLICT);
            }
            ours.push(path);
        }
        for path in ours {
            fs::remove_file(path).map_err(|_| DB)?;
        }
        let _ = fs::remove_dir(&season);
        let _ = fs::remove_dir(&show);
    }
    retire(db, id, "removed").await?;
    if let Ok(client) = jellyfin() {
        let _ = client.refresh().await;
    }
    Ok(())
}

/// Limit concurrency across simultaneous season checks as well as within one pack.
/// Dropping the set cancels outstanding probes if a file fails or the caller leaves.
async fn probe_files(db: &SqlitePool, transfer: i64, ids: HashSet<i64>) -> Result<(), StatusCode> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let mut pending = ids.into_iter();
    let mut tasks = tokio::task::JoinSet::new();
    loop {
        while tasks.len() < 3 {
            let Some(file) = pending.next() else { break };
            let db = db.clone();
            tasks.spawn(async move {
                let _slot = SLOTS.acquire().await.map_err(|_| DB)?;
                crate::debrid::relay::reachable(&db, transfer, file).await
            });
        }
        let Some(done) = tasks.join_next().await else {
            return Ok(());
        };
        done.map_err(|_| DB)??;
    }
}
