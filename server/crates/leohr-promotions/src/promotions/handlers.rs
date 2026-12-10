//! Thin handlers of the `Promotions` slice (C# `PromotionsController`): policy, binding, one service call.

use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::response::Response;
use leohr_core::auth::{Authorized, RequireDefault, policy};
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::PromotionStatus;
use leohr_core::extract::{IntRoute, QueryParams, int_constraint};
use leohr_core::json::{Json, JsonBody, ok_or_no_content};
use leohr_core::paging::{BaseFilter, PagedResult};
use leohr_core::{AppError, AppResult, AppState, NoContent};

use super::dto::{
    AddActivitiesResult, AddActivityRequest, ApproveActivityRequest, CreatePromotionRequest, EmailRecipientsDto,
    EmployeeLevelDto, PendingApprovalDto, PromotionActivityDto, PromotionDetailDto, PromotionDto,
    PromotionTargetLevelsDto, SendPromotionRequest, SetCriterionRequest, UpdatePromotionRequest,
};
use super::internal::body::{ActivityIdsBody, OptionalJsonBody};
use super::service::{self, PromotionFilter};

type RequireManage = Authorized<(policy::Default, policy::Manage)>;

/// `{id:int}/activities/{employeeActivityId:int}`.
pub(super) struct ActivityRoute {
    id: i32,
    employee_activity_id: i32,
}

impl<S: Send + Sync> FromRequestParts<S> for ActivityRoute {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path((id, employee_activity_id)) = Path::<(String, String)>::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::NoEndpoint)?;
        Ok(Self {
            id: int_constraint(&id)?,
            employee_activity_id: int_constraint(&employee_activity_id)?,
        })
    }
}

pub(super) async fn get_all(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<PagedResult<PromotionDto>>> {
    let filter = PromotionFilter {
        status: q.property::<PromotionStatus>("Status"),
        has_pending_activities: q.property::<bool>("HasPendingActivities").unwrap_or(false),
        hr_managers: q.property_list("HrManagers"),
        employee_id: q.property("EmployeeId"),
        base: BaseFilter::bind(&mut q),
    };
    q.finish()?;
    service::get_all(&state, &lookup, &user, filter).await.map(Json)
}

pub(super) async fn create(
    user: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<CreatePromotionRequest>,
) -> AppResult<Json<PromotionDto>> {
    service::create(&state, &lookup, &user, request).await.map(Json)
}

pub(super) async fn get_detail(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<Json<PromotionDetailDto>> {
    service::get_detail(&state, &lookup, &user, id).await.map(Json)
}

pub(super) async fn get_active(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<PromotionDetailDto>> {
    service::get_detail_for_current_user(&state, &lookup, &user)
        .await
        .map(Json)
}

pub(super) async fn get_my_level(user: RequireDefault, lookup: EmployeeLookup) -> AppResult<Json<EmployeeLevelDto>> {
    service::get_current_user_level(&lookup, &user).await.map(Json)
}

pub(super) async fn get_active_for_employee(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    Path(employee_id): Path<String>,
) -> AppResult<Response> {
    service::get_active_detail_for_employee(&state, &lookup, &user, &employee_id)
        .await
        .map(ok_or_no_content)
}

pub(super) async fn get_by_company_id(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    Path(company_id): Path<String>,
) -> AppResult<Response> {
    service::get_by_company_id(&state, &lookup, &user, &company_id)
        .await
        .map(ok_or_no_content)
}

pub(super) async fn get_target_levels(
    _: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<PromotionTargetLevelsDto>> {
    let employee_id: Option<String> = q.required("employeeId");
    q.finish()?;
    service::get_target_levels(&state, &lookup, &employee_id.unwrap_or_default())
        .await
        .map(Json)
}

pub(super) async fn get_pending_approvals(
    _: Authorized<(policy::Default, policy::ManageRead)>,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<PendingApprovalDto>>> {
    let hr_managers: Vec<String> = q.list("hrManagers");
    q.finish()?;
    service::get_pending_approvals(&state, &lookup, &hr_managers)
        .await
        .map(Json)
}

pub(super) async fn update(
    user: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<UpdatePromotionRequest>,
) -> AppResult<NoContent> {
    service::update(&state, &lookup, &user, id, request).await
}

pub(super) async fn get_email_recipients(
    _: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<Json<EmailRecipientsDto>> {
    service::get_email_recipients(&state, &lookup, id).await.map(Json)
}

pub(super) async fn send(
    user: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    OptionalJsonBody(request): OptionalJsonBody<SendPromotionRequest>,
) -> AppResult<NoContent> {
    service::send_promotion_email(&state, &lookup, &user, id, request.unwrap_or_default()).await
}

pub(super) async fn set_criterion(
    user: RequireManage,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<SetCriterionRequest>,
) -> AppResult<NoContent> {
    service::set_criterion(&state, &user, id, request).await
}

pub(super) async fn verify_criteria(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<NoContent> {
    service::verify_criteria(&state, &lookup, &user, id).await
}

pub(super) async fn add_activity(
    user: RequireDefault,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<AddActivityRequest>,
) -> AppResult<Json<PromotionActivityDto>> {
    service::add_activity(&state, &user, id, request).await.map(Json)
}

pub(super) async fn add_activities(
    user: RequireDefault,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    ActivityIdsBody(activity_ids): ActivityIdsBody,
) -> AppResult<Json<AddActivitiesResult>> {
    service::add_activities(&state, &user, id, activity_ids).await.map(Json)
}

pub(super) async fn remove_activity(
    user: RequireDefault,
    State(state): State<AppState>,
    route: ActivityRoute,
) -> AppResult<NoContent> {
    service::remove_activity(&state, &user, route.id, route.employee_activity_id).await
}

pub(super) async fn approve_activity(
    user: RequireManage,
    State(state): State<AppState>,
    route: ActivityRoute,
    JsonBody(request): JsonBody<ApproveActivityRequest>,
) -> AppResult<NoContent> {
    let accomplished_on = request
        .accomplished_on
        .ok_or_else(|| AppError::internal("AccomplishedOn passed validation without a value"))?;
    service::approve_activity(
        &state,
        &user,
        route.id,
        route.employee_activity_id,
        accomplished_on,
        request.approved_by_id.as_deref(),
    )
    .await
}

pub(super) async fn revert_activity_approval(
    user: RequireManage,
    State(state): State<AppState>,
    route: ActivityRoute,
) -> AppResult<NoContent> {
    service::revert_activity_approval(&state, &user, route.id, route.employee_activity_id).await
}
