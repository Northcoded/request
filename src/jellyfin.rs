//! Shared authentication for requests to the configured Jellyfin server only.
use reqwest::{StatusCode, header::HeaderValue};

const OFF: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

pub(crate) fn authorization() -> Result<HeaderValue, StatusCode> {
    let key = std::env::var("REQUEST_JELLYFIN_API_KEY").map_err(|_| OFF)?;
    media_browser(&key)
}

fn media_browser(key: &str) -> Result<HeaderValue, StatusCode> {
    let key = key.trim();
    if key.is_empty() || key.contains(['"', '\\', ',']) || key.chars().any(char::is_control) {
        return Err(OFF);
    }
    let mut value =
        HeaderValue::from_str(&format!("MediaBrowser Token=\"{key}\"")).map_err(|_| OFF)?;
    value.set_sensitive(true);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_token_is_sensitive() {
        let value = media_browser(" fixture-token\n").unwrap();
        assert_eq!(value, "MediaBrowser Token=\"fixture-token\"");
        assert!(value.is_sensitive());
        for bad in ["", " ", "a\"b", "a\\b", "a,b", "a\r\nb"] {
            assert!(media_browser(bad).is_err());
        }
    }
}
