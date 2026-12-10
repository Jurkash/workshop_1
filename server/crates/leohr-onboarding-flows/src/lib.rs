//! Onboarding flows: the C# slice `Features/OnboardingFlows` (flows and tasks).
//!
//! What the app takes from this crate:
//!
//! * [`router()`] — every route of the crate's slices, already behind sign-in;
//! * [`ports::OnboardingFlowWarningsService`] — its implementations of the cross-slice ports (`leohr_core::ports`).
//!
//! Layout and conventions: `server/ARCHITECTURE.md`. One module per C# slice; slices never call each other.
#![forbid(unsafe_code)]

pub mod onboarding_flows;
pub mod ports;

use axum::Router;
use leohr_core::AppState;

/// All routes of this crate. Every route requires a signed-in caller; handlers add their policy.
pub fn router() -> Router<AppState> {
    leohr_core::http::authenticated(Router::new().merge(onboarding_flows::router()))
}
