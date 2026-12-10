//! The single `onboarding_settings` row (C# `OnboardingSettingsEntity`): read with defaults; a save writes only its
//! own columns and stamps the row only when a value really changes (EF left an unchanged entity alone).

use leohr_core::audit::AuditStamp;
use leohr_core::{AppError, AppResult};
use sqlx::PgPool;

/// C# `OnboardingSettingsEntity.SingletonId`.
const SINGLETON_ID: i32 = 1;

/// The editable values, defaulting like a new C# entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SettingsValues {
    pub days_before_start_to_notify: i32,
    pub weekly_digest_enabled: bool,
    pub overdue_alerts_enabled: bool,
    pub probation_months: i32,
    pub max_onboarding_hours: i32,
}

impl Default for SettingsValues {
    fn default() -> Self {
        Self {
            days_before_start_to_notify: 14,
            weekly_digest_enabled: false,
            overdue_alerts_enabled: false,
            probation_months: 3,
            max_onboarding_hours: 15,
        }
    }
}

/// The saved row's id and values; like C# `SingleOrDefault`, several rows are an error.
async fn current(db: &PgPool) -> AppResult<Option<(i32, SettingsValues)>> {
    let mut rows = sqlx::query!(
        "SELECT id, days_before_start_to_notify, weekly_digest_enabled, overdue_alerts_enabled, probation_months,
                max_onboarding_hours
           FROM onboarding_settings LIMIT 2"
    )
    .fetch_all(db)
    .await?;
    if rows.len() > 1 {
        return Err(AppError::internal("onboarding_settings holds more than one row"));
    }
    Ok(rows.pop().map(|r| {
        (
            r.id,
            SettingsValues {
                days_before_start_to_notify: r.days_before_start_to_notify,
                weekly_digest_enabled: r.weekly_digest_enabled,
                overdue_alerts_enabled: r.overdue_alerts_enabled,
                probation_months: r.probation_months,
                max_onboarding_hours: r.max_onboarding_hours,
            },
        )
    }))
}

/// The saved values, or the defaults when nothing was saved yet.
pub(crate) async fn read(db: &PgPool) -> AppResult<SettingsValues> {
    Ok(current(db).await?.map(|(_, values)| values).unwrap_or_default())
}

/// Saves the reminder settings.
pub(crate) async fn save_reminders(
    db: &PgPool,
    stamp: &AuditStamp,
    days_before_start_to_notify: i32,
    weekly_digest_enabled: bool,
    overdue_alerts_enabled: bool,
) -> AppResult<()> {
    let Some((id, _)) = current(db).await? else {
        let values = SettingsValues {
            days_before_start_to_notify,
            weekly_digest_enabled,
            overdue_alerts_enabled,
            ..SettingsValues::default()
        };
        return insert(db, stamp, values).await;
    };
    sqlx::query!(
        "UPDATE onboarding_settings
            SET days_before_start_to_notify = $2, weekly_digest_enabled = $3, overdue_alerts_enabled = $4,
                updated_at = $5, updated_by = $6
          WHERE id = $1
            AND (days_before_start_to_notify, weekly_digest_enabled, overdue_alerts_enabled) IS DISTINCT FROM ($2, $3, $4)",
        id,
        days_before_start_to_notify,
        weekly_digest_enabled,
        overdue_alerts_enabled,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Saves the phase settings.
pub(crate) async fn save_phases(
    db: &PgPool,
    stamp: &AuditStamp,
    probation_months: i32,
    max_onboarding_hours: i32,
) -> AppResult<()> {
    let Some((id, _)) = current(db).await? else {
        let values = SettingsValues {
            probation_months,
            max_onboarding_hours,
            ..SettingsValues::default()
        };
        return insert(db, stamp, values).await;
    };
    sqlx::query!(
        "UPDATE onboarding_settings
            SET probation_months = $2, max_onboarding_hours = $3, updated_at = $4, updated_by = $5
          WHERE id = $1 AND (probation_months, max_onboarding_hours) IS DISTINCT FROM ($2, $3)",
        id,
        probation_months,
        max_onboarding_hours,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    Ok(())
}

async fn insert(db: &PgPool, stamp: &AuditStamp, values: SettingsValues) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO onboarding_settings
                (id, days_before_start_to_notify, weekly_digest_enabled, overdue_alerts_enabled,
                 probation_months, max_onboarding_hours, created_at, created_by_id, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $7, $8)",
        SINGLETON_ID,
        values.days_before_start_to_notify,
        values.weekly_digest_enabled,
        values.overdue_alerts_enabled,
        values.probation_months,
        values.max_onboarding_hours,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    Ok(())
}
