//! Sign-in with Pocket ID. Default to sessions unless explicitly configured for local access.
//! OpenID Connect code flow with PKCE, the same pattern as the other House apps.
use axum::{
    Extension, Json, Router,
    extract::{ConnectInfo, Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, jwk::Jwk};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::{
    net::{SocketAddr, SocketAddrV4},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

const DAYS: i64 = 30;
const SIGN_IN_SECONDS: i64 = 600;
// The home screen icon and app name. Phones fetch these without cookies.
const PUBLIC: [&str; 6] = [
    "/request.webmanifest",
    "/request-192.png",
    "/request-512.png",
    "/request-icon.svg",
    "/request-badge.png",
    // Lets an installed app replace its old worker before anyone signs in. It holds nothing private.
    "/request-worker.js",
];

pub struct Config {
    issuer: String,
    client_id: String,
    secret: String,
    public: reqwest::Url,
    emails: Vec<String>,
    http: reqwest::Client,
    provider: Mutex<Option<(Instant, Provider)>>,
}
enum Mode {
    /// Local development only. See `start`.
    Open,
    Lan {
        host: String,
        /// Also open at this name, through the home's HTTPS proxy.
        name: Option<String>,
        /// Everyone else signs in, when that is set up.
        signin: Result<Box<Config>, String>,
    },
    /// Locked for everyone, with the settings to fix.
    Missing(String),
    Ready(Box<Config>),
}
#[derive(Clone)]
pub struct Auth {
    mode: Arc<Mode>,
    db: SqlitePool,
}
#[derive(Clone, Deserialize)]
struct Provider {
    issuer: String,
    #[serde(deserialize_with = "address")]
    authorization_endpoint: reqwest::Url,
    #[serde(deserialize_with = "address")]
    token_endpoint: reqwest::Url,
    #[serde(deserialize_with = "address")]
    jwks_uri: reqwest::Url,
    #[serde(default)]
    token_endpoint_auth_methods_supported: Vec<String>,
}
fn address<'de, D: serde::Deserializer<'de>>(value: D) -> Result<reqwest::Url, D::Error> {
    let text = String::deserialize(value)?;
    reqwest::Url::parse(&text).map_err(serde::de::Error::custom)
}
#[derive(Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    nonce: String,
    #[serde(default)]
    azp: String,
    aud: serde_json::Value,
}
#[derive(Clone, Serialize, sqlx::FromRow)]
pub struct Person {
    #[serde(skip)]
    id_hash: String,
    email: String,
    name: String,
}

fn env(name: &str) -> String {
    std::env::var(format!("REQUEST_{name}"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}
fn random() -> Result<String, ()> {
    use ring::rand::SecureRandom;
    let mut bytes = [0; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| ())?;
    Ok(B64.encode(bytes))
}
fn digest(value: &str) -> String {
    B64.encode(Sha256::digest(value))
}
/// HTTPS, or plain HTTP on this computer for development and tests.
fn trusted(url: &reqwest::Url) -> bool {
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    url.username().is_empty()
        && url.password().is_none()
        && (url.scheme() == "https" || url.scheme() == "http" && local)
}

impl Config {
    fn load() -> Result<Self, String> {
        let names = [
            "OIDC_ISSUER",
            "OIDC_CLIENT_ID",
            "OIDC_CLIENT_SECRET",
            "PUBLIC_URL",
        ];
        let missing: Vec<_> = names
            .iter()
            .filter(|n| env(n).is_empty())
            .map(|n| format!("REQUEST_{n}"))
            .collect();
        if !missing.is_empty() {
            return Err(format!("Set {}.", missing.join(", ")));
        }
        let address = |name: &str| {
            reqwest::Url::parse(&env(name))
                .ok()
                .filter(|u| trusted(u) && u.query().is_none() && u.fragment().is_none())
                .ok_or_else(|| format!("REQUEST_{name} must be a full https:// address."))
        };
        address("OIDC_ISSUER")?;
        let public = address("PUBLIC_URL")?;
        if public.path() != "/" {
            return Err("REQUEST_PUBLIC_URL must not include a path.".into());
        }
        Ok(Self {
            issuer: env("OIDC_ISSUER").trim_end_matches('/').to_owned(),
            client_id: env("OIDC_CLIENT_ID"),
            secret: env("OIDC_CLIENT_SECRET"),
            public,
            emails: env("OIDC_ALLOWED_EMAILS")
                .split(',')
                .map(|e| e.trim().to_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| "Sign-in client unavailable.")?,
            provider: Mutex::default(),
        })
    }
    fn secure(&self) -> bool {
        self.public.scheme() == "https"
    }
    fn at(&self, path: &str) -> String {
        format!("{}{path}", self.public.origin().ascii_serialization())
    }
    /// Sessions end when the provider or client changes.
    fn client(&self) -> String {
        digest(&format!("{}\0{}", self.issuer, self.client_id))
    }
    fn admits(&self, email: &str) -> bool {
        self.emails.is_empty() || self.emails.contains(&email.trim().to_lowercase())
    }
    fn cookie_name(&self, kind: &str) -> String {
        // Browsers refuse a __Host- cookie set by another subdomain.
        let prefix = if self.secure() { "__Host-" } else { "" };
        format!("{prefix}request_{kind}")
    }
    fn set_cookie(&self, kind: &str, value: &str, age: i64) -> HeaderValue {
        let secure = if self.secure() { "; Secure" } else { "" };
        HeaderValue::from_str(&format!(
            "{}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}",
            self.cookie_name(kind)
        ))
        .unwrap_or(HeaderValue::from_static(""))
    }
    fn cookie(&self, headers: &HeaderMap, kind: &str) -> Option<String> {
        let name = self.cookie_name(kind);
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|part| part.trim().split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_owned())
            .filter(|v| !v.is_empty() && v.len() < 4096)
    }
    async fn fetch<T: serde::de::DeserializeOwned>(&self, url: reqwest::Url) -> Result<T, String> {
        self.http
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.without_url().to_string())?
            .json()
            .await
            .map_err(|_| "unexpected answer".into())
    }
    async fn provider(&self) -> Result<Provider, String> {
        let mut saved = self.provider.lock().await;
        if let Some((at, provider)) = saved.as_ref()
            && at.elapsed() < Duration::from_secs(600)
        {
            return Ok(provider.clone());
        }
        let url = format!("{}/.well-known/openid-configuration", self.issuer);
        let found: Provider = self
            .fetch(reqwest::Url::parse(&url).map_err(|_| "bad issuer")?)
            .await?;
        if found.issuer.trim_end_matches('/') != self.issuer {
            return Err("it uses a different address than REQUEST_OIDC_ISSUER".into());
        }
        for url in [
            &found.authorization_endpoint,
            &found.token_endpoint,
            &found.jwks_uri,
        ] {
            if !trusted(url) {
                return Err("it listed an address without HTTPS".into());
            }
        }
        *saved = Some((Instant::now(), found.clone()));
        Ok(found)
    }
    async fn exchange(&self, code: &str, verifier: &str, nonce: &str) -> Result<Claims, String> {
        #[derive(Deserialize)]
        struct Token {
            id_token: String,
        }
        #[derive(Deserialize)]
        struct Keys {
            keys: Vec<serde_json::Value>,
        }
        let provider = self.provider().await?;
        let callback = self.at("/auth/callback");
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &callback),
            ("code_verifier", verifier),
        ];
        let mut request = self.http.post(provider.token_endpoint);
        if provider
            .token_endpoint_auth_methods_supported
            .iter()
            .any(|m| m == "client_secret_post")
        {
            form.extend([
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.secret.as_str()),
            ]);
        } else {
            request = request.basic_auth(&self.client_id, Some(&self.secret));
        }
        let answer = request
            .form(&form)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if !answer.status().is_success() {
            return Err(format!(
                "it refused the code (HTTP {}). Check the client ID, secret and callback address",
                answer.status().as_u16()
            ));
        }
        let token: Token = answer.json().await.map_err(|_| "it sent no ID token")?;
        let keys: Keys = self.fetch(provider.jwks_uri).await?;
        let keys: Vec<Jwk> = keys
            .keys
            .into_iter()
            .filter_map(|k| serde_json::from_value(k).ok())
            .collect();
        verify(
            &token.id_token,
            &keys,
            &provider.issuer,
            &self.client_id,
            nonce,
        )
        .ok_or_else(|| "its ID token did not check out".into())
    }
}

fn verify(token: &str, keys: &[Jwk], issuer: &str, client: &str, nonce: &str) -> Option<Claims> {
    use Algorithm::*;
    let head = jsonwebtoken::decode_header(token).ok()?;
    // Shared-secret algorithms would let a public key sign tokens.
    if ![
        RS256, RS384, RS512, PS256, PS384, PS512, ES256, ES384, EdDSA,
    ]
    .contains(&head.alg)
    {
        return None;
    }
    let key = match &head.kid {
        Some(kid) => keys
            .iter()
            .find(|k| k.common.key_id.as_ref() == Some(kid))?,
        None if keys.len() == 1 => &keys[0],
        None => return None,
    };
    let mut rules = Validation::new(head.alg);
    rules.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    rules.set_issuer(&[issuer]);
    rules.set_audience(&[client]);
    rules.validate_nbf = true;
    rules.leeway = 60;
    let claims = jsonwebtoken::decode::<Claims>(token, &DecodingKey::from_jwk(key).ok()?, &rules)
        .ok()?
        .claims;
    let shared = claims.aud.as_array().is_some_and(|a| a.len() > 1);
    (!nonce.is_empty()
        && claims.nonce == nonce
        && !claims.sub.is_empty()
        && (!shared || claims.azp == client))
        .then_some(claims)
}

/// Only a path inside Request may follow a sign-in.
fn destination(next: &str) -> &str {
    let safe = next.starts_with('/')
        && !next.starts_with("//")
        && !next.starts_with("/auth/")
        && next.len() < 500
        && next.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
    if safe { next } else { "/" }
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
/// `body` is HTML. Escape anything that came from outside.
fn page(status: StatusCode, title: &str, body: &str) -> Response {
    (status, Html(format!(r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title} · Request</title><link rel="icon" href="/request-icon.svg"><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#f6f1e6;color:#22251d;font:17px/1.5 system-ui,sans-serif}}main{{max-width:30rem;padding:2rem}}h1{{font:600 2.2rem Georgia,serif;margin:0 0 .5rem}}a{{display:inline-block;margin-top:1rem;padding:.7rem 1.2rem;background:#8f3d1f;color:#fff;text-decoration:none}}a:focus-visible{{outline:3px solid #22251d;outline-offset:3px}}</style></head><body><main><h1>{title}</h1><p>{body}</p></main></body></html>"#))).into_response()
}
const AGAIN: &str = r#"</p><a href="/auth/login">Sign in</a><p>"#;

fn lan_mode(host: &str) -> Mode {
    if let Ok(addr) = host.parse::<SocketAddrV4>()
        && addr.ip().is_private()
        && addr.port() != 0
        && addr.to_string() == host
    {
        eprintln!("Sign-in disabled for direct LAN access at {host}. All users share control.");
        // With Pocket ID set up too, every other address works by signing in.
        return Mode::Lan {
            host: host.to_owned(),
            name: open_name(),
            signin: Config::load().map(Box::new),
        };
    }
    Mode::Missing("Set REQUEST_LAN_HOST to a private IPv4 address and port.".into())
}

/// The public name, when it should open without signing in for people at home.
fn open_name() -> Option<String> {
    if env("LAN_PUBLIC_URL_OPEN") != "true" {
        return None;
    }
    let url = reqwest::Url::parse(&env("PUBLIC_URL")).ok()?;
    let name = url.domain()?.to_lowercase();
    (url.scheme() == "https" && url.port().is_none()).then(|| {
        eprintln!("Sign-in disabled at {name} for home-network visitors. All users share control.");
        name
    })
}
/// Came through the home's own HTTPS proxy, which vouches that the visitor is at home too.
fn home_proxy_allowed(name: &str, request: &Request) -> bool {
    let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>() else {
        return false;
    };
    let headers = request.headers();
    let text = |h: &str| headers.get(h).and_then(|v| v.to_str().ok());
    let once = |h: &str| headers.get_all(h).iter().count() == 1;
    // Every address on the way has to be a private one. A visitor from the internet signs in.
    let visitors_home = once("x-forwarded-for")
        && text("x-forwarded-for")
            .is_some_and(|v| v.split(',').all(|a| a.trim().parse().is_ok_and(at_home)));
    at_home(peer.ip())
        && once("host")
        && text("host").is_some_and(|h| h.eq_ignore_ascii_case(name))
        && visitors_home
        && headers.get_all(header::ORIGIN).iter().count() <= 1
        && match text("origin") {
            Some(origin) => origin == format!("https://{name}"),
            None => matches!(*request.method(), Method::GET | Method::HEAD),
        }
}
fn at_home(address: std::net::IpAddr) -> bool {
    match address.to_canonical() {
        std::net::IpAddr::V4(a) => a.is_private() || a.is_loopback(),
        std::net::IpAddr::V6(a) => a.is_unique_local() || a.is_loopback(),
    }
}

fn lan_allowed(host: &str, request: &Request) -> bool {
    let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>() else {
        return false;
    };
    let SocketAddr::V4(peer) = peer else {
        return false;
    };
    let headers = request.headers();
    let origin = format!("http://{host}");
    (peer.ip().is_private() || peer.ip().is_loopback())
        && headers.get(header::HOST).is_some_and(|h| h == host)
        && !headers.keys().any(|h| {
            matches!(h.as_str(), "forwarded" | "x-real-ip" | "via")
                || h.as_str().starts_with("x-forwarded-")
        })
        && headers.get_all(header::ORIGIN).iter().count() <= 1
        && match headers.get(header::ORIGIN) {
            Some(value) => value == origin.as_str(),
            None => matches!(*request.method(), Method::GET | Method::HEAD),
        }
}

impl Auth {
    pub fn start(db: SqlitePool, bind: &str) -> Self {
        let loopback = bind
            .parse::<std::net::SocketAddr>()
            .is_ok_and(|a| a.ip().is_loopback());
        let setting = env("AUTH");
        let mode = if setting == "lan" {
            lan_mode(&env("LAN_HOST"))
        } else if setting == "off" && loopback {
            eprintln!("Sign-in is off. Only this computer can open Request.");
            Mode::Open
        } else {
            match Config::load() {
                Ok(config) => Mode::Ready(Box::new(config)),
                Err(why) => {
                    eprintln!("Request is locked because sign-in is not set up. {why}");
                    Mode::Missing(why)
                }
            }
        };
        Self {
            mode: Arc::new(mode),
            db,
        }
    }
    /// Pocket ID's settings, when sign-in is in use.
    fn config(&self) -> Option<&Config> {
        match &*self.mode {
            Mode::Ready(config)
            | Mode::Lan {
                signin: Ok(config), ..
            } => Some(config),
            _ => None,
        }
    }
    async fn person(&self, config: &Config, headers: &HeaderMap) -> Option<Person> {
        let token = config.cookie(headers, "session")?;
        let person: Person = sqlx::query_as("SELECT id_hash,email,name FROM sessions WHERE id_hash=? AND client=? AND expires_at>unixepoch()")
            .bind(digest(&token)).bind(config.client())
            .fetch_optional(&self.db).await.ok()??;
        config.admits(&person.email).then_some(person)
    }
    /// Long-lived streams check this, so signing out also ends them.
    pub async fn active(&self, person: &Option<Person>) -> bool {
        match person {
            None => matches!(*self.mode, Mode::Open | Mode::Lan { .. }),
            Some(p) => sqlx::query_scalar::<_, i64>(
                "SELECT 1 FROM sessions WHERE id_hash=? AND expires_at>unixepoch()",
            )
            .bind(&p.id_hash)
            .fetch_optional(&self.db)
            .await
            .is_ok_and(|r| r.is_some()),
        }
    }
}

/// Wraps the whole app, static files and unknown paths included.
pub async fn gate(State(auth): State<Auth>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = match admit(&auth, &mut request).await {
        Ok(()) => next.run(request).await,
        Err(refusal) => refusal,
    };
    let headers = response.headers_mut();
    if !headers.contains_key(header::CACHE_CONTROL) {
        // Built files have a hash in their name. Nothing else may be reused
        // without asking, so it stays locked after signing out.
        let rule = if path.starts_with("/_app/immutable/") && headers.contains_key("last-modified")
        {
            "private, max-age=31536000, immutable"
        } else if path.starts_with("/api/")
            || path.starts_with("/auth/")
            || crate::stream::is_capability_path(&path)
        {
            "no-store"
        } else {
            "private, no-cache"
        };
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(rule));
    }
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("content-security-policy", "frame-ancestors 'none'"),
        ("referrer-policy", "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if crate::stream::is_capability_path(&path) {
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    response
}
async fn admit(auth: &Auth, request: &mut Request) -> Result<(), Response> {
    let path = request.uri().path();
    let reading = matches!(*request.method(), Method::GET | Method::HEAD);
    let headers = request.headers();
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    // A random, per-file, revocable playback capability is the sole exception
    // to Pocket ID sessions. The handler verifies its SHA-256 against SQLite.
    if reading && crate::stream::is_capability_path(path) {
        return Ok(());
    }
    if reading && (matches!(path, "/healthz" | "/readyz") || PUBLIC.contains(&path)) {
        return Ok(());
    }
    let config = match &*auth.mode {
        Mode::Lan { host, name, .. }
            if lan_allowed(host, request)
                || name
                    .as_ref()
                    .is_some_and(|n| home_proxy_allowed(n, request)) =>
        {
            request.extensions_mut().insert(None::<Person>);
            return Ok(());
        }
        Mode::Lan {
            signin: Ok(config), ..
        } => config,
        Mode::Lan {
            signin: Err(why), ..
        } => {
            return Err(if path.starts_with("/api/") || !reading {
                StatusCode::FORBIDDEN.into_response()
            } else {
                page(
                    StatusCode::FORBIDDEN,
                    "This address needs sign-in",
                    &format!(
                        "Request is set to open only at its home-network address. To use this one as well, connect Pocket ID. {}",
                        escape(why)
                    ),
                )
            });
        }
        Mode::Open => {
            let local = text("origin")
                .is_none_or(|o| text("host").is_some_and(|h| o.strip_prefix("http://") == Some(h)));
            if !local {
                return Err(StatusCode::FORBIDDEN.into_response());
            }
            request.extensions_mut().insert(None::<Person>);
            return Ok(());
        }
        Mode::Missing(why) => {
            return Err(if path.starts_with("/api/") {
                (StatusCode::UNAUTHORIZED, "Sign-in is not set up").into_response()
            } else {
                page(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Sign-in isn’t set up",
                    &format!(
                        "Request stays locked until Pocket ID is connected. {}",
                        escape(why)
                    ),
                )
            });
        }
        Mode::Ready(config) => config,
    };
    // Other apps on this domain count as the same site, so cookies alone do not
    // prove that a change came from Request.
    if !reading && text("origin") != Some(&config.public.origin().ascii_serialization()) {
        return Err((StatusCode::FORBIDDEN, "Cross-site request refused").into_response());
    }
    if matches!(path, "/auth/login" | "/auth/callback" | "/auth/logout") {
        return Ok(());
    }
    if let Some(person) = auth.person(config, headers).await {
        request.extensions_mut().insert(Some(person));
        return Ok(());
    }
    // A page load that a service worker passes on is no longer marked as one in Firefox,
    // but it still asks for HTML. The app's own requests don't.
    let visiting = request.method() == Method::GET
        && (text("sec-fetch-mode") == Some("navigate")
            || text("accept").is_some_and(|a| a.contains("text/html")));
    if !visiting {
        return Err((StatusCode::UNAUTHORIZED, "Sign in first").into_response());
    }
    let wanted = request.uri().path_and_query().map_or("/", |p| p.as_str());
    // Always the public address, because the cookie and callback belong to it.
    let mut login = config.public.clone();
    login.set_path("/auth/login");
    login
        .query_pairs_mut()
        .append_pair("next", destination(wanted));
    Err(Redirect::to(login.as_str()).into_response())
}

pub fn routes() -> Router<Auth> {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
}
/// Who is signed in. Null in local development or shared LAN mode.
pub async fn me(Extension(person): Extension<Option<Person>>) -> Json<Option<Person>> {
    Json(person)
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    next: String,
}
async fn login(State(auth): State<Auth>, Query(query): Query<Login>) -> Response {
    let Some(config) = auth.config() else {
        return Redirect::to("/").into_response();
    };
    let provider = match config.provider().await {
        Ok(p) => p,
        Err(why) => {
            eprintln!("Pocket ID is unavailable: {why}");
            return page(
                StatusCode::SERVICE_UNAVAILABLE,
                "Can’t reach Pocket ID",
                &format!("Sign-in isn’t available right now. Try again in a moment.{AGAIN}"),
            );
        }
    };
    let (Ok(state), Ok(nonce), Ok(verifier)) = (random(), random(), random()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut url = provider.authorization_endpoint;
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", &config.client_id),
        ("redirect_uri", &config.at("/auth/callback")),
        ("scope", "openid email profile"),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &digest(&verifier)),
        ("code_challenge_method", "S256"),
    ]);
    // Kept in this browser rather than on the server, so visitors who never
    // finish cannot fill anything up or push out somebody else's sign-in.
    let pending = [
        &state,
        &nonce,
        &verifier,
        &B64.encode(destination(&query.next)),
    ]
    .map(String::as_str)
    .join(".");
    let cookie = config.set_cookie("signin", &pending, SIGN_IN_SECONDS);
    ([(header::SET_COOKIE, cookie)], Redirect::to(url.as_str())).into_response()
}

#[derive(Deserialize)]
struct Callback {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
    iss: Option<String>,
}
async fn callback(
    State(auth): State<Auth>,
    Query(query): Query<Callback>,
    headers: HeaderMap,
) -> Response {
    let Some(config) = auth.config() else {
        return Redirect::to("/").into_response();
    };
    let done = config.set_cookie("signin", "", 0);
    let fail = |status, title: &str, body: &str| {
        (
            [(header::SET_COOKIE, done.clone())],
            page(status, title, body),
        )
            .into_response()
    };
    let pending = config.cookie(&headers, "signin").unwrap_or_default();
    let parts: Vec<&str> = pending.split('.').collect();
    let [state, nonce, verifier, next] = parts[..] else {
        return fail(
            StatusCode::BAD_REQUEST,
            "Not signed in",
            &format!("That sign-in took too long or started in another browser.{AGAIN}"),
        );
    };
    let known = !query.code.is_empty()
        && digest(&query.state) == digest(state)
        && query
            .iss
            .as_deref()
            .is_none_or(|i| i.trim_end_matches('/') == config.issuer);
    if !known {
        return fail(
            StatusCode::BAD_REQUEST,
            "Not signed in",
            &format!("The sign-in didn’t finish. Nothing changed.{AGAIN}"),
        );
    }
    let claims = match config.exchange(&query.code, verifier, nonce).await {
        Ok(c) => c,
        Err(why) => {
            eprintln!("Pocket ID sign-in failed: {why}");
            return fail(
                StatusCode::BAD_GATEWAY,
                "Not signed in",
                &format!(
                    "Pocket ID didn’t confirm that sign-in. The container log says why.{AGAIN}"
                ),
            );
        }
    };
    if !config.admits(&claims.email) {
        return fail(
            StatusCode::FORBIDDEN,
            "No access yet",
            &format!(
                "You’re signed in as {}, but that account can’t use Request. Ask whoever runs the House.{AGAIN}",
                escape(&claims.email)
            ),
        );
    }
    let Ok(token) = random() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let cut = |s: &str| s.chars().take(200).collect::<String>();
    let _ = sqlx::query("DELETE FROM sessions WHERE expires_at<=unixepoch()")
        .execute(&auth.db)
        .await;
    let saved = sqlx::query("INSERT INTO sessions(id_hash,client,subject,email,name,expires_at) VALUES(?,?,?,?,?,unixepoch()+?)")
        .bind(digest(&token)).bind(config.client()).bind(cut(&claims.sub))
        .bind(cut(&claims.email)).bind(cut(&claims.name)).bind(DAYS * 86400)
        .execute(&auth.db).await;
    if saved.is_err() {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Not signed in",
            &format!("Request couldn’t save your sign-in.{AGAIN}"),
        );
    }
    let next = B64
        .decode(next)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    let mut response = Redirect::to(destination(&next)).into_response();
    let set = response.headers_mut();
    set.append(header::SET_COOKIE, done);
    set.append(
        header::SET_COOKIE,
        config.set_cookie("session", &token, DAYS * 86400),
    );
    response
}
async fn logout(State(auth): State<Auth>, headers: HeaderMap) -> Response {
    let Some(config) = auth.config() else {
        return Redirect::to("/").into_response();
    };
    if let Some(token) = config.cookie(&headers, "session")
        && sqlx::query("DELETE FROM sessions WHERE id_hash=?")
            .bind(digest(&token))
            .execute(&auth.db)
            .await
            .is_err()
    {
        return page(
            StatusCode::SERVICE_UNAVAILABLE,
            "Still signed in",
            "Request couldn’t sign you out. Try again in a moment.",
        );
    }
    (
        [(header::SET_COOKIE, config.set_cookie("session", "", 0))],
        page(
            StatusCode::OK,
            "Signed out",
            &format!("You’re signed out of Request on this device.{AGAIN}"),
        ),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lan_access_is_explicit_and_direct() {
        let host = "192.168.1.2:8787";
        assert!(matches!(lan_mode(host), Mode::Lan { .. }));
        for bad in ["", "example.org", "8.8.8.8:8080", "0.0.0.0:0", "10.1.2.3"] {
            assert!(matches!(lan_mode(bad), Mode::Missing(_)));
        }
        let mut req = Request::new(axum::body::Body::empty());
        req.headers_mut()
            .insert(header::HOST, host.parse().unwrap());
        assert!(!lan_allowed(host, &req));
        let local: SocketAddr = "10.0.0.2:1234".parse().unwrap();
        let remote: SocketAddr = "203.0.113.5:1234".parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(remote));
        assert!(!lan_allowed(host, &req));
        req.extensions_mut().insert(ConnectInfo(local));
        assert!(lan_allowed(host, &req));
        assert!(!lan_allowed("10.0.0.1:8787", &req));
        *req.method_mut() = Method::POST;
        assert!(!lan_allowed(host, &req));
        let other = "http://other.example".parse().unwrap();
        req.headers_mut().insert(header::ORIGIN, other);
        assert!(!lan_allowed(host, &req));
        let same = format!("http://{host}").parse().unwrap();
        req.headers_mut().insert(header::ORIGIN, same);
        assert!(lan_allowed(host, &req));
        let spoof = "10.1.1.1".parse().unwrap();
        req.headers_mut().insert("x-forwarded-for", spoof);
        assert!(!lan_allowed(host, &req));
    }
    #[test]
    fn home_name_needs_a_home_visitor() {
        let name = "request.example";
        let make = |peer: &str, seen: &str, origin: Option<&str>| {
            let mut req = Request::new(axum::body::Body::empty());
            let peer: SocketAddr = peer.parse().unwrap();
            req.extensions_mut().insert(ConnectInfo(peer));
            req.headers_mut()
                .insert(header::HOST, name.parse().unwrap());
            if !seen.is_empty() {
                req.headers_mut()
                    .insert("x-forwarded-for", seen.parse().unwrap());
            }
            if let Some(origin) = origin {
                *req.method_mut() = Method::POST;
                req.headers_mut()
                    .insert(header::ORIGIN, origin.parse().unwrap());
            }
            req
        };
        let ok = |r: &Request| home_proxy_allowed(name, r);
        assert!(ok(&make("10.0.0.2:1", "192.168.1.9", None)));
        assert!(ok(&make(
            "10.0.0.2:1",
            "192.168.1.9",
            Some("https://request.example")
        )));
        assert!(!home_proxy_allowed(
            "other.example",
            &make("10.0.0.2:1", "192.168.1.9", None)
        ));
        for (peer, seen, origin) in [
            ("203.0.113.5:1", "192.168.1.9", None),
            ("10.0.0.2:1", "203.0.113.5", None),
            ("10.0.0.2:1", "192.168.1.9, 203.0.113.5", None),
            ("10.0.0.2:1", "203.0.113.5, 192.168.1.9", None),
            ("10.0.0.2:1", "someone", None),
            ("10.0.0.2:1", "", None),
            ("10.0.0.2:1", "192.168.1.9", Some("https://other.example")),
            ("10.0.0.2:1", "192.168.1.9", Some("http://request.example")),
        ] {
            assert!(!ok(&make(peer, seen, origin)), "{peer} {seen} {origin:?}");
        }
    }
    #[test]
    fn only_returns_to_request() {
        for good in ["/", "/?view=downloads", "/api/v1/activity/3/open"] {
            assert_eq!(destination(good), good);
        }
        for bad in [
            "",
            "//evil.example",
            "/\\evil.example",
            "https://evil.example",
            "/a b",
            "/a\r\nb",
            "/auth/login",
        ] {
            assert_eq!(destination(bad), "/", "{bad:?}");
        }
    }
    #[test]
    fn requires_https_except_on_this_computer() {
        let ok = |u: &str| trusted(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://id.example") && ok("http://127.0.0.1:9") && ok("http://localhost"));
        assert!(!ok("http://id.example") && !ok("https://user:pass@id.example"));
        assert!(!ok("http://localhost.evil.example"));
    }
}
