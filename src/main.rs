mod acquisition;
mod audiobookbay;
mod bookmarks;
mod catalog;
mod discovery;
mod engines;
mod integrations;
mod library;
mod pipeline;
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode},
};
use tower_http::services::ServeDir;
#[derive(Serialize)]
struct Health {
    status: &'static str,
    mode: &'static str,
}
async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        mode: "foundation",
    })
}
async fn ready(State(db): State<SqlitePool>) -> StatusCode {
    if sqlx::query_scalar::<_, i64>("SELECT 1")
        .fetch_one(&db)
        .await
        .is_ok()
    {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = std::path::PathBuf::from(
        std::env::var("REQUEST_DATA_DIR").unwrap_or_else(|_| "data".into()),
    );
    tokio::fs::create_dir_all(&data).await?;
    let db = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(data.join("request.db"))
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true),
    )
    .await?;
    sqlx::migrate!().run(&db).await?;
    pipeline::offline::start(db.clone(), &data).await?;
    let pipeline = pipeline::start(db.clone()).await?;
    let discovery = discovery::start(db.clone(), pipeline.clone())?;
    let app = Router::new()
        .route(
            "/api/v1/soulseek",
            get(pipeline::soul::search).post(pipeline::soul::select),
        )
        .route("/api/v1/explore", get(discovery::search))
        .route("/api/v1/explore/home", get(discovery::home))
        .route(
            "/api/v1/explore/select",
            axum::routing::post(discovery::select),
        )
        .route(
            "/api/v1/explore/recommend",
            axum::routing::post(discovery::recommend),
        )
        .route("/api/v1/watches", axum::routing::post(discovery::follow))
        .route(
            "/api/v1/watches/{id}",
            axum::routing::delete(discovery::unfollow),
        )
        .route("/healthz", get(health))
        .route("/api/v1/offline", get(pipeline::offline::status))
        .route("/api/v1/sources", get(pipeline::search))
        .route("/readyz", get(ready))
        .route("/api/v1/health", get(health))
        .route("/api/v1/events", get(acquisition::events))
        .route("/api/v1/queue", get(acquisition::snapshot))
        .route(
            "/api/v1/activity/{id}/retry",
            axum::routing::post(acquisition::retry),
        )
        .route(
            "/api/v1/activity/{id}/cancel",
            axum::routing::post(acquisition::cancel_job),
        )
        .route("/api/v1/activity", get(acquisition::activity))
        .route(
            "/api/v1/queue/jobs/{id}/{action}",
            axum::routing::post(acquisition::manage),
        )
        .route("/api/v1/queue/jobs", get(acquisition::activity))
        .route(
            "/api/v1/queue/history/clear",
            axum::routing::post(acquisition::clear_history),
        )
        .route("/api/v1/activity/{id}/open", get(pipeline::open))
        .route("/api/v1/activity/{id}/cover", get(pipeline::cover))
        .route("/api/v1/activity/{id}/history", get(acquisition::history))
        .route("/api/v1/engines", get(engines::status))
        .route("/api/v1/providers", get(acquisition::providers))
        .route(
            "/api/v1/audiobooks/audiobookbay/approved",
            get(audiobookbay::approved).post(acquisition::download_listing),
        )
        .route(
            "/api/v1/audiobooks/audiobookbay/select",
            axum::routing::post(audiobookbay::select),
        )
        .route("/api/v1/audiobooks/audiobookbay", get(audiobookbay::search))
        .route(
            "/api/v1/requests",
            get(acquisition::list).post(acquisition::create),
        )
        .route(
            "/api/v1/requests/{id}/cancel",
            axum::routing::post(acquisition::cancel),
        )
        .route(
            "/api/v1/bookmarks",
            get(bookmarks::list).post(bookmarks::change),
        )
        .route("/api/v1/library/books", get(pipeline::collection::books))
        .route(
            "/api/v1/library/books/{id}/cover",
            get(pipeline::collection::cover),
        )
        .layer(axum::Extension(pipeline::collection::Cache::default()))
        .route("/api/v1/library/status", get(library::status))
        .route("/api/v1/library/matches", get(library::matches))
        .route("/api/v1/integrations", get(integrations::status))
        .route(
            "/api/v1/integrations/{id}/test",
            axum::routing::post(integrations::test_connection),
        )
        .route(
            "/api/v1/books/download",
            axum::routing::post(pipeline::soul::download),
        )
        .route("/api/v1/books/author", get(catalog::author))
        .route("/api/v1/books/browse", get(catalog::browse))
        .route("/api/v1/books/search", get(catalog::search))
        .route("/api/v1/books/{id}", get(catalog::detail))
        .route(
            "/api/v1/audiobooks/public-domain",
            get(catalog::public_domain),
        )
        .layer(axum::Extension(discovery))
        .layer(axum::Extension(pipeline))
        .layer(axum::Extension(catalog::Client::new()?))
        .nest(
            "/api",
            Router::new().fallback(|| async { StatusCode::NOT_FOUND }),
        )
        .fallback_service(ServeDir::new("web/build"))
        .with_state(db);
    let listener = tokio::net::TcpListener::bind(
        std::env::var("REQUEST_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into()),
    )
    .await?;
    axum::serve(listener, app).await?;
    Ok(())
}
