//! Something a person picked from the Internet Archive, put in the movies library as one small .strm
//! file. The video stays at archive.org. Removing it takes back that one file and nothing else.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pick {
    item: String,
    file: String,
    title: String,
    year: Option<i64>,
    /// The film it is, when it was found on that film's page. Jellyfin then knows its poster.
    tmdb: Option<i64>,
}
type Row = (
    i64,
    String,
    String,
    String,
    Option<i64>,
    Option<i64>,
    Option<String>,
);
fn shown((id, item, file, title, year, tmdb, _): Row) -> Value {
    json!({"id":id,"item":item,"file":file,"title":title,"year":year,"tmdb":tmdb})
}
const ALL: &str = "SELECT id,item,file,title,year,tmdb,path FROM archive_saves";

/// What was saved, and whether saving works on this server.
pub(crate) async fn list(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "{ALL} WHERE path IS NOT NULL ORDER BY id DESC LIMIT 500"
    ))
    .fetch_all(&db)
    .await
    .map_err(|_| DB)?;
    let ready =
        enabled() && root("REQUEST_STREAM_MOVIES_DIR").is_ok() && Jellyfin::movies().is_ok();
    Ok(Json(
        json!({"ready":ready,"items":rows.into_iter().map(shown).collect::<Vec<_>>()}),
    ))
}

fn write(folder: &Path, full: &Path, url: &str) -> Result<(), StatusCode> {
    fs::create_dir(folder).map_err(|_| StatusCode::CONFLICT)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(full)
        .map_err(|_| StatusCode::CONFLICT)?;
    file.write_all(format!("{url}\n").as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| DB)
}
pub(crate) async fn save(
    State(db): State<SqlitePool>,
    Json(pick): Json<Pick>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    guard()?;
    let name = safe_name(pick.title.trim()).ok_or(StatusCode::BAD_REQUEST)?;
    if pick.year.is_some_and(|y| !(1880..=2100).contains(&y))
        || pick.tmdb.is_some_and(|t| t <= 0)
        || pick.file.len() > 400
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let movies = root("REQUEST_STREAM_MOVIES_DIR")?;
    let jellyfin = Jellyfin::movies()?;
    // The address comes from the Archive's own list, never from whoever asks.
    let url = crate::archive::picked(&pick.item, &pick.file).await?;
    let known: Option<Row> = sqlx::query_as(&format!("{ALL} WHERE item=? AND file=?"))
        .bind(&pick.item)
        .bind(&pick.file)
        .fetch_optional(&db)
        .await
        .map_err(|_| DB)?;
    if let Some(row) = known {
        if row.6.is_some() {
            return Ok((StatusCode::OK, Json(shown(row))));
        }
        // Left behind by a save that never finished.
        sqlx::query("DELETE FROM archive_saves WHERE id=? AND path IS NULL")
            .bind(row.0)
            .execute(&db)
            .await
            .map_err(|_| DB)?;
    }
    let id = match sqlx::query(
        "INSERT INTO archive_saves(item,file,title,year,tmdb,url) VALUES(?,?,?,?,?,?)",
    )
    .bind(&pick.item)
    .bind(&pick.file)
    .bind(pick.title.trim())
    .bind(pick.year)
    .bind(pick.tmdb)
    .bind(&url)
    .execute(&db)
    .await
    {
        Ok(row) => row.last_insert_rowid(),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(StatusCode::CONFLICT);
        }
        Err(_) => return Err(DB),
    };
    let year = pick.year.map(|y| format!(" ({y})")).unwrap_or_default();
    let film = pick
        .tmdb
        .map(|t| format!(" [tmdbid-{t}]"))
        .unwrap_or_default();
    // A folder of its own, so nothing that is there already can be touched.
    let folder = movies.join(format!("{name}{year}{film} [Archive-{id}]"));
    let full = folder.join(format!("{name}{year}.strm"));
    if let Err(why) = write(&folder, &full, &url) {
        let _ = fs::remove_file(&full);
        let _ = fs::remove_dir(&folder);
        let _ = sqlx::query("DELETE FROM archive_saves WHERE id=?")
            .bind(id)
            .execute(&db)
            .await;
        return Err(why);
    }
    sqlx::query("UPDATE archive_saves SET path=? WHERE id=?")
        .bind(full.to_string_lossy().to_string())
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    let told = jellyfin.refresh().await.is_ok();
    Ok((
        StatusCode::CREATED,
        Json(
            json!({"id":id,"item":pick.item,"file":pick.file,"title":pick.title.trim(),"year":pick.year,
            "tmdb":pick.tmdb,"told":told}),
        ),
    ))
}
pub(crate) async fn remove(
    State(db): State<SqlitePool>,
    RoutePath(id): RoutePath<i64>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let (url, path): (String, Option<String>) =
        sqlx::query_as("SELECT url,path FROM archive_saves WHERE id=?")
            .bind(id)
            .fetch_optional(&db)
            .await
            .map_err(|_| DB)?
            .ok_or(StatusCode::NOT_FOUND)?;
    let movies = root("REQUEST_STREAM_MOVIES_DIR")?;
    if let Some(path) = path.map(PathBuf::from)
        && path.symlink_metadata().is_ok()
    {
        let folder = path.parent().ok_or(StatusCode::CONFLICT)?;
        let ours = folder.parent() == Some(movies.as_path())
            && folder.canonicalize().ok().as_deref() == Some(folder)
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() < 4096)
            && fs::read_to_string(&path).is_ok_and(|text| text.trim() == url);
        if !ours {
            return Err(StatusCode::CONFLICT);
        }
        fs::remove_file(&path).map_err(|_| DB)?;
        // Only when nothing else is in it.
        let _ = fs::remove_dir(folder);
    }
    sqlx::query("DELETE FROM archive_saves WHERE id=?")
        .bind(id)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    if let Ok(jellyfin) = Jellyfin::movies() {
        let _ = jellyfin.refresh().await;
    }
    Ok(StatusCode::NO_CONTENT)
}
