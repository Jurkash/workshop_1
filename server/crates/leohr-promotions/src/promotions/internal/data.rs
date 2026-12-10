//! C# `PromotionData`: the slice's reads that mix the database with Employee API data.

use std::collections::{HashMap, HashSet};

use leohr_core::auth::CurrentUser;
use leohr_core::email::Recipient;
use leohr_core::employees::{EmployeeLookup, EmployeeRef, with_hr_managers};
use leohr_core::entities::{ActivityCategory, ActivityPeriod, EmployeeActivityStatus, PromotionStatus};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::messages;
use crate::promotions::dto::{PendingApprovalDto, PromotionHistoryItem};

const MAX_PENDING_APPROVALS: i64 = 1000;

/// C# `AppSettingsEntity.DefaultPromotionHolder`.
pub const DEFAULT_PROMOTION_HOLDER: &str = "sh";

/// C# `LoadPendingApprovals`: self-reported records of the given employees, oldest first, at most 1000.
pub async fn pending_approvals(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    active_employee_ids: &[String],
) -> AppResult<Vec<PendingApprovalDto>> {
    let rows = sqlx::query!(
        r#"SELECT ea.id, ea.employee_id, ea.promotion_id, p.from_role AS "from_role?", p.to_role AS "to_role?",
                  a.category AS "category: ActivityCategory", a.name,
                  a.within_period AS "within_period: ActivityPeriod",
                  COALESCE(ea.points_snapshot, a.points) AS "points!",
                  ea.status AS "status: EmployeeActivityStatus", ea.accomplished_on, ea.note
             FROM employee_activities ea
             JOIN activities a ON a.id = ea.activity_id
             LEFT JOIN promotions p ON p.id = ea.promotion_id AND NOT p.is_deleted
            WHERE ea.status = 'SelfReported' AND ea.employee_id = ANY($1)
            ORDER BY ea.created_at, ea.id
            LIMIT $2"#,
        active_employee_ids,
        MAX_PENDING_APPROVALS
    )
    .fetch_all(db)
    .await?;
    let ids: Vec<String> = rows
        .iter()
        .map(|r| r.employee_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let by_id: HashMap<String, EmployeeRef> = lookup
        .get_by_ids(&ids)
        .await?
        .into_iter()
        .map(|e| (e.id.clone(), e))
        .collect();
    Ok(rows
        .into_iter()
        .map(|r| PendingApprovalDto {
            employee_activity_id: r.id,
            employee_name: by_id
                .get(&r.employee_id)
                .map(EmployeeRef::display_name)
                .unwrap_or_default(),
            employee_id: r.employee_id,
            promotion_id: r.promotion_id,
            from_role: r.from_role,
            to_role: r.to_role,
            category: r.category.as_str().to_owned(),
            name: r.name,
            within_period: r.within_period.as_str().to_owned(),
            points_snapshot: r.points,
            status: r.status,
            accomplished_on: r.accomplished_on,
            note: r.note,
        })
        .collect())
}

/// C# `GetDefaultHolderId`: the caller's saved holder, else the company default — when still an employee and not
/// the promoted employee. Either holder may have left since; a dangling id would be stored and then dropped from
/// the email.
pub async fn default_holder_id(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    user: Option<&CurrentUser>,
    promoted_employee_id: &str,
) -> AppResult<String> {
    let user_id = user.and_then(CurrentUser::user_id).unwrap_or_default();
    let saved = sqlx::query_scalar!(
        "SELECT promotion_default_holder FROM app_settings WHERE user_id = $1",
        user_id
    )
    .fetch_optional(db)
    .await?;
    let mut holder_id = String::new();
    if let Some(saved) = saved
        && is_employee(lookup, &saved).await
    {
        holder_id = saved;
    } else if is_employee(lookup, DEFAULT_PROMOTION_HOLDER).await {
        holder_id = DEFAULT_PROMOTION_HOLDER.to_owned();
    }
    Ok(if holder_id == promoted_employee_id {
        String::new()
    } else {
        holder_id
    })
}

/// C# `FindExtraCc`: the added CC recipients; every id must be an active employee with an email.
pub async fn extra_cc(lookup: &EmployeeLookup, employee_ids: Option<&[String]>) -> AppResult<Vec<Recipient>> {
    let Some(ids) = employee_ids.filter(|ids| !ids.is_empty()) else {
        return Ok(Vec::new());
    };
    let employees: Vec<EmployeeRef> = lookup
        .get_by_ids(ids)
        .await?
        .into_iter()
        .filter(|e| !e.email.trim().is_empty())
        .collect();
    if employees.len() != ids.iter().collect::<HashSet<_>>().len() {
        return Err(AppError::business_rule_for(
            messages::EXTRA_CC_NOT_FOUND,
            "ExtraCcEmployeeIds",
        ));
    }
    Ok(employees
        .iter()
        .map(|e| Recipient {
            name: e.display_name(),
            email: e.email.clone(),
        })
        .collect())
}

/// C# `GetActiveEmployeeIds`.
pub async fn active_employee_ids(lookup: &EmployeeLookup) -> AppResult<Vec<String>> {
    Ok(lookup.get_all_active().await?.into_iter().map(|e| e.id).collect())
}

/// C# `FilterByHrManagers`: no HR managers means no filter.
pub async fn filter_by_hr_managers(
    lookup: &EmployeeLookup,
    employee_ids: Vec<String>,
    hr_managers: &[String],
) -> AppResult<Vec<String>> {
    if hr_managers.is_empty() {
        return Ok(employee_ids);
    }
    let employees = lookup.get_by_ids(&employee_ids).await?;
    Ok(with_hr_managers(&employees, hr_managers)
        .map(|e| e.id.clone())
        .collect())
}

/// C# `LoadHistory`: the employee's other sent promotions, newest first.
pub async fn history(
    db: &mut PgConnection,
    employee_id: &str,
    promotion_id: i32,
) -> AppResult<Vec<PromotionHistoryItem>> {
    Ok(sqlx::query_as!(
        PromotionHistoryItem,
        r#"SELECT id, from_role, to_role, status AS "status: PromotionStatus", created_at FROM promotions
            WHERE employee_id = $1 AND id <> $2 AND status = 'Sent' AND NOT is_deleted
            ORDER BY created_at DESC, id DESC"#,
        employee_id,
        promotion_id
    )
    .fetch_all(db)
    .await?)
}

async fn is_employee(lookup: &EmployeeLookup, employee_id: &str) -> bool {
    !employee_id.trim().is_empty() && lookup.get_by_id(employee_id).await.is_some()
}
