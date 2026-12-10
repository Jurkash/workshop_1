//! The `KnowledgeEvaluations` slice — port of C# `LeoHR.Server/Features/KnowledgeEvaluations/` (`KnowledgeEvaluationsController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::extract::State;
use axum::routing::{get, patch, put};
use leohr_core::auth::policy;
use leohr_core::auth::{Authorized, PolicySet};
use leohr_core::features::Feature;
use leohr_core::{AppError, AppState};

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll
        .route(
            "/api/knowledge-evaluations",
            get(not_ported_gated::<(policy::Default, policy::Manage)>),
        )
        // GET GetLatestForPromotion {promotionId:int}; POST Create {promotionId:int}
        .route(
            "/api/knowledge-evaluations/promotion/{promotionId}",
            get(not_ported_gated::<policy::Default>).post(not_ported_gated::<policy::Default>),
        )
        // PUT UpdateRequest {id:int}
        .route(
            "/api/knowledge-evaluations/{id}/request",
            put(not_ported_gated::<policy::Default>),
        )
        // PATCH Update {id:int}
        .route(
            "/api/knowledge-evaluations/{id}",
            patch(not_ported_gated::<(policy::Default, policy::Manage)>),
        )
}

/// `not_ported` behind the controller's `[FeatureGate(KnowledgeEvaluation)]`: policy first (401/403), then the
/// flag (404 `ProblemDetails` when off), then 500.
async fn not_ported_gated<P: PolicySet>(user: Authorized<P>, State(state): State<AppState>) -> AppError {
    match state.features.gate(Feature::KnowledgeEvaluation) {
        Err(disabled) => disabled,
        Ok(()) => leohr_core::http::not_ported(user).await,
    }
}
