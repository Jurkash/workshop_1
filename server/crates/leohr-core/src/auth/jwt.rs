//! JWT bearer authentication against the Leobit IdentityServer — the C# `AddJwtBearer` setup:
//! `Authority` (discovery + JWKS), `Audience = ApiName`, issuer/audience/lifetime validated with the default
//! 5-minute clock skew, `RequireHttpsMetadata`.
//!
//! The discovery document and key set are fetched on first use, cached for 12 hours and refetched (at most every
//! 5 minutes) when a token names an unknown key — the .NET `ConfigurationManager` behaviour. Any failure,
//! including an unreachable authority, rejects the token (401), it never fails the request with a 500.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::http::{HeaderMap, HeaderValue, header};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use tokio::sync::RwLock;

use super::{AuthState, Authenticator, CurrentUser};
use crate::config::IdentityServerSettings;

const METADATA_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);
const CLOCK_SKEW_SECONDS: u64 = 300;

/// Why the JWT authenticator could not be created.
#[derive(Debug, thiserror::Error)]
pub enum JwtSetupError {
    /// `RequireHttpsMetadata` is on but the authority is not HTTPS.
    #[error("IdentityServer:Authority must use HTTPS unless IdentityServer:RequireHttpsMetadata is false")]
    HttpsRequired,
    /// The HTTP client could not be built.
    #[error("building the metadata HTTP client: {0}")]
    Client(String),
}

#[derive(Debug, Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

struct Metadata {
    issuer: String,
    keys: JwkSet,
    fetched_at: Instant,
}

/// Validates `Authorization: Bearer` access tokens issued by the configured authority.
pub struct JwtAuthenticator {
    settings: IdentityServerSettings,
    http: reqwest::Client,
    metadata: RwLock<Option<Metadata>>,
}

impl JwtAuthenticator {
    /// Creates the authenticator; nothing is fetched until the first token arrives.
    pub fn new(settings: IdentityServerSettings) -> Result<Self, JwtSetupError> {
        if settings.require_https_metadata && !settings.authority.to_ascii_lowercase().starts_with("https://") {
            return Err(JwtSetupError::HttpsRequired);
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .https_only(settings.require_https_metadata)
            .build()
            .map_err(|e| JwtSetupError::Client(e.to_string()))?;
        Ok(Self {
            settings,
            http,
            metadata: RwLock::new(None),
        })
    }

    async fn fetch_metadata(&self) -> Result<Metadata, String> {
        let url = format!(
            "{}/.well-known/openid-configuration",
            self.settings.authority.trim_end_matches('/')
        );
        let discovery: Discovery = self.get_json(&url).await?;
        let keys: JwkSet = self.get_json(&discovery.jwks_uri).await?;
        Ok(Metadata {
            issuer: discovery.issuer,
            keys,
            fetched_at: Instant::now(),
        })
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, String> {
        let response = self.http.get(url).send().await.map_err(|e| format!("GET {url}: {e}"))?;
        let response = response.error_for_status().map_err(|e| format!("GET {url}: {e}"))?;
        response.json().await.map_err(|e| format!("GET {url}: {e}"))
    }

    /// Returns the issuer and the decoding key for `kid`, refreshing the cached metadata when needed.
    async fn key_for(&self, kid: Option<&str>, alg: Algorithm) -> Result<(String, DecodingKey), String> {
        {
            let cached = self.metadata.read().await;
            if let Some(m) = cached.as_ref().filter(|m| m.fetched_at.elapsed() < METADATA_LIFETIME)
                && let Some(key) = find_key(&m.keys, kid, alg)
            {
                return Ok((m.issuer.clone(), key?));
            }
        }
        let mut cached = self.metadata.write().await;
        let stale = cached
            .as_ref()
            .is_none_or(|m| m.fetched_at.elapsed() >= MIN_REFRESH_INTERVAL);
        if stale {
            *cached = Some(self.fetch_metadata().await?);
        }
        let m = cached.as_ref().ok_or("no metadata")?;
        let key = find_key(&m.keys, kid, alg).ok_or_else(|| format!("no signing key {kid:?}"))??;
        Ok((m.issuer.clone(), key))
    }

    async fn validate(&self, token: &str) -> Result<CurrentUser, String> {
        let header = jsonwebtoken::decode_header(token).map_err(|e| e.to_string())?;
        if !ALLOWED.contains(&header.alg) {
            return Err(format!("algorithm {:?} not allowed", header.alg));
        }
        let (issuer, key) = self.key_for(header.kid.as_deref(), header.alg).await?;
        let mut validation = Validation::new(header.alg);
        validation.leeway = CLOCK_SKEW_SECONDS;
        validation.validate_nbf = true;
        validation.set_audience(&[&self.settings.api_name]);
        validation.set_issuer(&[&issuer]);
        validation.set_required_spec_claims(&["exp"]);
        let data = jsonwebtoken::decode::<serde_json::Map<String, serde_json::Value>>(token, &key, &validation)
            .map_err(|e| e.to_string())?;
        Ok(CurrentUser::new(claims_of(&data.claims)))
    }
}

const ALLOWED: &[Algorithm] = &[
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
];

fn find_key(keys: &JwkSet, kid: Option<&str>, _alg: Algorithm) -> Option<Result<DecodingKey, String>> {
    let jwk = match kid {
        Some(kid) => keys.find(kid)?,
        None => keys.keys.first()?,
    };
    Some(DecodingKey::from_jwk(jwk).map_err(|e| e.to_string()))
}

/// JSON payload → .NET-style claims: arrays become one claim per element, other values their JSON text.
fn claims_of(payload: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, String)> {
    let text = |v: &serde_json::Value| match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let mut claims = Vec::new();
    for (name, value) in payload {
        match value {
            serde_json::Value::Array(items) => claims.extend(items.iter().map(|v| (name.clone(), text(v)))),
            serde_json::Value::Null => {}
            other => claims.push((name.clone(), text(other))),
        }
    }
    claims
}

#[async_trait]
impl Authenticator for JwtAuthenticator {
    async fn authenticate(&self, headers: &HeaderMap) -> AuthState {
        let Some(value) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
            return AuthState::Anonymous;
        };
        let Some(token) = value
            .strip_prefix("Bearer ")
            .or_else(|| value.strip_prefix("bearer "))
            .map(str::trim)
        else {
            return AuthState::Anonymous;
        };
        if token.is_empty() {
            return AuthState::Anonymous;
        }
        match self.validate(token).await {
            Ok(user) => AuthState::Authenticated(user),
            Err(reason) => {
                tracing::info!(%reason, "bearer token rejected");
                AuthState::Failed
            }
        }
    }

    fn challenge(&self, state: &AuthState) -> Option<HeaderValue> {
        Some(match state {
            AuthState::Failed => HeaderValue::from_static("Bearer error=\"invalid_token\""),
            _ => HeaderValue::from_static("Bearer"),
        })
    }
}
