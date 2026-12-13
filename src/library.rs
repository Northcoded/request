use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct LibraryStatus {
    configured: bool,
    authenticated: bool,
    library_count: Option<usize>,
    message: &'static str,
}

pub async fn status() -> Json<LibraryStatus> {
    let (Ok(base), Ok(token)) = (std::env::var("REQUEST_ABS_URL"), std::env::var("REQUEST_ABS_TOKEN")) else {
        return result(false, false, None, "Audiobookshelf URL and token required");
    };
    if token.trim().is_empty() { return result(false, false, None, "Audiobookshelf token required"); }
    let Ok(url) = reqwest::Url::parse(&format!("{}/api/libraries", base.trim_end_matches('/'))) else {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    };
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return result(true, false, None, "Invalid Audiobookshelf URL");
    }
    let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build() else {
        return result(true, false, None, "Unable to initialize client");
    };
    let Ok(response) = client.get(url).bearer_auth(token).send().await else {
        return result(true, false, None, "Audiobookshelf unreachable");
    };
    if !response.status().is_success() { return result(true, false, None, "Audiobookshelf rejected library request"); }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return result(true, false, None, "Unexpected Audiobookshelf response");
    };
    match body.get("libraries").and_then(|v| v.as_array()) {
        Some(libraries) => result(true, true, Some(libraries.len()), "Library access verified"),
        None => result(true, false, None, "Unexpected Audiobookshelf response"),
    }
}

fn result(configured: bool, authenticated: bool, library_count: Option<usize>, message: &'static str) -> Json<LibraryStatus> {
    Json(LibraryStatus { configured, authenticated, library_count, message })
}
