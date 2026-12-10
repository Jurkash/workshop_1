//! Authentication (C# `AddLeoHRAuthentication`, JwtBearer) and the current-user helpers
//! (C# `ClaimsPrincipalExtensions`, `OwnerOrManagerAttribute`).
//!
//! The [`authenticate`] middleware runs the configured [`Authenticator`] once per request and stores an
//! [`AuthState`] in the request extensions. Handlers then take a policy extractor from [`policy`] as their
//! **first** argument (`_: RequireManage`, `user: RequireDefault`), which answers 401 (not signed in) or 403
//! (policy failed) with an empty body before any body/query binding — ASP.NET authorizes before model binding.
//!
//! Production uses [`jwt::JwtAuthenticator`]; the header-based test authenticator lives only in `leohr-testkit`.

pub mod jwt;
pub mod policy;

use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::AppError;
use crate::state::AppState;

pub use policy::{
    Authorized, Policy, PolicySet, RequireDefault, RequireIntegrations, RequireManage, RequireManageAdmin,
    RequireManageRead, RequireOnboardingAdmin, RequireOnboardingTasks, RequireOnboardingWrite,
};

/// `LeoHRManage` claim type.
pub const CLAIM_MANAGE: &str = "LeoHRManage";
/// `LeoHROnboarding` claim type.
pub const CLAIM_ONBOARDING: &str = "LeoHROnboarding";
/// Scope held by machine clients of `api/integrations`.
pub const SCOPE_INTEGRATIONS: &str = "leohr.integrations";

const NAME_IDENTIFIER: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier";
const GIVEN_NAME: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/givenname";
const SURNAME: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/surname";

/// Claim values of the access claims (C# `ClaimValue`): `1` read, `2` write, `3` read-write.
const ANY_ACCESS: &[&str] = &["1", "2", "3"];
const WRITE_ACCESS: &[&str] = &["2", "3"];
const READ_WRITE: &[&str] = &["3"];

/// The signed-in caller: the token's claims (array claims become one claim per element, like .NET).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CurrentUser {
    claims: Arc<Vec<(String, String)>>,
}

impl CurrentUser {
    /// A user with the given `(type, value)` claims.
    pub fn new(claims: Vec<(String, String)>) -> Self {
        Self {
            claims: Arc::new(claims),
        }
    }

    /// Every claim.
    pub fn claims(&self) -> &[(String, String)] {
        &self.claims
    }

    /// The first value of a claim type (C# `FindFirstValue`, case-sensitive type match).
    pub fn find_first(&self, claim_type: &str) -> Option<&str> {
        self.claims
            .iter()
            .find(|(t, _)| t == claim_type)
            .map(|(_, v)| v.as_str())
    }

    /// Whether a claim with exactly this type and value exists.
    pub fn has_claim(&self, claim_type: &str, value: &str) -> bool {
        self.claims.iter().any(|(t, v)| t == claim_type && v == value)
    }

    fn has_access(&self, claim_type: &str, levels: &[&str]) -> bool {
        self.claims
            .iter()
            .any(|(t, v)| t == claim_type && levels.contains(&v.as_str()))
    }

    /// C# `GetUserId`: `sub` (or the mapped name identifier). Present but empty is still `Some("")`.
    pub fn user_id(&self) -> Option<&str> {
        self.find_first("sub").or_else(|| self.find_first(NAME_IDENTIFIER))
    }

    /// C# `GetClientId`: the requesting app (`client_id`), present in every IdentityServer access token.
    pub fn client_id(&self) -> Option<&str> {
        self.find_first("client_id")
    }

    /// C# `GetUserFullName`: `"{given_name} {family_name}"` trimmed, `None` when blank.
    pub fn full_name(&self) -> Option<String> {
        let first = self
            .find_first(GIVEN_NAME)
            .or_else(|| self.find_first("given_name"))
            .unwrap_or_default();
        let last = self
            .find_first(SURNAME)
            .or_else(|| self.find_first("family_name"))
            .unwrap_or_default();
        let full = format!("{first} {last}").trim().to_owned();
        (!full.is_empty()).then_some(full)
    }

    /// `LeoHRManage` read, write or read-write.
    pub fn can_read_manage(&self) -> bool {
        self.has_access(CLAIM_MANAGE, ANY_ACCESS)
    }

    /// `LeoHRManage` write or read-write.
    pub fn can_write_manage(&self) -> bool {
        self.has_access(CLAIM_MANAGE, WRITE_ACCESS)
    }

    /// `LeoHRManage` read-write.
    pub fn can_manage_admin(&self) -> bool {
        self.has_access(CLAIM_MANAGE, READ_WRITE)
    }

    /// `LeoHROnboarding` read, write or read-write.
    pub fn can_read_onboarding(&self) -> bool {
        self.has_access(CLAIM_ONBOARDING, ANY_ACCESS)
    }

    /// `LeoHROnboarding` write or read-write.
    pub fn can_write_onboarding(&self) -> bool {
        self.has_access(CLAIM_ONBOARDING, WRITE_ACCESS)
    }

    /// `LeoHROnboarding` read-write (onboarding admin).
    pub fn is_onboarding_admin(&self) -> bool {
        self.has_access(CLAIM_ONBOARDING, READ_WRITE)
    }

    /// C# `[OwnerOrManager]`: managers pass (`read_only` also lets `LeoHRManage` read through); otherwise the
    /// route's employee id must be the caller's own id. Fails with an empty 403 (`ForbidResult`).
    pub fn owner_or_manager(&self, employee_id: &str, read_only: bool) -> Result<(), AppError> {
        if if read_only {
            self.can_read_manage()
        } else {
            self.can_write_manage()
        } {
            return Ok(());
        }
        match self.user_id() {
            Some(id) if !id.is_empty() && !employee_id.is_empty() && id == employee_id => Ok(()),
            _ => Err(AppError::Forbid),
        }
    }
}

/// The result of authenticating a request, stored in the request extensions by [`authenticate`].
#[derive(Debug, Clone)]
pub enum AuthState {
    /// No credentials were sent.
    Anonymous,
    /// Credentials were sent but rejected (bad signature, expired, unreachable authority, …).
    Failed,
    /// A valid caller.
    Authenticated(CurrentUser),
}

impl AuthState {
    /// The caller, when authenticated.
    pub fn user(&self) -> Option<&CurrentUser> {
        match self {
            Self::Authenticated(user) => Some(user),
            _ => None,
        }
    }

    /// ASP.NET's fallback policy for requests that reach no endpoint: 401 when not signed in, 403 without a
    /// user id, otherwise `None` (the caller answers 404).
    pub fn fallback_policy_error(&self) -> Option<AppError> {
        match self.user() {
            None => Some(AppError::Unauthorized),
            Some(user) if user.user_id().is_none() => Some(AppError::Forbid),
            Some(_) => None,
        }
    }
}

/// Turns request headers into an [`AuthState`].
#[async_trait]
pub trait Authenticator: Send + Sync + 'static {
    /// Authenticates one request.
    async fn authenticate(&self, headers: &HeaderMap) -> AuthState;

    /// The `WWW-Authenticate` header of a 401 for this state (JwtBearer: `Bearer`), if any.
    fn challenge(&self, _state: &AuthState) -> Option<HeaderValue> {
        None
    }
}

/// Middleware: authenticates every request, stores the [`AuthState`], adds the challenge header to 401s and
/// applies ASP.NET's fallback policy to "method not allowed" answers (a 405 needs a signed-in caller).
pub async fn authenticate(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let auth = state.authenticator.authenticate(request.headers()).await;
    request.extensions_mut().insert(auth.clone());
    let mut response = next.run(request).await;
    if response.status() == StatusCode::METHOD_NOT_ALLOWED
        && let Some(error) = auth.fallback_policy_error()
    {
        response = error.into_response();
    }
    if response.status() == StatusCode::UNAUTHORIZED
        && !response.headers().contains_key(header::WWW_AUTHENTICATE)
        && let Some(challenge) = state.authenticator.challenge(&auth)
    {
        response.headers_mut().insert(header::WWW_AUTHENTICATE, challenge);
    }
    response
}

/// Route layer for every slice router: no route answers an anonymous caller (C# `FallbackPolicy` + every policy
/// starts with `RequireAuthenticatedUser`). The policy extractor then decides 403.
pub async fn require_authenticated(request: Request, next: Next) -> Response {
    match request.extensions().get::<AuthState>() {
        Some(AuthState::Authenticated(_)) => next.run(request).await,
        _ => AppError::Unauthorized.into_response(),
    }
}

/// The state stored by [`authenticate`] (anonymous when the middleware did not run).
pub fn auth_state(extensions: &axum::http::Extensions) -> AuthState {
    extensions.get::<AuthState>().cloned().unwrap_or(AuthState::Anonymous)
}
