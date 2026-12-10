//! People & admin: the C# slices `Features/Employees`, `Features/Notifications`, `Features/EmailTemplates` and
//! `Features/AppSettings`.
//!
//! What the app takes from this crate:
//!
//! * [`router()`] — every route of the crate's slices, already behind sign-in;
//! * [`ports::EmployeeLevelStartService`] — its implementations of the cross-slice ports (`leohr_core::ports`).
//!
//! Layout and conventions: `server/ARCHITECTURE.md`. One module per C# slice; slices never call each other.
#![forbid(unsafe_code)]

pub mod app_settings;
pub mod email_templates;
pub mod employees;
pub mod notifications;
pub mod ports;

use axum::Router;
use leohr_core::AppState;

/// All routes of this crate. Every route requires a signed-in caller; handlers add their policy.
pub fn router() -> Router<AppState> {
    leohr_core::http::authenticated(
        Router::new()
            .merge(employees::router())
            .merge(notifications::router())
            .merge(email_templates::router())
            .merge(app_settings::router()),
    )
}
