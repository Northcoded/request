mod acquisition;
mod alarm;
mod archive;
mod audiobookbay;
mod auth;
mod backup;
mod blogs;
mod bookmarks;
mod books;
mod catalog;
mod checks;
mod cinema;
mod coming;
mod covers;
mod debrid;
mod deep;
mod discovery;
mod engines;
mod explore;
mod foryou;
mod gallery;
mod hidden;
mod insights;
mod integrations;
mod jellyfin;
mod known;
mod lettering;
mod library;
mod local;
mod mdblist;
mod pipeline;
mod playback;
mod profiles;
mod prowlarr;
mod push;
mod reviews;
mod shelves;
mod store;
mod stream;
mod titles;
mod watchlist;
mod workers;
use std::future::IntoFuture;

use axum::{Json, Router, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode},
};
use tower_http::{
    compression::{CompressionLayer, Predicate},
    services::{ServeDir, ServeFile},
};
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
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Inside a container Request is process 1, which ignores stop signals
    // unless it handles them.
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let (stop, stopping) = tokio::sync::watch::channel(false);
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
    backup::before_migrating(&db, &data, &sqlx::migrate!()).await?;
    sqlx::migrate!().run(&db).await?;
    if let Err(why) = pipeline::offline::start(db.clone(), &data).await {
        eprintln!("Offline backups are off: {why}. Restart Request after fixing this.");
    }
    covers::start(&data);
    known::start(&data).await;
    archive::finds::start(&data).await;
    catalog::start(&data);
    let (pipeline, worker) = pipeline::start(db.clone(), stopping.clone()).await;
    let discovery = discovery::start(db.clone(), pipeline.clone())?;
    debrid::movies::follow::recover(&db).await?;
    let (monitor, mut jobs) = workers::start(&db, stopping.clone());
    jobs.spawn(stream::archived::work(db.clone(), stopping.clone()));
    jobs.spawn(archive::follows::work(db.clone(), stopping.clone()));
    jobs.spawn(archive::serials::work(db.clone(), stopping.clone()));
    jobs.spawn(archive::inside::work(stopping.clone()));
    jobs.spawn(stream::drivein::work(db.clone(), stopping.clone()));
    jobs.spawn(stream::commentary::work(db.clone(), stopping.clone()));
    let bind = std::env::var("REQUEST_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let auth = auth::Auth::start(db.clone(), &bind);
    let collection = pipeline::collection::Cache::default();
    collection.warm();
    jobs.spawn(pipeline::waits::work(
        db.clone(),
        discovery.clone(),
        collection.clone(),
        stopping.clone(),
    ));
    let app = Router::new()
        .route(
            "/api/v1/cinema/profiles",
            axum::routing::post(profiles::create),
        )
        .route(
            "/api/v1/cinema/profiles/{id}",
            get(profiles::read).post(profiles::write),
        )
        .route("/api/v1/cinema/deep", get(deep::catalogue).post(deep::grow))
        .route(
            "/api/v1/cinema/deep/history",
            get(deep::history).post(deep::mark),
        )
        .route("/api/v1/cinema/deep/director/{id}", get(deep::director))
        .route("/api/v1/cinema/deep/festival", get(deep::festival))
        .route("/api/v1/cinema/deep/like/{id}", get(deep::like))
        .route("/api/v1/cinema/connections", get(local::connections))
        .route("/api/v1/cinema/search", get(local::search))
        .route("/api/v1/cinema/curated", get(mdblist::directory))
        .route(
            "/api/v1/cinema/curated/{owner}/{slug}",
            get(mdblist::curated),
        )
        .route("/api/v1/cinema/explore/{kind}", get(explore::browse))
        .route(
            "/api/v1/cinema/connections/{role}/{id}",
            get(explore::credits),
        )
        .route("/api/v1/cinema/playable/{id}", get(explore::check))
        .route("/api/v1/playback/jellyfin/{id}", get(playback::info))
        .route("/api/v1/playback/jellyfin/{id}/media", get(playback::media))
        .route("/api/v1/cinema/library", get(cinema::library))
        .route("/api/v1/cinema/art/{id}/{kind}", get(cinema::image))
        .route("/api/v1/cinema/discover/{shelf}", get(cinema::discover))
        .route("/api/v1/cinema/shelf/{name}", get(shelves::shelf))
        .route("/api/v1/cinema/fitting/{kind}/{age}", get(shelves::fitting))
        .route("/api/v1/cinema/title/{kind}/{id}", get(titles::title))
        .route("/api/v1/cinema/collection/{id}", get(titles::collection))
        .route(
            "/api/v1/cinema/episodes/{id}/{season}",
            get(titles::episodes),
        )
        .route("/api/v1/cinema/person/{id}", get(titles::person))
        .route("/api/v1/cinema/ratings/{imdb}", get(titles::ratings))
        .route("/api/v1/cinema/ages/{kind}", get(mdblist::ages))
        .route("/api/v1/cinema/saga/{imdb}", get(titles::saga))
        .route("/api/v1/cinema/world/{id}", get(titles::world))
        .route("/api/v1/cinema/lettering/{kind}/{id}", get(lettering::find))
        .route(
            "/api/v1/cinema/lettering/{kind}/{id}/picture",
            get(lettering::picture),
        )
        .route("/api/v1/cinema/gallery/{kind}/{id}", get(gallery::find))
        .route(
            "/api/v1/cinema/gallery/{kind}/{id}/{piece}",
            get(gallery::picture),
        )
        .route("/api/v1/cinema/awards/{imdb}", get(titles::awards))
        .route("/api/v1/cinema/review/{kind}/{id}", get(reviews::review))
        .route_service(
            "/api/v1/cinema/local",
            tower_http::services::ServeFile::new("/catalog/titles.json"),
        )
        .route("/api/v1/archive/shelf", get(archive::shelf))
        .route("/api/v1/archive/shelves/{group}", get(archive::shelves))
        .route("/api/v1/archive/year/{year}", get(archive::year_of))
        .route("/api/v1/archive/today", get(archive::today))
        .route("/api/v1/archive/like/{id}", get(archive::like))
        .route("/api/v1/archive/search", get(archive::search))
        .route("/api/v1/archive/taped", get(archive::on_tape))
        .route("/api/v1/archive/film", get(archive::whole_films))
        .route("/api/v1/archive/extras", get(archive::extras::extras))
        .route("/api/v1/archive/commentary", get(archive::commentary::list))
        .route(
            "/api/v1/commentary/{tmdb}",
            get(stream::commentary::list).post(stream::commentary::set),
        )
        .route(
            "/api/v1/commentary/{tmdb}/{item}",
            axum::routing::delete(stream::commentary::remove),
        )
        .merge(
            Router::new()
                .route(
                    "/api/v1/cinemania",
                    get(stream::cinemania::status)
                        .post(stream::cinemania::get)
                        .delete(stream::cinemania::remove),
                )
                .route("/api/v1/cinemania/{file}", get(stream::cinemania::file))
                .with_state(stream::cinemania::Shelf::start(&data, stopping.clone())),
        )
        .route("/api/v1/drive-in/program", get(archive::drivein::program))
        .route("/api/v1/drive-in/screens", get(stream::drivein::screens))
        .route(
            "/api/v1/drive-in",
            get(stream::drivein::list).post(stream::drivein::make),
        )
        .route(
            "/api/v1/drive-in/{id}",
            axum::routing::delete(stream::drivein::clear).post(stream::drivein::play),
        )
        .route("/api/v1/archive/library", get(archive::films::shelves))
        .route(
            "/api/v1/archive/library/browse",
            get(archive::films::browse),
        )
        .route(
            "/api/v1/archive/library/judge",
            get(archive::films::docket).post(archive::films::judge),
        )
        .route(
            "/api/v1/archive/follows",
            get(archive::follows::list).post(archive::follows::add),
        )
        .route(
            "/api/v1/archive/follows/{id}",
            axum::routing::delete(archive::follows::remove),
        )
        .route("/api/v1/archive/item/{id}", get(archive::item))
        .route(
            "/api/v1/archive/inside",
            axum::routing::post(archive::inside::lookup),
        )
        .route("/api/v1/archive/finds", get(archive::finds::film))
        .route("/api/v1/archive/finds/all", get(archive::finds::kinds))
        .route("/api/v1/archive/finds/covers", get(archive::finds::covers))
        .route(
            "/api/v1/archive/finds/judge",
            axum::routing::post(archive::finds::judge),
        )
        .route("/api/v1/archive/finds/{kind}", get(archive::finds::shelves))
        .route(
            "/api/v1/archive/finds/{kind}/judge",
            get(archive::finds::docket),
        )
        .route(
            "/api/v1/archive/finds/{kind}/shelf/{id}",
            get(archive::finds::shelf),
        )
        .route("/api/v1/archive/hosts", get(archive::hosts::shelves))
        .route(
            "/api/v1/archive/hosts/judge",
            get(archive::hosts::docket).post(archive::hosts::judge),
        )
        .route("/api/v1/archive/hosts/{id}", get(archive::hosts::nights))
        .route("/api/v1/archive/serials", get(archive::serials::list))
        .route(
            "/api/v1/archive/serials/{id}",
            get(archive::serials::one)
                .post(archive::serials::change)
                .delete(archive::serials::stop),
        )
        .route(
            "/api/v1/archive/saved",
            get(stream::archived::list).post(stream::archived::save),
        )
        .route(
            "/api/v1/archive/saved/{id}",
            axum::routing::delete(stream::archived::remove).post(stream::archived::again),
        )
        .route("/api/v1/me", get(auth::me))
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
        .route("/readyz", get(workers::ready))
        .route("/api/v1/health", get(workers::health))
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
        .route("/api/v1/prowlarr", get(prowlarr::api::status))
        .route(
            "/api/v1/prowlarr/test",
            axum::routing::post(prowlarr::api::test),
        )
        .route("/api/v1/providers", get(acquisition::providers))
        .route(
            "/api/v1/movies/request",
            axum::routing::post(debrid::movies::follow::movie),
        )
        .route(
            "/api/v1/movies/wait",
            axum::routing::post(debrid::movies::premiere::add),
        )
        .route(
            "/api/v1/shows/request",
            axum::routing::post(debrid::movies::follow::show),
        )
        .route(
            "/api/v1/shows/all",
            axum::routing::post(debrid::movies::subscriptions::all),
        )
        .route(
            "/api/v1/shows/guide/{tmdb}/{season}",
            get(debrid::movies::guide::read),
        )
        .route("/api/v1/push", get(push::public_key).post(push::subscribe))
        .route("/api/v1/push/off", axum::routing::post(push::unsubscribe))
        .route("/api/v1/push/seen", axum::routing::post(push::seen))
        .route("/api/v1/push/test", axum::routing::post(push::test))
        .route("/api/v1/checks", get(checks::all))
        .route(
            "/api/v1/cinema/insights",
            get(insights::feed).post(insights::seen),
        )
        .route(
            "/api/v1/cinema/sources",
            get(foryou::choices).post(foryou::choose),
        )
        .route(
            "/api/v1/cinema/for-you",
            get(foryou::feed).post(foryou::say),
        )
        .route(
            "/api/v1/cinema/movie-rating",
            axum::routing::post(foryou::rate),
        )
        .route("/api/v1/cinema/playback-health", get(insights::health))
        .route("/api/v1/store", get(store::view).post(store::manage))
        .route("/api/v1/store/market", get(store::market))
        .route(
            "/api/v1/store/bring",
            axum::routing::post(store::could_bring),
        )
        .route("/api/v1/hidden", get(hidden::list).post(hidden::change))
        .route(
            "/api/v1/my-list",
            get(watchlist::list).post(watchlist::change),
        )
        .route(
            "/api/v1/shows/subscribe",
            axum::routing::post(debrid::movies::subscriptions::add),
        )
        .route(
            "/api/v1/shows/finale",
            axum::routing::post(debrid::movies::finale::add),
        )
        .route("/api/v1/asks", get(debrid::movies::asks::list))
        .route(
            "/api/v1/asks/{id}/again",
            axum::routing::post(debrid::movies::asks::again),
        )
        .route(
            "/api/v1/asks/{id}/stop",
            axum::routing::post(debrid::movies::asks::stop_it),
        )
        .route(
            "/api/v1/asks/{id}/dismiss",
            axum::routing::post(debrid::movies::asks::dismiss),
        )
        .route("/api/v1/watching", get(debrid::movies::done::list))
        .route(
            "/api/v1/watching/{kind}/{id}/keep",
            axum::routing::post(debrid::movies::keep::keep),
        )
        .route(
            "/api/v1/watching/{kind}/{id}/let-go",
            axum::routing::post(debrid::movies::keep::let_go),
        )
        .route(
            "/api/v1/watching/{kind}/{id}/again",
            axum::routing::post(debrid::movies::lost::again),
        )
        .route(
            "/api/v1/quality",
            get(debrid::movies::quality::get).post(debrid::movies::quality::set),
        )
        .route(
            "/api/v1/watching/{kind}/{id}/next",
            axum::routing::post(debrid::movies::done::next),
        )
        .route(
            "/api/v1/watching/{kind}/{id}/done",
            axum::routing::post(debrid::movies::done::finish),
        )
        .route("/api/v1/debrid/capabilities", get(debrid::capabilities))
        .route(
            "/api/v1/stream-poc/movies",
            get(stream::list).post(stream::create),
        )
        .route(
            "/api/v1/stream-poc/movies/{id}",
            get(stream::status).delete(stream::remove),
        )
        .route(
            "/api/v1/stream-poc/movies/{id}/refresh",
            axum::routing::post(stream::refresh),
        )
        .route("/stream/{token}", get(stream::playback))
        .route(
            "/api/v1/debrid/transfers",
            get(debrid::list).post(debrid::create),
        )
        .route("/api/v1/debrid/transfers/{id}", get(debrid::inspect))
        .route(
            "/api/v1/debrid/transfers/{id}/files/{file}",
            get(debrid::resolve),
        )
        .route(
            "/api/v1/debrid/transfers/{id}/delete",
            axum::routing::post(debrid::delete),
        )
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
        .route("/api/v1/coming/{kind}", get(coming::coming))
        .route("/api/v1/library/books", get(pipeline::collection::books))
        .route(
            "/api/v1/library/books/{id}/cover",
            get(pipeline::collection::cover),
        )
        .layer(axum::Extension(collection))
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
        .route(
            "/api/v1/books/wait",
            get(pipeline::waits::list).post(pipeline::waits::add),
        )
        .route(
            "/api/v1/books/wait/{id}",
            axum::routing::delete(pipeline::waits::cancel),
        )
        .route("/api/v1/books/author", get(catalog::author))
        .route("/api/v1/books/browse", get(catalog::browse))
        .route("/api/v1/art/{size}/{file}", get(covers::art))
        .route("/api/v1/books/cover/{kind}/{id}", get(covers::cover))
        .route("/api/v1/books/search", get(catalog::search))
        .route("/api/v1/books/about/{part}", get(books::about))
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
        // Every page has its own address, and the app works out what to show there.
        .merge(
            [
                "/movie/{*title}",
                "/tv/{*title}",
                "/movies",
                "/tv-shows",
                "/audiobooks",
                "/audiobooks/{page}",
                "/audiobooks/{page}/{name}",
                "/video-store",
                "/video-store/inside",
                "/video-store/manage",
                "/explore",
                "/for-you",
                "/archive",
                "/coming-soon",
                "/archive/{item}",
                "/cinemania",
                "/drive-in",
                "/drive-in/{film}",
                "/my-list",
                "/settings",
                "/library",
                "/downloads",
            ]
            .into_iter()
            .fold(Router::new(), |pages, path| {
                pages.route_service(path, ServeFile::new("web/build/index.html"))
            }),
        )
        .fallback_service(ServeDir::new("web/build"))
        .with_state(db.clone())
        .merge(auth::routes().with_state(auth.clone()))
        .layer(axum::Extension(monitor))
        .layer(axum::Extension(auth.clone()))
        // Last, so it covers every route, file and unknown path above.
        .layer(axum::middleware::from_fn_with_state(auth, auth::gate))
        .layer(CompressionLayer::new().compress_when(TextOnly));
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    let mut server_stop = stopping.clone();
    let service = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let mut server = tokio::spawn(
        axum::serve(listener, service)
            .with_graceful_shutdown(async move {
                let _ = server_stop.wait_for(|v| *v).await;
            })
            .into_future(),
    );
    tokio::select! {
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
        ended = &mut server => {
            ended??;
            return Err("Web server stopped".into());
        }
    }
    eprintln!("Stopping Request");
    let _ = stop.send(true);
    // Podman allows ten seconds. Live progress streams never end by themselves,
    // so give requests a moment and then let the worker finish its pass.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), &mut server).await;
    let drain = async {
        if let Some(worker) = worker {
            let _ = worker.await;
        }
        while jobs.join_next().await.is_some() {}
    };
    if tokio::time::timeout(std::time::Duration::from_secs(5), drain)
        .await
        .is_err()
    {
        eprintln!("Background work exceeded the shutdown deadline.");
        jobs.abort_all();
    }
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), db.close()).await;
    // Do not wait for a file check on a blocked thread.
    std::process::exit(0)
}

/// Pages and lists shrink to about a third. Pictures, video and live progress are passed on untouched.
#[derive(Clone, Copy)]
struct TextOnly;
impl Predicate for TextOnly {
    fn should_compress<B: axum::body::HttpBody>(&self, response: &axum::http::Response<B>) -> bool {
        let kind = response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .unwrap_or_default();
        response.status() == StatusCode::OK
            && response
                .headers()
                .get(axum::http::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                .or(response.body().size_hint().exact())
                .is_none_or(|bytes| bytes > 900)
            && matches!(
                kind,
                "text/html"
                    | "text/css"
                    | "text/javascript"
                    | "application/javascript"
                    | "application/json"
                    | "application/manifest+json"
                    | "image/svg+xml"
            )
    }
}
