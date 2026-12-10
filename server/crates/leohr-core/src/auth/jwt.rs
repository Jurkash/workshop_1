//! JWT bearer authentication against the Leobit IdentityServer — the C# `AddJwtBearer` setup:
//! `Authority` (discovery + JWKS), `Audience = ApiName`, issuer/audience/lifetime validated with the default
//! 5-minute clock skew, `RequireHttpsMetadata`.
//!
//! The discovery document and key set are fetched on first use and cached for 12 hours, like the .NET
//! `ConfigurationManager`: a token naming an unknown key triggers a refetch (at most every 5 minutes), one fetch runs
//! at a time, and a failed refresh keeps the last keys that worked, so an IdentityServer outage doesn't sign everyone
//! out. A token that can't be validated is rejected (401), never a 500.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::http::{HeaderMap, HeaderValue, header};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use tokio::sync::{Mutex, RwLock};

use super::{AuthState, Authenticator, CurrentUser};
use crate::config::IdentityServerSettings;

const METADATA_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);
// With nothing cached yet, retry sooner so a short outage at startup heals quickly.
const MIN_RETRY_WITHOUT_KEYS: Duration = Duration::from_secs(30);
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
    metadata: RwLock<Option<Arc<Metadata>>>,
    /// Held while fetching, so one fetch runs at a time; holds when the last fetch was attempted.
    refresh: Mutex<Option<Instant>>,
    algorithms: &'static [Algorithm],
}

impl JwtAuthenticator {
    /// Creates the authenticator; nothing is fetched until the first token arrives.
    pub fn new(settings: IdentityServerSettings) -> Result<Self, JwtSetupError> {
        if settings.require_https_metadata && !settings.authority.to_ascii_lowercase().starts_with("https://") {
            return Err(JwtSetupError::HttpsRequired);
        }
        crate::http::install_crypto_provider();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .https_only(settings.require_https_metadata)
            .build()
            .map_err(|e| JwtSetupError::Client(e.to_string()))?;
        Ok(Self {
            settings,
            http,
            metadata: RwLock::new(None),
            refresh: Mutex::new(None),
            algorithms: ALLOWED,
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

    /// Refetches the metadata unless another request just did or the last attempt was too recent. `seen` is what
    /// the caller found in the cache; on failure the cached metadata (if any) stays in use.
    async fn refresh(
        &self,
        last_attempt: &mut Option<Instant>,
        seen: Option<&Arc<Metadata>>,
    ) -> Result<Arc<Metadata>, String> {
        let current = self.metadata.read().await.clone();
        if let Some(current) = &current {
            let newer = seen.is_none_or(|s| !Arc::ptr_eq(s, current));
            if newer || last_attempt.is_some_and(|t| t.elapsed() < MIN_REFRESH_INTERVAL) {
                return Ok(Arc::clone(current));
            }
        } else if last_attempt.is_some_and(|t| t.elapsed() < MIN_RETRY_WITHOUT_KEYS) {
            return Err("IdentityServer metadata unavailable (recent fetch failed)".to_owned());
        }
        *last_attempt = Some(Instant::now());
        match self.fetch_metadata().await {
            Ok(fresh) => {
                let fresh = Arc::new(fresh);
                *self.metadata.write().await = Some(Arc::clone(&fresh));
                Ok(fresh)
            }
            Err(error) => match current {
                Some(current) => {
                    tracing::warn!(%error, "refreshing the IdentityServer signing keys failed; keeping the last ones");
                    Ok(current)
                }
                None => Err(error),
            },
        }
    }

    /// The issuer and the keys that may have signed a token with this `kid` (every key when it has none).
    async fn candidates(&self, kid: Option<&str>) -> Result<(String, Vec<DecodingKey>), String> {
        let cached = self.metadata.read().await.clone();
        let metadata = match &cached {
            Some(m) if !keys_for(&m.keys, kid).is_empty() => {
                if m.fetched_at.elapsed() < METADATA_LIFETIME {
                    return Ok((m.issuer.clone(), keys_for(&m.keys, kid)));
                }
                // Expired: refresh if no other request is already doing it; meanwhile the old keys stay valid.
                match self.refresh.try_lock() {
                    Ok(mut last_attempt) => self.refresh(&mut last_attempt, cached.as_ref()).await?,
                    Err(_) => Arc::clone(m),
                }
            }
            _ => {
                let mut last_attempt = self.refresh.lock().await;
                self.refresh(&mut last_attempt, cached.as_ref()).await?
            }
        };
        let keys = keys_for(&metadata.keys, kid);
        if keys.is_empty() {
            return Err(format!("no signing key {kid:?}"));
        }
        Ok((metadata.issuer.clone(), keys))
    }

    async fn validate(&self, token: &str) -> Result<CurrentUser, String> {
        let header = jsonwebtoken::decode_header(token).map_err(|e| e.to_string())?;
        if !self.algorithms.contains(&header.alg) {
            return Err(format!("algorithm {:?} not allowed", header.alg));
        }
        let (issuer, keys) = self.candidates(header.kid.as_deref()).await?;
        let mut validation = Validation::new(header.alg);
        validation.leeway = CLOCK_SKEW_SECONDS;
        validation.validate_nbf = true;
        validation.set_audience(&[&self.settings.api_name]);
        validation.set_issuer(&[&issuer]);
        // jsonwebtoken checks aud/iss only when present; C# (RequireAudience, ValidateIssuer) rejects a token without them.
        validation.set_required_spec_claims(&["exp", "aud", "iss"]);
        let mut last_error = String::from("no signing key");
        for key in &keys {
            match jsonwebtoken::decode::<serde_json::Map<String, serde_json::Value>>(token, key, &validation) {
                Ok(data) => return Ok(CurrentUser::new(claims_of(&data.claims))),
                Err(e) => last_error = e.to_string(),
            }
        }
        Err(last_error)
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

fn keys_for(keys: &JwkSet, kid: Option<&str>) -> Vec<DecodingKey> {
    let jwks: Vec<_> = match kid {
        Some(kid) => keys.find(kid).into_iter().collect(),
        None => keys.keys.iter().collect(),
    };
    jwks.into_iter()
        .filter_map(|jwk| DecodingKey::from_jwk(jwk).ok())
        .collect()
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

#[cfg(test)]
#[path = "jwt_tests.rs"]
mod tests;
