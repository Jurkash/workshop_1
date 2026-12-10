//! The job use cases of C# `PromotionsService`: creating missing promotions, removing leavers' open promotions
//! and emailing HR about promotions that became ready.

use std::collections::HashSet;

use leohr_core::audit::AuditStamp;
use leohr_core::email::{EmployeeEmail, catalog};
use leohr_core::employees::EmployeeLookup;
use leohr_core::{AppError, AppResult, AppState};
use sqlx::Connection;

use crate::promotions::internal::creation::{self, CreateError};
use crate::promotions::internal::data::DEFAULT_PROMOTION_HOLDER;
use crate::promotions::internal::{levels, messages, store};

/// C# `CreateMissingPromotions`: one open promotion per active employee with a promotion track.
pub async fn create_missing_promotions(state: &AppState, lookup: &EmployeeLookup) -> AppResult<i32> {
    let employees = lookup.get_all_active().await?;
    let mut conn = state.db.acquire().await?;
    let with_open: HashSet<String> = sqlx::query_scalar!(
        "SELECT employee_id FROM promotions WHERE status IN ('InProgress', 'Ready') AND NOT is_deleted"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let last_promoted_to = levels::last_promoted_to_roles(&mut conn).await?;
    let all_levels = levels::active_levels(&mut conn, None).await?;

    // No signed-in HR here, so the company default stands in for a per-user setting.
    let default_holder_id = if employees.iter().any(|e| e.id == DEFAULT_PROMOTION_HOLDER) {
        DEFAULT_PROMOTION_HOLDER
    } else {
        ""
    };

    let mut created = 0;
    for emp in employees.iter().filter(|e| !with_open.contains(&e.id)) {
        let request = levels::missing_promotion_request(
            emp,
            last_promoted_to.get(&emp.id).map(String::as_str),
            &all_levels,
            default_holder_id,
        );
        // Re-checked per employee: HR can create one by hand while this loop runs.
        let Some(request) = request else { continue };
        if store::has_open(&mut conn, &emp.id).await? {
            continue;
        }
        match creation::create(state, &mut conn, &AuditStamp::system(), &request, Some(emp)).await {
            Ok(_) => created += 1,
            Err(CreateError::OpenPromotionExists) => {}
            Err(CreateError::Failed(e)) => {
                tracing::error!(error = %e, employee_id = %emp.id, "Creating the missing promotion failed");
            }
        }
    }
    Ok(created)
}

/// C# `DeleteLeaversPromotions`: soft-deletes the open promotions of employees the API reports inactive (an
/// absent employee is unknown, not a leaver), unless more than the configured maximum would go at once.
pub async fn delete_leavers_promotions(state: &AppState, lookup: &EmployeeLookup) -> AppResult<i32> {
    let active_by_id = lookup.get_active_flags_by_id().await?;
    let mut conn = state.db.acquire().await?;
    let open_employee_ids = sqlx::query_scalar!(
        "SELECT DISTINCT employee_id FROM promotions
          WHERE status IN ('InProgress', 'Ready') AND NOT is_deleted
          ORDER BY employee_id"
    )
    .fetch_all(&mut *conn)
    .await?;

    let missing: Vec<&String> = open_employee_ids
        .iter()
        .filter(|id| !active_by_id.contains_key(*id))
        .collect();
    if !missing.is_empty() {
        tracing::warn!(
            count = missing.len(),
            employee_ids = ?missing,
            "Kept the open promotions of employees missing from the Employee API"
        );
    }
    let leaver_ids: Vec<String> = open_employee_ids
        .iter()
        .filter(|id| active_by_id.get(*id) == Some(&false))
        .cloned()
        .collect();
    if leaver_ids.is_empty() {
        return Ok(0);
    }

    let promotion_ids = sqlx::query_scalar!(
        "SELECT id FROM promotions
          WHERE status IN ('InProgress', 'Ready') AND NOT is_deleted AND employee_id = ANY($1)
          ORDER BY id",
        &leaver_ids[..]
    )
    .fetch_all(&mut *conn)
    .await?;
    let count = i32::try_from(promotion_ids.len()).map_err(AppError::internal)?;
    let max_removals = state.settings.promotions.max_leavers_per_cleanup;
    if count > max_removals {
        tracing::error!(
            count,
            max = max_removals,
            "Removed no leavers' promotions: too many would be removed at once"
        );
        return Ok(0);
    }

    let stamp = AuditStamp::system();
    let mut tx = Connection::begin(&mut *conn).await?;
    state
        .ports
        .promotion_activities
        .delete_all_for_promotions(&mut tx, &promotion_ids)
        .await?;
    sqlx::query!(
        "UPDATE promotions SET is_deleted = true, updated_at = $2, updated_by = $3 WHERE id = ANY($1)",
        &promotion_ids[..],
        stamp.at,
        stamp.user_id.as_deref()
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(count)
}

/// C# `NotifyReadyPromotions`: emails HR once about every promotion that became ready.
pub async fn notify_ready_promotions(state: &AppState, lookup: &EmployeeLookup) -> AppResult<i32> {
    let mut conn = state.db.acquire().await?;
    let ready = sqlx::query!(
        "SELECT id, employee_id, to_role FROM promotions
          WHERE status = 'Ready' AND ready_email_sent_at IS NULL AND NOT is_deleted
          ORDER BY id"
    )
    .fetch_all(&mut *conn)
    .await?;
    if ready.is_empty() {
        return Ok(0);
    }

    // Marked before sending: a failed email is logged, never retried, so HR is never told twice.
    let stamp = AuditStamp::system();
    let ids: Vec<i32> = ready.iter().map(|p| p.id).collect();
    sqlx::query!(
        "UPDATE promotions SET ready_email_sent_at = $2, updated_at = $2, updated_by = $3 WHERE id = ANY($1)",
        &ids[..],
        stamp.at,
        stamp.user_id.as_deref()
    )
    .execute(&mut *conn)
    .await?;

    let mut sent = 0;
    for promotion in &ready {
        match send_ready_email(state, lookup, promotion.id, &promotion.employee_id, &promotion.to_role).await {
            Ok(()) => sent += 1,
            Err(e) => tracing::error!(
                error = %e,
                promotion_id = promotion.id,
                "The Ready to Send email for a promotion could not be sent"
            ),
        }
    }
    Ok(sent)
}

async fn send_ready_email(
    state: &AppState,
    lookup: &EmployeeLookup,
    promotion_id: i32,
    employee_id: &str,
    to_role: &str,
) -> AppResult<()> {
    let emp = lookup
        .get_by_id(employee_id)
        .await
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE, employee_id))?;
    state
        .email_service(lookup)
        .send_for_employee(EmployeeEmail {
            template_id: catalog::PROMOTION_READY,
            employee_id: &emp.id,
            parameters: vec![
                ("firstName", emp.first_name.clone()),
                ("lastName", emp.last_name.clone()),
                ("toRole", to_role.to_owned()),
                ("promotionLink", state.settings.email.promotion_url(promotion_id)),
            ],
            ..Default::default()
        })
        .await
}
