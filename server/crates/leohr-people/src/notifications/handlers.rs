//! Thin handlers of `NotificationsController` (controller policy `Integrations`: machine clients only).

use axum::extract::State;
use axum::http::StatusCode;
use leohr_core::auth::RequireIntegrations;
use leohr_core::employees::EmployeeLookup;
use leohr_core::json::JsonBody;
use leohr_core::{AppResult, AppState};

use super::dto::EmployeeEventRequest;
use super::service;

/// `POST /api/integrations/events` — 202 once the email is sent.
pub async fn report_employee_event(
    _: RequireIntegrations,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<EmployeeEventRequest>,
) -> AppResult<StatusCode> {
    service::handle_employee_event(&state, &lookup, &request).await?;
    Ok(StatusCode::ACCEPTED)
}
