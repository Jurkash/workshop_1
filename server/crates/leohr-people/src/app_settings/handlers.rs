//! Thin handlers of `AppSettingsController` (controller policy `Manage`); every action works on the caller's own
//! settings.

use axum::extract::State;
use leohr_core::auth::RequireManage;
use leohr_core::employees::EmployeeLookup;
use leohr_core::json::{Json, JsonBody};
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{
    EmployeeHistorySettingsDto, PromotionDefaultHolderDto, SaveEmployeeHistorySettingsRequest,
    SavePromotionDefaultHolderRequest,
};
use super::service;

/// `GET /api/settings/employee-history`.
pub async fn get_employee_history_settings(
    user: RequireManage,
    State(state): State<AppState>,
) -> AppResult<Json<EmployeeHistorySettingsDto>> {
    service::get_employee_history_settings(&state.db, &user).await.map(Json)
}

/// `PUT /api/settings/employee-history`.
pub async fn save_employee_history_settings(
    user: RequireManage,
    State(state): State<AppState>,
    JsonBody(request): JsonBody<SaveEmployeeHistorySettingsRequest>,
) -> AppResult<NoContent> {
    service::save_employee_history_settings(&state.db, &user, &request).await?;
    Ok(NoContent)
}

/// `GET /api/settings/promotion-default-holder`.
pub async fn get_promotion_default_holder(
    user: RequireManage,
    State(state): State<AppState>,
) -> AppResult<Json<PromotionDefaultHolderDto>> {
    service::get_promotion_default_holder(&state.db, &user).await.map(Json)
}

/// `PUT /api/settings/promotion-default-holder`.
pub async fn save_promotion_default_holder(
    user: RequireManage,
    State(state): State<AppState>,
    lookup: EmployeeLookup,
    JsonBody(request): JsonBody<SavePromotionDefaultHolderRequest>,
) -> AppResult<NoContent> {
    service::save_promotion_default_holder(&state.db, &lookup, &user, &request).await?;
    Ok(NoContent)
}
