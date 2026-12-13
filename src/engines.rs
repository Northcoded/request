use axum::Json;
use serde::Serialize;
#[derive(Serialize)]
pub struct Engine {
    name: &'static str,
    configured: bool,
    reachable: bool,
    message: &'static str,
}
pub async fn status() -> Json<Vec<Engine>> {
    let mut tasks = tokio::task::JoinSet::new();
    for (name, setting, key, path) in [
        (
            "Radarr",
            "REQUEST_RADARR_URL",
            "REQUEST_RADARR_API_KEY",
            "/api/v3/system/status",
        ),
        (
            "Sonarr",
            "REQUEST_SONARR_URL",
            "REQUEST_SONARR_API_KEY",
            "/api/v3/system/status",
        ),
        (
            "Prowlarr",
            "REQUEST_PROWLARR_URL",
            "REQUEST_PROWLARR_API_KEY",
            "/api/v1/system/status",
        ),
        (
            "slskd",
            "REQUEST_SLSKD_URL",
            "REQUEST_SLSKD_API_KEY",
            "/api/v0/server",
        ),
    ] {
        tasks.spawn(async move {
            let mut result = Engine {
                name,
                configured: false,
                reachable: false,
                message: "URL and API key required",
            };
            let (Ok(base), Ok(secret)) = (std::env::var(setting), std::env::var(key)) else {
                return result;
            };
            if base.trim().is_empty() || secret.trim().is_empty() {
                return result;
            }
            result.configured = true;
            let Ok(url) = reqwest::Url::parse(&format!("{}{}", base.trim_end_matches('/'), path))
            else {
                result.message = "Invalid URL";
                return result;
            };
            if !matches!(url.scheme(), "http" | "https")
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                result.message = "Invalid URL";
                return result;
            }
            let Ok(client) = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
            else {
                result.message = "Client initialization failed";
                return result;
            };
            match client.get(url).header("X-Api-Key", secret).send().await {
                Ok(r) if name == "slskd" && r.status().is_success() => {
                    let data = r.json::<serde_json::Value>().await.unwrap_or_default();
                    match data["isLoggedIn"].as_bool() {
                        Some(true) => {
                            result.reachable = true;
                            result.message = "Connected to Soulseek"
                        }
                        Some(false) => result.message = "slskd reachable · Soulseek disconnected",
                        None => result.message = "API responded · Soulseek status unknown",
                    }
                }
                Ok(r) if r.status().is_success() => {
                    result.reachable = true;
                    result.message = "API connection verified"
                }
                Ok(_) => result.message = "API rejected status request",
                Err(_) => result.message = "Connection failed",
            }
            result
        });
    }
    let mut results = Vec::new();
    while let Some(r) = tasks.join_next().await {
        if let Ok(engine) = r {
            results.push(engine)
        }
    }
    results.sort_by_key(|r| r.name);
    Json(results)
}
