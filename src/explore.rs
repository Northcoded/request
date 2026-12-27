//! Bounded discovery requests. One page per format, only after a filter is applied.
use crate::{
    cinema::{listed, tmdb_titles},
    known::{self, Answer, DAY, Newest, Span, tell},
    titles::{list, with_kind},
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filters {
    genres: String,
    year: u16,
    decade: bool,
    minutes: u16,
    gems: bool,
    keyword: u64,
}

fn path(kind: &str, f: &Filters) -> Result<String, StatusCode> {
    let bad = StatusCode::BAD_REQUEST;
    if !matches!(kind, "movie" | "tv")
        || f.year != 0 && !(1880..=2100).contains(&f.year)
        || f.minutes > 1440
        || f.keyword > 999999999
    {
        return Err(bad);
    }
    let mut ids = Vec::new();
    if !f.genres.is_empty() {
        for v in f.genres.split(',') {
            let id = v.parse::<u32>().map_err(|_| bad)?;
            if ids.len() >= 4
                || !matches!(
                    id,
                    28 | 12
                        | 16
                        | 35
                        | 80
                        | 99
                        | 18
                        | 10751
                        | 14
                        | 36
                        | 27
                        | 10402
                        | 9648
                        | 10749
                        | 878
                        | 53
                        | 10752
                        | 37
                        | 10759
                        | 10762
                        | 10764
                        | 10765
                        | 10768
                )
            {
                return Err(bad);
            }
            ids.push(id);
        }
    }
    ids.sort_unstable();
    ids.dedup();
    let mut path = format!("discover/{kind}?sort_by=popularity.desc&vote_count.gte=20");
    if !ids.is_empty() {
        path += &format!(
            "&with_genres={}",
            ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
        );
    }
    if f.year != 0 {
        let field = if kind == "movie" {
            "primary_release_date"
        } else {
            "first_air_date"
        };
        let end = f.year + if f.decade { 9 } else { 0 };
        path += &format!("&{field}.gte={}-01-01&{field}.lte={end}-12-31", f.year);
    }
    if f.minutes > 0 {
        path += &format!("&with_runtime.gte=1&with_runtime.lte={}", f.minutes)
    }
    if f.gems {
        path += "&vote_count.lte=1000&vote_average.gte=7"
    }
    if f.keyword > 0 {
        path += &format!("&with_keywords={}", f.keyword)
    }
    Ok(path)
}
pub async fn browse(
    Path(kind): Path<String>,
    Query(f): Query<Filters>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let path = path(&kind, &f)?;
    tell(&format!("explore/{path}"), newest, move || async move {
        let data = listed(&path, &[]).await?;
        let Json(items) = tmdb_titles(&with_kind(&data, &kind))?;
        Ok((items, Span::of(DAY)))
    })
    .await
}

fn contributions(data: &Value, job: &str) -> Result<Value, StatusCode> {
    let mut work = list(&data["crew"])
        .filter(|c| c["job"] == job && c["adult"] != true)
        .cloned()
        .collect::<Vec<_>>();
    work.sort_by_key(|c| std::cmp::Reverse(c["vote_count"].as_u64().unwrap_or(0)));
    let Json(cards) = tmdb_titles(&json!({"results":work}))?;
    Ok(cards)
}
pub async fn credits(
    Path((role, id)): Path<(String, u64)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    let job = match role.as_str() {
        "music" => "Original Music Composer",
        "director" => "Director",
        "novel" => "Novel",
        "camera" => "Director of Photography",
        "writer" => "Screenplay",
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    tell(
        &format!("explore/{role}/{id}"),
        newest,
        move || async move {
            let data = listed(&format!("person/{id}/combined_credits"), &[]).await?;
            Ok((contributions(&data, job)?, Span::of(7 * DAY)))
        },
    )
    .await
}

/// A failed or slow probe is inconclusive. Only the existing recovery worker may mark a copy lost.
pub async fn check(Path(id): Path<String>) -> Result<Json<Value>, StatusCode> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = format!("playable/{id}");
    if let Some(v) = known::recall(&key) {
        return Ok(Json(v));
    }
    let ok = tokio::time::timeout(Duration::from_secs(5), crate::stream::probe(&id))
        .await
        .unwrap_or(false);
    let value = json!({"verified":ok});
    if ok {
        known::keep(key, &value, Duration::from_secs(90));
    }
    Ok(Json(value))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combination() {
        let mut f = Filters {
            genres: "35,27".into(),
            year: 1980,
            decade: true,
            minutes: 99,
            gems: true,
            ..Default::default()
        };
        let p = path("movie", &f).unwrap();
        for filter in [
            "with_genres=27,35",
            "1980-01-01",
            "1989-12-31",
            "with_runtime.lte=99",
            "vote_average.gte=7",
        ] {
            assert!(p.contains(filter))
        }
        f.genres = "35&include_adult=true".into();
        assert!(path("movie", &f).is_err());
        assert!(path("person", &Filters::default()).is_err());
    }
    #[test]
    fn only_matching_credits() {
        let data = json!({"crew":[{"id":1,"title":"Score","media_type":"movie","job":"Original Music Composer"},{"id":2,"title":"Unrelated","media_type":"movie","job":"Director"}]});
        let items = contributions(&data, "Original Music Composer").unwrap();
        assert_eq!(items.as_array().unwrap().len(), 1);
        assert_eq!(items[0]["title"], "Score");
    }
}
