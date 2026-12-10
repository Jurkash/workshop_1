//! The `EmployeeActivities` slice — port of C# `LeoHR.Server/Features/EmployeeActivities/`
//! (`EmployeeActivitiesController` and `IntegrationsController`): an employee's activity records
//! (`Planned → SelfReported → Approved`, points frozen at approval), the planned-activities list, the records other
//! internal apps report, and the ports through which Promotions and Activities change records.

mod dto;
mod handlers;
mod integrations;
pub(crate) mod internal;
pub mod ports;
mod service;

use axum::Router;
use axum::routing::{get, patch, post, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll [OwnerOrManager ReadOnly]; POST Create [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities",
            get(handlers::get_all).post(handlers::create),
        )
        // GET GetById [OwnerOrManager ReadOnly]; PUT Update [OwnerOrManager]; DELETE Delete [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities/{id}",
            get(handlers::get_by_id).put(handlers::update).delete(handlers::delete),
        )
        // PUT SelfReport [OwnerOrManager]
        .route(
            "/api/employees/{employeeId}/activities/{id}/self-report",
            put(handlers::self_report),
        )
        // PUT Approve
        .route(
            "/api/employees/{employeeId}/activities/{id}/approve",
            put(handlers::approve),
        )
        // GET GetPlanned
        .route("/api/planned-activities", get(handlers::get_planned))
        // PATCH UpdatePlannedDate
        .route(
            "/api/employees/{employeeId}/activities/{id}/planned-date",
            patch(handlers::update_planned_date),
        )
        // GET GetActivities
        .route(
            "/api/integrations/activities",
            get(handlers::get_integration_activities),
        )
        // POST RecordEmployeeActivity; GET GetEmployeeActivities
        .route(
            "/api/integrations/employee-activities",
            post(handlers::record_employee_activity).get(handlers::get_integration_employee_activities),
        )
        // PUT UpdateEmployeeActivity {id:int}
        .route(
            "/api/integrations/employee-activities/{id}",
            put(handlers::update_integration_employee_activity),
        )
}
