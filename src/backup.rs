//! A verified copy of the database before its structure changes.
use sqlx::{Connection, SqlitePool, migrate::Migrator, sqlite::SqliteConnectOptions};
use std::path::Path;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

pub(crate) async fn before_migrating(db: &SqlitePool, data: &Path, steps: &Migrator) -> Result {
    let known: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
    )
    .fetch_one(db)
    .await?;
    if known == 0 {
        return Ok(()); // A new installation has nothing to lose.
    }
    let done: i64 = sqlx::query_scalar("SELECT coalesce(max(version),0) FROM _sqlx_migrations")
        .fetch_one(db)
        .await?;
    if done == 0 || !steps.iter().any(|m| m.version > done) {
        return Ok(());
    }
    copy(db, data, done).await.inspect_err(|_| {
        eprintln!("The database copy failed, so nothing was changed. Check free space and permissions in the data folder.");
    })
}

async fn copy(db: &SqlitePool, data: &Path, done: i64) -> Result {
    let folder = data.join("backups");
    tokio::fs::create_dir_all(&folder).await?;
    let stamp: i64 = sqlx::query_scalar("SELECT unixepoch()")
        .fetch_one(db)
        .await?;
    let last = folder.join(format!("request-schema{done}-{stamp}.db"));
    let part = last.with_extension("part");
    let _ = tokio::fs::remove_file(&part).await;
    sqlx::query("VACUUM INTO ?")
        .bind(part.to_string_lossy().into_owned())
        .execute(db)
        .await?;
    {
        // The copy holds the same private data as the original.
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600)).await?;
    }
    let options = SqliteConnectOptions::new().filename(&part).read_only(true);
    let mut check = sqlx::SqliteConnection::connect_with(&options).await?;
    let health: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut check)
        .await?;
    let version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&mut check)
        .await?;
    check.close().await?;
    if health != "ok" || version != done {
        return Err("The database copy did not pass its check".into());
    }
    tokio::fs::File::open(&part).await?.sync_all().await?;
    tokio::fs::rename(&part, &last).await?;
    eprintln!("Saved a database copy in backups before updating.");
    Ok(())
}
