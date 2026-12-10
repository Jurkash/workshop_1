//! The `OnboardingSettings` slice — port of C# `LeoHR.Server/Features/OnboardingSettings/`
//! (`OnboardingSettingsController`): role defaults, allowed responsible positions (admins only), reminders and
//! phases. Also owns the `OnboardingCandidates` port.

mod dto;
mod handlers;
mod internal;
pub(crate) mod ports;
mod service;

use axum::Router;
use axum::routing::get;
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/onboarding/settings/responsible-roles",
            get(handlers::get_responsible_roles).put(handlers::save_responsible_roles),
        )
        .route(
            "/api/onboarding/settings/responsible-roles/options",
            get(handlers::get_template_role_options),
        )
        .route(
            "/api/onboarding/settings/responsible-positions",
            get(handlers::get_responsible_positions).put(handlers::save_responsible_positions),
        )
        .route(
            "/api/onboarding/settings/reminders",
            get(handlers::get_reminders).put(handlers::save_reminders),
        )
        .route(
            "/api/onboarding/settings/phases",
            get(handlers::get_phases).put(handlers::save_phases),
        )
}
