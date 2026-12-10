//! `X-Test-User` authentication (C# `TestAuthHandler`): the header describes the caller, the real policies judge.

use async_trait::async_trait;
use axum::http::HeaderMap;
use leohr_core::auth::{AuthState, Authenticator, CLAIM_MANAGE, CLAIM_ONBOARDING, CurrentUser, SCOPE_INTEGRATIONS};

/// The header name.
pub const TEST_USER_HEADER: &str = "X-Test-User";

/// Claim values IdentityServer issues for `LeoHRManage` / `LeoHROnboarding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// No claim.
    #[default]
    None = 0,
    /// `1`.
    Read = 1,
    /// `2`.
    Write = 2,
    /// `3`.
    ReadWrite = 3,
}

impl Access {
    fn from_number(n: &str) -> Option<Self> {
        Some(match n.trim() {
            "0" => Self::None,
            "1" => Self::Read,
            "2" => Self::Write,
            "3" => Self::ReadWrite,
            _ => return None,
        })
    }
}

/// A test caller (C# `TestUser`); header form `{Id};{Manage};{Onboarding};{Integrations}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestUser {
    /// `sub`.
    pub id: String,
    /// `LeoHRManage`.
    pub manage: Access,
    /// `LeoHROnboarding`.
    pub onboarding: Access,
    /// `scope=leohr.integrations`.
    pub integrations: bool,
}

impl TestUser {
    /// An employee without HR claims.
    pub fn employee(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            manage: Access::None,
            onboarding: Access::None,
            integrations: false,
        }
    }

    /// Promotions HR admin (`LeoHRManage` read-write).
    pub fn hr_admin(id: impl Into<String>) -> Self {
        Self {
            manage: Access::ReadWrite,
            ..Self::employee(id)
        }
    }

    /// Onboarding admin (`LeoHROnboarding` read-write).
    pub fn onboarding_admin(id: impl Into<String>) -> Self {
        Self {
            onboarding: Access::ReadWrite,
            ..Self::employee(id)
        }
    }

    /// Onboarding HR (`LeoHROnboarding` write).
    pub fn onboarding_writer(id: impl Into<String>) -> Self {
        Self {
            onboarding: Access::Write,
            ..Self::employee(id)
        }
    }

    /// A service client such as the English app: the integrations scope, no person claims.
    pub fn integration_client(id: impl Into<String>) -> Self {
        Self {
            integrations: true,
            ..Self::employee(id)
        }
    }

    /// The header value.
    pub fn to_header(&self) -> String {
        let integrations = if self.integrations { "True" } else { "False" };
        format!(
            "{};{};{};{integrations}",
            self.id, self.manage as i32, self.onboarding as i32
        )
    }

    /// Parses the header value.
    pub fn from_header(header: &str) -> Option<Self> {
        let parts: Vec<&str> = header.split(';').collect();
        let [id, manage, onboarding, integrations] = parts.as_slice() else {
            return None;
        };
        Some(Self {
            id: (*id).to_owned(),
            manage: Access::from_number(manage)?,
            onboarding: Access::from_number(onboarding)?,
            integrations: match integrations.trim() {
                t if t.eq_ignore_ascii_case("true") => true,
                t if t.eq_ignore_ascii_case("false") => false,
                _ => return None,
            },
        })
    }

    /// The claims the C# `TestAuthHandler` issues for this user.
    pub fn claims(&self) -> Vec<(String, String)> {
        let mut claims = vec![("sub".to_owned(), self.id.clone())];
        if self.manage != Access::None {
            claims.push((CLAIM_MANAGE.to_owned(), (self.manage as i32).to_string()));
        }
        if self.onboarding != Access::None {
            claims.push((CLAIM_ONBOARDING.to_owned(), (self.onboarding as i32).to_string()));
        }
        if self.integrations {
            claims.push(("scope".to_owned(), SCOPE_INTEGRATIONS.to_owned()));
        }
        claims
    }
}

/// Authenticates from `X-Test-User`; no header means anonymous, a malformed one is rejected.
#[derive(Debug, Clone, Copy, Default)]
pub struct HeaderAuthenticator;

#[async_trait]
impl Authenticator for HeaderAuthenticator {
    async fn authenticate(&self, headers: &HeaderMap) -> AuthState {
        let Some(value) = headers.get(TEST_USER_HEADER) else {
            return AuthState::Anonymous;
        };
        match value.to_str().ok().and_then(TestUser::from_header) {
            Some(user) => AuthState::Authenticated(CurrentUser::new(user.claims())),
            None => AuthState::Failed,
        }
    }
}
