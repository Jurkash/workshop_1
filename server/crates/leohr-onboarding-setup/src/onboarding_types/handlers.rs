//! Thin handlers of the `OnboardingTypes` slice (C# `OnboardingTypesController`): policy, binding, one service call.

use axum::extract::State;
use leohr_core::auth::RequireOnboardingWrite;
use leohr_core::extract::IntRoute;
use leohr_core::json::{Json, JsonBody};
use leohr_core::{AppResult, AppState};

use super::dto::{
    OnboardingTypeDetailDto, OnboardingTypeDto, OnboardingTypesDto, SaveTypeRequest, SetTypeArchivedRequest,
    TypeLibraryTemplateDto,
};
use super::service;

pub(super) async fn get_all(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
) -> AppResult<Json<OnboardingTypesDto>> {
    service::get_all(&state.db).await.map(Json)
}

pub(super) async fn get_library(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<TypeLibraryTemplateDto>>> {
    service::get_library(&state.db).await.map(Json)
}

pub(super) async fn get_by_id(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
) -> AppResult<Json<OnboardingTypeDetailDto>> {
    service::get_by_id(&state.db, id).await.map(Json)
}

pub(super) async fn create(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveTypeRequest>,
) -> AppResult<Json<OnboardingTypeDto>> {
    service::create(&state.db, &user, request).await.map(Json)
}

pub(super) async fn update(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<SaveTypeRequest>,
) -> AppResult<Json<OnboardingTypeDto>> {
    service::update(&state.db, &user, id, request).await.map(Json)
}

pub(super) async fn duplicate(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
) -> AppResult<Json<OnboardingTypeDto>> {
    service::duplicate(&state.db, &user, id).await.map(Json)
}

pub(super) async fn set_archived(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<SetTypeArchivedRequest>,
) -> AppResult<Json<OnboardingTypeDto>> {
    service::set_archived(&state.db, id, request.is_archived)
        .await
        .map(Json)
}
