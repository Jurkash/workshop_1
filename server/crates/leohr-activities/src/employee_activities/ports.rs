//! The slice's implementations of the cross-slice ports (C# `PromotionActivitiesService`,
//! `ActivityVersionsService`). Each writes on the caller's connection and never commits.

use async_trait::async_trait;
use chrono::NaiveDate;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{ActivityEntity, EmployeeActivityEntity, EmployeeActivityStatus, PromotionEntity};
use leohr_core::ports::{ActivityVersions, PromotionActivities};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::internal::rows::{self, NewEmployeeActivity};

const ACTIVITY_RESOURCE: &str = "Activity";
const REMOVE_OTHERS_ACTIVITY: &str = "You can only remove activities you created.";
const ONLY_PLANNED_REMOVABLE: &str = "Only planned activities can be removed.";
const ACTIVITY_ALREADY_APPROVED: &str = "Activity is already approved.";
const PLANNED_NOT_APPROVABLE: &str = "A planned activity must be marked as done before it can be approved.";
const ONLY_APPROVED_REVERTIBLE: &str = "Only approved activities can be reverted.";
const CARRIED_OVER_NOT_REVERTIBLE: &str = "An activity carried over from a previous promotion can't be reverted.";
const FUTURE_APPROVAL_DATE: &str = "Date accomplished cannot be in the future for approved activities.";

/// C# `PromotionActivitiesService` — the records attached to promotions, written for the Promotions slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionActivitiesService;

struct RecordState {
    status: EmployeeActivityStatus,
    created_by_id: Option<String>,
    carried_from_promotion_id: Option<i32>,
}

async fn find_in_promotion(db: &mut PgConnection, promotion_id: i32, id: i32) -> AppResult<RecordState> {
    sqlx::query_as!(
        RecordState,
        r#"SELECT status AS "status: EmployeeActivityStatus", created_by_id, carried_from_promotion_id
           FROM employee_activities WHERE id = $1 AND promotion_id = $2"#,
        id,
        promotion_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(ACTIVITY_RESOURCE, id))
}

#[async_trait]
impl PromotionActivities for PromotionActivitiesService {
    async fn add_planned(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion: &PromotionEntity,
        activities: &[ActivityEntity],
        note: Option<&str>,
    ) -> AppResult<Vec<EmployeeActivityEntity>> {
        let mut added = Vec::with_capacity(activities.len());
        for activity in activities {
            let new = NewEmployeeActivity {
                employee_id: promotion.employee_id.clone(),
                activity_id: activity.id,
                promotion_id: Some(promotion.id),
                status: EmployeeActivityStatus::Planned,
                note: note.map(str::to_owned),
                ..NewEmployeeActivity::default()
            };
            added.push(rows::insert(db, stamp, &new).await?);
        }
        Ok(added)
    }

    async fn remove_planned(
        &self,
        db: &mut PgConnection,
        promotion_id: i32,
        employee_activity_id: i32,
        user: &CurrentUser,
    ) -> AppResult<()> {
        let record = find_in_promotion(db, promotion_id, employee_activity_id).await?;
        if !user.can_write_manage()
            && record
                .created_by_id
                .as_deref()
                .is_some_and(|creator| Some(creator) != user.user_id())
        {
            return Err(AppError::forbidden(REMOVE_OTHERS_ACTIVITY));
        }
        if record.status != EmployeeActivityStatus::Planned {
            return Err(AppError::business_rule(ONLY_PLANNED_REMOVABLE));
        }
        rows::delete(db, employee_activity_id).await
    }

    async fn approve(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        employee_id: &str,
        employee_activity_id: i32,
        accomplished_on: NaiveDate,
        approved_by_id: Option<&str>,
        approved_by_name: Option<&str>,
    ) -> AppResult<()> {
        let record = sqlx::query!(
            r#"SELECT status AS "status: EmployeeActivityStatus", points_snapshot, activity_id
               FROM employee_activities WHERE id = $1 AND employee_id = $2"#,
            employee_activity_id,
            employee_id
        )
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| AppError::not_found(ACTIVITY_RESOURCE, employee_activity_id))?;
        match record.status {
            EmployeeActivityStatus::Approved => return Err(AppError::business_rule(ACTIVITY_ALREADY_APPROVED)),
            EmployeeActivityStatus::Planned => return Err(AppError::business_rule(PLANNED_NOT_APPROVABLE)),
            EmployeeActivityStatus::SelfReported => {}
        }
        if accomplished_on > stamp.at.date_naive() {
            return Err(AppError::business_rule(FUTURE_APPROVAL_DATE));
        }

        let points_snapshot = match record.points_snapshot {
            Some(points) => points,
            None => sqlx::query_scalar!("SELECT points FROM activities WHERE id = $1", record.activity_id)
                .fetch_optional(&mut *db)
                .await?
                .unwrap_or(0),
        };
        sqlx::query!(
            "UPDATE employee_activities
             SET status = $2, accomplished_on = $3, points_snapshot = $4, approved_by_id = $5, approved_by_name = $6,
                 approved_at = $7, updated_at = $7, updated_by = $8
             WHERE id = $1",
            employee_activity_id,
            EmployeeActivityStatus::Approved.as_str(),
            accomplished_on,
            points_snapshot,
            approved_by_id,
            approved_by_name,
            stamp.at,
            stamp.user_id.as_deref(),
        )
        .execute(db)
        .await?;
        Ok(())
    }

    // Back to pending; clearing the snapshot lets a later approval take the catalog's current points.
    async fn revert_approval(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion_id: i32,
        employee_activity_id: i32,
    ) -> AppResult<()> {
        let record = find_in_promotion(db, promotion_id, employee_activity_id).await?;
        if record.status != EmployeeActivityStatus::Approved {
            return Err(AppError::business_rule(ONLY_APPROVED_REVERTIBLE));
        }
        if record.carried_from_promotion_id.is_some() {
            return Err(AppError::business_rule(CARRIED_OVER_NOT_REVERTIBLE));
        }
        sqlx::query!(
            "UPDATE employee_activities
             SET status = $2, points_snapshot = NULL, approved_by_id = NULL, approved_by_name = NULL,
                 approved_at = NULL, updated_at = $3, updated_by = $4
             WHERE id = $1",
            employee_activity_id,
            EmployeeActivityStatus::SelfReported.as_str(),
            stamp.at,
            stamp.user_id.as_deref(),
        )
        .execute(db)
        .await?;
        Ok(())
    }

    async fn add_carry_over(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        to_promotion: &PromotionEntity,
        from_promotion_id: i32,
        carried: &[(EmployeeActivityEntity, i32)],
    ) -> AppResult<()> {
        let today = stamp.at.date_naive();
        for (source, points) in carried {
            let clone = NewEmployeeActivity {
                employee_id: to_promotion.employee_id.clone(),
                activity_id: source.activity_id,
                promotion_id: Some(to_promotion.id),
                status: EmployeeActivityStatus::Approved,
                accomplished_on: Some(today),
                note: source.note.clone(),
                points_snapshot: Some(*points),
                approved_by_id: source.approved_by_id.clone(),
                approved_by_name: source.approved_by_name.clone(),
                approved_at: source.approved_at,
                carried_from_promotion_id: Some(from_promotion_id),
            };
            rows::insert(db, stamp, &clone).await?;
        }
        Ok(())
    }

    async fn adopt_orphaned(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion: &PromotionEntity,
    ) -> AppResult<()> {
        sqlx::query!(
            "UPDATE employee_activities a
             SET carried_from_promotion_id = CASE
                     WHEN a.promotion_id IS NOT NULL AND a.carried_from_promotion_id IS NULL THEN a.promotion_id
                     ELSE a.carried_from_promotion_id END,
                 promotion_id = $2, updated_at = $3, updated_by = $4
             WHERE a.employee_id = $1
               AND (a.promotion_id IS NULL OR a.promotion_id <> $2)
               AND (
                   -- pending activity from no promotion or a finished one — follows the employee forward
                   (a.status = 'SelfReported'
                       AND NOT EXISTS (SELECT 1 FROM promotions p
                                       WHERE p.id = a.promotion_id AND NOT p.is_deleted
                                         AND p.status IN ('InProgress', 'Ready')))
                   -- activity approved before any promotion existed — attach it to the first one
                   -- (a carry-over clone left orphaned by a deleted promotion must not be revived here)
                   OR (a.status = 'Approved' AND a.promotion_id IS NULL AND a.carried_from_promotion_id IS NULL))",
            promotion.employee_id,
            promotion.id,
            stamp.at,
            stamp.user_id.as_deref(),
        )
        .execute(db)
        .await?;
        Ok(())
    }

    // Every activity of promotions soft-deleted because the employee left, whatever its status.
    async fn delete_all_for_promotions(&self, db: &mut PgConnection, promotion_ids: &[i32]) -> AppResult<()> {
        sqlx::query!(
            "DELETE FROM employee_activities WHERE promotion_id = ANY($1)",
            promotion_ids
        )
        .execute(db)
        .await?;
        Ok(())
    }
}

/// C# `ActivityVersionsService` — moves open records to a new version of their activity.
#[derive(Debug, Clone, Copy, Default)]
pub struct ActivityVersionsService;

#[async_trait]
impl ActivityVersions for ActivityVersionsService {
    async fn move_open_records(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        from_activity_id: i32,
        to_activity_id: i32,
    ) -> AppResult<()> {
        // Planned and SelfReported records outside sent promotions follow the edit; approved ones keep their version.
        sqlx::query!(
            "UPDATE employee_activities a
             SET activity_id = $2, updated_at = $3, updated_by = $4
             WHERE a.activity_id = $1 AND a.activity_id <> $2
               AND a.status IN ('Planned', 'SelfReported')
               AND NOT EXISTS (SELECT 1 FROM promotions p
                               WHERE p.id = a.promotion_id AND NOT p.is_deleted AND p.status = 'Sent')",
            from_activity_id,
            to_activity_id,
            stamp.at,
            stamp.user_id.as_deref(),
        )
        .execute(db)
        .await?;
        Ok(())
    }
}
