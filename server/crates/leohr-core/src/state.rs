//! [`AppState`] — what every handler, service and job gets (the C# DI container, made explicit).

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use sqlx::PgPool;

use crate::auth::Authenticator;
use crate::config::Settings;
use crate::email::{EmailService, EmailTransport};
use crate::employees::{EmployeeApiClient, EmployeeLookup};
use crate::features::FeatureFlags;
use crate::ports::Ports;

/// Shared application state; cheap to clone (everything is behind `Arc`/pool handles).
#[derive(Clone)]
pub struct AppState {
    /// The LeoHR database.
    pub db: PgPool,
    /// Bound configuration.
    pub settings: Arc<Settings>,
    /// Feature flags (`FeatureManagement`).
    pub features: FeatureFlags,
    /// Employee API (cached in production, fake in tests).
    pub employee_api: Arc<dyn EmployeeApiClient>,
    /// Email transport (SMTP in production, recording in tests).
    pub email: Arc<dyn EmailTransport>,
    /// Request authentication (JWT in production, `X-Test-User` in tests).
    pub authenticator: Arc<dyn Authenticator>,
    /// Cross-slice ports.
    pub ports: Ports,
}

impl AppState {
    /// A fresh per-request/per-run employee lookup.
    pub fn employee_lookup(&self) -> EmployeeLookup {
        EmployeeLookup::new(self.employee_api.clone())
    }

    /// An email service sharing the caller's employee lookup.
    pub fn email_service(&self, lookup: &EmployeeLookup) -> EmailService {
        EmailService::new(self.db.clone(), self.email.clone(), lookup.clone())
    }
}

/// Handlers can take `lookup: EmployeeLookup` directly: one lookup per request.
impl FromRequestParts<AppState> for EmployeeLookup {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(_parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        Ok(state.employee_lookup())
    }
}
