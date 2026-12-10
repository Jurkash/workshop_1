//! The `OnboardingTypes` slice — port of C# `LeoHR.Server/Features/OnboardingTypes/` (`OnboardingTypesController`):
//! named sets of task templates a flow is started from. Template and flow counts are computed on every read;
//! archive and restore deliberately leave "last edited" alone.

mod dto;
mod handlers;
mod internal;
pub(crate) mod ports;
mod service;

use axum::Router;
use axum::routing::{get, post, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/onboarding/types", get(handlers::get_all).post(handlers::create))
        .route("/api/onboarding/types/library", get(handlers::get_library))
        .route(
            "/api/onboarding/types/{id}",
            get(handlers::get_by_id).put(handlers::update),
        )
        .route("/api/onboarding/types/{id}/duplicate", post(handlers::duplicate))
        .route("/api/onboarding/types/{id}/archived", put(handlers::set_archived))
}
