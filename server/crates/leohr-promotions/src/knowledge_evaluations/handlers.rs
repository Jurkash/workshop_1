//! Thin handlers of the `KnowledgeEvaluations` slice (C# `KnowledgeEvaluationsController`). The controller is
//! behind `[FeatureGate(KnowledgeEvaluation)]`: policy first (401/403), then the flag (404 when off).

use axum::extract::State;
use axum::response::Response;
use leohr_core::auth::{Authorized, RequireDefault, policy};
use leohr_core::employees::EmployeeLookup;
use leohr_core::extract::IntRoute;
use leohr_core::features::Feature;
use leohr_core::json::{Json, JsonBody, ok_or_no_content};
use leohr_core::{AppResult, AppState};

use super::dto::{KnowledgeEvaluationDto, RequestKnowledgeEvaluationRequest, UpdateKnowledgeEvaluationRequest};
use super::service;

type RequireManage = Authorized<(policy::Default, policy::Manage)>;

fn gate(state: &AppState) -> AppResult<()> {
    state.features.gate(Feature::KnowledgeEvaluation)
}

pub(super) async fn get_all(
    _: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<KnowledgeEvaluationDto>>> {
    gate(&state)?;
    service::get_all(&state, &lookup).await.map(Json)
}

pub(super) async fn get_latest_for_promotion(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<Response> {
    gate(&state)?;
    service::get_latest_for_promotion(&state, &lookup, &user, id)
        .await
        .map(ok_or_no_content)
}

pub(super) async fn create(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<RequestKnowledgeEvaluationRequest>,
) -> AppResult<Json<KnowledgeEvaluationDto>> {
    gate(&state)?;
    service::create(&state, &lookup, &user, id, request).await.map(Json)
}

pub(super) async fn update_request(
    user: RequireDefault,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<RequestKnowledgeEvaluationRequest>,
) -> AppResult<Json<KnowledgeEvaluationDto>> {
    gate(&state)?;
    service::update_request(&state, &lookup, &user, id, request)
        .await
        .map(Json)
}

pub(super) async fn update(
    user: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<UpdateKnowledgeEvaluationRequest>,
) -> AppResult<Json<KnowledgeEvaluationDto>> {
    gate(&state)?;
    service::update(&state, &lookup, &user, id, request).await.map(Json)
}
