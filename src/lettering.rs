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
pub(crate) async fn ask(path: &str) -> Result<Option<Value>, StatusCode> {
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

/// The path of a plain picture on fanart.tv's own picture server. Only the path is kept, so nothing
/// in an answer can point anywhere else.
pub(crate) fn address(raw: &str, end: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/._-".contains(&b);
    let path = url.path();
    let fine = matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("assets.fanart.tv")
        && url.port().is_none()
        && path.starts_with("/fanart/")
        && path.ends_with(end)
        && path.len() <= 300
        && path.bytes().all(plain);
    fine.then(|| path.to_owned())
}
pub(crate) fn on_assets(path: &str) -> Result<Url, StatusCode> {
    provider("REQUEST_FANART_ASSETS_URL", "https://assets.fanart.tv/")?
        .join(path)
        .map_err(|_| BAD)
}
/// How many people liked a picture. It comes as a number or in quotes.
pub(crate) fn liked(picture: &Value) -> u64 {
    let likes = &picture["likes"];
    likes
        .as_u64()
        .or_else(|| likes.as_str()?.parse().ok())
        .unwrap_or(0)
}
/// English first, then without a language, most liked first. The sharper kind goes before the old one.
fn best(data: &Value, kind: &str) -> Vec<String> {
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
            found.sort_by_key(|l| std::cmp::Reverse((l["lang"] == "en", liked(l))));
            found
        })
        .filter_map(|l| address(l["url"].as_str()?, ".png"))
        .take(3)
        .collect()
}

/// A picture with see-through parts, as plain pixels. Drawing it again leaves behind anything else
/// a file may carry.
pub(crate) struct Drawing {
    raw: Vec<u8>,
    wide: usize,
    high: usize,
}
impl Drawing {
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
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
        let (wide, high) = (frame.width as usize, frame.height as usize);
        let rows = raw.chunks(frame.line_size).take(high);
        let raw = rows
            .flat_map(|row| row[..wide * step].chunks(step))
            .flat_map(|p| match *p {
                [grey, alpha] => [grey, grey, grey, alpha],
                _ => [p[0], p[1], p[2], p[3]],
            })
            .collect();
        Some(Self { raw, wide, high })
    }
    fn alpha(&self, x: usize, y: usize) -> u8 {
        self.raw[(y * self.wide + x) * 4 + 3]
    }
    /// Cuts away the empty space around it. fanart.tv's pictures are all one size, however long a
    /// title is. None when what is left isn't shaped like what it should be.
    pub(crate) fn cut(self, shape: std::ops::Range<f64>) -> Option<Self> {
        // A trace of a glow at the edge doesn't count.
        let inked = |x: usize, y: usize| self.alpha(x, y) > 12;
        let rows: Vec<usize> = (0..self.high)
            .filter(|&y| (0..self.wide).any(|x| inked(x, y)))
            .collect();
        let (top, bottom) = (*rows.first()?, *rows.last()?);
        let left = (0..self.wide).find(|&x| rows.iter().any(|&y| inked(x, y)))?;
        let right = (0..self.wide)
            .rev()
            .find(|&x| rows.iter().any(|&y| inked(x, y)))?;
        let (wide, high) = (right - left + 1, bottom - top + 1);
        if wide < 40 || high < 10 || !shape.contains(&(wide as f64 / high as f64)) {
            return None;
        }
        let mut raw = Vec::with_capacity(wide * high * 4);
        for y in top..=bottom {
            let start = (y * self.wide + left) * 4;
            raw.extend_from_slice(&self.raw[start..start + wide * 4]);
        }
        Some(Self { raw, wide, high })
    }
    /// Makes it smaller when it is larger than it will ever be shown. Every new pixel is the average
    /// of those it covers, and see-through ones don't bleed in.
    pub(crate) fn within(self, most: u32) -> Self {
        let longest = self.wide.max(self.high);
        let most = most as usize;
        if longest <= most {
            return self;
        }
        let wide = (self.wide * most / longest).max(1);
        let high = (self.high * most / longest).max(1);
        let span = |n: usize, to: usize, from: usize| {
            let start = n * from / to;
            start..((n + 1) * from / to).max(start + 1)
        };
        let mut raw = Vec::with_capacity(wide * high * 4);
        for y in 0..high {
            for x in 0..wide {
                let (mut sum, mut count) = ([0u64; 4], 0);
                for row in span(y, high, self.high) {
                    for col in span(x, wide, self.wide) {
                        let at = (row * self.wide + col) * 4;
                        let alpha = u64::from(self.raw[at + 3]);
                        for (n, part) in sum.iter_mut().take(3).enumerate() {
                            *part += u64::from(self.raw[at + n]) * alpha;
                        }
                        sum[3] += alpha;
                        count += 1;
                    }
                }
                let ink = sum[3].max(1);
                raw.extend([sum[0], sum[1], sum[2]].map(|c| (c / ink) as u8));
                raw.push((sum[3] / count) as u8);
            }
        }
        Self { raw, wide, high }
    }
    pub(crate) fn write(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.wide as u32, self.high as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&self.raw).ok()?;
        writer.finish().ok()?;
        Some(out)
    }
}
#[cfg(test)]
impl Drawing {
    pub(crate) fn filled(
        wide: usize,
        high: usize,
        ink: impl Fn(usize, usize) -> Option<[u8; 3]>,
    ) -> Self {
        let raw = (0..wide * high)
            .flat_map(|n| match ink(n % wide, n / wide) {
                Some([r, g, b]) => [r, g, b, 255],
                None => [0; 4],
            })
            .collect();
        Self { raw, wide, high }
    }
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.wide, self.high)
    }
    pub(crate) fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.wide + x) * 4;
        self.raw[at..at + 4].try_into().unwrap()
    }
}
fn trim(bytes: &[u8]) -> Option<Vec<u8>> {
    Drawing::read(bytes)?.cut(0.6..12.0)?.write()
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
    for path in best(&data, &kind) {
        let request = client()?.get(on_assets(&path)?).timeout(PATIENCE);
        let Ok(bytes) = bounded(request, LARGEST).await else {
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
        Ok(Some(_)) => (
            true,
            "Title lettering, real discs and season pictures are working.",
        ),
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
            .map(|path| path.rsplit('/').next().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["en7.png", "en2.png", "none.png"]);
        assert!(best(&data, "tv").is_empty());
    }
    #[test]
    fn stays_on_its_picture_server() {
        let path = "/fanart/movies/120/hdmovielogo/a-film-5232c1.png";
        let fine = format!("https://assets.fanart.tv{path}");
        assert_eq!(address(&fine, ".png").as_deref(), Some(path));
        assert_eq!(on_assets(path).unwrap().as_str(), fine);
        // An old plain address is asked for safely.
        assert!(address("http://assets.fanart.tv/fanart/a.png", ".png").is_some());
        assert!(address(&fine, ".jpg").is_none());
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
            assert!(address(bad, ".png").is_none(), "{bad}");
        }
    }
}
