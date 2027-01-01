//! Microsoft Cinemania '95, the movie guide on CD-ROM, turned on in the browser. Nothing of Microsoft's comes with
//! Request. Someone asks for it once, and then the disc and a copy of Windows 3.11 are fetched from the Internet
//! Archive into the data folder. The browser does all the rest. See docs/CINEMANIA.md.
use super::archived::{DISK, QUIET, free, sha1};
use axum::{
    Json,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{io::AsyncWriteExt, sync::watch};
use tower_http::services::ServeFile;

/// What it is called here, the item it is in, and its name there.
const PARTS: [(&str, &str, &str); 2] = [
    ("windows.zip", "win3_stock", "win311-stock.zip"),
    (
        "disc.iso",
        "cinemania-95",
        "Microsoft Cinemania 95 OEM/CINEMANIA95.iso",
    ),
];
/// A CD holds less than this.
const MOST: u64 = 900_000_000;
/// Room that stays free for everything else.
const SPARE: u64 = 500_000_000;

#[derive(Clone, Default, Serialize)]
pub struct Shown {
    /// "none", "coming", "ready" or "failed".
    state: &'static str,
    have: u64,
    bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'static str>,
}
#[derive(Clone)]
pub struct Shelf {
    folder: PathBuf,
    now: Arc<Mutex<Shown>>,
    stop: watch::Receiver<bool>,
}
/// What the Archive says about one file.
fn listed(item: &Value, name: &str) -> Option<(u64, String)> {
    let file = item["files"]
        .as_array()?
        .iter()
        .find(|f| f["name"] == name)?;
    let bytes = file["size"].as_str()?.parse().ok()?;
    let sum = file["sha1"].as_str().filter(|s| s.len() == 40)?;
    (1..=MOST).contains(&bytes).then(|| (bytes, sum.to_owned()))
}
impl Shelf {
    pub fn start(data: &std::path::Path, stop: watch::Receiver<bool>) -> Self {
        let shelf = Self {
            folder: data.join("cinemania"),
            now: Arc::default(),
            stop,
        };
        let state = if shelf.whole() { "ready" } else { "none" };
        shelf.change(|s| s.state = state);
        shelf
    }
    /// A file gets its name only after it was checked.
    fn whole(&self) -> bool {
        PARTS.iter().all(|p| self.folder.join(p.0).is_file())
    }
    fn change(&self, how: impl FnOnce(&mut Shown)) -> Shown {
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        how(&mut now);
        now.clone()
    }
    async fn fetch(&self) -> Result<(), &'static str> {
        tokio::fs::create_dir_all(&self.folder)
            .await
            .map_err(|_| DISK)?;
        let mut wanted = Vec::new();
        for (here, item, name) in PARTS {
            if self.folder.join(here).is_file() {
                continue;
            }
            let about = crate::archive::listing(item).await.map_err(|_| QUIET)?;
            let (bytes, sum) =
                listed(&about, name).ok_or("The Archive doesn’t have it anymore.")?;
            let held = self.folder.join(format!("{here}.part"));
            let have = std::fs::metadata(&held).map_or(0, |m| m.len());
            wanted.push((here, item, name, bytes, sum, held, have));
        }
        let (have, bytes) = wanted
            .iter()
            .fold((0, 0), |(h, b), w| (h + w.6.min(w.3), b + w.3));
        if free(&self.folder).is_some_and(|f| f < bytes - have + SPARE) {
            return Err("There isn’t enough free space.");
        }
        self.change(|s| (s.have, s.bytes) = (have, bytes));
        for (here, item, name, bytes, sum, held, _) in wanted {
            let url = format!("https://archive.org/download/{item}/{name}");
            self.copy(&url, bytes, &held).await?;
            let look = held.clone();
            let real = tokio::task::spawn_blocking(move || sha1(&look)).await;
            if !real.is_ok_and(|s| s.is_ok_and(|s| s.eq_ignore_ascii_case(&sum))) {
                let _ = std::fs::remove_file(&held);
                return Err("A copy didn’t match the Archive’s checksum.");
            }
            std::fs::rename(&held, self.folder.join(here)).map_err(|_| DISK)?;
        }
        Ok(())
    }
    /// Goes on where it was, also after the connection breaks.
    async fn copy(
        &self,
        url: &str,
        bytes: u64,
        held: &std::path::Path,
    ) -> Result<(), &'static str> {
        let mut out = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(held)
            .await
            .map_err(|_| DISK)?;
        let mut have = out.metadata().await.map_err(|_| DISK)?.len();
        if have > bytes {
            out.set_len(0).await.map_err(|_| DISK)?;
            have = 0;
        }
        let mut idle = 0;
        while have < bytes {
            if idle > 4 {
                return Err(QUIET);
            }
            if idle > 0 {
                let mut stop = self.stop.clone();
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_secs(5 * idle)) => {}
                    _ = stop.wait_for(|s| *s) => return Err(QUIET),
                }
            }
            idle += 1;
            let Ok(mut answer) = crate::archive::stream(url, have, bytes).await else {
                continue;
            };
            while let Ok(Some(chunk)) = answer.chunk().await {
                if *self.stop.borrow() {
                    return Err(QUIET);
                }
                let size = chunk.len() as u64;
                if have + size > bytes {
                    break;
                }
                out.write_all(&chunk).await.map_err(|_| DISK)?;
                have += size;
                idle = 1;
                self.change(|s| s.have += size);
            }
            out.flush().await.map_err(|_| DISK)?;
        }
        out.sync_all().await.map_err(|_| DISK)
    }
}

pub async fn status(State(shelf): State<Shelf>) -> Result<Json<Shown>, StatusCode> {
    crate::archive::guard()?;
    Ok(Json(shelf.change(|_| {})))
}
/// Fetches what isn't here yet.
pub async fn get(State(shelf): State<Shelf>) -> Result<(StatusCode, Json<Shown>), StatusCode> {
    crate::archive::guard()?;
    let mut begins = false;
    let shown = shelf.change(|s| {
        if s.state != "coming" && s.state != "ready" {
            begins = true;
            *s = Shown {
                state: "coming",
                ..Shown::default()
            };
        }
    });
    if begins {
        tokio::spawn(async move {
            let ended = shelf.fetch().await;
            shelf.change(|s| match ended {
                Ok(()) => s.state = "ready",
                Err(why) => (s.state, s.why) = ("failed", Some(why)),
            });
        });
    }
    Ok((StatusCode::ACCEPTED, Json(shown)))
}
/// Gives the space back. Only the files this put there are touched.
pub async fn remove(State(shelf): State<Shelf>) -> Result<StatusCode, StatusCode> {
    crate::archive::guard()?;
    let mut now = shelf.now.lock().unwrap_or_else(|e| e.into_inner());
    if now.state == "coming" {
        return Err(StatusCode::CONFLICT);
    }
    for (name, ..) in PARTS {
        for file in [name.to_owned(), format!("{name}.part")] {
            match std::fs::remove_file(shelf.folder.join(file)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(StatusCode::INTERNAL_SERVER_ERROR);
                }
                _ => {}
            }
        }
    }
    *now = Shown {
        state: "none",
        ..Shown::default()
    };
    Ok(StatusCode::NO_CONTENT)
}
/// The browser reads the disc the way a drive does, one piece at a time.
pub async fn file(
    State(shelf): State<Shelf>,
    Path(name): Path<String>,
    request: Request,
) -> Result<Response, StatusCode> {
    crate::archive::guard()?;
    let (name, ..) = PARTS
        .iter()
        .find(|p| p.0 == name)
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut answer = ServeFile::new(shelf.folder.join(name))
        .try_call(request)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .into_response();
    answer.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_a_listed_file_that_fits_on_a_disc() {
        let sum = "a".repeat(40);
        let item =
            |size: &str, sum: &str| json!({"files":[{"name":"a.iso","size":size,"sha1":sum}]});
        assert_eq!(
            listed(&item("620697600", &sum), "a.iso"),
            Some((620_697_600, sum.clone()))
        );
        for bad in [
            listed(&item("620697600", &sum), "b.iso"),
            listed(&item("0", &sum), "a.iso"),
            listed(&item("99999999999", &sum), "a.iso"),
            listed(&item("5", "short"), "a.iso"),
            listed(&json!({}), "a.iso"),
        ] {
            assert_eq!(bad, None);
        }
    }
}
