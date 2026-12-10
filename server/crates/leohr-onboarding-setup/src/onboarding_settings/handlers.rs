//! Thin handlers of the `OnboardingSettings` slice (C# `OnboardingSettingsController`).

use axum::extract::State;
use leohr_core::auth::{Authorized, RequireOnboardingWrite, policy};
use leohr_core::employees::EmployeeLookup;
use leohr_core::json::{Json, JsonBody};
use leohr_core::onboarding::ResponsibleRoleOptionDto;
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{
    OnboardingPhasesDto, OnboardingRemindersDto, ResponsiblePositionsDto, ResponsibleRoleDto,
    SaveOnboardingPhasesRequest, SaveOnboardingRemindersRequest, SaveResponsiblePositionsRequest,
    SaveResponsibleRolesRequest,
};
use super::service;

/// Controller `OnboardingWrite` + action `OnboardingAdmin`.
type RequireWriteAndAdmin = Authorized<(policy::OnboardingWrite, policy::OnboardingAdmin)>;

pub(super) async fn get_responsible_roles(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<Vec<ResponsibleRoleDto>>> {
    service::get_responsible_roles(&state, &lookup).await.map(Json)
}

pub(super) async fn get_template_role_options(_: RequireOnboardingWrite) -> Json<Vec<ResponsibleRoleOptionDto>> {
    Json(service::get_template_role_options())
}

pub(super) async fn save_responsible_roles(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveResponsibleRolesRequest>,
) -> AppResult<NoContent> {
    service::save_responsible_roles(&state, &user, request).await
}

pub(super) async fn get_responsible_positions(
    _: RequireWriteAndAdmin,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
) -> AppResult<Json<ResponsiblePositionsDto>> {
    service::get_responsible_positions(&state, &lookup).await.map(Json)
}

pub(super) async fn save_responsible_positions(
    _: RequireWriteAndAdmin,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveResponsiblePositionsRequest>,
) -> AppResult<NoContent> {
    service::save_responsible_positions(&state, request).await
}

pub(super) async fn get_reminders(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
) -> AppResult<Json<OnboardingRemindersDto>> {
    service::get_reminders(&state).await.map(Json)
}

pub(super) async fn save_reminders(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveOnboardingRemindersRequest>,
) -> AppResult<NoContent> {
    service::save_reminders(&state, &user, request).await
}

pub(super) async fn get_phases(
    _: RequireOnboardingWrite,
    State(state): State<AppState>,
) -> AppResult<Json<OnboardingPhasesDto>> {
    service::get_phases(&state).await.map(Json)
}

pub(super) async fn save_phases(
    user: RequireOnboardingWrite,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveOnboardingPhasesRequest>,
) -> AppResult<NoContent> {
    service::save_phases(&state, &user, request).await
}
