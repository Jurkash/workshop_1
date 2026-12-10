//! The `OnboardingFlows` slice — port of C# `LeoHR.Server/Features/OnboardingFlows/` (`OnboardingFlowsController`
//! and `OnboardingTasksController`): HR creates a flow for a new hire from an onboarding type, the flow generates
//! dated tasks for responsible people, and assignees work on their tasks ("My tasks").
//!
//! Statuses and warnings are derived on every read, never stored. Types, templates and settings belong to the
//! setup slice: they are read straight from the database, and candidate lists come through
//! `state.ports.onboarding_candidates`.

mod dto;
mod handlers;
mod internal;
pub mod ports;
mod service;
mod task_dto;
mod task_service;

use axum::Router;
use axum::routing::{get, patch, post, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route("/api/onboarding/flows", get(handlers::get_all).post(handlers::create))
        // GET GetById {id:int}
        .route("/api/onboarding/flows/{id}", get(handlers::get_by_id))
        // PUT ChangeResponsible {id:int} (controller OnboardingWrite + action OnboardingAdmin)
        .route(
            "/api/onboarding/flows/{id}/responsible",
            put(handlers::change_responsible),
        )
        // GET GetResponsibleCandidates
        .route(
            "/api/onboarding/flows/responsible-candidates",
            get(handlers::get_responsible_candidates),
        )
        // GET GetAssigneeCandidates
        .route(
            "/api/onboarding/flows/assignee-candidates",
            get(handlers::get_assignee_candidates),
        )
        // GET GetUnassignedTasks
        .route(
            "/api/onboarding/flows/unassigned-tasks",
            get(handlers::get_unassigned_tasks),
        )
        // GET PreviewRecheck; POST ApplyRecheck
        .route(
            "/api/onboarding/flows/unassigned-tasks/recheck",
            get(handlers::preview_recheck).post(handlers::apply_recheck),
        )
        // PUT AssignTask {taskId:int}
        .route(
            "/api/onboarding/flows/tasks/{taskId}/assignee",
            put(handlers::assign_task),
        )
        // GET HasAssignedTasks (controller [Authorize])
        .route("/api/onboarding/tasks/has-any", get(handlers::has_assigned_tasks))
        // GET GetMyTasks (controller [Authorize] + action OnboardingTasks, like every route below)
        .route("/api/onboarding/tasks", get(handlers::get_my_tasks))
        // GET GetMyTasksSummary
        .route("/api/onboarding/tasks/summary", get(handlers::get_my_tasks_summary))
        // GET GetPersonFieldCandidates
        .route(
            "/api/onboarding/tasks/person-field-candidates",
            get(handlers::get_person_field_candidates),
        )
        // GET GetTask {taskId:int}
        .route("/api/onboarding/tasks/{taskId}", get(handlers::get_task))
        // PATCH UpdateFields {taskId:int}
        .route("/api/onboarding/tasks/{taskId}/fields", patch(handlers::update_fields))
        // POST StartTask {taskId:int}
        .route("/api/onboarding/tasks/{taskId}/start", post(handlers::start_task))
        // POST UndoStartTask {taskId:int}
        .route(
            "/api/onboarding/tasks/{taskId}/undo-start",
            post(handlers::undo_start_task),
        )
        // POST ReopenTask {taskId:int}
        .route("/api/onboarding/tasks/{taskId}/reopen", post(handlers::reopen_task))
        // PUT CompleteTask {taskId:int}
        .route("/api/onboarding/tasks/{taskId}/done", put(handlers::complete_task))
}
