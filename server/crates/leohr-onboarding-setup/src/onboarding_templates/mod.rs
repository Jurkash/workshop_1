//! The `OnboardingTemplates` slice — port of C# `LeoHR.Server/Features/OnboardingTemplates/`
//! (`OnboardingTemplatesController`): the task-template library, for onboarding admins only. Deactivating or
//! deleting a template archives the types it would leave empty (through the `OnboardingTypeArchive` port).

mod dto;
mod handlers;
mod internal;
mod service;

use axum::Router;
use axum::routing::{get, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/onboarding/templates",
            get(handlers::get_all).post(handlers::create),
        )
        .route(
            "/api/onboarding/templates/{id}",
            get(handlers::get_by_id).put(handlers::update).delete(handlers::delete),
        )
        .route("/api/onboarding/templates/{id}/status", put(handlers::set_status))
        .route(
            "/api/onboarding/templates/{id}/archive-impact",
            get(handlers::get_archive_impact),
        )
        .route("/api/onboarding/templates/milestones", get(handlers::get_milestones))
        .route(
            "/api/onboarding/templates/person-restrictions",
            get(handlers::get_person_restriction_options),
        )
}
