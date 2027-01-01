//! Films that are whole at the Internet Archive and have a page of their own here. People at Wikidata
//! linked them by hand, and tools/films.py put them in films.json.
use super::*;
use axum::Json;
use sqlx::SqlitePool;
use std::collections::HashSet;

const GRID: usize = 48;
const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

#[derive(Deserialize)]
pub(crate) struct Held {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) year: i64,
    /// In how many languages Wikipedia writes about it.
    fame: u32,
    /// How often its best known copy was watched.
    seen: u64,
    /// Its copies at the Archive, the most watched one first.
    pub(crate) items: Vec<String>,
    genres: Vec<String>,
    #[serde(default)]
    pub(crate) minutes: Option<u32>,
    #[serde(default)]
    pub(crate) short: bool,
    #[serde(default)]
    by: Option<String>,
    /// Why somebody has to look at it first: "recent", "adult" or "propaganda".
    #[serde(default)]
    ask: Option<String>,
}
/// What the household said about single films.
pub(crate) type Said = HashMap<i64, bool>;
pub(crate) async fn said(db: &SqlitePool) -> Result<Said, StatusCode> {
    let rows: Vec<(i64, bool)> = sqlx::query_as("SELECT tmdb,allowed FROM archive_judged")
        .fetch_all(db)
        .await
        .map_err(|_| DB)?;
    Ok(rows.into_iter().collect())
}
impl Held {
    pub(crate) fn allowed(&self, said: &Said) -> bool {
        said.get(&self.id).copied().unwrap_or(self.ask.is_none())
    }
}
/// The best known first.
pub(crate) fn all() -> &'static [Held] {
    static ALL: LazyLock<Vec<Held>> = LazyLock::new(|| {
        let mut all: Vec<Held> =
            serde_json::from_str(include_str!("films.json")).expect("valid films");
        all.sort_by_key(|f| (std::cmp::Reverse((f.fame, f.seen)), f.id));
        all
    });
    &ALL
}
pub(crate) fn held(tmdb: i64) -> Option<&'static Held> {
    static BY: LazyLock<HashMap<i64, &'static Held>> =
        LazyLock::new(|| all().iter().map(|f| (f.id, f)).collect());
    BY.get(&tmdb).copied()
}
/// Number, name, and the genres at TMDB that go with it.
pub(crate) const SECTIONS: &[(&str, &str, &[i64])] = &[
    ("noir", "Film noir", &[80, 53]),
    ("horror", "Horror", &[27]),
    ("scifi", "Science fiction", &[878]),
    ("comedy", "Comedy", &[35]),
    ("western", "Westerns", &[37]),
    ("mystery", "Mystery and suspense", &[9648]),
    ("crime", "Crime", &[80]),
    ("adventure", "Adventure", &[12]),
    ("exploitation", "Drive-in trash", &[]),
    ("silent", "Silent films", &[]),
    ("war", "War", &[10752]),
    ("romance", "Romance", &[10749]),
    ("musical", "Musicals", &[10402]),
    ("fantasy", "Fantasy", &[14]),
    ("documentary", "Documentaries", &[99]),
    ("drama", "Drama", &[18]),
    ("animation", "Animation", &[16]),
];
/// The films of one section, without the shorts. An empty name is all of them.
pub(crate) fn section<'a>(
    name: &'a str,
    said: &'a Said,
) -> impl Iterator<Item = &'static Held> + 'a {
    all().iter().filter(move |f| {
        !f.short && f.allowed(said) && (name.is_empty() || f.genres.iter().any(|g| g == name))
    })
}

/// A card that opens the film's own page. Its poster is there when Request has seen it before.
fn shown(f: &Held, art: &HashMap<i64, Value>) -> Value {
    let genres: Vec<i64> = SECTIONS
        .iter()
        .filter(|s| f.genres.iter().any(|g| g == s.0))
        .flat_map(|s| s.2)
        .copied()
        .collect();
    let tag = match &f.by {
        Some(by) => format!("{} · {by}", f.year),
        None => f.year.to_string(),
    };
    let mut card = json!({"id":format!("tmdb:movie:{}", f.id),"kind":"movie","tmdb":f.id.to_string(),"title":f.title,"year":f.year,
        "minutes":f.minutes,"genreIds":genres,"pick":true,
        "tag":tag});
    if let Some(known) = art.get(&f.id) {
        for part in ["poster", "backdrop", "overview"] {
            card[part] = known[part].clone();
        }
    }
    card
}
async fn art(db: &SqlitePool, films: &[&Held]) -> Result<HashMap<i64, Value>, StatusCode> {
    let ids = json!(films.iter().map(|f| f.id).collect::<Vec<_>>()).to_string();
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT tmdb,card FROM recommendation_cards WHERE kind='movie' AND tmdb IN (SELECT value FROM json_each(?))",
    )
    .bind(ids)
    .fetch_all(db)
    .await
    .map_err(|_| DB)?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, card)| Some((id, serde_json::from_str(&card).ok()?)))
        .collect())
}

/// One shelf for each section. The famous ones lead, and the rest take turns from day to day.
pub(crate) async fn shelves(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let said = said(&db).await?;
    let day = (crate::known::now() / 86_400) as usize;
    let mut rows = vec![(
        "".to_owned(),
        "Best known".to_owned(),
        deal(&section("", &said).take(250).collect::<Vec<_>>(), day, 0),
    )];
    for (id, name, _) in SECTIONS {
        let films: Vec<_> = section(id, &said).take(120).collect();
        rows.push(((*id).into(), (*name).into(), deal(&films, day, 6)));
    }
    let every: Vec<_> = rows.iter().flat_map(|r| &r.2).copied().collect();
    let art = art(&db, &every).await?;
    let rows: Vec<_> = rows
            .into_iter()
            .filter(|r| r.2.len() > 3)
            .map(|(id, name, films)| {
                let total = section(&id, &said).count();
                json!({"id":id,"name":name,"total":total,"items":films.iter().map(|f| shown(f, &art)).collect::<Vec<_>>()})
            })
            .collect();
    let waiting = all()
        .iter()
        .filter(|f| f.ask.is_some() && !said.contains_key(&f.id))
        .count();
    Ok(Json(json!({"rows":rows,"waiting":waiting})))
}
/// Films somebody has to look at first, and the ones that were decided.
pub(crate) async fn docket(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let said = said(&db).await?;
    let films: Vec<_> = all()
        .iter()
        .filter(|f| f.ask.is_some() || said.contains_key(&f.id))
        .collect();
    let art = art(&db, &films).await?;
    Ok(Json(
        films
            .iter()
            .map(|f| {
                let mut card = shown(f, &art);
                card["ask"] = json!(f.ask);
                card["allowed"] = json!(said.get(&f.id));
                card["item"] = json!(f.items[0]);
                card
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Judged {
    tmdb: Vec<i64>,
    /// Nothing takes the decision back.
    allowed: Option<bool>,
}
pub(crate) async fn judge(
    State(db): State<SqlitePool>,
    Json(input): Json<Judged>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    if input.tmdb.is_empty()
        || input.tmdb.len() > 1000
        || input.tmdb.iter().any(|id| held(*id).is_none())
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let ids = json!(input.tmdb).to_string();
    let asked = match input.allowed {
        Some(ok) => sqlx::query("INSERT INTO archive_judged(tmdb,allowed) SELECT value,?2 FROM json_each(?1) WHERE true ON CONFLICT(tmdb) DO UPDATE SET allowed=excluded.allowed,at=unixepoch()")
            .bind(ids)
            .bind(ok),
        None => sqlx::query("DELETE FROM archive_judged WHERE tmdb IN (SELECT value FROM json_each(?1))").bind(ids),
    };
    asked.execute(&db).await.map_err(|_| DB)?;
    Ok(StatusCode::NO_CONTENT)
}
fn deal<'a>(films: &[&'a Held], day: usize, lead: usize) -> Vec<&'a Held> {
    let (first, rest) = films.split_at(films.len().min(lead));
    let many = SHOWN - first.len().min(SHOWN);
    let turn = if rest.len() > many {
        day * many % rest.len()
    } else {
        0
    };
    first
        .iter()
        .chain(rest.iter().cycle().skip(turn).take(many.min(rest.len())))
        .copied()
        .collect()
}
#[derive(Deserialize)]
pub(crate) struct Browse {
    #[serde(default)]
    genre: String,
    decade: Option<i64>,
    #[serde(default)]
    sort: String,
    page: Option<usize>,
}
pub(crate) async fn browse(
    State(db): State<SqlitePool>,
    Query(ask): Query<Browse>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let page = ask.page.unwrap_or(1);
    if !(1..=200).contains(&page)
        || !ask.genre.is_empty() && !SECTIONS.iter().any(|s| s.0 == ask.genre)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let said = said(&db).await?;
    let every: Vec<_> = section(&ask.genre, &said).collect();
    let decades: std::collections::BTreeSet<_> = every.iter().map(|f| f.year / 10 * 10).collect();
    let mut films: Vec<_> = every
        .into_iter()
        .filter(|f| ask.decade.is_none_or(|d| f.year / 10 * 10 == d))
        .collect();
    match ask.sort.as_str() {
        "" => {}
        "seen" => films.sort_by_key(|f| std::cmp::Reverse(f.seen)),
        "new" => films.sort_by_key(|f| std::cmp::Reverse(f.year)),
        "old" => films.sort_by_key(|f| f.year),
        _ => return Err(StatusCode::BAD_REQUEST),
    }
    let part: Vec<_> = films
        .iter()
        .skip((page - 1) * GRID)
        .take(GRID)
        .copied()
        .collect();
    let art = art(&db, &part).await?;
    Ok(Json(
        json!({"total":films.len(),"more":films.len() > page * GRID,"decades":decades,
        "items":part.iter().map(|f| shown(f, &art)).collect::<Vec<_>>()}),
    ))
}

/// The copies of one film as things at the Archive, the best known first.
pub(crate) fn copies(f: &Held) -> Vec<Value> {
    f.items
        .iter()
        .filter(|i| valid(i))
        .map(|i| {
            json!({"id":format!("archive:{i}"),"kind":"archive","title":f.title,"year":f.year,
            "poster":format!("https://archive.org/services/img/{i}"),"sound":false,"rights":null,"sure":true})
        })
        .collect()
}
/// Puts a film's own copies before what a search found, each of them once.
pub(crate) fn before(mut first: Vec<Value>, more: Vec<Value>) -> Vec<Value> {
    let had: HashSet<_> = first.iter().map(|c| c["id"].to_string()).collect();
    first.extend(
        more.into_iter()
            .filter(|c| !had.contains(&c["id"].to_string())),
    );
    first
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_library_makes_sense() {
        let mut ids = HashSet::new();
        for f in all() {
            assert!(ids.insert(f.id), "{} twice", f.title);
            assert!(
                !f.items.is_empty() && f.items.iter().all(|i| valid(i)),
                "{}",
                f.title
            );
            assert!((1870..=2026).contains(&f.year), "{} {}", f.title, f.year);
            assert!(
                f.genres.iter().all(|g| SECTIONS.iter().any(|s| s.0 == g)),
                "{}",
                f.title
            );
        }
        assert!(all().len() > 4000);
        for (id, name, _) in SECTIONS {
            assert!(section(id, &Said::new()).count() > 10, "{name}");
        }
        // Nothing is gone. What needs a decision waits for one.
        let wait: Vec<_> = all().iter().filter(|f| f.ask.is_some()).collect();
        assert!(!wait.is_empty() && wait.iter().all(|f| !f.allowed(&Said::new())));
        let yes = Said::from([(wait[0].id, true), (10331, false)]);
        assert!(wait[0].allowed(&yes) && !held(10331).unwrap().allowed(&yes));
        assert_eq!(
            held(10331).map(|f| f.title.as_str()),
            Some("Night of the Living Dead")
        );
    }
    #[test]
    fn another_part_every_day() {
        let none = Said::new();
        let films: Vec<_> = section("horror", &none).take(120).collect();
        let (a, b) = (deal(&films, 1, 6), deal(&films, 2, 6));
        assert_eq!((a.len(), a[..6].len()), (SHOWN, 6));
        assert!(a[..6].iter().zip(&b[..6]).all(|(x, y)| x.id == y.id));
        assert!(a[6..].iter().zip(&b[6..]).any(|(x, y)| x.id != y.id));
    }
}
