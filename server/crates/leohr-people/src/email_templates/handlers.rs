//! Thin handlers of `EmailTemplatesController` (controller policy `Manage`).

use axum::extract::{Path, State};
use leohr_core::auth::RequireManage;
use leohr_core::email::EmailTemplateCategory;
use leohr_core::extract::QueryParams;
use leohr_core::json::{Json, JsonBody};
use leohr_core::{AppError, AppResult, AppState, NoContent};

use super::dto::{EmailTemplateResponse, EmailTemplateSettingsResponse, UpdateEmailTemplateRequest};
use super::service;

/// `GET /api/email-templates?category=` (`[BindRequired]`).
pub async fn get_by_category(
    _: RequireManage,
    State(state): State<AppState>,
    mut q: QueryParams,
) -> AppResult<Json<Vec<EmailTemplateSettingsResponse>>> {
    let category: Option<EmailTemplateCategory> = q.required("category");
    q.finish()?;
    let Some(category) = category else {
        return Err(AppError::internal("category bound without a value"));
    };
    service::get_by_category(&state.db, category).await.map(Json)
}

/// `GET /api/email-templates/{id}` — bare 404 when unknown.
pub async fn get_by_id(
    _: RequireManage,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<EmailTemplateResponse>> {
    service::get_by_id(&state.db, &id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFoundProblem)
}

/// `PUT /api/email-templates/{id}`.
pub async fn update(
    _: RequireManage,
    State(state): State<AppState>,
    Path(id): Path<String>,
    JsonBody(request): JsonBody<UpdateEmailTemplateRequest>,
) -> AppResult<NoContent> {
    service::update(&state.db, &id, &request).await?;
    Ok(NoContent)
}
