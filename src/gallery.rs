//! More of fanart.tv's pictures: a movie's real disc, a background for each season of a show, and
//! a character cut out of theirs. One question covers a title. Each picture is fetched once, made
//! no larger than a screen needs, and kept in the data folder. The page only ever talks to Request.
use crate::{
    cinema::{bounded, client},
    covers,
    known::{Answer, DAY, Newest, Span, tell},
    lettering::{Drawing, address, ask, liked},
    titles::{self, list},
};
use axum::{
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use tokio::sync::Semaphore;

const LARGEST: usize = 6_000_000;
/// Wide enough for a disc on a big screen. It spins, so nobody counts its pixels.
const DISC: u32 = 480;
const FIGURE: u32 = 900;
static TURNS: Semaphore = Semaphore::const_new(3);

/// The paths of what could be shown, best first.
fn choose(data: &Value) -> Value {
    let paths = |mut found: Vec<&Value>, rank: &dyn Fn(&Value) -> u8, end: &str| -> Vec<String> {
        found.sort_by_key(|p| std::cmp::Reverse((rank(p), p["lang"] == "en", liked(p))));
        found
            .into_iter()
            .filter_map(|p| address(p["url"].as_str()?, end))
            .take(2)
            .collect()
    };
    let spoken = |p: &&Value| matches!(p["lang"].as_str(), None | Some("en" | "00" | ""));
    let disc = list(&data["moviedisc"])
        .filter(spoken)
        .filter(|d| matches!(d["disc"].as_str(), None | Some("" | "1")))
        .collect();
    let kind = |d: &Value| match d["disc_type"].as_str() {
        Some("bluray") => 2,
        Some("dvd") => 1,
        _ => 0,
    };
    let mut seasons: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for picture in list(&data["showbackground"]) {
        let season = &picture["season"];
        if let Some(n) = season
            .as_u64()
            .or_else(|| season.as_str()?.parse().ok())
            .filter(|n| (1..=99).contains(n))
        {
            seasons.entry(n).or_default().push(picture);
        }
    }
    let seasons: BTreeMap<String, Vec<String>> = seasons
        .into_iter()
        .map(|(n, found)| (n.to_string(), paths(found, &|_| 0, ".jpg")))
        .filter(|(_, found)| !found.is_empty())
        .collect();
    json!({
        "disc":paths(disc, &kind, ".png"),
        "figure":paths(list(&data["characterart"]).collect(), &|_| 0, ".png"),
        "seasons":seasons,
    })
}

async fn listing(kind: &str, id: u64, newest: bool) -> Result<Answer, StatusCode> {
    if !matches!(kind, "movie" | "tv") {
        return Err(StatusCode::NOT_FOUND);
    }
    if !crate::lettering::configured() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let kind = kind.to_owned();
    tell(
        &format!("gallery/{kind}/{id}"),
        newest,
        move || async move {
            let path = if kind == "movie" {
                Some(format!("movies/{id}"))
            } else {
                // It knows shows by TheTVDB's number only.
                let title = titles::facts("tv", id).await?;
                title["tvdb"].as_u64().map(|n| format!("tv/{n}"))
            };
            let data = match path {
                Some(path) => ask(&path).await?.unwrap_or_default(),
                None => Value::Null,
            };
            Ok((choose(&data), Span::of(7 * DAY)))
        },
    )
    .await
}
/// Which pictures there are for a title.
pub(crate) async fn find(
    Path((kind, id)): Path<(String, u64)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let mut answer = listing(&kind, id, newest).await?;
    let found = &answer.value;
    let some = |name: &str| found[name].as_array().is_some_and(|a| !a.is_empty());
    let seasons: Vec<u64> = found["seasons"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(n, _)| n.parse().ok())
        .collect();
    answer.value = json!({"disc":some("disc"),"figure":some("figure"),"seasons":seasons});
    Ok(answer)
}

/// Makes a fetched picture fit for the page. None when it isn't what it should be.
fn fit(piece: &str, bytes: Vec<u8>) -> Option<Vec<u8>> {
    match piece {
        // A disc is round, so its picture is square once the empty space is gone.
        "disc" => Drawing::read(&bytes)?.cut(0.9..1.12)?.within(DISC).write(),
        "figure" => Drawing::read(&bytes)?
            .cut(0.25..2.5)?
            .within(FIGURE)
            .write(),
        _ => (covers::kind(&bytes) == Some("image/jpeg")).then_some(bytes),
    }
}
async fn obtain(kind: &str, id: u64, piece: &str) -> Result<Vec<u8>, StatusCode> {
    let season = piece.strip_prefix("season-");
    let known = match (kind, piece, season) {
        ("movie", "disc", _) | ("tv", "figure", _) => true,
        ("tv", _, Some(n)) => n.parse::<u8>().is_ok_and(|v| v > 0 && v.to_string() == n),
        _ => false,
    };
    if !known {
        return Err(StatusCode::NOT_FOUND);
    }
    let name = format!("{piece}-{kind}-{id}");
    if let Some((bytes, _)) = covers::kept(&name).await {
        return Ok(bytes);
    }
    let _turn = TURNS.acquire().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    // Someone else may have fetched it during the wait.
    if let Some((bytes, _)) = covers::kept(&name).await {
        return Ok(bytes);
    }
    let found = listing(kind, id, false).await?.value;
    let paths = match season {
        Some(n) => &found["seasons"][n],
        None => &found[piece],
    };
    let mut trouble = StatusCode::NOT_FOUND;
    for path in list(paths).filter_map(Value::as_str) {
        let url = crate::lettering::on_assets(path)?;
        let request = client()?.get(url).timeout(Duration::from_secs(20));
        let Ok(bytes) = bounded(request, LARGEST).await else {
            trouble = StatusCode::BAD_GATEWAY;
            continue;
        };
        let what = piece.to_owned();
        if let Ok(Some(done)) =
            tokio::task::spawn_blocking(move || fit(&what, bytes.to_vec())).await
        {
            covers::keep(&name, &done).await;
            return Ok(done);
        }
    }
    Err(trouble)
}
pub(crate) async fn picture(Path((kind, id, piece)): Path<(String, u64, String)>) -> Response {
    match obtain(&kind, id, &piece).await {
        Ok(bytes) => covers::picture(bytes, "private, max-age=604800"),
        Err(why) => (why, [(header::CACHE_CONTROL, "private, no-store")]).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_what_fits() {
        let art = |file: &str, lang: &str, likes: &str| json!({"id":"1","lang":lang,"likes":likes,"url":format!("https://assets.fanart.tv/fanart/x/{file}")});
        let with = |mut v: Value, name: &str, value: &str| {
            v[name] = json!(value);
            v
        };
        let disc = |file: &str, lang: &str, likes: &str, disc: &str, kind: &str| {
            with(
                with(art(file, lang, likes), "disc", disc),
                "disc_type",
                kind,
            )
        };
        let found = choose(&json!({
            "moviedisc":[disc("dvd.png","en","90","1","dvd"),disc("two.png","en","99","2","bluray"),disc("de.png","de","99","1","bluray"),disc("blu.png","en","1","1","bluray")],
            "characterart":[art("a.png","en","1"),art("b.png","de","7"),art("c.gif","en","99")],
            "showbackground":[with(art("all.jpg","","50"),"season","all"),with(art("one.jpg","","2"),"season","1"),with(art("best.jpg","","9"),"season","1"),
                with(art("evil.jpg","","9"),"season","0"),with(art("no.png","","9"),"season","3")]}));
        assert_eq!(
            found["disc"],
            json!(["/fanart/x/blu.png", "/fanart/x/dvd.png"])
        );
        assert_eq!(
            found["figure"],
            json!(["/fanart/x/a.png", "/fanart/x/b.png"])
        );
        assert_eq!(
            found["seasons"],
            json!({"1":["/fanart/x/best.jpg","/fanart/x/one.jpg"]})
        );
        assert_eq!(
            choose(&Value::Null),
            json!({"disc":[],"figure":[],"seasons":{}})
        );
    }
    #[test]
    fn a_disc_is_round() {
        let square = Drawing::filled(1000, 1000, |x, y| {
            let (dx, dy) = (x as f64 - 499.5, y as f64 - 499.5);
            (dx.hypot(dy) < 470.0).then_some([200, 30, 30])
        });
        let done = fit("disc", square.write().unwrap()).unwrap();
        let small = Drawing::read(&done).unwrap();
        assert_eq!(small.size(), (480, 480));
        assert_eq!(small.pixel(240, 240), [200, 30, 30, 255]);
        assert_eq!(small.pixel(2, 2)[3], 0);
        let banner = Drawing::filled(1000, 400, |_, _| Some([9, 9, 9]));
        assert!(fit("disc", banner.write().unwrap()).is_none());
        assert!(fit("season-1", square.write().unwrap()).is_none());
    }
}
