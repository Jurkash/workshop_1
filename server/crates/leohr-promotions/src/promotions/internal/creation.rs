//! C# `PromotionCreation`: inserting a promotion with its carried-over points, adopted records and first
//! automatic ticks, and creating the next one after a send.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::db::{OPEN_PROMOTION_INDEX, is_unique_violation};
use leohr_core::employees::{EmployeeLookup, EmployeeRef};
use leohr_core::entities::PromotionEntity;
use leohr_core::{AppError, AppResult, AppState};
use sqlx::{Connection, PgConnection};

use super::levels::{self, PromotionRequest};
use super::store::{self, NewPromotion, Tracked};
use super::{activity_rows, criteria, data, ladder, rules};

/// Why [`create`] failed.
#[derive(Debug)]
pub enum CreateError {
    /// The employee already has an open promotion (the `ix_promotions_employee_id_open` unique index).
    OpenPromotionExists,
    /// Anything else (C# let it throw).
    Failed(AppError),
}

impl From<AppError> for CreateError {
    fn from(e: AppError) -> Self {
        Self::Failed(e)
    }
}

impl From<sqlx::Error> for CreateError {
    fn from(e: sqlx::Error) -> Self {
        Self::Failed(e.into())
    }
}

/// C# `PromotionCreation.Create`: one transaction for the promotion and everything it starts with.
pub async fn create(
    state: &AppState,
    db: &mut PgConnection,
    stamp: &AuditStamp,
    request: &PromotionRequest,
    emp: Option<&EmployeeRef>,
) -> Result<PromotionEntity, CreateError> {
    let level_start_date = store::level_start_date(db, &request.employee_id).await?;
    let new = NewPromotion {
        employee_id: request.employee_id.clone(),
        from_role: request.from_role.clone(),
        to_role: request.to_role.clone(),
        technology: request.technology,
        promotion_holder_id: request.promotion_holder_id.clone(),
        level_start_date,
    };
    let mut tx = Connection::begin(&mut *db).await?;
    let inserted = store::insert(&mut tx, stamp, &new).await.map_err(|e| {
        if is_unique_violation(&e, OPEN_PROMOTION_INDEX) {
            CreateError::OpenPromotionExists
        } else {
            CreateError::Failed(e.into())
        }
    })?;
    let mut promotion = Tracked::new(inserted);
    carry_over_surplus_points(state, &mut tx, stamp, &promotion).await?;
    state
        .ports
        .promotion_activities
        .adopt_orphaned(&mut tx, stamp, &promotion)
        .await?;
    if super::ticks::sync_auto_criteria(&mut tx, &mut promotion, emp).await? {
        promotion.save(&mut tx, stamp).await?;
    }
    tx.commit().await?;
    Ok(promotion.into_inner())
}

/// C# `PromotionCreation.CreateNext`: the promotion to the level after the one just sent. Never fails the send:
/// errors are logged and `MissingPromotionsJob` creates it on its next run.
pub async fn create_next(
    state: &AppState,
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    sent: &PromotionEntity,
    emp: Option<&EmployeeRef>,
) {
    let Some(emp) = emp else {
        return;
    };
    match try_create_next(state, db, lookup, user, sent, emp).await {
        // Another request created it first.
        Ok(()) | Err(CreateError::OpenPromotionExists) => {}
        Err(CreateError::Failed(e)) => {
            tracing::error!(error = %e, promotion_id = sent.id, "Creating the promotion after a send failed");
        }
    }
}

async fn try_create_next(
    state: &AppState,
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    sent: &PromotionEntity,
    emp: &EmployeeRef,
) -> Result<(), CreateError> {
    if store::has_open(db, &sent.employee_id).await? {
        return Ok(());
    }
    let Some(technology) = ladder::technology_from_profile(emp.profile.as_deref()) else {
        return Ok(());
    };
    let track = levels::active_levels(db, Some(technology)).await?;
    let Some(to_role) = ladder::find_next_level(&track, &sent.to_role) else {
        return Ok(());
    };
    let holder_id = data::default_holder_id(db, lookup, Some(user), &sent.employee_id).await?;
    let request = PromotionRequest {
        employee_id: sent.employee_id.clone(),
        from_role: sent.to_role.clone(),
        to_role,
        technology,
        promotion_holder_id: holder_id,
    };
    create(state, db, &AuditStamp::for_user(user), &request, Some(emp)).await?;
    Ok(())
}

async fn carry_over_surplus_points(
    state: &AppState,
    db: &mut PgConnection,
    stamp: &AuditStamp,
    new_promotion: &PromotionEntity,
) -> AppResult<()> {
    let Some(previous) = store::last_sent(db, &new_promotion.employee_id, new_promotion.id).await? else {
        return Ok(());
    };
    let Some(required_score) = criteria::for_promotion(db, &previous)
        .await?
        .and_then(|c| c.activities_score)
    else {
        return Ok(());
    };
    let approved = activity_rows::approved_in_promotion(db, previous.id).await?;
    if approved.is_empty() {
        return Ok(());
    }
    // Measure the previous promotion's surplus against the same window boundaries its own detail view uses (its
    // reference date and its snapshotted level start), so the carried amount matches what it shows as achieved.
    let ref_date = previous.reference_date.unwrap_or(previous.created_at);
    let valid = rules::valid_approved(&approved, ref_date, previous.level_start_date);
    let surplus = valid.iter().map(|a| a.record.points_snapshot.unwrap_or(0)).sum::<i32>() - required_score;
    if surplus <= 0 {
        return Ok(());
    }
    let required_ids: Vec<i32> = criteria::for_promotion(db, new_promotion)
        .await?
        .map(|c| c.required_activities.iter().map(|a| a.id).collect())
        .unwrap_or_default();
    let carried = rules::select_carry_over(surplus, &valid, &required_ids);
    if carried.is_empty() {
        return Ok(());
    }
    state
        .ports
        .promotion_activities
        .add_carry_over(db, stamp, new_promotion, previous.id, &carried)
        .await
}
