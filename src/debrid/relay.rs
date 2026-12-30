//! Streams one TorBox file through Request. TorBox puts the account key inside its download
//! links, so a link never leaves the server, not even towards Jellyfin.
use super::*;
use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, Method, header},
    response::Response,
};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Instant,
};

/// TorBox keeps a link open for three hours. Reusing it saves an account request on every seek.
const KEEP: Duration = Duration::from_secs(2 * 3600);
type Key = (Kind, i64, i64);
static LINKS: LazyLock<Mutex<HashMap<Key, (Instant, Url)>>> = LazyLock::new(Default::default);
fn links() -> std::sync::MutexGuard<'static, HashMap<Key, (Instant, Url)>> {
    LINKS.lock().unwrap_or_else(|e| e.into_inner())
}

async fn link(key: Key, fresh: bool) -> Result<Url, StatusCode> {
    if !fresh {
        let mut links = links();
        links.retain(|_, (at, _)| at.elapsed() < KEEP);
        if let Some((_, url)) = links.get(&key) {
            return Ok(url.clone());
        }
    }
    links().remove(&key);
    let client = TorBox::new()?;
    let item = client.item(key.0, key.1).await?;
    if held(&item) != Held::Here || !numbers(&item).contains(&key.2) {
        return Err(StatusCode::NOT_FOUND);
    }
    let url = Url::parse(&client.file_link(key.0, key.1, key.2).await?).map_err(|_| UPSTREAM)?;
    links().insert(key, (Instant::now(), url.clone()));
    Ok(url)
}

/// Opens the file, asking TorBox for a new link once if the saved one stopped working.
async fn read(key: Key, range: Option<String>) -> Result<reqwest::Response, StatusCode> {
    let mut last = UPSTREAM;
    for fresh in [false, true] {
        match audio::open(
            link(key, fresh).await?,
            range.clone(),
            audio::Reach::Anywhere,
        )
        .await
        {
            Ok(r) if matches!(r.status().as_u16(), 200 | 206 | 416) && !error_page(&r) => {
                return Ok(r);
            }
            Ok(r) if r.status() == StatusCode::TOO_MANY_REQUESTS => {
                return Err(StatusCode::TOO_MANY_REQUESTS);
            }
            Ok(r)
                if matches!(r.status().as_u16(), 403 | 404 | 410)
                    || (r.status().is_success() && error_page(&r)) =>
            {
                last = StatusCode::GONE
            }
            Ok(_) => last = UPSTREAM,
            Err(e) => last = e,
        }
    }
    links().remove(&key);
    Err(last)
}

async fn key_of(db: &SqlitePool, id: i64, file: i64) -> Result<Key, StatusCode> {
    guard()?;
    if file < 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let row = transfer(db, id).await?;
    if row["state"] != "ready" && row["state"] != "transferring" {
        return Err(StatusCode::CONFLICT);
    }
    let remote = row["remote_id"].as_i64().ok_or(StatusCode::CONFLICT)?;
    Ok((kind_of(&row), remote, file))
}

/// Whether TorBox really sends bytes for this file right now.
pub(crate) async fn reachable(db: &SqlitePool, id: i64, file: i64) -> Result<(), StatusCode> {
    let result = tokio::time::timeout(Duration::from_secs(15), async {
        let mut response = read(key_of(db, id, file).await?, Some("bytes=0-1023".into()))
            .await
            .map_err(|e| if e == StatusCode::GONE { UPSTREAM } else { e })?;
        let (start, end, total) = span(&response).ok_or(UPSTREAM)?;
        if response.status() != 206
            || start != 0
            || end != 1023.min(total - 1)
            || error_page(&response)
        {
            return Err(UPSTREAM);
        }
        let mut received = 0;
        while received <= end {
            let chunk = response
                .chunk()
                .await
                .map_err(|_| UPSTREAM)?
                .ok_or(UPSTREAM)?;
            received += chunk.len() as u64;
        }
        if received != end + 1 {
            return Err(UPSTREAM);
        }
        Ok(())
    })
    .await
    .unwrap_or(Err(StatusCode::GATEWAY_TIMEOUT));
    crate::insights::sample(db, id, file, result.is_ok());
    result
}

fn error_page(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|v| {
            let v = v.to_ascii_lowercase();
            v.starts_with("text/")
                || v.starts_with("application/json")
                || v.starts_with("application/xml")
        })
}

/// One plain byte range, which is all that players send.
fn one_range(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::RANGE)?.to_str().ok()?.trim();
    let (from, to) = raw.strip_prefix("bytes=")?.split_once('-')?;
    let digits = |s: &str| s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit());
    (digits(from) && digits(to) && !(from.is_empty() && to.is_empty())).then(|| raw.to_owned())
}
/// First byte, last byte and full size from "bytes 5-9/100".
fn span(response: &reqwest::Response) -> Option<(u64, u64, u64)> {
    let raw = response.headers().get("content-range")?.to_str().ok()?;
    let (range, total) = raw.strip_prefix("bytes ")?.split_once('/')?;
    let (from, to) = range.split_once('-')?;
    let found = (from.parse().ok()?, to.parse().ok()?, total.parse().ok()?);
    (found.0 <= found.1 && found.1 < found.2).then_some(found)
}

pub(crate) async fn serve(
    db: &SqlitePool,
    (id, file): (i64, i64),
    method: &Method,
    headers: &HeaderMap,
    title: Option<(&str, i64)>,
) -> Result<Response, StatusCode> {
    let key = key_of(db, id, file).await?;
    let asked = one_range(headers);
    // TorBox's file servers may not answer HEAD, so read one byte to learn the size.
    let head = method == Method::HEAD && asked.is_none();
    let range = if head {
        Some("bytes=0-0".to_owned())
    } else {
        asked
    };
    let mut upstream = read(key, range).await.inspect_err(|_| {
        if title.is_some() {
            crate::insights::sample(db, id, file, false)
        }
    })?;
    let mut reply = Response::builder().header(header::ACCEPT_RANGES, "bytes");
    if let Some(kind) = upstream
        .headers()
        .get("content-type")
        .and_then(|v| HeaderValue::from_bytes(v.as_bytes()).ok())
    {
        reply = reply.header(header::CONTENT_TYPE, kind);
    }
    let failed = |_| StatusCode::INTERNAL_SERVER_ERROR;
    if upstream.status() == 416 {
        if let Some(v) = upstream.headers().get("content-range") {
            reply = reply.header(header::CONTENT_RANGE, v.as_bytes());
        }
        return reply
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .body(Body::empty())
            .map_err(failed);
    }
    let (from, to) = if upstream.status() == 206 {
        let (from, to, total) = span(&upstream).ok_or(UPSTREAM)?;
        if head {
            return reply
                .header(header::CONTENT_LENGTH, total)
                .body(Body::empty())
                .map_err(failed);
        }
        reply = reply
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {from}-{to}/{total}"));
        (from, to)
    } else {
        let total = upstream
            .content_length()
            .filter(|n| *n > 0)
            .ok_or(UPSTREAM)?;
        (0, total - 1)
    };
    reply = reply.header(header::CONTENT_LENGTH, to - from + 1);
    if method == Method::HEAD {
        return reply.body(Body::empty()).map_err(failed);
    }
    let recovery = title.map(|(kind, title_id)| (db.clone(), kind.to_owned(), title_id));
    let samples = db.clone();
    let body = async_stream::stream! {
        let (mut at, mut stalls) = (from, 0u32);
        while at <= to {
            match upstream.chunk().await {
                Ok(Some(mut chunk)) if !chunk.is_empty() => {
                    chunk.truncate(usize::try_from(to - at + 1).unwrap_or(usize::MAX));
                    if at==from && recovery.is_some(){crate::insights::sample(&samples,id,file,true)}
                    at += chunk.len() as u64;
                    stalls = 0;
                    yield Ok::<_, std::io::Error>(chunk);
                }
                Ok(Some(_)) => (),
                // File servers drop long or paused connections. Carry on from the same byte.
                Ok(None) | Err(_) => {
                    loop {
                        stalls += 1;
                        if stalls > 5 { if recovery.is_some(){crate::insights::sample(&samples,id,file,false)}
                            yield Err(std::io::Error::other("The file stopped arriving"));
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(300 * u64::from(stalls))).await;
                        match read(key, Some(format!("bytes={at}-{to}"))).await {
                            Ok(next) if span(&next).is_some_and(|s| s.0 == at && s.1 == to) => {
                                upstream = next;
                                break;
                            }
                            Err(StatusCode::GONE) if recovery.is_some() => {
                                if let Some((db,kind,title_id))=&recovery {
                                    crate::insights::sample(db,id,file,false);super::movies::lost::failed_source(db,kind,*title_id,id).await;
                                }
                                yield Err(std::io::Error::other("The source refused the resumed stream"));
                                return;
                            }
                            _=>()
                        }
                    }
                }
            }
        }
    };
    reply.body(Body::from_stream(body)).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_ranges_pass() {
        let ask = |v: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(header::RANGE, HeaderValue::from_static(v));
            one_range(&h)
        };
        for good in ["bytes=0-", "bytes=5-9", "bytes=-500"] {
            assert_eq!(ask(good).as_deref(), Some(good));
        }
        for bad in [
            "bytes=-",
            "bytes=0-1,5-9",
            "items=0-1",
            "bytes=a-b",
            "bytes=0",
        ] {
            assert!(ask(bad).is_none(), "{bad}");
        }
    }
}
