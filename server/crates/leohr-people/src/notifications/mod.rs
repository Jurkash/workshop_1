//! The `Notifications` slice — port of C# `LeoHR.Server/Features/Notifications/` (`NotificationsController`,
//! `NotificationsService`).
//!
//! Other internal apps (e.g. the English app) report employee events with a client-credentials token holding the
//! `leohr.integrations` scope; LeoHR emails the employee from the event type's HR-editable template.

mod dto;
mod handlers;
mod service;

use axum::Router;
use axum::routing::post;
use leohr_core::AppState;

pub use dto::{EmployeeEventRequest, EmployeeEventType, EventParameters};
pub use service::handle_employee_event;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new().route("/api/integrations/events", post(handlers::report_employee_event))
}
