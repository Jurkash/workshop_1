//! Reads the slice needs around a record (C# `EmployeeActivityData`): catalogue activities, the employee's
//! promotions (through their soft-delete filter) and the duplicate rules of the validity periods.

use chrono::{DateTime, Utc};
use leohr_core::entities::{ActivityCategory, ActivityEntity, ActivityPeriod, Technology};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::messages;

/// The categories an integration may record.
const INTEGRATION_CATEGORIES: [ActivityCategory; 3] = [
    ActivityCategory::SelfCourses,
    ActivityCategory::Certifications,
    ActivityCategory::RnD,
];

fn integration_category_names() -> Vec<String> {
    INTEGRATION_CATEGORIES.iter().map(|c| c.as_str().to_owned()).collect()
}

/// A catalogue activity by id, active or not (C# `db.Activities.FindAsync`).
pub(crate) async fn find_activity(db: &mut PgConnection, id: i32) -> AppResult<Option<ActivityEntity>> {
    let activity = sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
           FROM activities WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(activity)
}

/// C# `IntegrationActivities()`: the active activities of the categories integrations record, by category and
/// name.
pub(crate) async fn integration_activities(db: &mut PgConnection) -> AppResult<Vec<ActivityEntity>> {
    let activities = sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
           FROM activities
           WHERE is_active AND category = ANY($1)
           ORDER BY category, name"#,
        &integration_category_names()[..]
    )
    .fetch_all(db)
    .await?;
    Ok(activities)
}

/// One activity an integration may record (`None` when unknown, inactive or of another category).
pub(crate) async fn find_integration_activity(db: &mut PgConnection, id: i32) -> AppResult<Option<ActivityEntity>> {
    let activity = sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
           FROM activities
           WHERE id = $1 AND is_active AND category = ANY($2)"#,
        id,
        &integration_category_names()[..]
    )
    .fetch_optional(db)
    .await?;
    Ok(activity)
}

/// Whether the promotion exists and is the employee's.
pub(crate) async fn is_employee_promotion(
    db: &mut PgConnection,
    employee_id: &str,
    promotion_id: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM promotions WHERE id = $1 AND employee_id = $2 AND NOT is_deleted) AS "exists!""#,
        promotion_id,
        employee_id
    )
    .fetch_one(db)
    .await?;
    Ok(exists)
}

/// Whether the promotion exists and was sent.
pub(crate) async fn is_sent_promotion(db: &mut PgConnection, promotion_id: i32) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM promotions WHERE id = $1 AND status = 'Sent' AND NOT is_deleted) AS "exists!""#,
        promotion_id
    )
    .fetch_one(db)
    .await?;
    Ok(exists)
}

// A sent promotion is read-only, so a new activity doesn't join it; it waits for the next promotion to adopt it.
pub(crate) async fn resolve_active_promotion_id(db: &mut PgConnection, employee_id: &str) -> AppResult<Option<i32>> {
    let id = sqlx::query_scalar!(
        "SELECT id FROM promotions
         WHERE employee_id = $1 AND status <> 'Sent' AND NOT is_deleted
         ORDER BY created_at DESC
         LIMIT 1",
        employee_id
    )
    .fetch_optional(db)
    .await?;
    Ok(id)
}

/// C# `ValidateDuplicateActivityAsync`: an `OverallActive` activity counts once ever, an `OverallInLevel` one once
/// since the employee's level start.
pub(crate) async fn validate_duplicate(
    db: &mut PgConnection,
    employee_id: &str,
    activity: &ActivityEntity,
) -> AppResult<()> {
    let (since, message) = match activity.within_period {
        ActivityPeriod::OverallActive => (None, messages::OVERALL_ACTIVE_SUBMITTED_ONCE),
        ActivityPeriod::OverallInLevel => (
            level_start_date(db, employee_id).await?,
            messages::ALREADY_COMPLETED_IN_LEVEL,
        ),
        ActivityPeriod::SixMonths | ActivityPeriod::TwelveMonths => return Ok(()),
    };
    let duplicate = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM employee_activities
               WHERE employee_id = $1 AND activity_id = $2 AND carried_from_promotion_id IS NULL
                 AND ($3::timestamptz IS NULL OR created_at >= $3)
           ) AS "exists!""#,
        employee_id,
        activity.id,
        since
    )
    .fetch_one(db)
    .await?;
    if duplicate {
        return Err(AppError::business_rule(message));
    }
    Ok(())
}

async fn level_start_date(db: &mut PgConnection, employee_id: &str) -> AppResult<Option<DateTime<Utc>>> {
    let date = sqlx::query_scalar!(
        "SELECT level_start_date FROM employee_extensions WHERE employee_id = $1",
        employee_id
    )
    .fetch_optional(db)
    .await?;
    Ok(date.flatten())
}
