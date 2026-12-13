use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct Provider {
    id: &'static str,
    name: &'static str,
    discovery: bool,
    acquisition: bool,
}

pub async fn providers() -> Json<Vec<Provider>> {
    Json(vec![
        Provider { id: "openlibrary", name: "Open Library", discovery: true, acquisition: false },
        Provider { id: "librivox", name: "LibriVox", discovery: true, acquisition: false },
        Provider { id: "internet_archive", name: "Internet Archive", discovery: false, acquisition: false },
        Provider { id: "local", name: "Personal library", discovery: false, acquisition: false },
        Provider { id: "audiobookshelf", name: "Audiobookshelf", discovery: false, acquisition: false },
    ])
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn acquisition_schema_is_durable_and_deduplicates() {
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        sqlx::query("INSERT INTO media_requests(provider,external_id,title) VALUES ('librivox','1','Example')").execute(&db).await.unwrap();
        sqlx::query("INSERT INTO acquisition_jobs(request_id) VALUES (1)").execute(&db).await.unwrap();
        assert!(sqlx::query("INSERT INTO acquisition_jobs(request_id) VALUES (1)").execute(&db).await.is_err());
        sqlx::query("UPDATE acquisition_jobs SET state='cancelled' WHERE id=1").execute(&db).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM acquisition_events").fetch_one(&db).await.unwrap();
        assert_eq!(count, 2);
        sqlx::query("INSERT INTO acquisition_jobs(request_id) VALUES (1)").execute(&db).await.unwrap();
    }
}

#[derive(serde::Deserialize)]
pub struct NewRequest { key: String, title: String }
#[derive(Serialize, sqlx::FromRow)]
pub struct RequestRow { id: i64, title: String, external_id: String, state: String }

fn enabled() -> bool { std::env::var("REQUEST_ENABLE_LAN_QUEUE").as_deref() == Ok("true") }

pub async fn list(axum::extract::State(db): axum::extract::State<sqlx::SqlitePool>) -> Result<Json<Vec<RequestRow>>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    if !enabled() { return Err(StatusCode::FORBIDDEN); }
    let rows = sqlx::query_as::<_, RequestRow>("SELECT r.id,r.title,r.external_id,j.state FROM media_requests r JOIN acquisition_jobs j ON j.id=(SELECT max(id) FROM acquisition_jobs WHERE request_id=r.id) ORDER BY j.id DESC LIMIT 100").fetch_all(&db).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
}

pub async fn create(axum::extract::State(db): axum::extract::State<sqlx::SqlitePool>, Json(input): Json<NewRequest>) -> Result<Json<RequestRow>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    if !enabled() { return Err(StatusCode::FORBIDDEN); }
    let valid = input.key.strip_prefix("/works/OL").and_then(|s|s.strip_suffix('W')).is_some_and(|s| !s.is_empty() && s.len()<=16 && s.bytes().all(|b|b.is_ascii_digit()));
    let title = input.title.trim();
    if !valid || title.is_empty() || title.len()>500 { return Err(StatusCode::BAD_REQUEST); }
    let mut tx=db.begin().await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO media_requests(provider,external_id,title) VALUES ('openlibrary',?,?) ON CONFLICT(provider,external_id) DO NOTHING").bind(&input.key).bind(title).execute(&mut *tx).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    let id:i64=sqlx::query_scalar("SELECT id FROM media_requests WHERE provider='openlibrary' AND external_id=?").bind(&input.key).fetch_one(&mut *tx).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    sqlx::query("INSERT INTO acquisition_jobs(request_id) SELECT ? WHERE NOT EXISTS (SELECT 1 FROM acquisition_jobs WHERE request_id=? AND state NOT IN ('cancelled','failed'))").bind(id).bind(id).execute(&mut *tx).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    let row=sqlx::query_as::<_,RequestRow>("SELECT r.id,r.title,r.external_id,j.state FROM media_requests r JOIN acquisition_jobs j ON j.request_id=r.id WHERE r.id=? ORDER BY j.id DESC LIMIT 1").bind(id).fetch_one(&mut *tx).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(row))
}

pub async fn cancel(axum::extract::State(db): axum::extract::State<sqlx::SqlitePool>, axum::extract::Path(id): axum::extract::Path<i64>) -> axum::http::StatusCode {
    use axum::http::StatusCode;
    if !enabled() { return StatusCode::FORBIDDEN; }
    match sqlx::query("UPDATE acquisition_jobs SET state='cancelled',updated_at=unixepoch() WHERE request_id=? AND state='requested'").bind(id).execute(&db).await {
        Ok(r) if r.rows_affected()>0 => StatusCode::NO_CONTENT,
        Ok(_) => StatusCode::CONFLICT,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ActivityRow { job_id:i64, request_id:i64, title:String, provider:String, state:String, updated_at:i64, attempt:i64 }
#[derive(Serialize, sqlx::FromRow)]
pub struct ActivityEvent { state:String, created_at:i64 }
pub async fn activity(axum::extract::State(db):axum::extract::State<sqlx::SqlitePool>) -> Result<Json<Vec<ActivityRow>>,axum::http::StatusCode> {
    use axum::http::StatusCode;
    if !enabled(){return Err(StatusCode::FORBIDDEN)}
    Ok(Json(sqlx::query_as::<_,ActivityRow>("SELECT j.id AS job_id,r.id AS request_id,r.title,r.provider,j.state,j.updated_at,j.attempt FROM acquisition_jobs j JOIN media_requests r ON r.id=j.request_id ORDER BY j.id DESC LIMIT 100").fetch_all(&db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?))
}
pub async fn history(axum::extract::State(db):axum::extract::State<sqlx::SqlitePool>,axum::extract::Path(id):axum::extract::Path<i64>) -> Result<Json<Vec<ActivityEvent>>,axum::http::StatusCode>{
    use axum::http::StatusCode;
    if !enabled(){return Err(StatusCode::FORBIDDEN)}
    Ok(Json(sqlx::query_as::<_,ActivityEvent>("SELECT state,created_at FROM acquisition_events WHERE job_id=? ORDER BY id DESC LIMIT 100").bind(id).fetch_all(&db).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?))
}
