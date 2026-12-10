//! Thin handlers of the `PromotionCriteria` slice (C# `PromotionCriteriaController`): policy, binding, one
//! service call. `{id}` has no route constraint, so a non-number is a 400 binding error.

use axum::extract::{Path, State};
use axum::response::Response;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::{Authorized, RequireDefault, policy};
use leohr_core::entities::EditMode;
use leohr_core::extract::{QueryParams, bind_int};
use leohr_core::json::{self, BaseUrl, Json, JsonBody};
use leohr_core::promotions::PromotionCriteriaDto;
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::PromotionCriteriaRequest;
use super::service;

type RequireManageAdmin = Authorized<(policy::Default, policy::ManageAdmin)>;

pub(super) async fn get_all(
    _: RequireDefault,
    State(state): State<AppState>,
    mut q: QueryParams,
) -> AppResult<Json<Vec<PromotionCriteriaDto>>> {
    let technology: Option<String> = q.optional("technology");
    let include_inactive = q.or_default("includeInactive", false);
    q.finish()?;
    service::get_all(&state, technology.as_deref(), include_inactive)
        .await
        .map(Json)
}

pub(super) async fn get_by_id(
    _: RequireDefault,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<PromotionCriteriaDto>> {
    let id = bind_int("id", &id)?;
    service::get_by_id(&state, id).await.map(Json)
}

pub(super) async fn create(
    _: RequireManageAdmin,
    State(state): State<AppState>,
    base: BaseUrl,
    JsonBody(request): JsonBody<PromotionCriteriaRequest>,
) -> AppResult<Response> {
    let dto = service::create(&state, request).await?;
    let location = format!("/api/promotion-criteria/{}", dto.id);
    Ok(json::created(&base, &location, dto))
}

pub(super) async fn update(
    user: RequireManageAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    mut q: QueryParams,
    JsonBody(request): JsonBody<PromotionCriteriaRequest>,
) -> AppResult<Json<PromotionCriteriaDto>> {
    let id = bind_int("id", &id)?;
    let mode = q.or_default("mode", EditMode::Soft);
    q.finish()?;
    service::update(&state, &AuditStamp::for_user(&user), id, request, mode)
        .await
        .map(Json)
}

pub(super) async fn reactivate(
    _: RequireManageAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<PromotionCriteriaDto>> {
    let id = bind_int("id", &id)?;
    service::reactivate(&state, id).await.map(Json)
}

pub(super) async fn delete(
    user: RequireManageAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<NoContent> {
    let id = bind_int("id", &id)?;
    service::delete(&state, &AuditStamp::for_user(&user), id).await
}
