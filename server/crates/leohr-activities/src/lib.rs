//! Activities: the C# slices `Features/Activities` and `Features/EmployeeActivities` (incl. `IntegrationsController`).
//!
//! What the app takes from this crate:
//!
//! * [`router()`] — every route of the crate's slices, already behind sign-in;
//! * [`ports::PromotionActivitiesService`], [`ports::ActivityVersionsService`] — its implementations of the cross-slice ports (`leohr_core::ports`).
//!
//! Layout and conventions: `server/ARCHITECTURE.md`. One module per C# slice; slices never call each other.
#![forbid(unsafe_code)]

pub mod activities;
pub mod employee_activities;
pub mod ports;

use axum::Router;
use leohr_core::AppState;

/// All routes of this crate. Every route requires a signed-in caller; handlers add their policy.
pub fn router() -> Router<AppState> {
    leohr_core::http::authenticated(
        Router::new()
            .merge(activities::router())
            .merge(employee_activities::router()),
    )
}
