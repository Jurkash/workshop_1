//! The `Employees` slice — port of C# `LeoHR.Server/Features/Employees/` (`EmployeesController`,
//! `EmployeesService`, `EmployeeHistoryAnalyzer`, `EmployeeLevelStartService`).
//!
//! Employee records are read from the Employee API (never stored); LeoHR keeps only `employee_extensions` (level
//! start, PDP link). Every route needs `ManageRead`; editing the PDP link also needs `Manage`.

mod dto;
mod handlers;
mod internal;
pub mod ports;
mod service;

use axum::Router;
use axum::routing::{get, put};
use leohr_core::AppState;

pub use dto::{EmployeeDto, EmployeeHistoryEventDto};

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/employees", get(handlers::get_active))
        .route("/api/employees/search", get(handlers::search))
        .route("/api/employees/filter-options", get(handlers::get_filter_options))
        .route("/api/employees/{id}", get(handlers::get_by_id))
        .route("/api/employees/{id}/history", get(handlers::get_history))
        .route("/api/employees/projects", get(handlers::get_projects))
        .route("/api/employees/seniorities", get(handlers::get_seniorities))
        .route("/api/employees/{id}/pdp-url", put(handlers::update_pdp_url))
}
