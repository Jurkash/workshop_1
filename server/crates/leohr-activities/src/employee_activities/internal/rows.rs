//! `employee_activities` rows as the slice reads and writes them: the record plus what C# loaded with
//! `.Include(x => x.Activity).Include(x => x.Promotion)` (the promotion through its soft-delete filter).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::AppResult;
use leohr_core::audit::AuditStamp;
use leohr_core::entities::{EmployeeActivityEntity, EmployeeActivityStatus, PromotionStatus};
use sqlx::PgConnection;

use super::rules::Approval;

/// One standalone record with its activity's current points and its (non-deleted) promotion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActivityRow {
    pub id: i32,
    pub employee_id: String,
    pub activity_id: i32,
    pub status: EmployeeActivityStatus,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
    pub promotion_id: Option<i32>,
    pub points_snapshot: Option<i32>,
    pub created_by_id: Option<String>,
    pub approved_by_id: Option<String>,
    pub approved_by_name: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub planned_at: Option<DateTime<Utc>>,
    pub activity_points: i32,
    pub promotion_status: Option<PromotionStatus>,
    pub from_role: Option<String>,
    pub to_role: Option<String>,
}

impl ActivityRow {
    /// C# `EmployeeActivityRules.IsInSentPromotion`.
    pub fn is_in_sent_promotion(&self) -> bool {
        self.promotion_status == Some(PromotionStatus::Sent)
    }

    /// C# `MarkApproved` on a loaded record.
    pub fn mark_approved(&mut self, approval: Approval) {
        self.status = EmployeeActivityStatus::Approved;
        self.accomplished_on = approval.accomplished_on;
        self.points_snapshot = Some(approval.points_snapshot);
        self.approved_by_id = approval.approved_by_id;
        self.approved_by_name = approval.approved_by_name;
        self.approved_at = Some(approval.approved_at);
    }

    fn persisted_differs(&self, other: &Self) -> bool {
        (
            self.activity_id,
            self.status,
            self.accomplished_on,
            &self.note,
            self.points_snapshot,
            &self.approved_by_id,
            &self.approved_by_name,
            self.approved_at,
            self.planned_at,
        ) != (
            other.activity_id,
            other.status,
            other.accomplished_on,
            &other.note,
            other.points_snapshot,
            &other.approved_by_id,
            &other.approved_by_name,
            other.approved_at,
            other.planned_at,
        )
    }
}

/// Which records [`load`] returns. Carry-over clones never match: they are promotion-derived and not
/// independently readable or editable.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RowFilter<'a> {
    pub id: Option<i32>,
    pub employee_id: Option<&'a str>,
    pub activity_id: Option<i32>,
    pub status: Option<EmployeeActivityStatus>,
    /// C# `IntegrationOwned`: recorded (and so owned) by this integration.
    pub integration: Option<&'a str>,
    /// Oldest first instead of newest first.
    pub oldest_first: bool,
}

/// The records matching `filter`, newest first (or oldest first).
pub(crate) async fn load(db: &mut PgConnection, filter: RowFilter<'_>) -> AppResult<Vec<ActivityRow>> {
    let rows = sqlx::query_as!(
        ActivityRow,
        r#"SELECT ea.id, ea.employee_id, ea.activity_id, ea.status AS "status: EmployeeActivityStatus",
                  ea.accomplished_on, ea.note, ea.promotion_id, ea.points_snapshot, ea.created_by_id,
                  ea.approved_by_id, ea.approved_by_name, ea.approved_at, ea.created_at, ea.updated_at, ea.planned_at,
                  act.points AS "activity_points!",
                  p.status AS "promotion_status?: PromotionStatus", p.from_role AS "from_role?", p.to_role AS "to_role?"
           FROM employee_activities ea
           JOIN activities act ON act.id = ea.activity_id
           LEFT JOIN promotions p ON p.id = ea.promotion_id AND NOT p.is_deleted
           WHERE ea.carried_from_promotion_id IS NULL
             AND ($1::int IS NULL OR ea.id = $1)
             AND ($2::text IS NULL OR ea.employee_id = $2)
             AND ($3::int IS NULL OR ea.activity_id = $3)
             AND ($4::text IS NULL OR ea.status = $4)
             AND ($5::text IS NULL OR (ea.approved_by_id IS NULL AND ea.approved_by_name = $5))
           ORDER BY CASE WHEN $6 THEN NULL ELSE ea.created_at END DESC, ea.id"#,
        filter.id,
        filter.employee_id,
        filter.activity_id,
        filter.status.map(|s| s.as_str()),
        filter.integration,
        filter.oldest_first,
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// C# `FindUserActivity`: the employee's standalone record `id`.
pub(crate) async fn find_user_activity(
    db: &mut PgConnection,
    employee_id: &str,
    id: i32,
) -> AppResult<Option<ActivityRow>> {
    let filter = RowFilter {
        id: Some(id),
        employee_id: Some(employee_id),
        ..RowFilter::default()
    };
    Ok(load(db, filter).await?.into_iter().next())
}

/// Writes the changes `row` holds compared with `before`, stamping them; nothing when no column changed
/// (EF saved only modified entities).
pub(crate) async fn save(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    before: &ActivityRow,
    row: &mut ActivityRow,
) -> AppResult<()> {
    if !row.persisted_differs(before) {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE employee_activities
         SET activity_id = $2, status = $3, accomplished_on = $4, note = $5, points_snapshot = $6,
             approved_by_id = $7, approved_by_name = $8, approved_at = $9, planned_at = $10,
             updated_at = $11, updated_by = $12
         WHERE id = $1",
        row.id,
        row.activity_id,
        row.status.as_str(),
        row.accomplished_on,
        row.note.as_deref(),
        row.points_snapshot,
        row.approved_by_id.as_deref(),
        row.approved_by_name.as_deref(),
        row.approved_at,
        row.planned_at,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    row.updated_at = Some(stamp.at);
    Ok(())
}

/// A record to insert.
#[derive(Debug, Clone, Default)]
pub(crate) struct NewEmployeeActivity {
    pub employee_id: String,
    pub activity_id: i32,
    pub status: EmployeeActivityStatus,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
    pub promotion_id: Option<i32>,
    pub points_snapshot: Option<i32>,
    pub approved_by_id: Option<String>,
    pub approved_by_name: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub carried_from_promotion_id: Option<i32>,
}

impl NewEmployeeActivity {
    /// C# `MarkApproved` on a new record.
    pub fn mark_approved(&mut self, approval: Approval) {
        self.status = EmployeeActivityStatus::Approved;
        self.accomplished_on = approval.accomplished_on;
        self.points_snapshot = Some(approval.points_snapshot);
        self.approved_by_id = approval.approved_by_id;
        self.approved_by_name = approval.approved_by_name;
        self.approved_at = Some(approval.approved_at);
    }
}

/// Inserts a record with the audit fields of `stamp`; returns the stored row.
pub(crate) async fn insert(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    new: &NewEmployeeActivity,
) -> AppResult<EmployeeActivityEntity> {
    let entity = sqlx::query_as!(
        EmployeeActivityEntity,
        r#"INSERT INTO employee_activities
               (employee_id, activity_id, status, accomplished_on, note, promotion_id, points_snapshot,
                approved_by_id, approved_by_name, approved_at, carried_from_promotion_id,
                created_at, created_by_id, updated_at, updated_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $12, $14)
           RETURNING id, employee_id, activity_id, status AS "status: EmployeeActivityStatus", accomplished_on, note,
                     promotion_id, points_snapshot, created_by_id, approved_by_id, approved_at, created_at,
                     updated_at, updated_by, approved_by_name, carried_from_promotion_id, planned_at"#,
        new.employee_id,
        new.activity_id,
        new.status.as_str(),
        new.accomplished_on,
        new.note.as_deref(),
        new.promotion_id,
        new.points_snapshot,
        new.approved_by_id.as_deref(),
        new.approved_by_name.as_deref(),
        new.approved_at,
        new.carried_from_promotion_id,
        stamp.at,
        stamp.user_id.as_deref(),
        stamp.user_id.as_deref(),
    )
    .fetch_one(db)
    .await?;
    Ok(entity)
}

/// Deletes one record.
pub(crate) async fn delete(db: &mut PgConnection, id: i32) -> AppResult<()> {
    sqlx::query!("DELETE FROM employee_activities WHERE id = $1", id)
        .execute(db)
        .await?;
    Ok(())
}
