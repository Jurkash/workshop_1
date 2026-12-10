//! Use cases of the `AppSettings` slice (C# `AppSettingsService`): the signed-in user's own settings, a row of
//! `app_settings` created with defaults on first use.

use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::AppSettingsEntity;
use leohr_core::{AppError, AppResult};
use sqlx::PgPool;

use super::dto::{
    EmployeeHistorySettingsDto, PromotionDefaultHolderDto, SaveEmployeeHistorySettingsRequest,
    SavePromotionDefaultHolderRequest,
};

const MISSING_USER_ID: &str = "The signed-in user has no id.";

/// C# `AppSettingsEntity.DefaultPromotionHolder` — the holder a new settings row starts with.
pub const DEFAULT_PROMOTION_HOLDER: &str = "sh";

/// The user's timeline settings (C# `GetEmployeeHistorySettings`).
pub async fn get_employee_history_settings(db: &PgPool, user: &CurrentUser) -> AppResult<EmployeeHistorySettingsDto> {
    let settings = get_or_create(db, user_id(user)?).await?;
    Ok(EmployeeHistorySettingsDto {
        show_manager: settings.show_manager,
        show_mentor: settings.show_mentor,
        show_employment: settings.show_employment,
    })
}

/// Saves the user's timeline settings (C# `SaveEmployeeHistorySettings`).
pub async fn save_employee_history_settings(
    db: &PgPool,
    user: &CurrentUser,
    request: &SaveEmployeeHistorySettingsRequest,
) -> AppResult<()> {
    let user_id = user_id(user)?;
    sqlx::query!(
        "INSERT INTO app_settings (user_id, show_employment, show_manager, show_mentor, promotion_default_holder)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id) DO UPDATE SET show_employment = EXCLUDED.show_employment,
             show_manager = EXCLUDED.show_manager, show_mentor = EXCLUDED.show_mentor",
        user_id,
        request.show_employment,
        request.show_manager,
        request.show_mentor,
        DEFAULT_PROMOTION_HOLDER
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The user's default promotion holder (C# `GetPromotionDefaultHolder`).
pub async fn get_promotion_default_holder(db: &PgPool, user: &CurrentUser) -> AppResult<PromotionDefaultHolderDto> {
    let settings = get_or_create(db, user_id(user)?).await?;
    Ok(PromotionDefaultHolderDto {
        employee_id: settings.promotion_default_holder,
    })
}

/// Saves the user's default promotion holder, an active employee (C# `SavePromotionDefaultHolder`).
pub async fn save_promotion_default_holder(
    db: &PgPool,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: &SavePromotionDefaultHolderRequest,
) -> AppResult<()> {
    let user_id = user_id(user)?;
    let employee_id = request.employee_id.as_deref().unwrap_or_default();
    if lookup.get_by_id(employee_id).await.is_none() {
        return Err(AppError::not_found_for("Employee", employee_id, "EmployeeId"));
    }
    sqlx::query!(
        "INSERT INTO app_settings (user_id, show_employment, show_manager, show_mentor, promotion_default_holder)
         VALUES ($1, false, false, false, $2)
         ON CONFLICT (user_id) DO UPDATE SET promotion_default_holder = EXCLUDED.promotion_default_holder",
        user_id,
        employee_id
    )
    .execute(db)
    .await?;
    Ok(())
}

fn user_id(user: &CurrentUser) -> AppResult<&str> {
    user.user_id()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::forbidden(MISSING_USER_ID))
}

// C# inserted the defaults and, when a concurrent first request won, read that row instead; same outcome.
async fn get_or_create(db: &PgPool, user_id: &str) -> AppResult<AppSettingsEntity> {
    sqlx::query!(
        "INSERT INTO app_settings (user_id, show_employment, show_manager, show_mentor, promotion_default_holder)
         VALUES ($1, false, false, false, $2) ON CONFLICT (user_id) DO NOTHING",
        user_id,
        DEFAULT_PROMOTION_HOLDER
    )
    .execute(db)
    .await?;
    Ok(sqlx::query_as!(
        AppSettingsEntity,
        "SELECT user_id, show_employment, show_manager, show_mentor, promotion_default_holder
         FROM app_settings WHERE user_id = $1",
        user_id
    )
    .fetch_one(db)
    .await?)
}
