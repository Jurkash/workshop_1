//! The `Activities` slice — port of C# `LeoHR.Server/Features/Activities/` (`ActivitiesController`): the activity
//! catalogue. A "soft" edit preserves history: it deactivates the activity, creates a new version and moves the
//! open records to it, so approved records keep the version they were judged by.

mod dto;
mod handlers;
mod service;

use axum::Router;
use axum::routing::{get, patch};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route("/api/activities", get(handlers::get_all).post(handlers::create))
        // GET GetAllGrouped
        .route("/api/activities/group", get(handlers::get_all_grouped))
        // GET GetById; PUT Update; DELETE Delete
        .route(
            "/api/activities/{id}",
            get(handlers::get_by_id).put(handlers::update).delete(handlers::delete),
        )
        // PATCH Reactivate
        .route("/api/activities/{id}/reactivate", patch(handlers::reactivate))
}
