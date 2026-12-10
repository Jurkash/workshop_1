//! Reads of the `EmployeeActivities` and `Activities` tables the promotions slice needs (C# `db.EmployeeActivities
//! ….Include(a => a.Activity)`, `db.Activities`). Writes go through the `PromotionActivities` port.

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::AppResult;
use leohr_core::entities::{
    ActivityCategory, ActivityEntity, ActivityPeriod, EmployeeActivityEntity, EmployeeActivityStatus, Technology,
};
use sqlx::PgConnection;

use super::rules::LoadedActivity;

struct Row {
    id: i32,
    employee_id: String,
    activity_id: i32,
    status: EmployeeActivityStatus,
    accomplished_on: Option<NaiveDate>,
    note: Option<String>,
    promotion_id: Option<i32>,
    points_snapshot: Option<i32>,
    created_by_id: Option<String>,
    approved_by_id: Option<String>,
    approved_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: Option<DateTime<Utc>>,
    updated_by: Option<String>,
    approved_by_name: Option<String>,
    carried_from_promotion_id: Option<i32>,
    planned_at: Option<DateTime<Utc>>,
    category: ActivityCategory,
    name: String,
    within_period: ActivityPeriod,
    points: i32,
    is_active: bool,
    activity_created_at: DateTime<Utc>,
    activity_updated_at: DateTime<Utc>,
    technology: Option<Technology>,
}

impl From<Row> for LoadedActivity {
    fn from(r: Row) -> Self {
        Self {
            activity: ActivityEntity {
                id: r.activity_id,
                category: r.category,
                name: r.name,
                within_period: r.within_period,
                points: r.points,
                is_active: r.is_active,
                created_at: r.activity_created_at,
                updated_at: r.activity_updated_at,
                technology: r.technology,
            },
            record: EmployeeActivityEntity {
                id: r.id,
                employee_id: r.employee_id,
                activity_id: r.activity_id,
                status: r.status,
                accomplished_on: r.accomplished_on,
                note: r.note,
                promotion_id: r.promotion_id,
                points_snapshot: r.points_snapshot,
                created_by_id: r.created_by_id,
                approved_by_id: r.approved_by_id,
                approved_at: r.approved_at,
                created_at: r.created_at,
                updated_at: r.updated_at,
                updated_by: r.updated_by,
                approved_by_name: r.approved_by_name,
                carried_from_promotion_id: r.carried_from_promotion_id,
                planned_at: r.planned_at,
            },
        }
    }
}

/// C# `ApprovedInPromotionAsync`: the promotion's approved records.
pub async fn approved_in_promotion(db: &mut PgConnection, promotion_id: i32) -> AppResult<Vec<LoadedActivity>> {
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT ea.id, ea.employee_id, ea.activity_id, ea.status AS "status: EmployeeActivityStatus",
                  ea.accomplished_on, ea.note, ea.promotion_id, ea.points_snapshot, ea.created_by_id,
                  ea.approved_by_id, ea.approved_at, ea.created_at, ea.updated_at, ea.updated_by,
                  ea.approved_by_name, ea.carried_from_promotion_id, ea.planned_at,
                  a.category AS "category: ActivityCategory", a.name,
                  a.within_period AS "within_period: ActivityPeriod", a.points, a.is_active,
                  a.created_at AS activity_created_at, a.updated_at AS activity_updated_at,
                  a.technology AS "technology: Technology"
             FROM employee_activities ea
             JOIN activities a ON a.id = ea.activity_id
            WHERE ea.promotion_id = $1 AND ea.status = 'Approved'
            ORDER BY ea.id"#,
        promotion_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// C# `PromotionData.LoadPromotionActivities`: the employee's records on the promotion.
pub async fn for_promotion(
    db: &mut PgConnection,
    employee_id: &str,
    promotion_id: i32,
) -> AppResult<Vec<LoadedActivity>> {
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT ea.id, ea.employee_id, ea.activity_id, ea.status AS "status: EmployeeActivityStatus",
                  ea.accomplished_on, ea.note, ea.promotion_id, ea.points_snapshot, ea.created_by_id,
                  ea.approved_by_id, ea.approved_at, ea.created_at, ea.updated_at, ea.updated_by,
                  ea.approved_by_name, ea.carried_from_promotion_id, ea.planned_at,
                  a.category AS "category: ActivityCategory", a.name,
                  a.within_period AS "within_period: ActivityPeriod", a.points, a.is_active,
                  a.created_at AS activity_created_at, a.updated_at AS activity_updated_at,
                  a.technology AS "technology: Technology"
             FROM employee_activities ea
             JOIN activities a ON a.id = ea.activity_id
            WHERE ea.employee_id = $1 AND ea.promotion_id = $2
            ORDER BY ea.id"#,
        employee_id,
        promotion_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// C# `db.Activities.FindAsync(id)`: any catalogue activity, active or not.
pub async fn find_activity(db: &mut PgConnection, id: i32) -> AppResult<Option<ActivityEntity>> {
    Ok(sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
             FROM activities WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// The active catalogue activities among `ids`.
pub async fn active_activities(db: &mut PgConnection, ids: &[i32]) -> AppResult<Vec<ActivityEntity>> {
    Ok(sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
             FROM activities WHERE id = ANY($1) AND is_active
            ORDER BY id"#,
        ids
    )
    .fetch_all(db)
    .await?)
}

/// The activity ids among `ids` that already have a record on the promotion.
pub async fn activity_ids_on_promotion(db: &mut PgConnection, promotion_id: i32, ids: &[i32]) -> AppResult<Vec<i32>> {
    Ok(sqlx::query_scalar!(
        "SELECT DISTINCT activity_id FROM employee_activities
          WHERE promotion_id = $1 AND activity_id = ANY($2)
          ORDER BY activity_id",
        promotion_id,
        ids
    )
    .fetch_all(db)
    .await?)
}
