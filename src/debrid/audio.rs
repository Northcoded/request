//! TorBox as the download client for audiobooks. Copies chosen files over HTTPS only.
use super::*;
use std::net::SocketAddr;

pub(crate) const OWNED: &str = "User confirmed download rights";

/// What TorBox reports about one item.
pub(crate) struct Remote {
    pub(crate) ready: bool,
    pub(crate) failed: bool,
    pub(crate) phase: &'static str,
    pub(crate) size: i64,
    pub(crate) done: i64,
    pub(crate) speed: Option<i64>,
    pub(crate) seeds: Option<i64>,
    pub(crate) files: Value,
}
/// What TorBox is doing with it, in one word.
pub(super) fn phase(item: &Value) -> &'static str {
    let state = item["download_state"].as_str().unwrap_or("").to_lowercase();
    if state.contains("queued") {
        "queued"
    } else if state.contains("meta") || item["size"].as_i64().unwrap_or(0) <= 0 {
        "metadata"
    } else if state.contains("stalled") {
        "stalled"
    } else if state.contains("checking") {
        "checking"
    } else {
        "cloud"
    }
}
fn remote(item: &Value) -> Remote {
    let size = item["size"].as_i64().unwrap_or(0).max(0);
    let state = item["download_state"].as_str().unwrap_or("").to_lowercase();
    let progress = item["progress"].as_f64().unwrap_or(0.).clamp(0., 1.);
    let files = item["files"].clone();
    Remote {
        ready: item["download_present"] == true && files.as_array().is_some_and(|f| !f.is_empty()),
        failed: state.starts_with("failed") || state.starts_with("error"),
        phase: phase(item),
        size,
        done: (size as f64 * progress) as i64,
        speed: item["download_speed"].as_i64().filter(|n| *n >= 0),
        seeds: item["seeds"].as_i64().filter(|n| *n >= 0),
        files,
    }
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_multicast()
                || a.is_broadcast()
                || a.is_documentation()
                || x == 0
                || x >= 240
                || (x == 100 && (64..128).contains(&y))
                || (x == 192 && y == 0 && z == 0)
                || (x == 198 && (y == 18 || y == 19)))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return public(v4.into());
            }
            let s = a.segments();
            // Global unicast only, without documentation, Teredo and 6to4 ranges.
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && (s[1] == 0xdb8 || s[1] < 0x200))
                && s[0] != 0x2002
        }
    }
}
/// Fixtures may serve files from loopback, under the same rule as the API address override.
pub(super) fn fixture(url: &Url) -> bool {
    api_url().is_ok_and(|api| api.scheme() == "http")
        && url.scheme() == "http"
        && url
            .host_str()
            .and_then(|h| h.parse::<IpAddr>().ok())
            .is_some_and(|ip| ip.is_loopback())
}

/// How far an address may lead.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Reach {
    /// TorBox and indexers keep files on servers all over.
    Anywhere,
    /// The Internet Archive and its own storage servers.
    Archive,
    /// Film blogs, which like to know who is calling.
    Blogs,
}
impl Reach {
    /// Fixtures may serve files from loopback, under the same rule as the addresses they stand in for.
    fn fixture(self, url: &Url) -> bool {
        match self {
            Self::Anywhere => fixture(url),
            Self::Archive => crate::pipeline::librivox::fixture(url),
            Self::Blogs => crate::blogs::fixture(url),
        }
    }
    fn allows(self, host: &str) -> bool {
        self != Self::Archive || host == "archive.org" || host.ends_with(".archive.org")
    }
}

/// Opens an address someone else gave us. Resolves it once, refuses private networks and connects
/// only to the addresses that were checked. Every redirect is checked the same way.
pub(crate) async fn open(
    mut url: Url,
    range: Option<String>,
    reach: Reach,
) -> Result<reqwest::Response, StatusCode> {
    for _ in 0..4 {
        let mut client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20));
        if reach != Reach::Anywhere {
            // A public library likes to know who is calling.
            client = client.user_agent("Request/0.1 (https://github.com/Northcoded/request)");
        }
        if !reach.fixture(&url) {
            let host = url.host_str().ok_or(UPSTREAM)?.to_owned();
            if url.scheme() != "https"
                || !reach.allows(&host)
                || !url.username().is_empty()
                || url.password().is_some()
                || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
            {
                return Err(UPSTREAM);
            }
            let port = url.port_or_known_default().ok_or(UPSTREAM)?;
            let found: Vec<SocketAddr> = tokio::time::timeout(
                Duration::from_secs(10),
                tokio::net::lookup_host((host.as_str(), port)),
            )
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
            .collect();
            if found.is_empty() || !found.iter().all(|a| public(a.ip())) {
                return Err(UPSTREAM);
            }
            client = client.resolve_to_addrs(&host, &found);
        }
        let mut request = client
            .build()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .get(url.clone());
        if let Some(range) = &range {
            request = request.header("Range", range);
        }
        let response = request
            .send()
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        let next = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or(UPSTREAM)?;
        url = url.join(next).map_err(|_| UPSTREAM)?;
    }
    Err(UPSTREAM)
}

impl TorBox {
    pub(crate) async fn add_audio(&self, hash: &str) -> Result<i64, StatusCode> {
        self.submit(hash, &[], false).await
    }
    /// The item for this hash, whoever added it.
    pub(crate) async fn find(&self, hash: &str) -> Result<Option<i64>, StatusCode> {
        for page in 0..5 {
            let data = self
                .query(
                    "v1/api/torrents/mylist",
                    &[
                        ("limit", "50".into()),
                        ("offset", (page * 50).to_string()),
                        ("bypass_cache", "true".into()),
                    ],
                )
                .await?;
            let rows = data.as_array().map(Vec::as_slice).unwrap_or(&[]);
            if let Some(id) = rows
                .iter()
                .find(|r| {
                    r["hash"]
                        .as_str()
                        .is_some_and(|h| h.eq_ignore_ascii_case(hash))
                })
                .and_then(|r| r["id"].as_i64().filter(|n| *n > 0))
            {
                return Ok(Some(id));
            }
            if rows.len() < 50 {
                break;
            }
        }
        Ok(None)
    }
    pub(crate) async fn watch(&self, kind: Kind, id: i64) -> Result<Remote, StatusCode> {
        Ok(remote(&self.item(kind, id).await?))
    }
    pub(crate) async fn forget(&self, kind: Kind, id: i64) -> Result<(), StatusCode> {
        match self.remove(kind, id).await {
            Err(StatusCode::NOT_FOUND) => Ok(()),
            other => other,
        }
    }
    /// Reads one file from `offset`. The caller checks length and stops at its own limit.
    pub(crate) async fn read_file(
        &self,
        kind: Kind,
        id: i64,
        file: i64,
        offset: u64,
        size: u64,
    ) -> Result<reqwest::Response, StatusCode> {
        let url = Url::parse(&self.file_link(kind, id, file).await?).map_err(|_| UPSTREAM)?;
        part(url, offset, size, Reach::Anywhere).await
    }
}
/// Opens a file at `offset`, and makes sure the answer continues exactly there.
pub(crate) async fn part(
    url: Url,
    offset: u64,
    size: u64,
    reach: Reach,
) -> Result<reqwest::Response, StatusCode> {
    let response = open(url, Some(format!("bytes={offset}-")), reach).await?;
    let status = response.status();
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        return Err(StatusCode::GATEWAY_TIMEOUT);
    }
    let range = response
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let resumed = status == StatusCode::PARTIAL_CONTENT
        && range == format!("bytes {offset}-{}/{size}", size.saturating_sub(1));
    let whole = status == StatusCode::OK
        && offset == 0
        && response.content_length().is_none_or(|n| n == size);
    if resumed || whole {
        Ok(response)
    } else {
        Err(UPSTREAM)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_networks_are_refused() {
        for bad in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "::ffff:10.0.0.1",
            "2002:a00:1::",
            "2001:db8::1",
        ] {
            assert!(!public(bad.parse().unwrap()), "{bad}");
        }
        for good in ["1.1.1.1", "2606:4700:4700::1111"] {
            assert!(public(good.parse().unwrap()), "{good}");
        }
    }
    #[tokio::test]
    async fn only_safe_addresses_are_opened() {
        for bad in [
            "http://example.com/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://localhost/a",
            "https://u:p@example.com/a",
        ] {
            for reach in [Reach::Anywhere, Reach::Archive] {
                let opened = open(Url::parse(bad).unwrap(), None, reach).await;
                assert!(opened.is_err(), "{bad}");
            }
        }
        for (host, ok) in [
            ("archive.org", true),
            ("ia800505.us.archive.org", true),
            ("archive.org.example.com", false),
            ("evilarchive.org", false),
        ] {
            assert_eq!(Reach::Archive.allows(host), ok, "{host}");
            assert!(Reach::Anywhere.allows(host));
        }
    }
    #[test]
    fn reads_progress_without_inventing_it() {
        let r = remote(
            &json!({"size":200,"progress":0.5,"download_state":"downloading","download_present":false}),
        );
        assert!(!r.ready && !r.failed && r.done == 100 && r.phase == "cloud");
        assert!(remote(&json!({"download_state":"failed (no seeds)"})).failed);
        assert!(!remote(&json!({"download_present":true,"files":[]})).ready);
    }
}
