//! Thin handlers of C# `OnboardingFlowsController` and `OnboardingTasksController`: policy, binding, one service
//! call.

use axum::extract::State;
use leohr_core::auth::policy::{self, Authorized, RequireDefault, RequireOnboardingWrite};
use leohr_core::employees::EmployeeLookup;
use leohr_core::extract::{IntRoute, QueryParams};
use leohr_core::json::{Json, JsonBody};
use leohr_core::onboarding::{EmployeeCandidateDto, ResponsibleCandidateDto};
use leohr_core::paging::PagedResult;
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{
    ApplyRecheckRequest, ApplyRecheckResultDto, AssignTaskRequest, ChangeResponsibleRequest,
    CreateOnboardingFlowRequest, OnboardingFlowDto, RecheckAssignmentDto, UnassignedTaskDto,
};
use super::task_dto::{
    OnboardingTaskDetailDto, OnboardingTaskFilter, OnboardingTaskFlowDto, OnboardingTasksSummaryDto,
    UpdateTaskFieldsRequest,
};
use super::{service, task_service};

/// Controller `OnboardingWrite` + action `OnboardingAdmin`.
type RequireFlowsAdmin = Authorized<(policy::OnboardingWrite, policy::OnboardingAdmin)>;
/// Controller `[Authorize]` + action `OnboardingTasks`.
type RequireTasks = Authorized<(policy::Default, policy::OnboardingTasks)>;

/// `GET /api/onboarding/flows`.
pub async fn get_all(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<OnboardingFlowDto>>> {
    service::get_all(&state, &lookup).await.map(Json)
}

/// `GET /api/onboarding/flows/{id:int}`.
pub async fn get_by_id(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<Json<OnboardingFlowDto>> {
    service::get_by_id(&state, &lookup, id).await.map(Json)
}

/// `PUT /api/onboarding/flows/{id:int}/responsible`.
pub async fn change_responsible(
    user: RequireFlowsAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<ChangeResponsibleRequest>,
) -> AppResult<NoContent> {
    service::change_responsible(&state, &lookup, &user, id, request).await?;
    Ok(NoContent)
}

/// `GET /api/onboarding/flows/responsible-candidates`.
pub async fn get_responsible_candidates(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<ResponsibleCandidateDto>>> {
    service::responsible_candidates(&state, &lookup).await.map(Json)
}

/// `GET /api/onboarding/flows/assignee-candidates?roleKey=`.
pub async fn get_assignee_candidates(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmployeeCandidateDto>>> {
    let role_key: Option<String> = q.optional("roleKey");
    q.finish()?;
    service::assignee_candidates(&state, &lookup, role_key.as_deref())
        .await
        .map(Json)
}

/// `GET /api/onboarding/flows/unassigned-tasks`.
pub async fn get_unassigned_tasks(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<UnassignedTaskDto>>> {
    service::get_unassigned_tasks(&state).await.map(Json)
}

/// `GET /api/onboarding/flows/unassigned-tasks/recheck`.
pub async fn preview_recheck(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<RecheckAssignmentDto>>> {
    service::preview_recheck(&state, &lookup).await.map(Json)
}

/// `POST /api/onboarding/flows/unassigned-tasks/recheck`.
pub async fn apply_recheck(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<ApplyRecheckRequest>,
) -> AppResult<Json<ApplyRecheckResultDto>> {
    service::apply_recheck(&state, &lookup, &user, request).await.map(Json)
}

/// `PUT /api/onboarding/flows/tasks/{taskId:int}/assignee`.
pub async fn assign_task(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(task_id): IntRoute,
    JsonBody(request): JsonBody<AssignTaskRequest>,
) -> AppResult<NoContent> {
    service::assign_task(&state, &lookup, &user, task_id, request).await?;
    Ok(NoContent)
}

/// `POST /api/onboarding/flows`.
pub async fn create(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<CreateOnboardingFlowRequest>,
) -> AppResult<Json<OnboardingFlowDto>> {
    service::create_flow(&state, &lookup, &user, request).await.map(Json)
}

/// `GET /api/onboarding/tasks/has-any`.
pub async fn has_assigned_tasks(user: RequireDefault, State(state): State<AppState>) -> AppResult<Json<bool>> {
    task_service::has_assigned_tasks(&state, &user).await.map(Json)
}

/// `GET /api/onboarding/tasks` (`[FromQuery] OnboardingTaskFilterModel`).
pub async fn get_my_tasks(
    user: RequireTasks,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<PagedResult<OnboardingTaskFlowDto>>> {
    let filter = OnboardingTaskFilter::bind(&mut q);
    q.finish()?;
    task_service::get_my_tasks(&state, &lookup, &user, &filter)
        .await
        .map(Json)
}

/// `GET /api/onboarding/tasks/summary`.
pub async fn get_my_tasks_summary(
    user: RequireTasks,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<OnboardingTasksSummaryDto>> {
    let filter = OnboardingTaskFilter::bind(&mut q);
    q.finish()?;
    task_service::get_my_tasks_summary(&state, &lookup, &user, &filter)
        .await
        .map(Json)
}

/// `GET /api/onboarding/tasks/person-field-candidates?restrictionKey=`.
pub async fn get_person_field_candidates(
    user: RequireTasks,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmployeeCandidateDto>>> {
    let restriction_key: Option<String> = q.optional("restrictionKey");
    q.finish()?;
    task_service::person_field_candidates(&state, &lookup, &user, restriction_key.as_deref())
        .await
        .map(Json)
}

/// `GET /api/onboarding/tasks/{taskId:int}`.
pub async fn get_task(
    user: RequireTasks,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(task_id): IntRoute,
) -> AppResult<Json<OnboardingTaskDetailDto>> {
    task_service::get_task(&state, &lookup, &user, task_id).await.map(Json)
}

/// `PATCH /api/onboarding/tasks/{taskId:int}/fields`.
pub async fn update_fields(
    user: RequireTasks,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(task_id): IntRoute,
    JsonBody(request): JsonBody<UpdateTaskFieldsRequest>,
) -> AppResult<NoContent> {
    task_service::update_task_fields(&state, &lookup, &user, task_id, request).await?;
    Ok(NoContent)
}

/// `POST /api/onboarding/tasks/{taskId:int}/start`.
pub async fn start_task(
    user: RequireTasks,
    State(state): State<AppState>,
    IntRoute(task_id): IntRoute,
) -> AppResult<NoContent> {
    task_service::start_task(&state, &user, task_id).await?;
    Ok(NoContent)
}

/// `POST /api/onboarding/tasks/{taskId:int}/undo-start`.
pub async fn undo_start_task(
    user: RequireTasks,
    State(state): State<AppState>,
    IntRoute(task_id): IntRoute,
) -> AppResult<NoContent> {
    task_service::undo_start_task(&state, &user, task_id).await?;
    Ok(NoContent)
}

/// `POST /api/onboarding/tasks/{taskId:int}/reopen`.
pub async fn reopen_task(
    user: RequireTasks,
    State(state): State<AppState>,
    IntRoute(task_id): IntRoute,
) -> AppResult<NoContent> {
    task_service::reopen_task(&state, &user, task_id).await?;
    Ok(NoContent)
}

/// `PUT /api/onboarding/tasks/{taskId:int}/done`.
pub async fn complete_task(
    user: RequireTasks,
    State(state): State<AppState>,
    IntRoute(task_id): IntRoute,
) -> AppResult<NoContent> {
    task_service::complete_task(&state, &user, task_id).await?;
    Ok(NoContent)
}
