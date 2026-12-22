use super::*;
use serde_json::Value;
const BAD: &str = "Invalid torrent metadata";
const LIMIT: i64 = 20_000_000_000;
const PATH: &str = "Check qBittorrent save path and Request inbox mapping";

fn files(data: &Value) -> Result<Vec<Track>> {
    let mut tracks = vec![];
    let mut total = 0;
    let mut names = std::collections::HashSet::new();
    for f in data.as_array().filter(|a| a.len() <= 1000).ok_or(BAD)? {
        let path = f["name"].as_str().ok_or(BAD)?;
        if !path.split('/').all(safe) || !names.insert(path) {
            return Err("Unsafe or duplicate torrent path");
        }
        if !matches!(
            path.rsplit_once('.')
                .map(|p| p.1.to_ascii_lowercase())
                .as_deref(),
            Some("m4b" | "mp3" | "m4a" | "flac" | "ogg" | "opus")
        ) {
            continue;
        }
        let bytes = f["size"]
            .as_i64()
            .filter(|n| (1..=10_000_000_000).contains(n))
            .ok_or(BAD)?;
        total += bytes;
        if total > LIMIT || tracks.len() >= 500 {
            return Err("Recording exceeds import limits");
        }
        if f["progress"].as_f64() != Some(1.) || f["priority"] == 0 {
            return Err("Missing or incomplete audio tracks");
        }
        tracks.push(Track {
            path: path.into(),
            bytes,
            sha256: String::new(),
            remote: String::new(),
        });
    }
    if tracks.is_empty() {
        return Err("No supported audio in torrent");
    }
    sort_tracks(&mut tracks);
    Ok(tracks)
}
pub(super) fn sort_tracks(tracks: &mut [Track]) {
    // Preserve disc and track order even with unpadded chapter numbers.
    tracks.sort_by_cached_key(|t| {
        let mut key = String::new();
        let mut number = String::new();
        for c in t.path.to_lowercase().chars().chain(std::iter::once('\0')) {
            if c.is_ascii_digit() {
                number.push(c);
                continue;
            }
            if !number.is_empty() {
                key.push_str(&format!("{number:0>150}"));
                number.clear()
            }
            key.push(c)
        }
        key
    });
}

impl Worker {
    pub(super) async fn bay_step(&self, j: &Job) -> Result<()> {
        if !crate::audiobookbay::direct_enabled() {
            return Err("AudiobookBay downloads disabled");
        }
        let fp = j.fingerprint.as_deref().ok_or(BAD)?;
        let hash = fp
            .strip_prefix("bt:")
            .or_else(|| fp.strip_prefix("nz:"))
            .filter(|v| hex(v, 40))
            .ok_or(BAD)?;
        if j.key != format!("bay:{:x}", Sha256::digest(hash.as_bytes())) {
            return Err(BAD);
        }
        let title:String=sqlx::query_scalar("SELECT title FROM media_requests JOIN acquisition_jobs j ON j.request_id=media_requests.id WHERE j.id=?").bind(j.id).fetch_one(&self.db).await.map_err(|_|DB)?;
        if !safe(&title) {
            return Err(BAD);
        }
        let mut s = Source {
            title,
            key: j.key.clone(),
            engine: "qbittorrent".into(),
            hash: hash.into(),
            rights: "User confirmed download and sharing rights".into(),
            tracks: vec![],
            priority: 0,
            peer: String::new(),
            asin: String::new(),
            audiobookbay: String::new(),
            author: j.book_author.clone().unwrap_or_default(),
            narrator: String::new(),
            merge_m4b: false,
        };
        let dest = s.destination();
        // Settled when the job starts, so changing the setting never moves a running download.
        let torbox = match j.state.as_str() {
            "requested" => cloud::enabled(),
            _ => j.source.as_deref() == Some(cloud::NAME),
        };
        if fp.starts_with("nz:") && !torbox {
            return Err("Usenet needs TorBox audiobooks turned on");
        }
        let path = env("QBIT_SAVE_PATH");
        let save = path.trim_end_matches('/');
        if torbox {
            // No shared folder is involved.
        } else if !save.starts_with('/') || !save[1..].split('/').all(safe) {
            return Err(PATH);
        }
        match j.state.as_str() {
            "requested" => {
                // Validate library access before asking the client to start.
                if let Some(item) = self.clients.shelf().await?.owned(&s)? {
                    sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id=?,source='Audiobookshelf',error=NULL,updated_at=unixepoch() WHERE id=? AND state='requested'").bind(item).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                } else {
                    sqlx::query("UPDATE acquisition_jobs SET source=?,state='queued',error=NULL,failures=0,updated_at=unixepoch() WHERE id=? AND state='requested'").bind(if torbox { cloud::NAME } else { "qBittorrent" }).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                }
            }
            "queued" | "transferring" if torbox => self.cloud_step(j, fp).await?,
            "verifying" if torbox => self.cloud_import(&mut s, j.id).await?,
            "queued" | "transferring" => {
                let info = self.clients.qb_data("info", hash).await?;
                let Some(t) = info.as_array().ok_or(BAD)?.iter().find(|t| {
                    t["hash"]
                        .as_str()
                        .is_some_and(|h| h.eq_ignore_ascii_case(hash))
                }) else {
                    if j.sent {
                        return Err("Awaiting qBittorrent acknowledgement");
                    }
                    let form = reqwest::multipart::Form::new()
                        .text("urls", format!("magnet:?xt=urn:btih:{hash}"))
                        .text("savepath", save.to_owned())
                        .text("autoTMM", "false")
                        .text("stopped", "false")
                        .text("paused", "false");
                    let req = self.clients.qb_api("add").await?.multipart(form);
                    let claimed=sqlx::query("UPDATE acquisition_jobs SET sent=1 WHERE id=? AND state='queued' AND sent=0 AND command IS NULL").bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
                    if claimed.rows_affected() == 1 {
                        let r = req
                            .send()
                            .await
                            .map_err(|_| "qBittorrent connection failed")?;
                        if !r.status().is_success()
                            || r.text().await.map_err(|_| BAD)?.trim() == "Fails."
                        {
                            return Err("Transfer failed");
                        }
                        sqlx::query("UPDATE acquisition_jobs SET managed=1 WHERE id=?")
                            .bind(j.id)
                            .execute(&self.db)
                            .await
                            .map_err(|_| DB)?;
                    }
                    return Ok(());
                };
                let state = t["state"].as_str().ok_or(BAD)?;
                if matches!(state, "error" | "missingFiles") {
                    return Err("Transfer failed");
                }
                if t["save_path"]
                    .as_str()
                    .is_none_or(|p| p.trim_end_matches('/') != save)
                {
                    return Err(PATH);
                }
                let total = t["size"]
                    .as_i64()
                    .filter(|n| (0..=LIMIT).contains(n))
                    .ok_or("Invalid or oversized torrent")?;
                let left = t["amount_left"]
                    .as_i64()
                    .filter(|n| (0..=total).contains(n))
                    .ok_or(BAD)?;
                let done = total > 0
                    && left == 0
                    && t["progress"].as_f64() == Some(1.)
                    && !state.starts_with("checking")
                    && state != "moving";
                let phase = match state {
                    "metaDL" | "forcedMetaDL" => "metadata",
                    "queuedDL" => "queued",
                    "stalledDL" => "stalled",
                    "pausedDL" | "stoppedDL" => "stopped",
                    "moving" => "moving",
                    "checkingDL" | "checkingUP" | "checkingResumeData" => "checking",
                    "allocating" => "allocating",
                    _ if total == 0 => "metadata",
                    _ => "transfer",
                };
                sqlx::query("UPDATE acquisition_jobs SET client_state=?,seed_count=?,state=?,bytes_total=?,bytes_done=?,speed=?,sent=1,failures=0,error=NULL,next_poll=unixepoch()+2,updated_at=unixepoch() WHERE id=? AND command IS NULL AND transport IS NULL")
                .bind(phase).bind(t["num_seeds"].as_i64().filter(|n| *n >= 0))
                .bind(if done{"verifying"}else{"transferring"}).bind(total).bind(total-left).bind(t["dlspeed"].as_i64()).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
            }
            "verifying" => {
                s.tracks = files(&self.clients.qb_data("files", hash).await?)?;
                if j.book_author.is_some()
                    && !soul::complete_set(
                        &s.tracks
                            .iter()
                            .map(|t| t.path.rsplit('/').next().unwrap_or_default().to_owned())
                            .collect::<Vec<_>>(),
                    )
                {
                    return Err(
                        "Possible sample or missing chapters. Check the torrent file list.",
                    );
                }
                for track in &mut s.tracks {
                    let file = self.inbox.join(&track.path);
                    track.sha256 =
                        tokio::task::block_in_place(|| media::hash_file(&file, None, track.bytes))?;
                }
                self.publish(&s, j.id, &self.library.join(&dest)).await?;
                self.advance(j.id, "importing").await?;
            }
            "importing" => {
                let item = self.clients.scan(&dest, patience::rescan(j)).await?;
                sqlx::query("UPDATE acquisition_jobs SET state='completed',item_id=?,error=NULL,updated_at=unixepoch() WHERE id=?").bind(item).bind(j.id).execute(&self.db).await.map_err(|_|DB)?;
            }
            _ => return Err(BAD),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ordered_complete_audio_only() {
        let file = |name: &str| json!({"name":name,"progress":1,"size":200,"priority":1});
        let tracks = files(&json!([file("10.mp3"), file("2.mp3"), file("cover.jpg")])).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].path, "2.mp3");
        for name in ["../a.mp3", "/etc/a.mp3", "a.zip", "a//b.mp3"] {
            assert!(files(&json!([file(name)])).is_err())
        }
        assert!(files(&json!([{"name":"a.mp3","progress":0.2,"size":200}])).is_err())
    }
}
