//! Usenet through TorBox. Request fetches the small NZB index file, checks it and hands it to
//! TorBox, which downloads, repairs and unpacks. Request never talks to a news server.
use super::*;
use crate::prowlarr::{Prowlarr, Release, score};
use std::{sync::Mutex, time::Instant};

const MAX_NZB: usize = 40_000_000;

pub(crate) fn enabled() -> bool {
    configured() && std::env::var("REQUEST_ENABLE_TORBOX_USENET").as_deref() == Ok("true")
}

/// TorBox only offers Usenet on some plans. After a refusal, stop offering it for a while.
static REFUSED: Mutex<Option<Instant>> = Mutex::new(None);
pub(crate) fn refused() -> bool {
    let at = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    at.is_some_and(|t| t.elapsed() < Duration::from_secs(6 * 3600))
}
pub(crate) fn available() -> bool {
    enabled() && !refused()
}

/// A stable name for one Usenet release. NZBs have no shared hash like torrents do.
pub(crate) fn identity(r: &Release) -> String {
    let raw = format!("{}\n{}\n{}", r.indexer_id, r.title, r.size);
    ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, raw.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub(crate) async fn remember(db: &SqlitePool, r: &Release) -> Result<Option<String>, StatusCode> {
    let Some((link, file)) = r.download() else {
        return Ok(None);
    };
    let id = identity(r);
    let failed = |_| StatusCode::INTERNAL_SERVER_ERROR;
    sqlx::query("DELETE FROM nzb_links WHERE seen<unixepoch()-90*86400")
        .execute(db)
        .await
        .map_err(failed)?;
    sqlx::query(
        "INSERT INTO nzb_links(id,indexer_id,link,file,title) VALUES(?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET link=excluded.link,file=excluded.file,seen=unixepoch()",
    )
    .bind(&id)
    .bind(r.indexer_id)
    .bind(link)
    .bind(file)
    .bind(&r.title)
    .execute(db)
    .await
    .map_err(failed)?;
    Ok(Some(id))
}

#[derive(Debug, PartialEq)]
pub(crate) enum Trouble {
    /// The indexer, Prowlarr or the network. The release may be fine later.
    Unreachable,
    Limited,
    /// The file is not a usable NZB.
    Bad,
}

#[derive(Debug)]
pub(crate) struct Nzb {
    raw: Vec<u8>,
    title: String,
    password: Option<String>,
}

/// Checks an untrusted NZB and reads the password its poster published, if any.
fn inspect(raw: &[u8]) -> Option<Option<String>> {
    let text = std::str::from_utf8(raw).ok()?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true, // Every standard NZB starts with a DOCTYPE. Nothing external is loaded.
        nodes_limit: 4_000_000,
    };
    let doc = roxmltree::Document::parse_with_options(text, options).ok()?;
    if doc.root_element().tag_name().name() != "nzb" {
        return None;
    }
    let (mut files, mut bytes) = (0usize, 0u64);
    for file in doc.descendants().filter(|n| n.tag_name().name() == "file") {
        files += 1;
        // Subjects usually quote the file name: "film.part01.rar" yEnc (1/50)
        let named = file.attribute("subject").unwrap_or("");
        if named.split('"').nth(1).is_some_and(score::dangerous) {
            return None;
        }
        for segment in file
            .descendants()
            .filter(|n| n.tag_name().name() == "segment")
        {
            segment.text().filter(|t| !t.trim().is_empty())?;
            bytes = bytes.saturating_add(segment.attribute("bytes")?.parse().ok()?);
        }
    }
    if files == 0 || bytes < 1_000_000 {
        return None;
    }
    let password = doc
        .descendants()
        .find(|n| n.tag_name().name() == "meta" && n.attribute("type") == Some("password"))
        .and_then(|n| n.text())
        .map(|t| t.trim().to_owned())
        .filter(|p| !p.is_empty() && p.len() <= 200 && !p.chars().any(char::is_control));
    Some(password)
}

/// Fetches a remembered NZB. Prowlarr answers with the indexer's own address, which holds the
/// person's indexer key, so it is used once, checked like any outside link and never logged.
pub(crate) async fn fetch(db: &SqlitePool, id: &str) -> Result<Nzb, Trouble> {
    let row: Option<(u32, String, String, String)> =
        sqlx::query_as("SELECT indexer_id,link,file,title FROM nzb_links WHERE id=?")
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(|_| Trouble::Unreachable)?;
    let (indexer, link, file, title) = row.ok_or(Trouble::Unreachable)?;
    let client = Prowlarr::new().map_err(|_| Trouble::Unreachable)?;
    let (raw, next) = client
        .download(indexer, link, file, MAX_NZB)
        .await
        .map_err(|e| {
            if e == crate::prowlarr::Trouble::Resting {
                Trouble::Limited
            } else {
                Trouble::Unreachable
            }
        })?;
    let raw = match next {
        None => raw,
        Some(address) => outside(&address).await?,
    };
    let (password, raw) = tokio::task::spawn_blocking(move || (inspect(&raw), raw))
        .await
        .map_err(|_| Trouble::Bad)?;
    Ok(Nzb {
        password: password.ok_or(Trouble::Bad)?,
        raw,
        title,
    })
}
async fn outside(address: &str) -> Result<Vec<u8>, Trouble> {
    let url = Url::parse(address).map_err(|_| Trouble::Bad)?;
    let whole = async {
        let mut response = audio::open(url, None, audio::Reach::Anywhere)
            .await
            .map_err(|_| Trouble::Unreachable)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            return Err(Trouble::Limited);
        }
        if !response.status().is_success() {
            return Err(Trouble::Unreachable);
        }
        let mut raw = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Trouble::Unreachable)? {
            if raw.len() + chunk.len() > MAX_NZB {
                return Err(Trouble::Bad);
            }
            raw.extend_from_slice(&chunk);
        }
        Ok(raw)
    };
    tokio::time::timeout(Duration::from_secs(40), whole)
        .await
        .map_err(|_| Trouble::Unreachable)?
}

impl TorBox {
    /// Tracks the ID only. TorBox can answer with another entry's hash for a cached download.
    pub(crate) async fn add_nzb(&self, nzb: &Nzb) -> Result<i64, StatusCode> {
        let part = reqwest::multipart::Part::bytes(nzb.raw.clone())
            .file_name("release.nzb")
            .mime_str("application/x-nzb")
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        // -1 repairs, unpacks and drops the leftovers.
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("name", nzb.title.clone())
            .text("post_processing", "-1");
        if let Some(password) = &nzb.password {
            form = form.text("password", password.clone());
        }
        let response = self
            .http
            .post(self.endpoint("v1/api/usenet/createusenetdownload")?)
            .timeout(Duration::from_secs(60))
            .bearer_auth(&self.key)
            .multipart(form)
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        let declined = matches!(response.status().as_u16(), 400 | 409 | 422);
        match Self::decode(response).await {
            Ok(data) => data["usenetdownload_id"]
                .as_i64()
                .filter(|id| *id > 0)
                .ok_or(UPSTREAM),
            Err(StatusCode::FAILED_DEPENDENCY) => {
                *REFUSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                Err(StatusCode::FAILED_DEPENDENCY)
            }
            Err(_) if declined => Err(StatusCode::UNPROCESSABLE_ENTITY),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nzb(head: &str, subject: &str, bytes: u64) -> String {
        format!(
            r#"<?xml version="1.0"?><!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
<nzb xmlns="http://www.newzbin.com/DTD/2003/nzb"><head>{head}</head><file poster="p" subject="{subject}"><groups><group>a.b</group></groups>
<segments><segment bytes="{bytes}" number="1">abc@def</segment></segments></file></nzb>"#
        )
    }
    #[test]
    fn reads_real_nzb_shapes() {
        let plain = nzb("", "&quot;film.part01.rar&quot; yEnc (1/50)", 5_000_000);
        assert_eq!(inspect(plain.as_bytes()), Some(None));
        let locked = nzb(
            r#"<meta type="password">open sesame</meta>"#,
            "x",
            5_000_000,
        );
        assert_eq!(inspect(locked.as_bytes()), Some(Some("open sesame".into())));
    }
    #[test]
    fn refuses_anything_else() {
        for bad in [
            String::new(),
            "<html>Log in</html>".into(),
            r#"<error code="100" description="Incorrect user credentials"/>"#.into(),
            nzb("", "&quot;setup.exe&quot; yEnc", 5_000_000),
            nzb("", "x", 10),
            r#"<!DOCTYPE n [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;">]><nzb><file subject="&c;"/></nzb>"#.into(),
        ] {
            assert!(inspect(bad.as_bytes()).is_none(), "{bad}");
        }
    }
}
