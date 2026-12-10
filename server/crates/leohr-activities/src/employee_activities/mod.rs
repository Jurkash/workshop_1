//! The `EmployeeActivities` slice — port of C# `LeoHR.Server/Features/EmployeeActivities/` (`EmployeeActivitiesController` and `IntegrationsController`).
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
        // GET GetAll [OwnerOrManager ReadOnly]; POST Create [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities",
            get(not_ported::<policy::Default>).post(not_ported::<policy::Default>),
        )
        // GET GetById [OwnerOrManager ReadOnly]; PUT Update [OwnerOrManager]; DELETE Delete [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities/{id}",
            get(not_ported::<policy::Default>)
                .put(not_ported::<policy::Default>)
                .delete(not_ported::<policy::Default>),
        )
        // PUT SelfReport [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities/{id}/self-report",
            put(not_ported::<policy::Default>),
        )
        // PUT Approve
        .route(
            "/api/employees/{employeeId}/activities/{id}/approve",
            put(not_ported::<(policy::Default, policy::Manage)>),
        )
        // GET GetPlanned
        .route(
            "/api/planned-activities",
            get(not_ported::<(policy::Default, policy::ManageRead)>),
        )
        // PATCH UpdatePlannedDate
        .route(
            "/api/employees/{employeeId}/activities/{id}/planned-date",
            patch(not_ported::<(policy::Default, policy::ManageAdmin)>),
        )
        // GET GetActivities
        .route("/api/integrations/activities", get(not_ported::<policy::Integrations>))
        // POST RecordEmployeeActivity; GET GetEmployeeActivities
        .route(
            "/api/integrations/employee-activities",
            post(not_ported::<policy::Integrations>).get(not_ported::<policy::Integrations>),
        )
        // PUT UpdateEmployeeActivity {id:int}
        .route(
            "/api/integrations/employee-activities/{id}",
            put(not_ported::<policy::Integrations>),
        )
}
