//! An unreachable service is not a failed download. Wait for it, within limits.
use super::*;

const HOUR: i64 = 3600;

/// How long to keep waiting for a problem that can clear up by itself.
/// Anything else counts as a real failure.
pub(super) fn window(reason: &str) -> Option<i64> {
    match reason {
        clients::NETWORK
        | clients::REJECTED
        | "qBittorrent connection failed"
        | "slskd rejected transfer lookup"
        | cloud::BUSY
        | cloud::DOWN
        | librivox::QUIET
        | librivox::DOWN => Some(24 * HOUR),
        clients::INDEXING => Some(6 * HOUR),
        // A client can list nothing while it starts up. A transfer that stays
        // missing was never accepted or was removed there.
        "Awaiting qBittorrent acknowledgement"
        | "Waiting for client acknowledgement"
        | cloud::ACK => Some(HOUR / 6),
        _ => None,
    }
}

/// Ask Audiobookshelf to scan on the first check, then about every ten minutes.
pub(super) fn rescan(j: &Job) -> bool {
    j.waits % 10 == 0
}

/// Retry after 5 seconds at first and settle at once a minute. A different
/// reason starts a new window, so a service coming back gets its own time.
pub(super) async fn wait(db: &SqlitePool, j: &Job, reason: &str, window: i64) -> Result<()> {
    sqlx::query(
        "UPDATE acquisition_jobs SET
          state=CASE WHEN error IS ?1 AND waiting_since<=unixepoch()-?2 THEN 'failed' ELSE state END,
          waiting_since=CASE WHEN error IS ?1 THEN coalesce(waiting_since,unixepoch()) ELSE unixepoch() END,
          waits=waits+1,error=?1,speed=NULL,updated_at=unixepoch(),
          next_poll=unixepoch()+min(60,5*(1<<min(waits,4)))
         WHERE id=?3 AND state=?4 AND command IS NULL AND transport IS NULL",
    )
    .bind(reason)
    .bind(window)
    .bind(j.id)
    .bind(&j.state)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    Ok(())
}

/// Time spent waiting for a service must not count as a stalled transfer.
pub(super) async fn resume(db: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query(
        "UPDATE acquisition_jobs SET waiting_since=NULL,waits=0,error=NULL,
          progress_at=CASE WHEN state='transferring' THEN unixepoch() ELSE progress_at END
         WHERE id=?",
    )
    .bind(id)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn waits_out_an_outage_then_gives_up() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        sqlx::query("INSERT INTO media_requests(provider,external_id,title) VALUES('slskd','soul:x','Example')").execute(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO acquisition_jobs(request_id,state,progress_at) VALUES(1,'transferring',1)",
        )
        .execute(&db)
        .await
        .unwrap();
        let mut j = Job {
            transport: None,
            managed: true,
            one_click: true,
            command: None,
            book_author: None,
            title: "Example".into(),
            id: 1,
            key: "soul:x".into(),
            state: "transferring".into(),
            fingerprint: None,
            sent: true,
            peer_position: None,
            waits: 0,
            source: None,
        };
        let state = || async {
            sqlx::query_as::<_, (String, i64, i64)>(
                "SELECT state,failures,next_poll-unixepoch() FROM acquisition_jobs",
            )
            .fetch_one(&db)
            .await
            .unwrap()
        };
        let limit = window(clients::NETWORK).unwrap();
        for _ in 0..20 {
            wait(&db, &j, clients::NETWORK, limit).await.unwrap();
        }
        let (current, failures, delay) = state().await;
        assert_eq!((current.as_str(), failures), ("transferring", 0));
        assert!((55..=60).contains(&delay));
        // A long outage followed by a slow start is a new reason to wait.
        sqlx::query("UPDATE acquisition_jobs SET waiting_since=unixepoch()-90000")
            .execute(&db)
            .await
            .unwrap();
        let slow = "Awaiting qBittorrent acknowledgement";
        wait(&db, &j, slow, window(slow).unwrap()).await.unwrap();
        assert_eq!(state().await.0, "transferring");
        resume(&db, 1).await.unwrap();
        let recent: bool = sqlx::query_scalar(
            "SELECT progress_at>=unixepoch()-5 AND waits=0 AND error IS NULL FROM acquisition_jobs",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(recent);
        wait(&db, &j, clients::NETWORK, limit).await.unwrap();
        sqlx::query("UPDATE acquisition_jobs SET waiting_since=unixepoch()-90000")
            .execute(&db)
            .await
            .unwrap();
        wait(&db, &j, clients::NETWORK, limit).await.unwrap();
        assert_eq!(state().await.0, "failed");
        assert!(window("Transfer failed").is_none() && window("Checksum mismatch").is_none());
        assert!(rescan(&j));
        j.waits = 3;
        assert!(!rescan(&j));
    }
}
