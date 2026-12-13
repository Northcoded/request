use super::*;

impl Worker {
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
