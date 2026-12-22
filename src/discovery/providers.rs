use super::*;
use reqwest::{Client, RequestBuilder, Url};

fn base(name: &str, default: &str) -> Result<Url> {
    let value = env(&format!("{name}_URL"));
    let u = Url::parse(if value.is_empty() { default } else { &value })
        .map_err(|_| "Invalid endpoint")?;
    if !matches!(u.scheme(), "http" | "https")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Invalid endpoint");
    }
    Ok(u)
}
pub(super) fn endpoint(name: &str, default: &str, path: &str) -> Result<String> {
    Ok(format!(
        "{}{path}",
        base(name, default)?.as_str().trim_end_matches('/')
    ))
}
async fn bytes(req: RequestBuilder) -> Result<Vec<u8>> {
    let mut r = req.send().await.map_err(|_| "Connection unavailable")?;
    if !r.status().is_success() {
        return Err("Service rejected request");
    }
    let mut data = vec![];
    while let Some(chunk) = r.chunk().await.map_err(|_| "Response interrupted")? {
        if data.len() + chunk.len() > 6_000_000 {
            return Err("Response too large");
        }
        data.extend_from_slice(&chunk)
    }
    Ok(data)
}
pub(super) async fn read(req: RequestBuilder) -> Result<Value> {
    serde_json::from_slice(&bytes(req).await?).map_err(|_| "Unexpected response")
}
fn label(v: &Value) -> String {
    if let Some(t) = v.as_str() {
        return t.trim().chars().take(400).collect();
    }
    if v.is_number() {
        return v.to_string();
    }
    if let Some(a) = v.as_array() {
        return a
            .iter()
            .take(8)
            .map(|v| label(v.get("name").unwrap_or(v)))
            .collect::<Vec<_>>()
            .join(", ");
    }
    String::new()
}
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn catalog(provider: &str, v: &Value) -> Option<Hit> {
    let mut h = Hit::new(provider, &label(&v["title"]));
    match provider {
        "Audible CA" | "Audnexus" => {
            let asin = label(&v["asin"]);
            if asin.len() != 10 || !asin.bytes().all(|c| c.is_ascii_alphanumeric()) {
                return None;
            }
            h.key = format!("asin:{}", asin.to_ascii_uppercase());
            h.author = label(&v["authors"]);
            h.reader = label(&v["narrators"]);
            h.series = label(&v["series"][0]["title"]);
            if h.series.is_empty() {
                h.series = label(&v["seriesPrimary"]["name"])
            }
            h.position = label(&v["series"][0]["sequence"]);
            if h.position.is_empty() {
                h.position = label(&v["seriesPrimary"]["position"])
            }
            h.minutes = number(&v["runtime_length_min"]).or_else(|| number(&v["runtimeLengthMin"]));
            h.details = label(&v["content_delivery_type"]);
            h.language = label(&v["language"]);
            h.date = label(&v["release_date"]);
            if h.date.is_empty() {
                h.date = label(&v["releaseDate"])
            }
        }
        "Google Books" => {
            let b = &v["volumeInfo"];
            h.title = label(&b["title"]);
            h.author = label(&b["authors"]);
            h.language = label(&b["language"]);
            h.date = label(&b["publishedDate"]);
            h.details = label(&b["description"]);
            h.key = format!("google:{}", label(&v["id"]));
        }
        "Hardcover" => {
            h.key = format!("hardcover:{}", label(&v["id"]));
            h.author = label(&v["author_names"]);
            h.series = label(&v["series_names"]);
            h.date = label(&v["release_date"]);
            h.details = label(&v["description"]);
        }
        _ => return None,
    }
    (!h.title.is_empty() && crate::acquisition::identity(&h.key).is_some()).then_some(h)
}
fn xml(provider: &str, body: &[u8]) -> Result<Vec<Hit>> {
    let doc = roxmltree::Document::parse(std::str::from_utf8(body).map_err(|_| "Invalid feed")?)
        .map_err(|_| "Invalid feed")?;
    if !doc.root_element().has_tag_name("rss") {
        return Err("Indexer returned no RSS feed");
    }
    let mut hits = vec![];
    for item in doc
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .take(60)
    {
        let child = |name: &str| {
            item.children()
                .find(|n| n.has_tag_name(name))
                .and_then(|n| n.text())
                .unwrap_or("")
        };
        let attr = |name: &str| {
            item.children()
                .find(|n| n.tag_name().name() == "attr" && n.attribute("name") == Some(name))
                .and_then(|n| n.attribute("value"))
                .unwrap_or("")
        };
        let mut h = Hit::new(provider, child("title"));
        h.bytes = child("size").parse().or_else(|_| attr("size").parse()).ok();
        h.seeds = attr("seeders").parse().ok();
        h.hash = attr("infohash").to_owned();
        if !h.title.is_empty() {
            hits.push(h)
        }
    }
    Ok(hits)
}
pub(crate) fn configured() -> Vec<&'static str> {
    let mut names = vec![];
    for (name, setting) in [
        ("Prowlarr", "PROWLARR"),
        ("Torznab", "TORZNAB"),
        ("Newznab", "NEWZNAB"),
        ("Soulseek", "SLSKD"),
    ] {
        if !env(&format!("{setting}_URL")).is_empty()
            && !env(&format!("{setting}_API_KEY")).is_empty()
        {
            names.push(name)
        }
    }
    if env("ENABLE_AUDIBLE") == "true" {
        names.extend(["Audible CA", "Audnexus"])
    }
    if !env("GOOGLE_API_KEY").is_empty() {
        names.push("Google Books")
    }
    if !env("HARDCOVER_TOKEN").is_empty() {
        names.push("Hardcover")
    }
    names
}
/// Audiobooks through Prowlarr, with a line for each indexer that could not help.
pub(super) async fn prowlarr(q: &str) -> Result<(Vec<Hit>, Vec<String>)> {
    use crate::prowlarr::{Prowlarr, Search};
    let found = Prowlarr::new()
        .map_err(|e| e.message())?
        // Stay inside the time the other sources get, so one slow indexer cannot hold them up.
        .search(Search::Audiobook(q.into()), None, Duration::from_secs(11))
        .await
        .map_err(|e| e.message())?;
    let notes = found.notes();
    let mut rows = found.releases;
    rows.sort_by_key(|r| std::cmp::Reverse(r.seeders));
    let hits = rows
        .into_iter()
        .take(60)
        .map(|r| {
            let mut h = Hit::new("Prowlarr", &r.title);
            h.details = format!(
                "{} · {}",
                r.indexer,
                if r.torrent { "torrent" } else { "usenet" }
            );
            h.bytes = (r.size > 0).then_some(r.size);
            h.seeds = r.torrent.then_some(r.seeders);
            h.hash = r.hash.unwrap_or_default();
            h
        })
        .collect();
    Ok((hits, notes))
}
pub(super) async fn fetch(c: &Client, name: &str, q: &str) -> Result<Vec<Hit>> {
    let invalid = "Unexpected response";
    let mut hits = vec![];
    match name {
        "Torznab" | "Newznab" => {
            let key = name.to_uppercase();
            return xml(
                name,
                &bytes(c.get(base(&key, "")?).query(&[
                    ("t", "search"),
                    ("cat", "3030"),
                    ("q", q),
                    ("apikey", &env(&format!("{key}_API_KEY"))),
                    ("limit", "60"),
                ]))
                .await?,
            );
        }
        "Soulseek" => {
            let data = soul_search(c, q).await?;
            for peer in data.as_array().ok_or(invalid)? {
                for file in peer["files"].as_array().into_iter().flatten() {
                    let remote = label(&file["filename"]);
                    let title = remote.rsplit(['/', '\\']).next().unwrap_or("");
                    if !matches!(
                        title.to_lowercase().rsplit('.').next(),
                        Some("m4b" | "mp3" | "m4a" | "flac" | "ogg" | "opus")
                    ) {
                        continue;
                    }
                    let mut h = Hit::new(name, title);
                    h.remote = remote;
                    h.peer = label(&peer["username"]);
                    h.bytes = number(&file["size"]);
                    hits.push(h);
                    if hits.len() >= 60 {
                        return Ok(hits);
                    }
                }
            }
        }
        "Audible CA" => {
            let data = read(
                c.get(endpoint(
                    "AUDIBLE",
                    "https://api.audible.ca",
                    "/1.0/catalog/products",
                )?)
                .query(&[
                    ("keywords", q),
                    ("num_results", "20"),
                    (
                        "response_groups",
                        "contributors,product_desc,series,product_attrs",
                    ),
                ]),
            )
            .await?;
            hits.extend(
                data["products"]
                    .as_array()
                    .ok_or(invalid)?
                    .iter()
                    .filter_map(|v| catalog(name, v)),
            )
        }
        "Audnexus" => {
            if q.len() != 10 || !q.bytes().all(|c| c.is_ascii_alphanumeric()) {
                return Ok(hits);
            }
            let v = read(
                c.get(endpoint(
                    "AUDNEXUS",
                    "https://api.audnex.us",
                    &format!("/books/{q}"),
                )?)
                .query(&[("region", "ca")]),
            )
            .await?;
            hits.extend(catalog(name, &v))
        }
        "Google Books" => {
            let data = read(
                c.get(endpoint(
                    "GOOGLE",
                    "https://www.googleapis.com",
                    "/books/v1/volumes",
                )?)
                .query(&[
                    ("q", q),
                    ("key", &env("GOOGLE_API_KEY")),
                    ("maxResults", "20"),
                ]),
            )
            .await?;
            if data["totalItems"] != 0 {
                hits.extend(
                    data["items"]
                        .as_array()
                        .ok_or(invalid)?
                        .iter()
                        .filter_map(|v| catalog(name, v)),
                )
            }
        }
        "Hardcover" => {
            let token = env("HARDCOVER_TOKEN");
            let data=read(c.post(endpoint("HARDCOVER","https://api.hardcover.app","/v1/graphql")?).bearer_auth(token.trim_start_matches("Bearer ")).json(&json!({"query":"query Search($q: String!) { search(query: $q, query_type: \"books\", per_page: 20) { results } }","variables":{"q":q}}))).await?;
            let result = &data["data"]["search"]["results"];
            let parsed = if let Some(raw) = result.as_str() {
                serde_json::from_str(raw).map_err(|_| invalid)?
            } else {
                result.clone()
            };
            hits.extend(
                parsed["hits"]
                    .as_array()
                    .ok_or(invalid)?
                    .iter()
                    .filter_map(|v| catalog(name, &v["document"])),
            )
        }
        _ => return Err("Unknown provider"),
    }
    Ok(hits)
}

pub(crate) async fn soul_search(c: &Client, q: &str) -> Result<Value> {
    let invalid = "Unexpected response";
    let url = endpoint("SLSKD", "", "/api/v0/searches")?;
    let key = env("SLSKD_API_KEY");
    let search = read(
        c.post(&url)
            .header("X-API-Key", &key)
            .json(&json!({"searchText":q,"searchTimeout":6000})),
    )
    .await?;
    let id = search["id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .ok_or(invalid)?;
    for _ in 0..6 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if read(c.get(format!("{url}/{id}")).header("X-API-Key", &key)).await?["isComplete"] == true
        {
            break;
        }
    }
    let data = read(
        c.get(format!("{url}/{id}/responses"))
            .header("X-API-Key", &key),
    )
    .await?;
    Ok(data)
}
