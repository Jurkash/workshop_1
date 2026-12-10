//! Activities recorded by other internal apps (C# `EmployeeActivitiesService`, the `IntegrationsController` part).
//! A record an integration writes is approved at once and owned by it: `approved_by_name` holds its name.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::EmployeeActivityStatus;
use leohr_core::{AppError, AppResult, AppState};

use super::dto::{
    IntegrationActivityDto, IntegrationEmployeeActivitiesFilter, IntegrationEmployeeActivityDto,
    RecordEmployeeActivityRequest, UpdateIntegrationEmployeeActivityRequest,
};
use super::internal::rows::{self, NewEmployeeActivity, RowFilter};
use super::internal::rules::{self, Approval};
use super::internal::{data, messages};
use super::service::sync_criteria_ticks;

/// The activities integrations may record, by category and name.
pub async fn get_activities(state: &AppState) -> AppResult<Vec<IntegrationActivityDto>> {
    let mut conn = state.db.acquire().await?;
    Ok(data::integration_activities(&mut conn)
        .await?
        .into_iter()
        .map(|a| IntegrationActivityDto {
            id: a.id,
            category: a.category,
            name: a.name,
            points: a.points,
            within_period: a.within_period,
        })
        .collect())
}

/// Records an accomplished activity as approved; idempotent for the same activity and day.
pub async fn record_employee_activity(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: RecordEmployeeActivityRequest,
) -> AppResult<()> {
    let accomplished_on = request.accomplished_on;
    rules::validate_accomplished_on(EmployeeActivityStatus::Approved, accomplished_on)?;
    let employee_id = request.employee_id.unwrap_or_default();

    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let activity = data::find_integration_activity(&mut tx, request.activity_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::ACTIVITY, request.activity_id))?;
    if lookup.get_by_id(&employee_id).await.is_none() {
        return Err(AppError::not_found(messages::EMPLOYEE, &employee_id));
    }

    let filter = RowFilter {
        employee_id: Some(&employee_id),
        activity_id: Some(activity.id),
        oldest_first: true,
        ..RowFilter::default()
    };
    let existing = rows::load(&mut tx, filter).await?;
    if existing
        .iter()
        .any(|x| x.status == EmployeeActivityStatus::Approved && x.accomplished_on == accomplished_on)
    {
        return Ok(());
    }

    // Without a client_id the record keeps the old shared marker, so the POST contract is unchanged.
    let approved_by_name = rules::integration_name(user).unwrap_or_else(|| messages::EXTERNAL_INTEGRATION.to_owned());
    let approval = Approval {
        accomplished_on,
        points_snapshot: activity.points,
        approved_by_id: None,
        approved_by_name: Some(approved_by_name),
        approved_at: stamp.at,
    };
    let pending = existing
        .into_iter()
        .find(|x| x.status != EmployeeActivityStatus::Approved && !x.is_in_sent_promotion());
    let (status, promotion_id) = match pending {
        Some(mut row) => {
            let before = row.clone();
            row.mark_approved(approval);
            if request.note.is_some() {
                row.note = request.note;
            }
            rows::save(&mut tx, &stamp, &before, &mut row).await?;
            (row.status, row.promotion_id)
        }
        None => {
            data::validate_duplicate(&mut tx, &employee_id, &activity).await?;
            let mut new = NewEmployeeActivity {
                promotion_id: data::resolve_active_promotion_id(&mut tx, &employee_id).await?,
                employee_id,
                activity_id: activity.id,
                note: request.note,
                ..NewEmployeeActivity::default()
            };
            new.mark_approved(approval);
            rows::insert(&mut tx, &stamp, &new).await?;
            (new.status, new.promotion_id)
        }
    };
    sync_criteria_ticks(state, &mut tx, &stamp, status, promotion_id).await?;
    tx.commit().await?;
    Ok(())
}

/// The records the calling integration owns for one employee, by accomplished day.
pub async fn get_employee_activities(
    state: &AppState,
    user: &CurrentUser,
    filter: IntegrationEmployeeActivitiesFilter,
) -> AppResult<Vec<IntegrationEmployeeActivityDto>> {
    let integration_name =
        rules::integration_name(user).ok_or_else(|| AppError::forbidden(messages::INTEGRATION_NOT_IDENTIFIED))?;
    let activities = sqlx::query_as!(
        IntegrationEmployeeActivityDto,
        r#"SELECT ea.id, ea.activity_id, act.name AS activity_name, ea.accomplished_on, ea.points_snapshot, ea.note,
                  (p.id IS NULL OR p.status <> 'Sent') AS "editable!"
           FROM employee_activities ea
           JOIN activities act ON act.id = ea.activity_id
           LEFT JOIN promotions p ON p.id = ea.promotion_id AND NOT p.is_deleted
           WHERE ea.approved_by_id IS NULL AND ea.approved_by_name = $1 AND ea.carried_from_promotion_id IS NULL
             AND ea.employee_id = $2
             AND ($3::int IS NULL OR ea.activity_id = $3)
             AND ($4::date IS NULL OR ea.accomplished_on = $4)
           ORDER BY ea.accomplished_on, ea.id"#,
        integration_name,
        filter.employee_id,
        filter.activity_id,
        filter.accomplished_on,
    )
    .fetch_all(&state.db)
    .await?;
    Ok(activities)
}

/// Corrects a record the calling integration owns (activity, day, note).
pub async fn update_employee_activity(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    request: UpdateIntegrationEmployeeActivityRequest,
) -> AppResult<()> {
    let integration_name =
        rules::integration_name(user).ok_or_else(|| AppError::forbidden(messages::INTEGRATION_NOT_IDENTIFIED))?;

    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let filter = RowFilter {
        id: Some(id),
        integration: Some(&integration_name),
        ..RowFilter::default()
    };
    let mut row = rows::load(&mut tx, filter)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE_ACTIVITY, id))?;
    if row.is_in_sent_promotion() {
        return Err(AppError::business_rule(messages::SENT_PROMOTION_READ_ONLY));
    }
    rules::validate_accomplished_on(EmployeeActivityStatus::Approved, request.accomplished_on)?;

    let before = row.clone();
    if request.activity_id != row.activity_id {
        let activity = data::find_integration_activity(&mut tx, request.activity_id)
            .await?
            .ok_or_else(|| AppError::not_found(messages::ACTIVITY, request.activity_id))?;
        // Skipped for an unchanged activity, which would count the record against itself.
        data::validate_duplicate(&mut tx, &row.employee_id, &activity).await?;
        row.activity_id = activity.id;
        row.activity_points = activity.points;
        row.points_snapshot = Some(activity.points);
    }
    row.accomplished_on = request.accomplished_on;
    if request.note.is_some() {
        row.note = request.note;
    }
    rows::save(&mut tx, &stamp, &before, &mut row).await?;
    sync_criteria_ticks(state, &mut tx, &stamp, row.status, row.promotion_id).await?;
    tx.commit().await?;
    Ok(())
}
