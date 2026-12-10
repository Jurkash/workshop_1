//! Local stand-ins for the ports other slices implement: `PromotionActivities` (C# `PromotionActivitiesService`,
//! same rules and SQL) and `EmployeeLevelStart` (the people side), which a test can make fail.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{ActivityEntity, EmployeeActivityEntity, EmployeeActivityStatus, PromotionEntity};
use leohr_core::ports::{EmployeeLevelStart, PromotionActivities};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

const ACTIVITY_RESOURCE: &str = "Activity";

/// C# `PromotionActivitiesService` on the caller's connection.
#[derive(Debug, Default)]
pub struct FakePromotionActivities;

fn record(
    employee_id: &str,
    activity_id: i32,
    promotion_id: i32,
    status: EmployeeActivityStatus,
) -> EmployeeActivityEntity {
    EmployeeActivityEntity {
        id: 0,
        employee_id: employee_id.to_owned(),
        activity_id,
        status,
        accomplished_on: None,
        note: None,
        promotion_id: Some(promotion_id),
        points_snapshot: None,
        created_by_id: None,
        approved_by_id: None,
        approved_at: None,
        created_at: Utc::now(),
        updated_at: None,
        updated_by: None,
        approved_by_name: None,
        carried_from_promotion_id: None,
        planned_at: None,
    }
}

async fn insert(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    r: &EmployeeActivityEntity,
) -> AppResult<EmployeeActivityEntity> {
    let planned_at = (r.status == EmployeeActivityStatus::Planned).then_some(stamp.at);
    Ok(sqlx::query_as!(
        EmployeeActivityEntity,
        r#"INSERT INTO employee_activities (employee_id, activity_id, status, accomplished_on, note, promotion_id,
                                            points_snapshot, created_by_id, approved_by_id, approved_at, created_at,
                                            updated_at, updated_by, approved_by_name, carried_from_promotion_id,
                                            planned_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11, $12, $13, $14, $15)
           RETURNING id, employee_id, activity_id, status AS "status: EmployeeActivityStatus", accomplished_on, note,
                     promotion_id, points_snapshot, created_by_id, approved_by_id, approved_at, created_at, updated_at,
                     updated_by, approved_by_name, carried_from_promotion_id, planned_at"#,
        r.employee_id,
        r.activity_id,
        r.status.as_str(),
        r.accomplished_on,
        r.note,
        r.promotion_id,
        r.points_snapshot,
        stamp.user_id.as_deref(),
        r.approved_by_id,
        r.approved_at,
        stamp.at,
        stamp.user_id.as_deref(),
        r.approved_by_name,
        r.carried_from_promotion_id,
        planned_at
    )
    .fetch_one(db)
    .await?)
}

struct State {
    status: EmployeeActivityStatus,
    created_by_id: Option<String>,
    carried_from_promotion_id: Option<i32>,
}

async fn find_in_promotion(db: &mut PgConnection, promotion_id: i32, id: i32) -> AppResult<State> {
    sqlx::query_as!(
        State,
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
impl PromotionActivities for FakePromotionActivities {
    async fn add_planned(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion: &PromotionEntity,
        activities: &[ActivityEntity],
        note: Option<&str>,
    ) -> AppResult<Vec<EmployeeActivityEntity>> {
        let mut added = Vec::new();
        for activity in activities {
            let mut new = record(
                &promotion.employee_id,
                activity.id,
                promotion.id,
                EmployeeActivityStatus::Planned,
            );
            new.note = note.map(str::to_owned);
            added.push(insert(db, stamp, &new).await?);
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
        let state = find_in_promotion(db, promotion_id, employee_activity_id).await?;
        if !user.can_write_manage()
            && state
                .created_by_id
                .as_deref()
                .is_some_and(|c| Some(c) != user.user_id())
        {
            return Err(AppError::forbidden("You can only remove activities you created."));
        }
        if state.status != EmployeeActivityStatus::Planned {
            return Err(AppError::business_rule("Only planned activities can be removed."));
        }
        sqlx::query!("DELETE FROM employee_activities WHERE id = $1", employee_activity_id)
            .execute(db)
            .await?;
        Ok(())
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
        let row = sqlx::query!(
            r#"SELECT status AS "status: EmployeeActivityStatus", points_snapshot, activity_id
                 FROM employee_activities WHERE id = $1 AND employee_id = $2"#,
            employee_activity_id,
            employee_id
        )
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| AppError::not_found(ACTIVITY_RESOURCE, employee_activity_id))?;
        match row.status {
            EmployeeActivityStatus::Approved => return Err(AppError::business_rule("Activity is already approved.")),
            EmployeeActivityStatus::Planned => {
                return Err(AppError::business_rule(
                    "A planned activity must be marked as done before it can be approved.",
                ));
            }
            EmployeeActivityStatus::SelfReported => {}
        }
        if accomplished_on > stamp.at.date_naive() {
            return Err(AppError::business_rule(
                "Date accomplished cannot be in the future for approved activities.",
            ));
        }
        let points = match row.points_snapshot {
            Some(points) => points,
            None => sqlx::query_scalar!("SELECT points FROM activities WHERE id = $1", row.activity_id)
                .fetch_optional(&mut *db)
                .await?
                .unwrap_or(0),
        };
        sqlx::query!(
            "UPDATE employee_activities
                SET status = 'Approved', accomplished_on = $2, points_snapshot = $3, approved_by_id = $4,
                    approved_by_name = $5, approved_at = $6, updated_at = $6, updated_by = $7
              WHERE id = $1",
            employee_activity_id,
            accomplished_on,
            points,
            approved_by_id,
            approved_by_name,
            stamp.at,
            stamp.user_id.as_deref()
        )
        .execute(db)
        .await?;
        Ok(())
    }

    async fn revert_approval(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion_id: i32,
        employee_activity_id: i32,
    ) -> AppResult<()> {
        let state = find_in_promotion(db, promotion_id, employee_activity_id).await?;
        if state.status != EmployeeActivityStatus::Approved {
            return Err(AppError::business_rule("Only approved activities can be reverted."));
        }
        if state.carried_from_promotion_id.is_some() {
            return Err(AppError::business_rule(
                "An activity carried over from a previous promotion can't be reverted.",
            ));
        }
        sqlx::query!(
            "UPDATE employee_activities
                SET status = 'SelfReported', points_snapshot = NULL, approved_by_id = NULL, approved_by_name = NULL,
                    approved_at = NULL, updated_at = $2, updated_by = $3
              WHERE id = $1",
            employee_activity_id,
            stamp.at,
            stamp.user_id.as_deref()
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
        for (source, points) in carried {
            let mut clone = record(
                &to_promotion.employee_id,
                source.activity_id,
                to_promotion.id,
                EmployeeActivityStatus::Approved,
            );
            clone.accomplished_on = Some(stamp.at.date_naive());
            clone.note.clone_from(&source.note);
            clone.points_snapshot = Some(*points);
            clone.approved_by_id.clone_from(&source.approved_by_id);
            clone.approved_by_name.clone_from(&source.approved_by_name);
            clone.approved_at = source.approved_at;
            clone.carried_from_promotion_id = Some(from_promotion_id);
            insert(db, stamp, &clone).await?;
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
                AND ((a.status = 'SelfReported'
                        AND NOT EXISTS (SELECT 1 FROM promotions p
                                         WHERE p.id = a.promotion_id AND NOT p.is_deleted
                                           AND p.status IN ('InProgress', 'Ready')))
                     OR (a.status = 'Approved' AND a.promotion_id IS NULL AND a.carried_from_promotion_id IS NULL))",
            promotion.employee_id,
            promotion.id,
            stamp.at,
            stamp.user_id.as_deref()
        )
        .execute(db)
        .await?;
        Ok(())
    }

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

/// The people side's level start (`employee_extensions`); `fail(true)` makes it fail like the C# `FailingLevelStart`.
#[derive(Debug, Default)]
pub struct FakeLevelStart {
    failing: AtomicBool,
}

impl FakeLevelStart {
    /// Makes every later call fail (or succeed again).
    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }
}

#[async_trait]
impl EmployeeLevelStart for FakeLevelStart {
    async fn set_level_start_date(
        &self,
        db: &mut PgConnection,
        employee_id: &str,
        date: DateTime<Utc>,
    ) -> AppResult<()> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(AppError::internal("Simulated failure after the email went out."));
        }
        sqlx::query!(
            "INSERT INTO employee_extensions (employee_id, level_start_date) VALUES ($1, $2)
             ON CONFLICT (employee_id) DO UPDATE SET level_start_date = EXCLUDED.level_start_date",
            employee_id,
            date
        )
        .execute(db)
        .await?;
        Ok(())
    }
}
