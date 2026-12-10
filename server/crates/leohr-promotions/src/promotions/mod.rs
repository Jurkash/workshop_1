//! The `Promotions` slice — port of C# `LeoHR.Server/Features/Promotions/` (`PromotionsController`): every active
//! employee's open promotion toward their next level, its criteria ticks and activities, and the send.

mod dto;
mod handlers;
mod internal;
pub(crate) mod ports;
pub(crate) mod service;

use axum::Router;
use axum::routing::{delete, get, patch, post, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/promotions", get(handlers::get_all).post(handlers::create))
        .route(
            "/api/promotions/{id}",
            get(handlers::get_detail).patch(handlers::update),
        )
        .route("/api/promotions/active", get(handlers::get_active))
        .route("/api/promotions/my-level", get(handlers::get_my_level))
        .route(
            "/api/promotions/active/{employeeId}",
            get(handlers::get_active_for_employee),
        )
        .route(
            "/api/promotions/by-company-id/{companyId}",
            get(handlers::get_by_company_id),
        )
        .route("/api/promotions/target-levels", get(handlers::get_target_levels))
        .route(
            "/api/promotions/pending-approvals",
            get(handlers::get_pending_approvals),
        )
        .route(
            "/api/promotions/{id}/email-recipients",
            get(handlers::get_email_recipients),
        )
        .route("/api/promotions/{id}/send", post(handlers::send))
        .route("/api/promotions/{id}/criteria", put(handlers::set_criterion))
        .route(
            "/api/promotions/{id}/criteria-verification",
            put(handlers::verify_criteria),
        )
        .route("/api/promotions/{id}/activities", post(handlers::add_activity))
        .route("/api/promotions/{id}/activities/batch", post(handlers::add_activities))
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}",
            delete(handlers::remove_activity),
        )
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}/approve",
            patch(handlers::approve_activity),
        )
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}/revert-approval",
            patch(handlers::revert_activity_approval),
        )
}
