//! What ran before the film at a drive-in, from tools/drivein.py: curtains, newsreels, cartoons,
//! trailers and the snack bar. The film's own year decides which ones come up first.
use super::*;
use axum::Json;
use serde::Serialize;

#[derive(Deserialize, Serialize)]
pub(crate) struct Clip {
    pub(crate) kind: String,
    pub(crate) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) year: Option<i64>,
    pub(crate) item: String,
    pub(crate) file: String,
    pub(crate) seconds: u64,
    pub(crate) bytes: u64,
    #[serde(skip_serializing)]
    pub(crate) sha1: String,
    /// Wars and disasters. Nobody gets those without choosing them.
    #[serde(default, skip_serializing)]
    grim: bool,
}
pub(crate) fn all() -> &'static [Clip] {
    static ALL: LazyLock<Vec<Clip>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("drivein.json")).expect("valid drive-in")
    });
    &ALL
}
pub(crate) fn clip(item: &str) -> Option<&'static Clip> {
    all().iter().find(|c| c.item == item)
}
impl Clip {
    pub(crate) fn url(&self) -> Option<String> {
        address(&self.item, &self.file)
    }
}
pub(crate) fn shown(c: &'static Clip) -> Value {
    let mut v = json!(c);
    v["url"] = json!(c.url());
    v
}
/// The evening in order. Two of a kind never show the same thing.
const PROGRAM: &[&str] = &[
    "welcome",
    "newsreel",
    "cartoon",
    "previews",
    "trailer",
    "trailer",
    "ad",
    "intermission",
    "curtain",
    "goodnight",
];
/// Every evening its own mix, the same one all day.
fn mix(item: &str, seed: i64) -> u64 {
    item.bytes()
        .fold(0xcbf2_9ce4_8422_2325 ^ seed as u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}
/// The pieces of one kind, the best for this film first.
fn ranked(kind: &str, film: &str, year: i64, seed: i64) -> Vec<&'static Clip> {
    let own = words_all(film).join(" ");
    let mut all: Vec<_> = all()
        .iter()
        // The trailer of the film they are about to see would be silly.
        .filter(|c| c.kind == kind && words_all(&c.title).join(" ") != own)
        .collect();
    all.sort_by_key(|c| {
        // Nothing from after that night, except trailers, which run a little ahead.
        let apart = c.year.map_or(0, |y| {
            let late = y > year + i64::from(c.kind == "trailer");
            (y - year).unsigned_abs() + if late { 30 } else { 0 }
        });
        // A ten minute intermission is for people who need the snack bar.
        (
            c.grim,
            c.kind == "intermission" && c.seconds > 330,
            apart / 3,
            mix(&c.item, seed),
        )
    });
    all
}
#[derive(Deserialize)]
pub(crate) struct Evening {
    title: String,
    year: i64,
}
pub(crate) async fn program(Query(film): Query<Evening>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    if film.title.len() > 200 || !(1870..=2100).contains(&film.year) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let seed = crate::known::now() / 86_400 + film.year;
    let mut turn: HashMap<&str, usize> = HashMap::new();
    let pieces: Vec<_> = PROGRAM
        .iter()
        .map(|kind| {
            let n = turn.entry(kind).or_default();
            let first = *n;
            *n += 1;
            json!({"kind":kind,"first":first})
        })
        .collect();
    let choices: HashMap<_, _> = turn
        .keys()
        .map(|kind| {
            let clips: Vec<_> = ranked(kind, &film.title, film.year, seed)
                .into_iter()
                .take(30)
                .map(shown)
                .collect();
            (*kind, clips)
        })
        .collect();
    Ok(Json(json!({"program":pieces,"choices":choices})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_evening_for_every_film() {
        let mut names = std::collections::HashSet::new();
        for c in all() {
            assert!(names.insert(&c.item), "{} twice", c.item);
            assert!(
                valid(&c.item) && c.url().is_some() && c.sha1.len() == 40 && c.seconds > 0,
                "{}",
                c.item
            );
            assert!(PROGRAM.contains(&c.kind.as_str()), "{}", c.kind);
        }
        for year in [1925, 1958, 1984, 2020] {
            for kind in PROGRAM {
                let best = ranked(kind, "Vertigo", year, 7);
                assert!(best.len() > 4, "{kind}");
                assert!(!best[0].grim && best.iter().all(|c| c.title != "Vertigo"));
            }
        }
        let near = ranked("trailer", "x", 1958, 1)[0].year.unwrap();
        assert!((1956..=1960).contains(&near), "{near}");
    }
}
