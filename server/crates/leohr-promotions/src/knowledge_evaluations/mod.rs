//! The `KnowledgeEvaluations` slice — port of C# `LeoHR.Server/Features/KnowledgeEvaluations/`
//! (`KnowledgeEvaluationsController`): technical exams attached to a promotion, behind the `KnowledgeEvaluation`
//! feature flag.

mod dto;
mod handlers;
mod messages;
mod rows;
mod service;

use axum::Router;
use axum::routing::{get, patch, put};
use leohr_core::AppState;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/knowledge-evaluations", get(handlers::get_all))
        .route(
            "/api/knowledge-evaluations/promotion/{promotionId}",
            get(handlers::get_latest_for_promotion).post(handlers::create),
        )
        .route("/api/knowledge-evaluations/{id}/request", put(handlers::update_request))
        .route("/api/knowledge-evaluations/{id}", patch(handlers::update))
}
