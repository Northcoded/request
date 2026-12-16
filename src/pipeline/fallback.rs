use super::*;

impl Worker {
    // A one-click book can change peers. Manual pins have no alternatives.
    // Claim the job before cancelling so a concurrent pause/remove wins first.
    pub(super) async fn recover_peer(&self, j: &Job, reason: &str) -> Result<bool> {
        if env("ENABLE_SOURCE_FALLBACK") != "true"
            || !(j.key.starts_with("soul:") || j.key.starts_with("bay:"))
            || j.book_author.is_none()
        {
            return Ok(false);
        }
        let next=sqlx::query_as::<_,(String,String,Option<String>)>("SELECT source_id,transfer_key,listing FROM book_alternatives a WHERE job_id=? AND NOT EXISTS (SELECT 1 FROM acquisition_jobs b WHERE b.fingerprint=a.source_id AND b.state NOT IN ('failed','cancelled')) ORDER BY priority LIMIT 1")
            .bind(j.id).fetch_optional(&self.db).await.map_err(|_|DB)?;
        let Some((next, key, listing)) = next else {
            if j.key.starts_with("bay:")
                && reason.starts_with("No progress")
                && crate::audiobookbay::direct_enabled()
            {
                let claimed = sqlx::query(CLAIM_LOOKUP)
                    .bind(j.id)
                    .execute(&self.db)
                    .await
                    .map_err(|_| DB)?;
                if claimed.rows_affected() == 1 {
                    let db = self.db.clone();
                    let id = j.id;
                    let title = soul::words(&j.title);
                    let author = soul::words(j.book_author.as_deref().unwrap_or_default());
                    // Never hold up other downloads or stop the original during a search.
                    tokio::spawn(async move {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(45),
                            lookup(&db, id, &title, &author),
                        )
                        .await;
                        let _ =
                            sqlx::query("UPDATE acquisition_jobs SET recovery_lookup=0 WHERE id=?")
                                .bind(id)
                                .execute(&db)
                                .await;
                    });
                }
            }
            return Ok(false);
        };
        let claim=sqlx::query("UPDATE acquisition_jobs SET state='searching',error=? WHERE id=? AND state IN ('transferring','queued') AND paused=0 AND transport IS NULL AND command IS NULL")
            .bind(reason).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
        if claim.rows_affected() == 0 {
            return Ok(true);
        }
        if let Err(why) = self.clients.stop_transfer(&self.db, j, false).await {
            sqlx::query("UPDATE acquisition_jobs SET state='failed',error=? WHERE id=?")
                .bind(format!("Could not switch sources. {why}"))
                .bind(j.id)
                .execute(&self.db)
                .await
                .map_err(|_| DB)?;
            return Ok(true);
        }
        let mut tx = self.db.begin().await.map_err(|_| DB)?;
        sqlx::query("UPDATE acquisition_jobs SET state='failed',speed=NULL,managed=0,updated_at=unixepoch() WHERE id=?").bind(j.id).execute(&mut *tx).await.map_err(|_|DB)?;
        let id=sqlx::query("INSERT INTO acquisition_jobs(request_id,attempt,fallback_from,fingerprint,manual_selection,transfer_key,listing,one_click) SELECT request_id,attempt+1,id,?,1,?,?,one_click FROM acquisition_jobs WHERE id=?")
            .bind(&next).bind(&key).bind(listing).bind(j.id).execute(&mut *tx).await.map_err(|_|DB)?.last_insert_rowid();
        sqlx::query("INSERT INTO book_alternatives SELECT ?,priority,source_id,listing,transfer_key FROM book_alternatives WHERE job_id=? AND source_id<>?").bind(id).bind(j.id).bind(next).execute(&mut *tx).await.map_err(|_|DB)?;
        tx.commit().await.map_err(|_| DB)?;
        Ok(true)
    }

    pub(super) async fn fallback(&self, job: &Job, reason: &str) -> Result<bool> {
        if env("ENABLE_SOURCE_FALLBACK") != "true"
            || !matches!(
                reason,
                "Transfer failed"
                    | "Checksum mismatch"
                    | "Audio verification failed"
                    | "Unexpected file type or size"
            )
        {
            return Ok(false);
        }
        // Follow only this automatic chain. A manual retry starts a fresh chain.
        let tried: Vec<String> = sqlx::query_scalar(
            "WITH RECURSIVE chain(id,previous,fingerprint) AS (
             SELECT id,fallback_from,fingerprint FROM acquisition_jobs WHERE id=?
             UNION ALL
             SELECT j.id,j.fallback_from,j.fingerprint FROM acquisition_jobs j
             JOIN chain c ON j.id=c.previous)
             SELECT fingerprint FROM chain LIMIT 3",
        )
        .bind(job.id)
        .fetch_all(&self.db)
        .await
        .map_err(|_| DB)?;
        if tried.len() >= 3 {
            return Ok(false);
        }
        let entries = self.catalog.snapshot();
        let Some(current) = entries
            .iter()
            .find(|s| Some(s.fingerprint()) == job.fingerprint)
        else {
            return Ok(false);
        };
        if self
            .library
            .join(current.destination())
            .try_exists()
            .unwrap_or(true)
        {
            return Ok(false);
        }
        let Some(next) = entries
            .iter()
            .find(|s| compatible(current, s) && !tried.contains(&s.fingerprint()))
        else {
            return Ok(false);
        };
        let mut tx = self.db.begin().await.map_err(|_| DB)?;
        let changed = sqlx::query(
            "UPDATE acquisition_jobs SET state='failed',error=?,speed=NULL,updated_at=unixepoch()
            WHERE id=? AND state=?",
        )
        .bind(reason)
        .bind(job.id)
        .bind(&job.state)
        .execute(&mut *tx)
        .await
        .map_err(|_| DB)?;
        if changed.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO acquisition_jobs(request_id,attempt,fallback_from,fingerprint)
            SELECT request_id,attempt+1,id,? FROM acquisition_jobs WHERE id=?",
        )
        .bind(next.fingerprint())
        .bind(job.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| DB)?;
        tx.commit().await.map_err(|_| DB)?;
        Ok(true)
    }
}

fn compatible(current: &Source, next: &Source) -> bool {
    // An Open Library work may map to several different recordings.
    current.key == next.key
        && current.asin.eq_ignore_ascii_case(&next.asin)
        && (current.key.starts_with("librivox:") || !current.asin.is_empty())
}

// Only the initial one-click attempt can trigger a new lookup. The timestamp
// doubles as a lease so an interrupted search cannot appear to run forever.
const CLAIM_LOOKUP: &str = "UPDATE acquisition_jobs SET recovery_lookup=unixepoch()
 WHERE id=? AND one_click=1 AND managed=1 AND fallback_from IS NULL
 AND recovery_lookup IS NULL AND state='transferring' AND paused=0
 AND command IS NULL AND transport IS NULL AND progress_at<=unixepoch()-900
 AND NOT EXISTS (SELECT 1 FROM book_alternatives WHERE job_id=acquisition_jobs.id)";

const SAVE_LOOKUP: &str =
    "INSERT OR IGNORE INTO book_alternatives(job_id,priority,source_id,listing,transfer_key)
 SELECT id,0,?1,?2,?3 FROM acquisition_jobs WHERE id=?4 AND state='transferring'
 AND managed=1 AND one_click=1 AND paused=0 AND transport IS NULL AND command IS NULL
 AND progress_at<=unixepoch()-900 AND recovery_lookup>0
 AND NOT EXISTS (SELECT 1 FROM acquisition_jobs WHERE fingerprint=?1)";

async fn lookup(db: &SqlitePool, id: i64, title: &str, author: &str) -> Result<()> {
    use crate::audiobookbay as abb;
    if title.is_empty() || author.is_empty() {
        return Ok(());
    }
    // The initial search used author + title. Widen discovery only, keeping
    // the same strict title, author and recording checks before selection.
    let q = if title.chars().count() >= 3 {
        title.to_owned()
    } else {
        format!("{title} {author}")
    };
    let Json(items) = abb::search(Query(abb::SearchQuery { q }))
        .await
        .map_err(|_| "Search unavailable")?;
    for item in items
        .into_iter()
        .filter(|i| i.recording_candidate() && soul::matches_book(&i.title, "", title, author))
        .take(3)
    {
        let Ok((key, hash)) = abb::resolve(&item.url).await else {
            continue;
        };
        let saved = sqlx::query(SAVE_LOOKUP)
            .bind(format!("bt:{hash}"))
            .bind(item.url)
            .bind(key)
            .bind(id)
            .execute(db)
            .await
            .map_err(|_| DB)?;
        if saved.rows_affected() == 1 {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_switch_recordings_on_work_identity_alone() {
        let source = |key: &str, asin: &str| {
            serde_json::from_value::<Source>(serde_json::json!({
                "key":key,"title":"Book","engine":"local","rights":"fixture","tracks":[],"asin":asin
            }))
            .unwrap()
        };
        let work = "/works/OL12W";
        let a = source(work, "B000000001");
        assert!(compatible(&a, &source(work, "b000000001")));
        assert!(!compatible(&a, &source(work, "B000000002")));
        assert!(!compatible(&source(work, ""), &source(work, "")));
        assert!(compatible(
            &source("librivox:1", ""),
            &source("librivox:1", "")
        ));
        assert!(!compatible(
            &source("librivox:1", ""),
            &source("librivox:2", "")
        ));
    }

    #[tokio::test]
    async fn lookup_once_rechecks_progress_and_rejects_already_tried_hashes() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        sqlx::query("INSERT INTO media_requests(provider,external_id,title) VALUES('audiobookbay','bay:test','Example')").execute(&db).await.unwrap();
        sqlx::query("INSERT INTO acquisition_jobs(request_id,managed,one_click,fingerprint,state,progress_at) VALUES(1,1,1,'bt:old','transferring',unixepoch()-905)").execute(&db).await.unwrap();
        for expected in [1, 0] {
            assert_eq!(
                sqlx::query(CLAIM_LOOKUP)
                    .bind(1)
                    .execute(&db)
                    .await
                    .unwrap()
                    .rows_affected(),
                expected
            );
        }
        for (age, hash, expected) in [(901, "bt:old", 0), (5, "bt:new", 0), (901, "bt:new", 1)] {
            sqlx::query("UPDATE acquisition_jobs SET progress_at=unixepoch()-?")
                .bind(age)
                .execute(&db)
                .await
                .unwrap();
            assert_eq!(
                sqlx::query(SAVE_LOOKUP)
                    .bind(hash)
                    .bind("listing")
                    .bind("bay:new")
                    .bind(1)
                    .execute(&db)
                    .await
                    .unwrap()
                    .rows_affected(),
                expected
            );
        }
    }
}
