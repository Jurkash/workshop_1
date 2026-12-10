//! The employee's own activity records (C# `EmployeeActivitiesService`, the `EmployeeActivitiesController` part).

use std::collections::HashMap;

use chrono::{NaiveDate, NaiveTime};
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::{EmployeeLookup, EmployeeRef, with_hr_managers};
use leohr_core::entities::{ActivityCategory, EmployeeActivityStatus};
use leohr_core::{AppError, AppResult, AppState};
use sqlx::PgConnection;

use super::dto::{
    ApproveEmployeeActivityRequest, CreateEmployeeActivityRequest, EmployeeActivityDto, PlannedActivityDto,
    PlannedActivityFilter, SelfReportRequest, UpdateEmployeeActivityRequest,
};
use super::internal::rows::{self, ActivityRow, NewEmployeeActivity, RowFilter};
use super::internal::rules::{self, Approval};
use super::internal::{data, messages};

const MAX_PLANNED_ACTIVITIES: i64 = 1000;

/// The employee's standalone records, newest first, optionally of one status.
pub async fn get_all(
    state: &AppState,
    lookup: &EmployeeLookup,
    employee_id: &str,
    status: Option<EmployeeActivityStatus>,
) -> AppResult<Vec<EmployeeActivityDto>> {
    let mut conn = state.db.acquire().await?;
    // Carry-over clones are excluded: they would double-list an activity.
    let filter = RowFilter {
        employee_id: Some(employee_id),
        status,
        ..RowFilter::default()
    };
    let rows = rows::load(&mut conn, filter).await?;
    Ok(with_creator_names(lookup, rows.iter().map(EmployeeActivityDto::from).collect()).await)
}

/// One standalone record of the employee; `None` when there is none.
pub async fn get_by_id(
    state: &AppState,
    lookup: &EmployeeLookup,
    employee_id: &str,
    id: i32,
) -> AppResult<Option<EmployeeActivityDto>> {
    let mut conn = state.db.acquire().await?;
    let Some(row) = rows::find_user_activity(&mut conn, employee_id, id).await? else {
        return Ok(None);
    };
    Ok(with_creator_names(lookup, vec![EmployeeActivityDto::from(&row)])
        .await
        .pop())
}

/// Records an activity for the employee; only managers may record it straight as approved.
pub async fn create(
    state: &AppState,
    user: &CurrentUser,
    employee_id: &str,
    request: CreateEmployeeActivityRequest,
) -> AppResult<EmployeeActivityDto> {
    if !user.can_write_manage() && request.status == EmployeeActivityStatus::Approved {
        return Err(AppError::forbidden(messages::ONLY_ADMINS_CREATE_APPROVED));
    }
    let done = matches!(
        request.status,
        EmployeeActivityStatus::SelfReported | EmployeeActivityStatus::Approved
    );
    if done && request.accomplished_on.is_none() {
        return Err(AppError::business_rule(messages::ACCOMPLISHED_ON_REQUIRED));
    }
    rules::validate_accomplished_on(request.status, request.accomplished_on)?;

    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let activity = data::find_activity(&mut tx, request.activity_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::ACTIVITY, request.activity_id))?;
    data::validate_duplicate(&mut tx, employee_id, &activity).await?;

    if let Some(requested) = request.promotion_id {
        if !data::is_employee_promotion(&mut tx, employee_id, requested).await? {
            return Err(AppError::not_found(messages::PROMOTION, requested));
        }
        if data::is_sent_promotion(&mut tx, requested).await? {
            return Err(AppError::business_rule(messages::SENT_PROMOTION_READ_ONLY));
        }
    }
    let promotion_id = match request.promotion_id {
        Some(id) => Some(id),
        None => data::resolve_active_promotion_id(&mut tx, employee_id).await?,
    };

    let mut new = NewEmployeeActivity {
        employee_id: employee_id.to_owned(),
        activity_id: request.activity_id,
        status: request.status,
        accomplished_on: request.accomplished_on,
        note: request.note,
        promotion_id,
        ..NewEmployeeActivity::default()
    };
    if request.status == EmployeeActivityStatus::Approved {
        new.mark_approved(Approval {
            accomplished_on: request.accomplished_on,
            points_snapshot: activity.points,
            approved_by_id: request.created_by_id,
            approved_by_name: user.full_name(),
            approved_at: stamp.at,
        });
    }
    let id = rows::insert(&mut tx, &stamp, &new).await?.id;
    sync_criteria_ticks(state, &mut tx, &stamp, new.status, new.promotion_id).await?;
    let row = rows::find_user_activity(&mut tx, employee_id, id)
        .await?
        .ok_or_else(|| AppError::internal("the inserted employee activity was not found"))?;
    tx.commit().await?;
    Ok(EmployeeActivityDto::from(&row))
}

/// Changes a record's activity, date or note; an approved one only by a manager.
pub async fn update(
    state: &AppState,
    user: &CurrentUser,
    employee_id: &str,
    id: i32,
    request: UpdateEmployeeActivityRequest,
) -> AppResult<EmployeeActivityDto> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let mut row = find_modifiable(&mut tx, employee_id, id).await?;
    if row.status == EmployeeActivityStatus::Approved && !user.can_write_manage() {
        return Err(AppError::forbidden(messages::APPROVED_NOT_EDITABLE));
    }

    let before = row.clone();
    if let Some(activity_id) = request.activity_id.filter(|a| *a != row.activity_id) {
        let activity = data::find_activity(&mut tx, activity_id)
            .await?
            .ok_or_else(|| AppError::not_found(messages::ACTIVITY, activity_id))?;
        row.activity_id = activity.id;
        row.activity_points = activity.points;
        // The snapshot is taken at approval, so only an approved record carries one.
        if row.status == EmployeeActivityStatus::Approved {
            row.points_snapshot = Some(activity.points);
        }
    }
    if request.accomplished_on.is_some() {
        // row.status, not a request field — UpdateEmployeeActivityRequest can't change status.
        rules::validate_accomplished_on(row.status, request.accomplished_on)?;
    }
    row.accomplished_on = request.accomplished_on.or(row.accomplished_on);
    if request.note.is_some() {
        row.note = request.note;
    }

    rows::save(&mut tx, &stamp, &before, &mut row).await?;
    sync_criteria_ticks(state, &mut tx, &stamp, row.status, row.promotion_id).await?;
    tx.commit().await?;
    Ok(EmployeeActivityDto::from(&row))
}

/// The employee reports a planned activity as done.
pub async fn self_report(
    state: &AppState,
    user: &CurrentUser,
    employee_id: &str,
    id: i32,
    request: SelfReportRequest,
) -> AppResult<EmployeeActivityDto> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let mut row = find_modifiable(&mut tx, employee_id, id).await?;
    if row.status != EmployeeActivityStatus::Planned {
        return Err(AppError::business_rule(messages::ALREADY_SELF_REPORTED_OR_APPROVED));
    }
    rules::validate_accomplished_on(EmployeeActivityStatus::SelfReported, Some(request.accomplished_on))?;

    let before = row.clone();
    row.status = EmployeeActivityStatus::SelfReported;
    row.accomplished_on = Some(request.accomplished_on);
    if request.note.is_some() {
        row.note = request.note;
    }
    rows::save(&mut tx, &stamp, &before, &mut row).await?;
    tx.commit().await?;
    Ok(EmployeeActivityDto::from(&row))
}

/// HR approves a reported record, freezing the activity's current points.
pub async fn approve(
    state: &AppState,
    user: &CurrentUser,
    employee_id: &str,
    id: i32,
    request: ApproveEmployeeActivityRequest,
) -> AppResult<EmployeeActivityDto> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let mut row = find_modifiable(&mut tx, employee_id, id).await?;
    match row.status {
        EmployeeActivityStatus::Approved => return Err(AppError::business_rule(messages::ALREADY_APPROVED)),
        EmployeeActivityStatus::Planned => return Err(AppError::business_rule(messages::PLANNED_NOT_APPROVABLE)),
        EmployeeActivityStatus::SelfReported => {}
    }
    rules::validate_accomplished_on(EmployeeActivityStatus::Approved, request.accomplished_on)?;

    let before = row.clone();
    row.mark_approved(Approval {
        accomplished_on: request.accomplished_on,
        points_snapshot: row.activity_points,
        approved_by_id: request.approved_by_id,
        approved_by_name: user.full_name(),
        approved_at: stamp.at,
    });
    rows::save(&mut tx, &stamp, &before, &mut row).await?;
    sync_criteria_ticks(state, &mut tx, &stamp, row.status, row.promotion_id).await?;
    tx.commit().await?;
    Ok(EmployeeActivityDto::from(&row))
}

/// Deletes a record; a non-manager only one they created.
pub async fn delete(state: &AppState, user: &CurrentUser, employee_id: &str, id: i32) -> AppResult<()> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let row = find_modifiable(&mut tx, employee_id, id).await?;
    if !user.can_write_manage() && row.created_by_id.as_deref() != user.user_id() {
        return Err(AppError::forbidden(messages::CANNOT_DELETE_OTHERS_ACTIVITY));
    }
    rows::delete(&mut tx, row.id).await?;
    sync_criteria_ticks(state, &mut tx, &stamp, row.status, row.promotion_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Planned records of active employees outside sent promotions, by planned date (at most 1000).
pub async fn get_planned(
    state: &AppState,
    lookup: &EmployeeLookup,
    filter: PlannedActivityFilter,
) -> AppResult<Vec<PlannedActivityDto>> {
    // Active employees only, so a leaver's planned activities drop out of the list.
    let active = lookup.get_all_active().await?;
    let by_id: HashMap<&str, &EmployeeRef> = with_hr_managers(&active, &filter.hr_managers)
        .map(|e| (e.id.as_str(), e))
        .collect();
    if by_id.is_empty() {
        return Ok(Vec::new());
    }

    let employee_ids: Vec<String> = by_id.keys().map(|id| (*id).to_owned()).collect();
    let search = filter.search_term.filter(|t| !t.trim().is_empty());
    let (term, matching_ids) = match &search {
        Some(text) => (Some(text.trim().to_lowercase()), lookup.search_ids_by_name(text).await?),
        None => (None, Vec::new()),
    };
    let categories: Vec<String> = filter.categories.iter().map(|c| c.as_str().to_owned()).collect();
    let rows = sqlx::query!(
        r#"SELECT ea.id, ea.employee_id, ea.promotion_id, act.category AS "category: ActivityCategory", act.name,
                  COALESCE(ea.planned_at, ea.created_at) AS "planned_at!"
           FROM employee_activities ea
           JOIN activities act ON act.id = ea.activity_id
           LEFT JOIN promotions p ON p.id = ea.promotion_id AND NOT p.is_deleted
           WHERE ea.status = 'Planned' AND ea.employee_id = ANY($1) AND (p.id IS NULL OR p.status <> 'Sent')
             AND ($2::text IS NULL OR ea.employee_id = ANY($3) OR strpos(lower(act.name), $2) > 0)
             AND (cardinality($4::text[]) = 0 OR act.category = ANY($4))
           ORDER BY COALESCE(ea.planned_at, ea.created_at), ea.id
           LIMIT $5"#,
        &employee_ids[..],
        term,
        &matching_ids[..],
        &categories[..],
        MAX_PLANNED_ACTIVITIES,
    )
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let employee = by_id.get(r.employee_id.as_str())?;
            Some(PlannedActivityDto {
                employee_activity_id: r.id,
                employee_name: employee.display_name(),
                hr_manager: employee.hr_manager.clone(),
                employee_id: r.employee_id,
                promotion_id: r.promotion_id,
                category: r.category.as_str().to_owned(),
                name: r.name,
                planned_at: r.planned_at,
            })
        })
        .collect())
}

/// HR corrects when a planned record was really planned (not in the future).
pub async fn update_planned_date(
    state: &AppState,
    user: &CurrentUser,
    employee_id: &str,
    id: i32,
    planned_at: NaiveDate,
) -> AppResult<()> {
    if planned_at > rules::today() {
        return Err(AppError::business_rule(messages::FUTURE_PLANNED_DATE));
    }
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let mut row = rows::find_user_activity(&mut tx, employee_id, id)
        .await?
        .filter(|r| r.status == EmployeeActivityStatus::Planned)
        .ok_or_else(|| AppError::not_found(messages::PLANNED_ACTIVITY, id))?;
    if row.is_in_sent_promotion() {
        return Err(AppError::business_rule(messages::SENT_PROMOTION_READ_ONLY));
    }
    let before = row.clone();
    row.planned_at = Some(planned_at.and_time(NaiveTime::MIN).and_utc());
    rows::save(&mut tx, &stamp, &before, &mut row).await?;
    tx.commit().await?;
    Ok(())
}

/// The employee's standalone record, unless it belongs to a sent promotion.
async fn find_modifiable(db: &mut PgConnection, employee_id: &str, id: i32) -> AppResult<ActivityRow> {
    let row = rows::find_user_activity(db, employee_id, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE_ACTIVITY, id))?;
    if row.is_in_sent_promotion() {
        return Err(AppError::business_rule(messages::SENT_PROMOTION_READ_ONLY));
    }
    Ok(row)
}

// Promotions re-checks the score in the same transaction as the save.
pub(crate) async fn sync_criteria_ticks(
    state: &AppState,
    db: &mut PgConnection,
    stamp: &AuditStamp,
    status: EmployeeActivityStatus,
    promotion_id: Option<i32>,
) -> AppResult<()> {
    if let (EmployeeActivityStatus::Approved, Some(promotion_id)) = (status, promotion_id) {
        state
            .ports
            .promotion_criteria_ticks
            .sync_score(db, stamp, promotion_id)
            .await?;
    }
    Ok(())
}

async fn with_creator_names(
    lookup: &EmployeeLookup,
    mut activities: Vec<EmployeeActivityDto>,
) -> Vec<EmployeeActivityDto> {
    let mut creator_ids: Vec<String> = activities.iter().filter_map(|a| a.created_by_id.clone()).collect();
    creator_ids.sort();
    creator_ids.dedup();
    if creator_ids.is_empty() {
        return activities;
    }
    match lookup.get_names_by_ids(&creator_ids).await {
        Ok(names) => {
            for a in &mut activities {
                a.created_by_name = a.created_by_id.as_ref().and_then(|id| names.get(id).cloned());
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "Could not resolve activity creator names; showing records without them");
        }
    }
    activities
}
