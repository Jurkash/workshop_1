//! Thin handlers of the `OnboardingTemplates` slice (C# `OnboardingTemplatesController`, `OnboardingAdmin` only).

use axum::extract::State;
use leohr_core::auth::RequireOnboardingAdmin;
use leohr_core::employees::EmployeeLookup;
use leohr_core::extract::IntRoute;
use leohr_core::json::{Json, JsonBody};
use leohr_core::onboarding::{AffectedTypeDto, ResponsibleRoleOptionDto};
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{MilestoneOptionDto, OnboardingTemplateDto, SaveTemplateRequest, SetTemplateStatusRequest};
use super::service;

pub(super) async fn get_all(
    _: RequireOnboardingAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<OnboardingTemplateDto>>> {
    service::get_all(&state, &lookup).await.map(Json)
}

pub(super) async fn get_by_id(
    _: RequireOnboardingAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
) -> AppResult<Json<OnboardingTemplateDto>> {
    service::get_by_id(&state, &lookup, id).await.map(Json)
}

pub(super) async fn create(
    user: RequireOnboardingAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<SaveTemplateRequest>,
) -> AppResult<Json<OnboardingTemplateDto>> {
    service::create(&state, &lookup, &user, request).await.map(Json)
}

pub(super) async fn update(
    user: RequireOnboardingAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<SaveTemplateRequest>,
) -> AppResult<Json<OnboardingTemplateDto>> {
    service::update(&state, &lookup, &user, id, request).await.map(Json)
}

pub(super) async fn set_status(
    user: RequireOnboardingAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    IntRoute(id): IntRoute,
    JsonBody(request): JsonBody<SetTemplateStatusRequest>,
) -> AppResult<Json<OnboardingTemplateDto>> {
    service::set_status(&state, &lookup, &user, id, request.is_active)
        .await
        .map(Json)
}

pub(super) async fn get_archive_impact(
    _: RequireOnboardingAdmin,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
) -> AppResult<Json<Vec<AffectedTypeDto>>> {
    service::get_archive_impact(&state, id).await.map(Json)
}

pub(super) async fn get_milestones(
    _: RequireOnboardingAdmin,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<MilestoneOptionDto>>> {
    service::get_milestones(&state).await.map(Json)
}

pub(super) async fn get_person_restriction_options(
    _: RequireOnboardingAdmin,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<ResponsibleRoleOptionDto>>> {
    service::get_person_restriction_options(&lookup).await.map(Json)
}

pub(super) async fn delete(
    _: RequireOnboardingAdmin,
    State(state): State<AppState>,
    IntRoute(id): IntRoute,
) -> AppResult<NoContent> {
    service::delete(&state, id).await
}
