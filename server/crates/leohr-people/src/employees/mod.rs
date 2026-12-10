//! The `Employees` slice — port of C# `LeoHR.Server/Features/Employees/` (`EmployeesController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::{get, put};
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetActive
        .route("/api/employees", get(not_ported::<policy::ManageRead>))
        // GET Search
        .route("/api/employees/search", get(not_ported::<policy::ManageRead>))
        // GET GetFilterOptions
        .route("/api/employees/filter-options", get(not_ported::<policy::ManageRead>))
        // GET GetById
        .route("/api/employees/{id}", get(not_ported::<policy::ManageRead>))
        // GET GetHistory
        .route("/api/employees/{id}/history", get(not_ported::<policy::ManageRead>))
        // GET GetProjects
        .route("/api/employees/projects", get(not_ported::<policy::ManageRead>))
        // GET GetSeniorities
        .route("/api/employees/seniorities", get(not_ported::<policy::ManageRead>))
        // PUT UpdatePdpUrl
        .route(
            "/api/employees/{id}/pdp-url",
            put(not_ported::<(policy::ManageRead, policy::Manage)>),
        )
}
