//! Thin handlers of `EmployeeActivitiesController` and `IntegrationsController`: extract → one service call → response.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use leohr_core::auth::{Authorized, RequireIntegrations, policy};
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{ActivityCategory, EmployeeActivityStatus};
use leohr_core::extract::{IntRoute, QueryParams, bind_int};
use leohr_core::json::{self, BaseUrl, Json, JsonBody};
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{
    ApproveEmployeeActivityRequest, CreateEmployeeActivityRequest, EmployeeActivityDto, IntegrationActivityDto,
    IntegrationEmployeeActivitiesFilter, IntegrationEmployeeActivityDto, PlannedActivityDto, PlannedActivityFilter,
    RecordEmployeeActivityRequest, SelfReportRequest, UpdateEmployeeActivityRequest,
    UpdateIntegrationEmployeeActivityRequest, UpdatePlannedDateRequest,
};
use super::internal::access::OwnerOrManager;
use super::{integrations, service};

/// `GET api/employees/{employeeId}/activities?status=` — `[OwnerOrManager(ReadOnly = true)]`.
pub async fn get_all(
    access: OwnerOrManager<true>,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmployeeActivityDto>>> {
    let status: Option<EmployeeActivityStatus> = q.optional("status");
    q.finish()?;
    service::get_all(&state, &lookup, &access.employee_id, status)
        .await
        .map(Json)
}

/// `GET api/employees/{employeeId}/activities/{id}` — `[OwnerOrManager(ReadOnly = true)]`; bare 404 when missing.
pub async fn get_by_id(
    access: OwnerOrManager<true>,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    Path((_, id)): Path<(String, String)>,
) -> AppResult<Json<EmployeeActivityDto>> {
    let id = bind_int("id", &id)?;
    service::get_by_id(&state, &lookup, &access.employee_id, id)
        .await?
        .map(Json)
        .ok_or(leohr_core::AppError::NotFoundProblem)
}

/// `POST api/employees/{employeeId}/activities` — `[OwnerOrManager]`; 201 with the record.
pub async fn create(
    access: OwnerOrManager<false>,
    State(state): State<AppState>,
    base: BaseUrl,
    JsonBody(request): JsonBody<CreateEmployeeActivityRequest>,
) -> AppResult<Response> {
    let dto = service::create(&state, &access.user, &access.employee_id, request).await?;
    let location = format!(
        "/api/employees/{}/activities/{}",
        encode_segment(&access.employee_id),
        dto.id
    );
    Ok(json::created(&base, &location, dto))
}

/// `PUT api/employees/{employeeId}/activities/{id}` — `[OwnerOrManager]`.
pub async fn update(
    access: OwnerOrManager<false>,
    State(state): State<AppState>,
    Path((_, id)): Path<(String, String)>,
    JsonBody(request): JsonBody<UpdateEmployeeActivityRequest>,
) -> AppResult<Json<EmployeeActivityDto>> {
    let id = bind_int("id", &id)?;
    service::update(&state, &access.user, &access.employee_id, id, request)
        .await
        .map(Json)
}

/// `PUT api/employees/{employeeId}/activities/{id}/self-report` — `[OwnerOrManager]`.
pub async fn self_report(
    access: OwnerOrManager<false>,
    State(state): State<AppState>,
    Path((_, id)): Path<(String, String)>,
    JsonBody(request): JsonBody<SelfReportRequest>,
) -> AppResult<Json<EmployeeActivityDto>> {
    let id = bind_int("id", &id)?;
    service::self_report(&state, &access.user, &access.employee_id, id, request)
        .await
        .map(Json)
}

/// `PUT api/employees/{employeeId}/activities/{id}/approve` — `Manage`.
pub async fn approve(
    user: Authorized<(policy::Default, policy::Manage)>,
    State(state): State<AppState>,
    Path((employee_id, id)): Path<(String, String)>,
    JsonBody(request): JsonBody<ApproveEmployeeActivityRequest>,
) -> AppResult<Json<EmployeeActivityDto>> {
    let id = bind_int("id", &id)?;
    service::approve(&state, &user, &employee_id, id, request)
        .await
        .map(Json)
}

/// `DELETE api/employees/{employeeId}/activities/{id}` — `[OwnerOrManager]`; 204.
pub async fn delete(
    access: OwnerOrManager<false>,
    State(state): State<AppState>,
    Path((_, id)): Path<(String, String)>,
) -> AppResult<NoContent> {
    let id = bind_int("id", &id)?;
    service::delete(&state, &access.user, &access.employee_id, id).await?;
    Ok(NoContent)
}

/// `GET api/planned-activities` — `ManageRead`; every employee's planned records.
pub async fn get_planned(
    _: Authorized<(policy::Default, policy::ManageRead)>,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<PlannedActivityDto>>> {
    let filter = PlannedActivityFilter {
        search_term: q.property("SearchTerm"),
        hr_managers: q.property_list("HrManagers"),
        categories: q.property_list::<ActivityCategory>("Categories"),
    };
    q.finish()?;
    service::get_planned(&state, &lookup, filter).await.map(Json)
}

/// `PATCH api/employees/{employeeId}/activities/{id}/planned-date` — `ManageAdmin`; 204.
pub async fn update_planned_date(
    user: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    Path((employee_id, id)): Path<(String, String)>,
    JsonBody(request): JsonBody<UpdatePlannedDateRequest>,
) -> AppResult<NoContent> {
    let id = bind_int("id", &id)?;
    let planned_at = request.planned_at.unwrap_or_default();
    service::update_planned_date(&state, &user, &employee_id, id, planned_at).await?;
    Ok(NoContent)
}

/// `GET api/integrations/activities` — `Integrations`.
pub async fn get_integration_activities(
    _: RequireIntegrations,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<IntegrationActivityDto>>> {
    integrations::get_activities(&state).await.map(Json)
}

/// `POST api/integrations/employee-activities` — `Integrations`; 201 without a body.
pub async fn record_employee_activity(
    user: RequireIntegrations,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<RecordEmployeeActivityRequest>,
) -> AppResult<Response> {
    integrations::record_employee_activity(&state, &lookup, &user, request).await?;
    Ok(StatusCode::CREATED.into_response())
}

/// `GET api/integrations/employee-activities?employeeId=&activityId=&accomplishedOn=` — `Integrations`.
pub async fn get_integration_employee_activities(
    user: RequireIntegrations,
    State(state): State<AppState>,
    mut q: QueryParams,
) -> AppResult<Json<Vec<IntegrationEmployeeActivityDto>>> {
    let employee_id: Option<String> = q.property("EmployeeId");
    let activity_id: Option<i32> = q.property("ActivityId");
    let accomplished_on: Option<NaiveDate> = q.property("AccomplishedOn");
    let mut errors = q.into_errors();
    if employee_id.as_deref().is_none_or(|id| id.trim().is_empty()) {
        errors.add("EmployeeId", "The EmployeeId field is required.");
    }
    errors.into_result()?;
    let filter = IntegrationEmployeeActivitiesFilter {
        employee_id: employee_id.unwrap_or_default(),
        activity_id,
        accomplished_on,
    };
    integrations::get_employee_activities(&state, &user, filter)
        .await
        .map(Json)
}

/// `PUT api/integrations/employee-activities/{id:int}` — `Integrations`; 204.
pub async fn update_integration_employee_activity(
    user: RequireIntegrations,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<UpdateIntegrationEmployeeActivityRequest>,
) -> AppResult<NoContent> {
    integrations::update_employee_activity(&state, &user, id, request).await?;
    Ok(NoContent)
}

// ASP.NET escapes route values in generated links (`CreatedAtAction`); unreserved characters stay as they are.
fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::encode_segment;

    #[test]
    fn route_values_are_escaped_like_link_generation() {
        assert_eq!(encode_segment("test-1a2b_c.d~e"), "test-1a2b_c.d~e");
        assert_eq!(encode_segment("a b/ü"), "a%20b%2F%C3%BC");
    }
}
