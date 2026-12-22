use axum::Json;
use serde::Serialize;
#[derive(Serialize)]
pub struct Integration {
    name: &'static str,
    setting: &'static str,
    configured: bool,
}
pub async fn status() -> Json<Vec<Integration>> {
    Json(
        [
            ("Audiobookshelf", "REQUEST_ABS_URL"),
            ("Radarr", "REQUEST_RADARR_URL"),
            ("Sonarr", "REQUEST_SONARR_URL"),
            ("Prowlarr", "REQUEST_PROWLARR_URL"),
            ("qBittorrent", "REQUEST_QBIT_URL"),
            ("Soulseek", "REQUEST_SLSKD_URL"),
            ("SABnzbd", "REQUEST_SABNZBD_URL"),
            ("NZBGet", "REQUEST_NZBGET_URL"),
            ("Cratedigger", "REQUEST_CRATEDIGGER_URL"),
            ("OMDb scores", "REQUEST_OMDB_API_KEY"),
            ("Ollama", "REQUEST_OLLAMA_URL"),
            ("Pocket ID", "REQUEST_OIDC_ISSUER"),
        ]
        .into_iter()
        .map(|(name, setting)| Integration {
            name,
            setting,
            configured: std::env::var(setting).is_ok_and(|v| !v.trim().is_empty()),
        })
        .collect(),
    )
}

#[derive(Serialize)]
pub struct ConnectionTest {
    reachable: bool,
    message: &'static str,
}

pub async fn test_connection(
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<ConnectionTest>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    if id == "REQUEST_QBIT_URL" {
        if !crate::acquisition::enabled() {
            return Err(StatusCode::FORBIDDEN);
        }
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(12),
            crate::pipeline::test_qbit(),
        )
        .await;
        return Ok(Json(match result {
            Ok(Ok(())) => ConnectionTest {
                reachable: true,
                message: "Signed in to qBittorrent. Web UI access verified.",
            },
            Ok(Err(message)) => ConnectionTest {
                reachable: false,
                message,
            },
            Err(_) => ConnectionTest {
                reachable: false,
                message: "qBittorrent timed out. Check QBIT_URL and the container network.",
            },
        }));
    }
    if id == "REQUEST_OMDB_API_KEY" {
        let (reachable, message) = crate::titles::test_scores().await;
        return Ok(Json(ConnectionTest { reachable, message }));
    }
    let (setting, suffix) = match id.as_str() {
        "REQUEST_ABS_URL" => ("REQUEST_ABS_URL", "/healthcheck"),
        "REQUEST_OLLAMA_URL" => ("REQUEST_OLLAMA_URL", "/api/tags"),
        "REQUEST_OIDC_ISSUER" => ("REQUEST_OIDC_ISSUER", "/.well-known/openid-configuration"),
        _ => return Err(StatusCode::NOT_IMPLEMENTED),
    };
    let base = std::env::var(setting).map_err(|_| StatusCode::BAD_REQUEST)?;
    let url = reqwest::Url::parse(&format!("{}{}", base.trim_end_matches('/'), suffix))
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let result = match client.get(url).send().await {
        Ok(response) if response.status().is_success() => ConnectionTest {
            reachable: true,
            message: "Endpoint returned success; credentials not verified",
        },
        Ok(_) => ConnectionTest {
            reachable: true,
            message: "Server responded, but endpoint did not return success",
        },
        Err(_) => ConnectionTest {
            reachable: false,
            message: "Connection failed or timed out",
        },
    };
    Ok(Json(result))
}
