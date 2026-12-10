//! Onboarding setup: the C# slices `Features/OnboardingTypes`, `Features/OnboardingTemplates` and
//! `Features/OnboardingSettings`.
//!
//! What the app takes from this crate:
//!
//! * [`router()`] — every route of the crate's slices, already behind sign-in;
//! * [`ports::OnboardingCandidatesService`], [`ports::OnboardingTypeArchiveService`] — its implementations of the cross-slice ports (`leohr_core::ports`).
//!
//! Layout and conventions: `server/ARCHITECTURE.md`. One module per C# slice; slices never call each other.
#![forbid(unsafe_code)]

pub mod onboarding_settings;
pub mod onboarding_templates;
pub mod onboarding_types;
pub mod ports;
mod text;

use axum::Router;
use leohr_core::AppState;

/// All routes of this crate. Every route requires a signed-in caller; handlers add their policy.
pub fn router() -> Router<AppState> {
    leohr_core::http::authenticated(
        Router::new()
            .merge(onboarding_types::router())
            .merge(onboarding_templates::router())
            .merge(onboarding_settings::router()),
    )
}
