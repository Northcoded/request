use axum::Json;
use serde::Serialize;
#[derive(Serialize)]
pub struct Engine {
    name: &'static str,
    configured: bool,
    reachable: bool,
    message: String,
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
                message: "URL and API key required".into(),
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
                result.message = "Invalid URL".into();
                return result;
            };
            if !matches!(url.scheme(), "http" | "https")
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                result.message = "Invalid URL".into();
                return result;
            }
            let Ok(client) = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
            else {
                result.message = "Client initialization failed".into();
                return result;
            };
            match client.get(url).header("X-Api-Key", secret).send().await {
                Ok(r) if name == "slskd" && r.status().is_success() => {
                    let Ok(data) = r.json::<serde_json::Value>().await else {
                        result.message =
                            "Expected slskd JSON. Check the base URL and proxy login page.".into();
                        return result;
                    };
                    match data["isLoggedIn"].as_bool() {
                        Some(true) => {
                            result.reachable = true;
                            result.message = "Connected to Soulseek".into()
                        }
                        Some(false) => {
                            result.message = "slskd reachable · Soulseek disconnected".into()
                        }
                        None => result.message = "API responded · Soulseek status unknown".into(),
                    }
                }
                Ok(r) if r.status().is_success() => {
                    result.reachable = true;
                    result.message = "API connection verified".into()
                }
                Ok(r) if name == "slskd" => {
                    let code = r.status().as_u16();
                    let hint = match code {
                        301..=399 => "Redirected. Check SLSKD_URL and any proxy login page.",
                        401 => "Authentication rejected. Check SLSKD_API_KEY in Arcane.",
                        403 => {
                            "Access denied. Check the API key permissions and proxy access rules."
                        }
                        404 | 405 => {
                            "Status endpoint missing. Use the slskd base URL without /api/v0."
                        }
                        429 => "Too many requests. Wait a few minutes and try again.",
                        500..=599 => "Service unavailable. Check slskd and reverse proxy logs.",
                        _ => "Status check rejected. Check the slskd logs.",
                    };
                    result.message = format!("HTTP {code} · {hint}");
                }
                Ok(_) => result.message = "API rejected status request".into(),
                Err(e) if name == "slskd" => {
                    result.message = if e.is_timeout() {
                        "slskd timed out. Check the container network."
                    } else if e.is_builder() {
                        "Invalid slskd request. Check the URL and API key formatting."
                    } else {
                        "Cannot reach slskd. Check the hostname, port and TLS."
                    }
                    .into()
                }
                Err(_) => result.message = "Connection failed".into(),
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
