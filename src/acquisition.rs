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
