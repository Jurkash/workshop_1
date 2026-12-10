//! The activity use cases of C# `PromotionsService`: planning, removing, approving and reverting activities of a
//! promotion. The records themselves are written by the `PromotionActivities` port.

use chrono::NaiveDate;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{ActivityEntity, PromotionEntity, PromotionStatus};
use leohr_core::{AppError, AppResult, AppState, NoContent};
use sqlx::{Connection, PgConnection};

use super::write::load_unsent;
use crate::promotions::dto::{AddActivitiesResult, AddActivityRequest, PromotionActivityDto};
use crate::promotions::internal::{access, activity_rows, mapper, messages, store, ticks};

/// `POST /api/promotions/{id}/activities`: plans one catalogue activity.
pub async fn add_activity(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    request: AddActivityRequest,
) -> AppResult<PromotionActivityDto> {
    let mut conn = state.db.acquire().await?;
    let promotion = load_modifiable(&mut conn, user, id).await?;
    let activity = activity_rows::find_activity(&mut conn, request.activity_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::ACTIVITY, request.activity_id))?;
    if !activity_rows::activity_ids_on_promotion(&mut conn, id, &[activity.id])
        .await?
        .is_empty()
    {
        return Err(AppError::duplicate(messages::ACTIVITY_ALREADY_ADDED));
    }
    let added = state
        .ports
        .promotion_activities
        .add_planned(
            &mut conn,
            &AuditStamp::for_user(user),
            &promotion,
            std::slice::from_ref(&activity),
            request.note.as_deref(),
        )
        .await?;
    match added.as_slice() {
        [record] => Ok(mapper::activity(record, &activity)),
        _ => Err(AppError::internal(format!(
            "expected one planned record, got {}",
            added.len()
        ))),
    }
}

/// `POST /api/promotions/{id}/activities/batch`: plans every active activity not on the promotion yet.
pub async fn add_activities(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    activity_ids: Vec<i32>,
) -> AppResult<AddActivitiesResult> {
    let mut conn = state.db.acquire().await?;
    let promotion = load_modifiable(&mut conn, user, id).await?;
    let activities = activity_rows::active_activities(&mut conn, &activity_ids).await?;
    let not_found: Vec<i32> = activity_ids
        .iter()
        .copied()
        .filter(|id| !activities.iter().any(|a| a.id == *id))
        .collect();
    let existing = activity_rows::activity_ids_on_promotion(&mut conn, id, &activity_ids).await?;
    let new_activities: Vec<ActivityEntity> = activities.into_iter().filter(|a| !existing.contains(&a.id)).collect();
    if new_activities.is_empty() {
        return Ok(AddActivitiesResult {
            added: Vec::new(),
            not_found,
            already_exists: existing,
        });
    }
    let added = state
        .ports
        .promotion_activities
        .add_planned(
            &mut conn,
            &AuditStamp::for_user(user),
            &promotion,
            &new_activities,
            Some(""),
        )
        .await?;
    let added = added
        .iter()
        .map(|record| {
            new_activities
                .iter()
                .find(|a| a.id == record.activity_id)
                .map(|activity| mapper::activity(record, activity))
                .ok_or_else(|| AppError::internal(format!("planned record {} has no activity", record.id)))
        })
        .collect::<AppResult<Vec<_>>>()?;
    Ok(AddActivitiesResult {
        added,
        not_found,
        already_exists: existing,
    })
}

/// `DELETE /api/promotions/{id}/activities/{employeeActivityId}`.
pub async fn remove_activity(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    employee_activity_id: i32,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    load_modifiable(&mut conn, user, id).await?;
    state
        .ports
        .promotion_activities
        .remove_planned(&mut conn, id, employee_activity_id, user)
        .await?;
    Ok(NoContent)
}

/// `PATCH …/activities/{employeeActivityId}/approve`: approves a self-reported record and re-ticks the score.
pub async fn approve_activity(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    employee_activity_id: i32,
    accomplished_on: NaiveDate,
    approved_by_id: Option<&str>,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let mut promotion = load_unsent(&mut conn, id).await?;
    let stamp = AuditStamp::for_user(user);
    let mut tx = Connection::begin(&mut *conn).await?;
    state
        .ports
        .promotion_activities
        .approve(
            &mut tx,
            &stamp,
            &promotion.employee_id,
            employee_activity_id,
            accomplished_on,
            approved_by_id,
            user.full_name().as_deref(),
        )
        .await?;
    ticks::sync_score(&mut tx, &mut promotion).await?;
    promotion.save(&mut tx, &stamp).await?;
    tx.commit().await?;
    Ok(NoContent)
}

/// `PATCH …/activities/{employeeActivityId}/revert-approval`.
pub async fn revert_activity_approval(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    employee_activity_id: i32,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let mut promotion = load_unsent(&mut conn, id).await?;
    let stamp = AuditStamp::for_user(user);
    let mut tx = Connection::begin(&mut *conn).await?;
    state
        .ports
        .promotion_activities
        .revert_approval(&mut tx, &stamp, id, employee_activity_id)
        .await?;
    ticks::sync_score(&mut tx, &mut promotion).await?;
    promotion.save(&mut tx, &stamp).await?;
    tx.commit().await?;
    Ok(NoContent)
}

/// C# `LoadModifiablePromotion`: HR writers or the employee, and only while in progress.
async fn load_modifiable(db: &mut PgConnection, user: &CurrentUser, id: i32) -> AppResult<PromotionEntity> {
    let promotion = store::find(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?;
    access::ensure_can_modify(&promotion, user)?;
    if promotion.status != PromotionStatus::InProgress {
        return Err(AppError::business_rule(messages::PROMOTION_NOT_IN_PROGRESS));
    }
    Ok(promotion)
}
