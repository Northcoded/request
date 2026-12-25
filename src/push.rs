//! Web Push without a middleman: RFC 8291 encryption and RFC 8292 signing. The phone's own push
//! service carries the message but cannot read it.
use axum::{Json, extract::State, http::StatusCode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Url;
use ring::{
    aead, agreement, hkdf,
    rand::{SecureRandom, SystemRandom},
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DB: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
/// The push services of every current browser. Nothing else is ever contacted.
const SERVICES: &[&str] = &[
    "fcm.googleapis.com",
    "push.apple.com",
    "push.services.mozilla.com",
    "notify.windows.com",
];

fn endpoint(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok().filter(|_| raw.len() <= 1500)?;
    let host = url.host_str()?;
    let known = SERVICES
        .iter()
        .any(|s| host == *s || host.strip_suffix(s).is_some_and(|h| h.ends_with('.')));
    let real = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && known;
    (real || fixture(&url)).then_some(url)
}
/// Tests use a loopback service. Only possible without sign-in on a loopback address.
fn fixture(url: &Url) -> bool {
    let is = |name: &str, want: &str| std::env::var(name).as_deref() == Ok(want);
    is("REQUEST_PUSH_FIXTURE", "true")
        && is("REQUEST_AUTH", "off")
        && std::env::var("REQUEST_BIND").is_ok_and(|b| b.starts_with("127.0.0.1:"))
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
}

async fn keys(db: &SqlitePool) -> Result<EcdsaKeyPair, StatusCode> {
    let random = SystemRandom::new();
    let known: Option<Vec<u8>> = sqlx::query_scalar("SELECT signing_key FROM push_state")
        .fetch_optional(db)
        .await
        .map_err(|_| DB)?;
    let pkcs8 = match known {
        Some(key) => key,
        None => {
            let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)
                .map_err(|_| DB)?;
            sqlx::query(
                "INSERT INTO push_state(only,signing_key,last_event)
                 VALUES(1,?,(SELECT coalesce(max(id),0) FROM acquisition_events)) ON CONFLICT DO NOTHING",
            )
            .bind(made.as_ref())
            .execute(db)
            .await
            .map_err(|_| DB)?;
            // Another request may have been first.
            sqlx::query_scalar("SELECT signing_key FROM push_state")
                .fetch_one(db)
                .await
                .map_err(|_| DB)?
        }
    };
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &pkcs8, &random).map_err(|_| DB)
}

/// Proves to the push service that this installation sent the message.
fn authorization(key: &EcdsaKeyPair, to: &Url, now: u64) -> Option<String> {
    // Apple refuses a contact that is not a public-looking address.
    let contact = std::env::var("REQUEST_PUBLIC_URL")
        .ok()
        .and_then(|u| Url::parse(&u).ok())
        .filter(|u| u.scheme() == "https" && u.domain().is_some_and(|d| d.contains('.')))
        .map_or("https://github.com/Northcoded/request".to_owned(), |u| {
            u.origin().ascii_serialization()
        });
    let head = B64.encode(r#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = json!({"aud":to.origin().ascii_serialization(),"exp":now+12*3600,"sub":contact});
    let text = format!("{head}.{}", B64.encode(claims.to_string()));
    let signed = key.sign(&SystemRandom::new(), text.as_bytes()).ok()?;
    Some(format!(
        "vapid t={text}.{}, k={}",
        B64.encode(signed),
        B64.encode(key.public_key())
    ))
}

struct Length(usize);
impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}
fn derive<const N: usize>(salt: &[u8], secret: &[u8], info: &[&[u8]]) -> Option<[u8; N]> {
    let mut out = [0; N];
    hkdf::Salt::new(hkdf::HKDF_SHA256, salt)
        .extract(secret)
        .expand(info, Length(N))
        .ok()?
        .fill(&mut out)
        .ok()?;
    Some(out)
}
fn encrypt(theirs: &[u8], auth: &[u8], message: &[u8]) -> Option<Vec<u8>> {
    let random = SystemRandom::new();
    let ours = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).ok()?;
    let public = ours.compute_public_key().ok()?;
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, theirs);
    let secret = agreement::agree_ephemeral(ours, &peer, |shared| {
        derive::<32>(auth, shared, &[b"WebPush: info\0", theirs, public.as_ref()])
    })
    .ok()??;
    let mut salt = [0; 16];
    random.fill(&mut salt).ok()?;
    let key: [u8; 16] = derive(&salt, &secret, &[b"Content-Encoding: aes128gcm\0"])?;
    let nonce: [u8; 12] = derive(&salt, &secret, &[b"Content-Encoding: nonce\0"])?;
    // One record. The trailing 2 marks it as the last.
    let mut body = message.to_vec();
    body.push(2);
    aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).ok()?)
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut body,
        )
        .ok()?;
    let mut out = salt.to_vec();
    out.extend_from_slice(&4096u32.to_be_bytes());
    out.push(u8::try_from(public.as_ref().len()).ok()?);
    out.extend_from_slice(public.as_ref());
    out.append(&mut body);
    Some(out)
}

fn identity(endpoint: &str) -> String {
    let hash = ring::digest::digest(&ring::digest::SHA256, endpoint.as_bytes());
    B64.encode(&hash.as_ref()[..24])
}
/// A device ID sent by the page, or None when it is not one of ours.
pub(crate) fn device(headers: &axum::http::HeaderMap) -> Option<String> {
    let id = headers.get("x-request-device")?.to_str().ok()?;
    (id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| id.to_owned())
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum To<'a> {
    /// The device that asked, and those that want everything.
    Asker(Option<&'a str>),
    /// Those that want everything, except this one, which already knows.
    Others(Option<&'a str>),
    Everyone,
    /// Those that want everything, or everyone when nobody does. For what the whole house relies on.
    Keepers,
    Only(&'a str),
}
type Device = (String, String, Vec<u8>, Vec<u8>, i64);

/// Sends in the background, so a push service that is slow or down never holds up other work.
pub(crate) fn post(db: &SqlitePool, to: To<'_>, message: Value) {
    let db = db.clone();
    let id = match to {
        To::Asker(id) | To::Others(id) => id.map(str::to_owned),
        To::Only(id) => Some(id.to_owned()),
        To::Everyone | To::Keepers => None,
    };
    let (asker, others, only) = (
        matches!(to, To::Asker(_)),
        matches!(to, To::Others(_)),
        matches!(to, To::Only(_)),
    );
    tokio::spawn(async move {
        let id = id.as_deref();
        let to = match id {
            _ if asker => To::Asker(id),
            _ if others => To::Others(id),
            Some(id) if only => To::Only(id),
            _ => To::Everyone,
        };
        send(&db, to, message).await
    });
}
/// Sends to every matching device and forgets those that are gone. Returns how many accepted it.
pub(crate) async fn send(db: &SqlitePool, to: To<'_>, mut message: Value) -> usize {
    let (filter, id) = match to {
        To::Asker(id) => ("everything=1 OR id=?", id),
        To::Others(id) => ("everything=1 AND id IS NOT ?", id),
        To::Everyone => ("?1 IS NULL", None),
        To::Keepers => (
            "?1 IS NULL AND (everything=1 OR NOT EXISTS(SELECT 1 FROM push_devices WHERE everything=1))",
            None,
        ),
        To::Only(id) => ("id=?", Some(id)),
    };
    let devices: Vec<Device> = sqlx::query_as(&format!(
        "UPDATE push_devices SET unread=unread+1 WHERE {filter} RETURNING id,endpoint,p256dh,auth,unread"
    ))
    .bind(id)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    if devices.is_empty() {
        return 0;
    }
    let (Ok(key), Ok(http)) = (
        keys(db).await,
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build(),
    ) else {
        return 0;
    };
    let tag = message["tag"].as_str().unwrap_or("request").to_owned();
    // Hashed, because the push service can read this header. A newer message replaces an unseen one.
    let topic = identity(&tag);
    let mut sent = 0;
    for (id, address, p256dh, auth, unread) in devices {
        message["unread"] = json!(unread);
        let (Some(url), Some(body)) = (
            endpoint(&address),
            encrypt(&p256dh, &auth, message.to_string().as_bytes()),
        ) else {
            continue;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let Some(authorization) = authorization(&key, &url, now) else {
            continue;
        };
        for attempt in 0..2 {
            let answer = http
                .post(url.clone())
                .header("Authorization", &authorization)
                .header("Content-Encoding", "aes128gcm")
                .header("Content-Type", "application/octet-stream")
                .header("TTL", "86400")
                .header("Urgency", "high")
                .header("Topic", &topic)
                .body(body.clone())
                .send()
                .await;
            match answer.map(|r| r.status().as_u16()) {
                Ok(200..=299) => {
                    sent += 1;
                    break;
                }
                // The person turned notifications off or removed the app.
                Ok(404 | 410) => {
                    let _ = sqlx::query("DELETE FROM push_devices WHERE id=?")
                        .bind(&id)
                        .execute(db)
                        .await;
                    break;
                }
                Ok(status) if attempt == 1 || !(status == 429 || status >= 500) => {
                    eprintln!("A push service refused a notification (HTTP {status}).");
                    break;
                }
                Err(_) if attempt == 1 => {
                    eprintln!("A push service couldn't be reached. Check outgoing HTTPS.");
                }
                _ => tokio::time::sleep(Duration::from_secs(3)).await,
            }
        }
    }
    sent
}

pub(crate) async fn public_key(State(db): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    Ok(Json(
        json!({"key":B64.encode(keys(&db).await?.public_key())}),
    ))
}
#[derive(Deserialize)]
pub(crate) struct Keys {
    p256dh: String,
    auth: String,
}
#[derive(Deserialize)]
pub(crate) struct Subscription {
    endpoint: String,
    keys: Keys,
    #[serde(default)]
    everything: bool,
}
pub(crate) async fn subscribe(
    State(db): State<SqlitePool>,
    Json(input): Json<Subscription>,
) -> Result<Json<Value>, StatusCode> {
    const BAD: StatusCode = StatusCode::BAD_REQUEST;
    endpoint(&input.endpoint).ok_or(BAD)?;
    // Some browsers pad these values.
    let read = |s: &str| B64.decode(s.trim_end_matches('=')).map_err(|_| BAD);
    let (p256dh, auth) = (read(&input.keys.p256dh)?, read(&input.keys.auth)?);
    // Encrypting once proves that the key is a real point on the curve.
    if p256dh.len() != 65 || auth.len() != 16 || encrypt(&p256dh, &auth, b"x").is_none() {
        return Err(BAD);
    }
    let id = identity(&input.endpoint);
    let others: i64 = sqlx::query_scalar("SELECT count(*) FROM push_devices WHERE id!=?")
        .bind(&id)
        .fetch_one(&db)
        .await
        .map_err(|_| DB)?;
    if others >= 50 {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    sqlx::query(
        "INSERT INTO push_devices(id,endpoint,p256dh,auth,everything) VALUES(?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET p256dh=excluded.p256dh,auth=excluded.auth,
         everything=excluded.everything,updated_at=unixepoch()",
    )
    .bind(&id)
    .bind(&input.endpoint)
    .bind(p256dh)
    .bind(auth)
    .bind(input.everything)
    .execute(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(json!({"device":id})))
}
#[derive(Deserialize)]
pub(crate) struct Which {
    device: String,
}
pub(crate) async fn unsubscribe(
    State(db): State<SqlitePool>,
    Json(input): Json<Which>,
) -> Result<StatusCode, StatusCode> {
    sqlx::query("DELETE FROM push_devices WHERE id=?")
        .bind(input.device)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    Ok(StatusCode::NO_CONTENT)
}
/// The app was opened, so its badge starts again at nothing.
pub(crate) async fn seen(
    State(db): State<SqlitePool>,
    Json(input): Json<Which>,
) -> Result<StatusCode, StatusCode> {
    sqlx::query("UPDATE push_devices SET unread=0 WHERE id=?")
        .bind(input.device)
        .execute(&db)
        .await
        .map_err(|_| DB)?;
    Ok(StatusCode::NO_CONTENT)
}
pub(crate) async fn test(
    State(db): State<SqlitePool>,
    Json(input): Json<Which>,
) -> Result<StatusCode, StatusCode> {
    let message = json!({"title":"You're all set","body":"This is how Request tells you a movie or season is ready.",
        "tag":"test","url":"/"});
    match send(&db, To::Only(&input.device), message).await {
        0 => Err(StatusCode::BAD_GATEWAY),
        _ => Ok(StatusCode::NO_CONTENT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_real_push_services() {
        for good in [
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://web.push.apple.com/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://wns2-by3p.notify.windows.com/w/?token=abc",
        ] {
            assert!(endpoint(good).is_some(), "{good}");
        }
        for bad in [
            "http://fcm.googleapis.com/x",
            "https://evilpush.apple.com.example.org/x",
            "https://notpush.apple.com.evil/x",
            "https://xpush.apple.com/x",
            "https://192.168.0.1/x",
            "https://fcm.googleapis.com:8443/x",
            "https://a@fcm.googleapis.com/x",
            "http://127.0.0.1:9/x",
        ] {
            assert!(endpoint(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn the_phone_can_read_it() {
        let random = SystemRandom::new();
        let phone =
            agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).unwrap();
        let public = phone.compute_public_key().unwrap();
        let auth = [7u8; 16];
        let sent = encrypt(public.as_ref(), &auth, b"Casino is ready").unwrap();
        let (salt, sender) = (&sent[..16], &sent[21..86]);
        assert_eq!((&sent[16..20], sent[20]), (&[0, 0, 16, 0][..], 65));
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, sender);
        let secret: [u8; 32] = agreement::agree_ephemeral(phone, &peer, |s| {
            derive(&auth, s, &[b"WebPush: info\0", public.as_ref(), sender]).unwrap()
        })
        .unwrap();
        let key: [u8; 16] = derive(salt, &secret, &[b"Content-Encoding: aes128gcm\0"]).unwrap();
        let nonce: [u8; 12] = derive(salt, &secret, &[b"Content-Encoding: nonce\0"]).unwrap();
        let mut body = sent[86..].to_vec();
        let plain =
            aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap())
                .open_in_place(
                    aead::Nonce::assume_unique_for_key(nonce),
                    aead::Aad::empty(),
                    &mut body,
                )
                .unwrap();
        assert_eq!(plain, b"Casino is ready\x02");
        assert!(encrypt(&[4; 65], &auth, b"x").is_none());
    }
}
