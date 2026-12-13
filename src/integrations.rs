use axum::Json;
use serde::Serialize;
#[derive(Serialize)]
pub struct Integration { name: &'static str, setting: &'static str, configured: bool }
pub async fn status() -> Json<Vec<Integration>> {
    Json([("Audiobookshelf","REQUEST_ABS_URL"),("Prowlarr","REQUEST_PROWLARR_URL"),("qBittorrent","REQUEST_QBITTORRENT_URL"),("Soulseek","REQUEST_SLSKD_URL"),("SABnzbd","REQUEST_SABNZBD_URL"),("NZBGet","REQUEST_NZBGET_URL"),("Cratedigger","REQUEST_CRATEDIGGER_URL"),("Ollama","REQUEST_OLLAMA_URL"),("Pocket ID","REQUEST_OIDC_ISSUER")].into_iter().map(|(name,setting)| Integration {name,setting,configured:std::env::var(setting).is_ok_and(|v| !v.trim().is_empty())}).collect())
}
