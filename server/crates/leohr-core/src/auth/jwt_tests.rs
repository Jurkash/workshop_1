//! `JwtAuthenticator` against an in-process fake authority (discovery + JWKS). Tokens are signed with HS256 and
//! `oct` keys so no key pair is needed; production only allows asymmetric algorithms (checked below).

use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};

use super::{JwtAuthenticator, METADATA_LIFETIME};
use crate::auth::{AuthState, Authenticator};
use crate::config::IdentityServerSettings;

const KEY_ONE: &[u8] = b"leohr-jwt-test-key-one-0123456789abcdef";
const KEY_TWO: &[u8] = b"leohr-jwt-test-key-two-0123456789abcdef";
const AUDIENCE: &str = "LeoHR";

#[derive(Default)]
struct Fake {
    base: String,
    down: bool,
    hits: usize,
}

type Shared = Arc<StdMutex<Fake>>;

async fn discovery(State(fake): State<Shared>) -> axum::response::Response {
    let mut fake = fake.lock().unwrap();
    fake.hits += 1;
    if fake.down {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(json!({ "issuer": fake.base, "jwks_uri": format!("{}/jwks", fake.base) })).into_response()
}

async fn jwks(State(fake): State<Shared>) -> axum::response::Response {
    if fake.lock().unwrap().down {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(json!({ "keys": [
        { "kty": "oct", "kid": "k1", "alg": "HS256", "k": "bGVvaHItand0LXRlc3Qta2V5LW9uZS0wMTIzNDU2Nzg5YWJjZGVm" },
        { "kty": "oct", "kid": "k2", "alg": "HS256", "k": "bGVvaHItand0LXRlc3Qta2V5LXR3by0wMTIzNDU2Nzg5YWJjZGVm" },
    ]}))
    .into_response()
}

/// Starts the fake authority; returns its state and an authenticator that also accepts HS256 (tests only).
async fn authority() -> (Shared, JwtAuthenticator) {
    let fake: Shared = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    fake.lock().unwrap().base = base.clone();
    let app = axum::Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .with_state(Arc::clone(&fake));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut auth = JwtAuthenticator::new(IdentityServerSettings {
        authority: base,
        api_name: AUDIENCE.to_owned(),
        require_https_metadata: false,
    })
    .unwrap();
    auth.algorithms = &[Algorithm::HS256];
    (fake, auth)
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn token(kid: Option<&str>, secret: &[u8], claims: Value) -> String {
    let mut header = Header::new(Algorithm::HS256);
    header.kid = kid.map(str::to_owned);
    jsonwebtoken::encode(&header, &claims, &EncodingKey::from_secret(secret)).unwrap()
}

fn claims(fake: &Shared) -> Value {
    json!({ "sub": "u1", "aud": AUDIENCE, "iss": fake.lock().unwrap().base, "exp": now() + 600 })
}

async fn check(auth: &JwtAuthenticator, token: &str) -> Option<String> {
    let mut headers = HeaderMap::new();
    let value = HeaderValue::from_str(&format!("Bearer {token}")).unwrap();
    headers.insert(header::AUTHORIZATION, value);
    match auth.authenticate(&headers).await {
        AuthState::Authenticated(user) => Some(user.user_id().unwrap_or_default().to_owned()),
        _ => None,
    }
}

fn without(mut claims: Value, name: &str) -> Value {
    claims.as_object_mut().unwrap().remove(name);
    claims
}

fn with(mut claims: Value, name: &str, value: Value) -> Value {
    claims[name] = value;
    claims
}

#[tokio::test]
async fn a_valid_token_is_accepted() {
    let (fake, auth) = authority().await;
    let user = check(&auth, &token(Some("k1"), KEY_ONE, claims(&fake))).await;
    assert_eq!(user.as_deref(), Some("u1"));
}

#[tokio::test]
async fn a_token_without_or_with_another_audience_or_issuer_is_rejected() {
    let (fake, auth) = authority().await;
    let valid = claims(&fake);
    for bad in [
        without(valid.clone(), "aud"),
        without(valid.clone(), "iss"),
        without(valid.clone(), "exp"),
        with(valid.clone(), "aud", json!("OtherApi")),
        with(valid.clone(), "iss", json!("https://evil.example")),
        with(valid.clone(), "exp", json!(now() - 3600)),
    ] {
        assert_eq!(
            check(&auth, &token(Some("k1"), KEY_ONE, bad.clone())).await,
            None,
            "{bad}"
        );
    }
    assert_eq!(
        check(&auth, &token(Some("k1"), KEY_TWO, valid)).await,
        None,
        "wrong signature"
    );
}

#[tokio::test]
async fn production_accepts_only_asymmetric_algorithms() {
    let (fake, mut auth) = authority().await;
    auth.algorithms = super::ALLOWED;
    assert_eq!(check(&auth, &token(Some("k1"), KEY_ONE, claims(&fake))).await, None);
    // alg "none": decode_header refuses it.
    assert_eq!(check(&auth, "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ1MSJ9.").await, None);
    assert_eq!(
        fake.lock().unwrap().hits,
        0,
        "a refused algorithm never reaches the authority"
    );
}

#[tokio::test]
async fn a_token_without_kid_is_checked_against_every_key() {
    let (fake, auth) = authority().await;
    let user = check(&auth, &token(None, KEY_TWO, claims(&fake))).await;
    assert_eq!(user.as_deref(), Some("u1"));
}

#[tokio::test]
async fn the_last_keys_stay_in_use_when_the_authority_is_down() {
    let (fake, auth) = authority().await;
    let valid = token(Some("k1"), KEY_ONE, claims(&fake));
    assert!(check(&auth, &valid).await.is_some());

    fake.lock().unwrap().down = true;
    age_cache(&auth).await;
    assert!(
        check(&auth, &valid).await.is_some(),
        "expired cache + failed refresh keeps the old keys"
    );
    assert!(check(&auth, &valid).await.is_some());
    assert_eq!(
        fake.lock().unwrap().hits,
        2,
        "one initial fetch, then one refresh attempt"
    );
}

#[tokio::test]
async fn an_unknown_key_refetches_at_most_every_five_minutes() {
    let (fake, auth) = authority().await;
    assert!(check(&auth, &token(Some("k1"), KEY_ONE, claims(&fake))).await.is_some());
    let unknown = token(Some("rotated"), KEY_ONE, claims(&fake));
    assert_eq!(check(&auth, &unknown).await, None);
    assert_eq!(check(&auth, &unknown).await, None);
    assert_eq!(
        fake.lock().unwrap().hits,
        1,
        "the unknown kid came within 5 minutes of the last fetch"
    );

    *auth.refresh.lock().await = Some(Instant::now() - Duration::from_secs(6 * 60));
    assert_eq!(check(&auth, &unknown).await, None);
    assert_eq!(
        fake.lock().unwrap().hits,
        2,
        "after 5 minutes an unknown kid refetches once"
    );
}

#[tokio::test]
async fn nothing_is_fetched_twice_while_the_authority_is_down_at_startup() {
    let (fake, auth) = authority().await;
    fake.lock().unwrap().down = true;
    let valid = token(Some("k1"), KEY_ONE, claims(&fake));
    assert_eq!(check(&auth, &valid).await, None);
    assert_eq!(check(&auth, &valid).await, None);
    assert_eq!(
        fake.lock().unwrap().hits,
        1,
        "a failed first fetch is retried after 30 s, not per request"
    );

    fake.lock().unwrap().down = false;
    *auth.refresh.lock().await = Some(Instant::now() - Duration::from_secs(31));
    assert!(check(&auth, &valid).await.is_some(), "the authority is back");
}

/// Makes the cached metadata look older than its 12-hour lifetime and allows the next refresh attempt.
async fn age_cache(auth: &JwtAuthenticator) {
    let mut cached = auth.metadata.write().await;
    let current = cached.as_ref().unwrap();
    *cached = Some(Arc::new(super::Metadata {
        issuer: current.issuer.clone(),
        keys: current.keys.clone(),
        fetched_at: Instant::now() - METADATA_LIFETIME - Duration::from_secs(1),
    }));
    *auth.refresh.lock().await = None;
}
