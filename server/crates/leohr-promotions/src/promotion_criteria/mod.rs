//! The `PromotionCriteria` slice — port of C# `LeoHR.Server/Features/PromotionCriteria/`
//! (`PromotionCriteriaController`): the requirements of each level per technology, versioned when promotions
//! depend on them.

mod dto;
mod handlers;
mod service;

use axum::Router;
use axum::routing::{get, patch};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/promotion-criteria", get(handlers::get_all).post(handlers::create))
        .route(
            "/api/promotion-criteria/{id}",
            get(handlers::get_by_id).put(handlers::update).delete(handlers::delete),
        )
        .route("/api/promotion-criteria/{id}/reactivate", patch(handlers::reactivate))
}
