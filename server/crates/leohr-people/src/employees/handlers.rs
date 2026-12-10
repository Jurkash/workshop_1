//! Thin handlers of `EmployeesController` (controller policy `ManageRead`).

use axum::extract::{Path, State};
use leohr_core::auth::RequireManageRead;
use leohr_core::auth::policy::{self, Authorized};
use leohr_core::employees::EmployeeLookup;
use leohr_core::extract::QueryParams;
use leohr_core::json::{Json, JsonBody};
use leohr_core::paging::PagedResult;
use leohr_core::{AppError, AppResult, AppState, NoContent};

use super::dto::{
    EmployeeDto, EmployeeFilter, EmployeeFilterOptionsDto, EmployeeHistoryEventDto, EmployeeProjectsDto,
    UpdatePdpUrlRequest,
};
use super::service;

/// `GET /api/employees` — every active employee, unfiltered (the birthdays page reads this too).
pub async fn get_active(_: RequireManageRead, lookup: EmployeeLookup) -> AppResult<Json<Vec<EmployeeDto>>> {
    service::get_active(&lookup).await.map(Json)
}

/// `GET /api/employees/search` — filtered and paged server-side; the client infinite-scrolls through pages.
pub async fn search(
    _: RequireManageRead,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<PagedResult<EmployeeDto>>> {
    let filter = EmployeeFilter::bind(&mut q);
    q.finish()?;
    service::search(&state, &lookup, &filter).await.map(Json)
}

/// `GET /api/employees/filter-options`.
pub async fn get_filter_options(
    _: RequireManageRead,
    lookup: EmployeeLookup,
) -> AppResult<Json<EmployeeFilterOptionsDto>> {
    service::get_filter_options(&lookup).await.map(Json)
}

/// `GET /api/employees/{id}` — bare 404 for leavers and unknown ids.
pub async fn get_by_id(
    _: RequireManageRead,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    Path(id): Path<String>,
) -> AppResult<Json<EmployeeDto>> {
    service::get_by_id(&state, &lookup, &id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFoundProblem)
}

/// `GET /api/employees/{id}/history?userId=` — `userId` is the viewer whose history settings apply.
pub async fn get_history(
    _: RequireManageRead,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    Path(id): Path<String>,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmployeeHistoryEventDto>>> {
    let viewer_id: Option<String> = q.optional("userId");
    q.finish()?;
    service::get_history(&state, &lookup, &id, viewer_id.as_deref())
        .await
        .map(Json)
}

/// `GET /api/employees/projects?userIds=…`.
pub async fn get_projects(
    _: RequireManageRead,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmployeeProjectsDto>>> {
    let user_ids: Vec<String> = q.list("userIds");
    q.finish()?;
    service::get_projects_for_users(&lookup, &user_ids).await.map(Json)
}

/// `GET /api/employees/seniorities`.
pub async fn get_seniorities(_: RequireManageRead, lookup: EmployeeLookup) -> AppResult<Json<Vec<String>>> {
    service::get_levels(&lookup).await.map(Json)
}

/// `PUT /api/employees/{id}/pdp-url` — controller `ManageRead` and action `Manage`.
pub async fn update_pdp_url(
    _: Authorized<(policy::ManageRead, policy::Manage)>,
    State(state): State<AppState>,
    Path(id): Path<String>,
    JsonBody(request): JsonBody<UpdatePdpUrlRequest>,
) -> AppResult<NoContent> {
    service::update_pdp_url(&state, &id, request.pdp_url.as_deref()).await?;
    Ok(NoContent)
}
