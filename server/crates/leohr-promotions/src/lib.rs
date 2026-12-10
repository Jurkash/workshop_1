//! Promotions & knowledge evaluations: the C# slices `Features/Promotions`, `Features/PromotionCriteria` and
//! `Features/KnowledgeEvaluations`, plus `MissingPromotionsJob` and `PromotionReadyEmailJob`.
//!
//! What the app takes from this crate:
//!
//! * [`router()`] — every route of the crate's slices, already behind sign-in;
//! * [`ports::PromotionCriteriaHistoryService`], [`ports::PromotionCriteriaTicksService`], [`ports::PromotionKnowledgeEvaluationService`] — its implementations of the cross-slice ports (`leohr_core::ports`).
//! * [`jobs()`] — its background jobs, spawned by the app.
//!
//! Layout and conventions: `server/ARCHITECTURE.md`. One module per C# slice; slices never call each other.
#![forbid(unsafe_code)]

mod criteria_rows;
pub mod jobs;
pub mod knowledge_evaluations;
pub mod ports;
pub mod promotion_criteria;
pub mod promotions;

use axum::Router;
use leohr_core::AppState;

/// All routes of this crate. Every route requires a signed-in caller; handlers add their policy.
pub fn router() -> Router<AppState> {
    leohr_core::http::authenticated(
        Router::new()
            .merge(promotions::router())
            .merge(promotion_criteria::router())
            .merge(knowledge_evaluations::router()),
    )
}

/// The crate's background jobs (C# `AddHostedService<…>`), spawned by the app at startup.
pub fn jobs() -> Vec<std::sync::Arc<dyn leohr_core::jobs::BackgroundJob>> {
    vec![
        std::sync::Arc::new(jobs::MissingPromotionsJob),
        std::sync::Arc::new(jobs::PromotionReadyEmailJob),
    ]
}
