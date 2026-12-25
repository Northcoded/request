//! Keep: holds on to a title for good. TorBox lets go of a file nobody has played for about 30 days,
//! unless it sits in AirLock, the permanent part of the account.
use super::*;

#[derive(Debug, PartialEq)]
enum Lock {
    /// AirLock has a size limit that depends on the plan.
    Full,
    /// The free plan has no AirLock.
    Plan,
    /// TorBox no longer has the file.
    Gone,
    Other(StatusCode),
}
impl Lock {
    fn why(&self) -> &'static str {
        match self {
            Self::Full => {
                "Your AirLock is full. Let go of another title first, or TorBox may drop this one after about 30 days without a play."
            }
            Self::Plan => "TorBox keeps files for good in AirLock, which needs a paid plan.",
            Self::Gone => "TorBox no longer has this one. Get it again first.",
            Self::Other(_) => "TorBox didn't answer. Try again shortly.",
        }
    }
}

impl TorBox {
    /// Puts an item in AirLock or takes it out. Nothing else about it changes.
    async fn airlock(&self, kind: Kind, id: i64, on: bool) -> Result<(), Lock> {
        let item = self.item(kind, id).await.map_err(|status| {
            if status == StatusCode::NOT_FOUND {
                Lock::Gone
            } else {
                Lock::Other(status)
            }
        })?;
        if on && held(&item) != Held::Here {
            return Err(Lock::Gone);
        }
        if item["airlocked"].as_bool().unwrap_or(false) == on {
            return Ok(());
        }
        let (path, name) = match kind {
            Kind::Torrent => ("v1/api/torrents/edittorrent", "torrent_id"),
            Kind::Usenet => ("v1/api/usenet/editusenetdownload", "usenet_download_id"),
        };
        let mut body = json!({name:id,"airlocked":on});
        // An edit replaces what it names, so hand back what someone may have set at TorBox.
        for field in ["tags", "alternative_hashes"] {
            if item[field].as_array().is_some_and(|a| !a.is_empty()) {
                body[field] = item[field].clone();
            }
        }
        let mut response = self
            .http
            .put(self.endpoint(path).map_err(Lock::Other)?)
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await
            .map_err(|_| Lock::Other(StatusCode::GATEWAY_TIMEOUT))?;
        let status = response.status();
        let mut raw = Vec::new();
        while let Ok(Some(chunk)) = response.chunk().await {
            raw.extend_from_slice(&chunk);
            if raw.len() > 1_000_000 {
                return Err(Lock::Other(UPSTREAM));
            }
        }
        let answer: Value = serde_json::from_slice(&raw).unwrap_or_default();
        if status.is_success() && answer["success"] == true {
            return Ok(());
        }
        // Only TorBox's fixed code is read. Its free text can echo names and addresses.
        Err(refused(status, answer["error"].as_str().unwrap_or("")))
    }
}
fn refused(status: StatusCode, code: &str) -> Lock {
    match code {
        "AIRLOCK_LIMIT_REACHED" => Lock::Full,
        "UPGRADE_REQUIRED" | "PLAN_RESTRICTED_FEATURE" => Lock::Plan,
        _ if status == StatusCode::FORBIDDEN => Lock::Plan,
        _ => Lock::Other(status),
    }
}
async fn hold(title: &Title, on: bool) -> Result<(), Lock> {
    let remote = title.remote.ok_or(Lock::Gone)?;
    TorBox::new()
        .map_err(Lock::Other)?
        .airlock(Kind::of(&title.fingerprint), remote, on)
        .await
}
async fn note(db: &SqlitePool, title: &Title, kept: bool) -> Result<(), StatusCode> {
    sqlx::query(&format!(
        "UPDATE {} SET kept=? WHERE id=?",
        table(&title.kind)?
    ))
    .bind(kept)
    .bind(title.id)
    .execute(db)
    .await
    .map_err(|_| DB)?;
    Ok(())
}

pub(crate) async fn keep(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let mut title = Title::one(&db, &kind, id).await?;
    let mut held = hold(&title, true).await;
    if held == Err(Lock::Gone) && lost::revive(&db, title.transfer).await == lost::Back::Here {
        title = Title::one(&db, &kind, id).await?;
        held = hold(&title, true).await;
    }
    // Either way, stop asking whether to clear it out.
    let asked = watched::keep(&db, &kind, id).await?;
    match held {
        Ok(()) => {
            note(&db, &title, true).await?;
            Ok(Json(
                json!({"kept":true,"message":"Kept. TorBox holds on to it until you let it go."}),
            ))
        }
        Err(lock) if asked => Ok(Json(
            json!({"kept":false,"message":format!("It stays in Jellyfin. {}", lock.why())}),
        )),
        Err(lock) => Err(refuse(
            match lock {
                Lock::Other(status) if status != StatusCode::OK => status,
                _ => StatusCode::CONFLICT,
            },
            lock.why(),
        )),
    }
}
pub(crate) async fn let_go(
    State(db): State<SqlitePool>,
    Path((kind, id)): Path<(String, i64)>,
) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let title = Title::one(&db, &kind, id).await?;
    release(&db, &title)
        .await
        .map_err(|lock| refuse(UPSTREAM, lock.why()))?;
    note(&db, &title, false).await?;
    Ok(Json(json!({"kept":false,
        "message":"Okay. TorBox may drop it once nobody has played it for about 30 days."})))
}
/// Takes the files out of AirLock, unless another kept title plays from them.
async fn release(db: &SqlitePool, title: &Title) -> Result<(), Lock> {
    if !title.kept || title.shares(db, true).await.map_err(Lock::Other)? {
        return Ok(());
    }
    match hold(title, false).await {
        Err(Lock::Gone) => Ok(()),
        other => other,
    }
}
/// A title was cleared out, but its files stay in the account. AirLock is not for those.
pub(super) async fn cleared(db: &SqlitePool, title: &Title) {
    let _ = release(db, title).await;
}
/// Another copy took over, and AirLock follows it. Says so when it can't.
pub(super) async fn moved(db: &SqlitePool, kind: &str, old: i64, new: i64) -> Option<String> {
    let title = Title::one(db, kind, new).await.ok()?;
    if !title.kept || title.transfer == old {
        return None;
    }
    // The old one goes first, because both together may not fit.
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT fingerprint,remote_id FROM debrid_transfers WHERE id=?1 AND remote_id IS NOT NULL
         AND NOT EXISTS(SELECT 1 FROM titles WHERE transfer=?1 AND kept=1)",
    )
    .bind(old)
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    if let Some((fingerprint, remote)) = row
        && let Ok(client) = TorBox::new()
    {
        let _ = client.airlock(Kind::of(&fingerprint), remote, false).await;
    }
    let lock = hold(&title, true).await.err()?;
    let _ = note(db, &title, false).await;
    Some(format!("It isn't kept any more. {}", lock.why()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_the_reason() {
        let bad = StatusCode::TOO_MANY_REQUESTS;
        assert_eq!(refused(bad, "AIRLOCK_LIMIT_REACHED"), Lock::Full);
        // An ordinary rate limit has the same status.
        assert_eq!(refused(bad, "RATE_LIMITED"), Lock::Other(bad));
        assert_eq!(
            refused(StatusCode::FORBIDDEN, "UPGRADE_REQUIRED"),
            Lock::Plan
        );
        assert!(Lock::Full.why().contains("full"));
    }
}
