//! The `OnboardingFlows` slice — port of C# `LeoHR.Server/Features/OnboardingFlows/` (`OnboardingFlowsController` and `OnboardingTasksController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::{get, patch, post, put};
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route(
            "/api/onboarding/flows",
            get(not_ported::<policy::OnboardingWrite>).post(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetById {id:int}
        .route("/api/onboarding/flows/{id}", get(not_ported::<policy::OnboardingWrite>))
        // PUT ChangeResponsible {id:int}
        .route(
            "/api/onboarding/flows/{id}/responsible",
            put(not_ported::<(policy::OnboardingWrite, policy::OnboardingAdmin)>),
        )
        // GET GetResponsibleCandidates
        .route(
            "/api/onboarding/flows/responsible-candidates",
            get(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetAssigneeCandidates
        .route(
            "/api/onboarding/flows/assignee-candidates",
            get(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetUnassignedTasks
        .route(
            "/api/onboarding/flows/unassigned-tasks",
            get(not_ported::<policy::OnboardingWrite>),
        )
        // GET PreviewRecheck; POST ApplyRecheck
        .route(
            "/api/onboarding/flows/unassigned-tasks/recheck",
            get(not_ported::<policy::OnboardingWrite>).post(not_ported::<policy::OnboardingWrite>),
        )
        // PUT AssignTask {taskId:int}
        .route(
            "/api/onboarding/flows/tasks/{taskId}/assignee",
            put(not_ported::<policy::OnboardingWrite>),
        )
        // GET HasAssignedTasks
        .route("/api/onboarding/tasks/has-any", get(not_ported::<policy::Default>))
        // GET GetMyTasks
        .route(
            "/api/onboarding/tasks",
            get(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // GET GetMyTasksSummary
        .route(
            "/api/onboarding/tasks/summary",
            get(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // GET GetPersonFieldCandidates
        .route(
            "/api/onboarding/tasks/person-field-candidates",
            get(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // GET GetTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}",
            get(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // PATCH UpdateFields {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/fields",
            patch(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // POST StartTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/start",
            post(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // POST UndoStartTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/undo-start",
            post(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // POST ReopenTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/reopen",
            post(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
        // PUT CompleteTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/done",
            put(not_ported::<(policy::Default, policy::OnboardingTasks)>),
        )
}
