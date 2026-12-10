//! The LeoHR server: wires the slice crates into one API (C# `Program.cs`).
//!
//! The binary (`leohr-server`, `main.rs`) loads configuration, migrates the database, builds [`AppState`] with the
//! production adapters, spawns [`jobs()`] and serves [`leohr_core::http::app`]`(`[`api_router()`]`, …)`. Tests build
//! the same router through `leohr-testkit` with fakes instead.
#![forbid(unsafe_code)]

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use leohr_core::AppState;
use leohr_core::jobs::{BackgroundJob, EmployeeCacheRefresher};
use leohr_core::json::Json;
use leohr_core::ports::Ports;
use serde::Serialize;

/// Every API route: the anonymous endpoints plus each slice crate's (signed-in) router.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/api/features", get(features))
        .route("/api/health/db", get(health_db))
        .merge(leohr_promotions::router())
        .merge(leohr_activities::router())
        .merge(leohr_onboarding_flows::router())
        .merge(leohr_onboarding_setup::router())
        .merge(leohr_people::router())
}

/// The cross-slice ports, each implemented by its owning slice crate.
pub fn ports() -> Ports {
    Ports {
        promotion_activities: Arc::new(leohr_activities::ports::PromotionActivitiesService),
        activity_versions: Arc::new(leohr_activities::ports::ActivityVersionsService),
        promotion_criteria_history: Arc::new(leohr_promotions::ports::PromotionCriteriaHistoryService),
        promotion_criteria_ticks: Arc::new(leohr_promotions::ports::PromotionCriteriaTicksService),
        promotion_knowledge_evaluation: Arc::new(leohr_promotions::ports::PromotionKnowledgeEvaluationService),
        employee_level_start: Arc::new(leohr_people::ports::EmployeeLevelStartService),
        onboarding_candidates: Arc::new(leohr_onboarding_setup::ports::OnboardingCandidatesService),
        onboarding_type_archive: Arc::new(leohr_onboarding_setup::ports::OnboardingTypeArchiveService),
        onboarding_flow_warnings: Arc::new(leohr_onboarding_flows::ports::OnboardingFlowWarningsService),
    }
}

/// Background jobs started with the server (C# `AddHostedService`).
pub fn jobs() -> Vec<Arc<dyn BackgroundJob>> {
    let mut jobs: Vec<Arc<dyn BackgroundJob>> = vec![Arc::new(EmployeeCacheRefresher)];
    jobs.extend(leohr_promotions::jobs());
    jobs
}

/// `GET /api/features` body (C# `FeatureFlagsDto`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FeatureFlagsDto {
    knowledge_evaluation: bool,
}

/// `GET /api/features` — anonymous; the SPA reads it before sign-in.
async fn features(State(state): State<AppState>) -> Json<FeatureFlagsDto> {
    Json(FeatureFlagsDto {
        knowledge_evaluation: state.features.knowledge_evaluation,
    })
}

/// `GET /api/health/db` — anonymous; the deploy waits for it. Deliberately does not probe the Employee API: it is
/// monitored separately and LeoHR runs from cache when it is down.
async fn health_db(State(state): State<AppState>) -> Response {
    if leohr_core::db::can_connect(&state.db).await {
        Json("Connected").into_response()
    } else {
        leohr_core::error::problem::server_error("Failed")
    }
}
