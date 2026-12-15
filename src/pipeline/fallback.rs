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
}
