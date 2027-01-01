//! Films as Svengoolie, Elvira and the others showed them on TV, with everything in between.
//! tools/hosts.py found out which film each recording is.
use super::*;
use axum::Json;
use sqlx::SqlitePool;

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

#[derive(Deserialize)]
pub(crate) struct Night {
    host: String,
    item: String,
    /// The film's name, or the recording's own when nobody knows the film.
    title: String,
    /// The film's year and its number at TMDB.
    year: Option<i64>,
    tmdb: Option<i64>,
    seen: u64,
    /// Why somebody has to look at it first: "clip", "about" or "locked".
    #[serde(default)]
    ask: Option<String>,
}
type Said = HashMap<String, bool>;
async fn said(db: &SqlitePool) -> Result<Said, StatusCode> {
    let rows: Vec<(String, bool)> = sqlx::query_as("SELECT item,allowed FROM archive_items_judged")
        .fetch_all(db)
        .await
        .map_err(|_| DB)?;
    Ok(rows.into_iter().collect())
}
impl Night {
    fn allowed(&self, said: &Said) -> bool {
        said.get(&self.item).copied().unwrap_or(self.ask.is_none())
    }
}
fn all() -> &'static [Night] {
    static ALL: LazyLock<Vec<Night>> =
        LazyLock::new(|| serde_json::from_str(include_str!("hosts.json")).expect("valid hosts"));
    &ALL
}
/// "Big Chuck and Lil’ John" is big-chuck-and-lil-john in an address.
fn slug(host: &str) -> String {
    words(host).join("-")
}
fn shown(n: &Night) -> Value {
    json!({"id":format!("archive:{}", n.item),"kind":"archive","title":n.title,"year":n.year,"sound":false,"rights":null,
        "poster":format!("https://archive.org/services/img/{}", n.item),
        "tag":n.year.map(|y| y.to_string())})
}
/// Every host in turn, and who they are.
fn hosts(said: &Said) -> Vec<(&'static str, Vec<&'static Night>)> {
    let mut out: Vec<(&str, Vec<&Night>)> = Vec::new();
    for n in all().iter().filter(|n| n.allowed(said)) {
        match out.iter_mut().find(|h| h.0 == n.host) {
            Some(h) => h.1.push(n),
            None => out.push((&n.host, vec![n])),
        }
    }
    out
}
/// A shelf for each host: films people watched most, a different part of them every day.
pub(crate) async fn shelves(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let said = said(&db).await?;
    let day = (crate::known::now() / 86_400) as usize;
    let rows: Vec<_> = hosts(&said)
        .into_iter()
        .map(|(host, nights)| {
            let mut best: Vec<_> = nights.iter().filter(|n| n.tmdb.is_some()).collect();
            best.sort_by_key(|n| std::cmp::Reverse(n.seen));
            let mut had = std::collections::HashSet::new();
            best.retain(|n| had.insert(n.tmdb));
            best.truncate(SHOWN * 5);
            let turn = if best.len() > SHOWN {
                day * SHOWN % best.len()
            } else {
                0
            };
            let items: Vec<_> = best
                .iter()
                .cycle()
                .skip(turn)
                .take(SHOWN.min(best.len()))
                .map(|n| shown(n))
                .collect();
            json!({"id":slug(host),"name":host,"total":nights.len(),"items":items})
        })
        .collect();
    let waiting = all()
        .iter()
        .filter(|n| n.ask.is_some() && !said.contains_key(&n.item))
        .count();
    Ok(Json(json!({"rows":rows,"waiting":waiting})))
}
/// Recordings somebody has to look at first, and the ones that were decided.
pub(crate) async fn docket(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let said = said(&db).await?;
    Ok(Json(
        all()
            .iter()
            .filter(|n| n.ask.is_some() || said.contains_key(&n.item))
            .map(|n| {
                let mut card = shown(n);
                card["tag"] = json!(n.host);
                card["ask"] = json!(n.ask);
                card["allowed"] = json!(said.get(&n.item));
                card["item"] = json!(n.item);
                card
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Judged {
    items: Vec<String>,
    /// Nothing takes the decision back.
    allowed: Option<bool>,
}
pub(crate) async fn judge(
    State(db): State<SqlitePool>,
    Json(input): Json<Judged>,
) -> Result<StatusCode, StatusCode> {
    guard()?;
    let known: std::collections::HashSet<_> = all().iter().map(|n| n.item.as_str()).collect();
    if input.items.is_empty() || input.items.iter().any(|i| !known.contains(i.as_str())) {
        return Err(StatusCode::BAD_REQUEST);
    }
    keep(&db, json!(input.items).to_string(), input.allowed).await
}
/// Writes a decision down, or takes it back.
pub(super) async fn keep(
    db: &SqlitePool,
    items: String,
    allowed: Option<bool>,
) -> Result<StatusCode, StatusCode> {
    let asked = match allowed {
        Some(ok) => sqlx::query("INSERT INTO archive_items_judged(item,allowed) SELECT value,?2 FROM json_each(?1) WHERE true ON CONFLICT(item) DO UPDATE SET allowed=excluded.allowed,at=unixepoch()")
            .bind(items)
            .bind(ok),
        None => sqlx::query("DELETE FROM archive_items_judged WHERE item IN (SELECT value FROM json_each(?1))").bind(items),
    };
    asked.execute(db).await.map_err(|_| DB)?;
    Ok(StatusCode::NO_CONTENT)
}
/// Everything of one host by the film's name. What nobody could name comes last.
pub(crate) async fn nights(
    State(db): State<SqlitePool>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    guard()?;
    let said = said(&db).await?;
    let (name, nights) = hosts(&said)
        .into_iter()
        .find(|h| slug(h.0) == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(
        json!({"id":id,"name":name,"total":nights.len(),"items":nights.iter().map(|n| shown(n)).collect::<Vec<_>>()}),
    ))
}
/// The nights one film was on, for its own page.
pub(crate) fn of(film: &str, year: i64) -> Vec<Value> {
    let wanted = words_all(film);
    let mut found: Vec<_> = all()
        .iter()
        .filter(|n| {
            n.ask.is_none()
                && n.tmdb.is_some()
                && n.year.is_some_and(|y| (y - year).abs() <= 1)
                && words_all(&n.title) == wanted
        })
        .collect();
    found.sort_by_key(|n| std::cmp::Reverse(n.seen));
    found
        .iter()
        .map(|n| {
            let mut card = shown(n);
            card["what"] = json!(n.host);
            card
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_night_can_be_opened() {
        let mut had = std::collections::HashSet::new();
        for n in all() {
            assert!(valid(&n.item) && had.insert(&n.item), "{}", n.item);
            assert!(!n.title.is_empty() && n.tmdb.is_some() == n.year.is_some());
        }
        // Nothing is gone. What is doubtful waits for a decision.
        assert!(
            all()
                .iter()
                .any(|n| n.ask.is_some() && !n.allowed(&Said::new()))
        );
        let hosts = hosts(&Said::new());
        assert!(hosts.len() > 8 && hosts[0].0 == "Svengoolie" && hosts[0].1.len() > 300);
        assert!(!of("The Black Cat", 1934).is_empty());
        assert!(of("The Black Cat", 1990).is_empty());
    }
}
