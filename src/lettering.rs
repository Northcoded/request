//! Title lettering from fanart.tv, for titles TMDB has none for.
//! Each one is fetched once, trimmed to its letters and kept in the data folder.
use crate::{
    cinema::{bounded, client, provider, secret},
    covers,
    known::{self, DAY, HOUR, Span, forget, keep, recall},
    titles::{self, json_within, list},
};
use axum::{
    Json,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    io::Cursor,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
const REST: &str = "fanart/rest";
const LARGEST: usize = 4_000_000;
/// The title stays blank for this long at most before plain words take over.
const PATIENCE: Duration = Duration::from_secs(5);
/// fanart.tv has keys for projects and for people, and each goes in its own header.
/// Which kind this one is shows from the answer.
static PERSONAL: AtomicBool = AtomicBool::new(false);

fn token() -> Result<String, StatusCode> {
    secret("REQUEST_FANART_API_KEY").or_else(|_| secret("FANART_API_KEY"))
}
pub(crate) fn configured() -> bool {
    token().is_ok()
}

/// What fanart.tv has for one title. None when it doesn't know it.
async fn ask(path: &str) -> Result<Option<Value>, StatusCode> {
    let token = token()?;
    if recall(REST).is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let url = provider("REQUEST_FANART_API_URL", "https://webservice.fanart.tv/")?
        .join(&format!("v3/{path}"))
        .map_err(|_| BAD)?;
    let known = PERSONAL.load(Relaxed);
    for personal in [known, !known] {
        let mut response = client()?
            .get(url.clone())
            .header(
                if personal { "client-key" } else { "api-key" },
                token.trim(),
            )
            .timeout(PATIENCE)
            .send()
            .await
            .map_err(|_| BAD)?;
        match response.status() {
            StatusCode::OK => {
                PERSONAL.store(personal, Relaxed);
                return Ok(Some(json_within(&mut response, 3_000_000).await?));
            }
            StatusCode::NOT_FOUND => {
                PERSONAL.store(personal, Relaxed);
                return Ok(None);
            }
            StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {}
            StatusCode::TOO_MANY_REQUESTS => {
                let pause = titles::pause(response.headers());
                keep(REST.into(), &Value::Null, pause);
                return Err(StatusCode::TOO_MANY_REQUESTS);
            }
            _ => return Err(BAD),
        }
    }
    keep(REST.into(), &Value::Null, HOUR / 4);
    Err(StatusCode::UNAUTHORIZED)
}

/// Only a plain PNG on fanart.tv's own picture server. The address is built again from its path,
/// so nothing in an answer can point anywhere else.
fn address(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/._-".contains(&b);
    let path = url.path();
    let fine = matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("assets.fanart.tv")
        && url.port().is_none()
        && path.starts_with("/fanart/")
        && path.ends_with(".png")
        && path.len() <= 300
        && path.bytes().all(plain);
    fine.then(|| {
        provider("REQUEST_FANART_ASSETS_URL", "https://assets.fanart.tv/")
            .ok()?
            .join(path)
            .ok()
    })?
}
/// English first, then without a language, most liked first. The sharper kind goes before the old one.
fn best(data: &Value, kind: &str) -> Vec<Url> {
    let shelves = if kind == "tv" {
        ["hdtvlogo", "clearlogo"]
    } else {
        ["hdmovielogo", "movielogo"]
    };
    shelves
        .iter()
        .flat_map(|name| {
            let mut found: Vec<_> = list(&data[*name])
                .filter(|l| matches!(l["lang"].as_str(), None | Some("en" | "00" | "")))
                .collect();
            found.sort_by_key(|l| {
                let likes = l["likes"]
                    .as_u64()
                    .or_else(|| l["likes"].as_str()?.parse().ok())
                    .unwrap_or(0);
                std::cmp::Reverse((l["lang"] == "en", likes))
            });
            found
        })
        .filter_map(|l| address(l["url"].as_str()?))
        .take(3)
        .collect()
}

/// Cuts away the empty space around the letters. fanart.tv's pictures are all one size, however
/// long the title is. Drawing it again also leaves behind anything else a file may carry.
fn trim(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 64 << 20 });
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !(40..=4000).contains(&width) || !(10..=4000).contains(&height) {
        return None;
    }
    let mut raw = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut raw).ok()?;
    let step = frame.color_type.samples();
    if frame.bit_depth != png::BitDepth::Eight || !matches!(step, 2 | 4) {
        return None;
    }
    let (w, line) = (frame.width as usize, frame.line_size);
    // A trace of a glow at the edge doesn't count.
    let inked = |x: usize, y: usize| raw[y * line + x * step + step - 1] > 12;
    let rows: Vec<usize> = (0..frame.height as usize)
        .filter(|&y| (0..w).any(|x| inked(x, y)))
        .collect();
    let (top, bottom) = (*rows.first()?, *rows.last()?);
    let left = (0..w).find(|&x| rows.iter().any(|&y| inked(x, y)))?;
    let right = (0..w).rev().find(|&x| rows.iter().any(|&y| inked(x, y)))?;
    let (wide, high) = (right - left + 1, bottom - top + 1);
    if wide < 40 || high < 10 || !(0.6..12.0).contains(&(wide as f64 / high as f64)) {
        return None;
    }
    let mut cut = Vec::with_capacity(wide * high * step);
    for y in top..=bottom {
        cut.extend_from_slice(&raw[y * line + left * step..y * line + (right + 1) * step]);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, wide as u32, high as u32);
    encoder.set_color(frame.color_type);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&cut).ok()?;
    writer.finish().ok()?;
    Some(out)
}
/// Width over height, which a PNG says in its first bytes.
fn ratio(bytes: &[u8]) -> Option<f64> {
    let side = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(f64::from(u32::from_be_bytes(four)))
    };
    let (w, h) = (side(16)?, side(20)?);
    (h > 0.0).then(|| (w / h * 1000.0).round() / 1000.0)
}

fn name(kind: &str, id: u64) -> Result<String, StatusCode> {
    matches!(kind, "movie" | "tv")
        .then(|| format!("lettering-{kind}-{id}"))
        .ok_or(StatusCode::NOT_FOUND)
}
fn told(kind: &str, id: u64, bytes: &[u8]) -> Json<Value> {
    Json(
        json!({"src":format!("/api/v1/cinema/lettering/{kind}/{id}/picture"),"small":null,"ratio":ratio(bytes)}),
    )
}

/// Lettering for a title TMDB has none for, in the shape a title's own takes, or null.
pub(crate) async fn find(Path((kind, id)): Path<(String, u64)>) -> Result<Json<Value>, StatusCode> {
    let name = name(&kind, id)?;
    token()?;
    if let Some((bytes, _)) = covers::kept(&name).await {
        return Ok(told(&kind, id, &bytes));
    }
    let none = format!("fanart/{kind}/{id}");
    if known::fresh(&none).await.is_some() {
        return Ok(Json(Value::Null));
    }
    let nothing = |time: Duration| {
        known::put(&none, &Value::Null, Span::of(time));
        Ok(Json(Value::Null))
    };
    let title = titles::facts(&kind, id).await?;
    if title["logo"].is_object() {
        return Ok(Json(title["logo"].clone()));
    }
    // It knows shows by TheTVDB's number only.
    let path = match (kind.as_str(), title["tvdb"].as_u64()) {
        ("tv", None) => return nothing(3 * DAY),
        ("tv", Some(number)) => format!("tv/{number}"),
        _ => format!("movies/{id}"),
    };
    let Some(data) = ask(&path).await? else {
        return nothing(3 * DAY);
    };
    let mut lost = false;
    for url in best(&data, &kind) {
        let Ok(bytes) = bounded(client()?.get(url).timeout(PATIENCE), LARGEST).await else {
            lost = true;
            continue;
        };
        if let Ok(Some(cut)) = tokio::task::spawn_blocking(move || trim(&bytes)).await {
            covers::keep(&name, &cut).await;
            return Ok(told(&kind, id, &cut));
        }
    }
    // A picture that didn't arrive is tried again soon.
    nothing(if lost { HOUR / 6 } else { 3 * DAY })
}
pub(crate) async fn picture(Path((kind, id)): Path<(String, u64)>) -> Response {
    let Ok(name) = name(&kind, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match covers::kept(&name).await {
        Some((bytes, _)) => covers::picture(bytes, "private, max-age=604800"),
        None => (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, "private, no-store")],
        )
            .into_response(),
    }
}

/// Asks for one well-known film, for the checks in Settings.
pub(crate) async fn test() -> (bool, &'static str) {
    forget(REST);
    match ask("movies/603").await {
        Ok(Some(_)) => (true, "It fills in title lettering TMDB doesn't have."),
        Ok(None) => (
            false,
            "fanart.tv answered, but without pictures. Try again later.",
        ),
        Err(StatusCode::UNAUTHORIZED) => (
            false,
            "fanart.tv refused the key. Copy it again from fanart.tv/get-an-api-key.",
        ),
        Err(StatusCode::TOO_MANY_REQUESTS) => {
            (false, "fanart.tv is limiting requests. Try again later.")
        }
        Err(_) => (false, "fanart.tv can't be reached from the container."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drawn(color: png::ColorType, pixels: &[u8], w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        out
    }
    /// A block of ink in an otherwise empty picture.
    fn block(step: usize, w: usize, h: usize, x: (usize, usize), y: (usize, usize)) -> Vec<u8> {
        let mut raw = vec![0; w * h * step];
        for row in y.0..y.1 {
            for col in x.0..x.1 {
                raw[(row * w + col) * step..(row * w + col + 1) * step].fill(200);
            }
        }
        raw
    }
    #[test]
    fn cuts_to_the_letters() {
        for (color, step) in [
            (png::ColorType::Rgba, 4),
            (png::ColorType::GrayscaleAlpha, 2),
        ] {
            let whole = drawn(color, &block(step, 200, 80, (30, 150), (20, 60)), 200, 80);
            let cut = trim(&whole).unwrap();
            assert_eq!(ratio(&cut), Some(3.0));
            assert_eq!(covers::kind(&cut), Some("image/png"));
            // Nothing is left to cut the second time.
            assert_eq!(ratio(&trim(&cut).unwrap()), Some(3.0));
        }
        // Without an alpha channel everything is ink, so it stays as it is.
        let solid = drawn(png::ColorType::Rgb, &vec![9; 120 * 40 * 3], 120, 40);
        assert_eq!(ratio(&trim(&solid).unwrap()), Some(3.0));
    }
    #[test]
    fn refuses_what_is_no_lettering() {
        let empty = drawn(png::ColorType::Rgba, &vec![0; 200 * 80 * 4], 200, 80);
        assert!(trim(&empty).is_none());
        let speck = block(4, 200, 80, (30, 40), (20, 22));
        assert!(trim(&drawn(png::ColorType::Rgba, &speck, 200, 80)).is_none());
        assert!(trim(b"\x89PNG\r\n\x1a\nnot a picture").is_none());
        assert!(trim(b"<svg/>").is_none());
    }
    #[test]
    fn picks_english_and_the_sharpest() {
        let logo = |lang: &str, likes: &str, name: &str| json!({"lang":lang,"likes":likes,"url":format!("https://assets.fanart.tv/fanart/movies/1/{name}.png")});
        let data = json!({"hdmovielogo":[logo("de","90","de"),logo("00","50","none"),logo("en","2","en2"),logo("en","7","en7")],
            "movielogo":[logo("en","99","old")]});
        let names: Vec<_> = best(&data, "movie")
            .iter()
            .map(|u| u.path().rsplit('/').next().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["en7.png", "en2.png", "none.png"]);
        assert!(best(&data, "tv").is_empty());
    }
    #[test]
    fn stays_on_its_picture_server() {
        let fine = "https://assets.fanart.tv/fanart/movies/120/hdmovielogo/a-film-5232c1.png";
        assert_eq!(address(fine).unwrap().as_str(), fine);
        // An old plain address is asked for safely.
        let plain = "http://assets.fanart.tv/fanart/a.png";
        assert_eq!(address(plain).unwrap().scheme(), "https");
        for bad in [
            "https://evil.example/fanart/a.png",
            "https://assets.fanart.tv.evil.example/fanart/a.png",
            "https://assets.fanart.tv:8443/fanart/a.png",
            "https://assets.fanart.tv/fanart/a.svg",
            "https://assets.fanart.tv/fanart/%2e%2e/a.png",
            "https://assets.fanart.tv/other/a.png",
            "file:///fanart/a.png",
            "a-film-5232c1.png",
        ] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }
}
