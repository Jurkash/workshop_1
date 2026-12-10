//! C# `PromotionLevels`: which levels an employee can be promoted to, and the level they are at now.

use std::collections::{HashMap, HashSet};

use leohr_core::employees::EmployeeRef;
use leohr_core::entities::{Seniority, SubLevel, Technology};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::ladder::{self, PromotionLevel};
use super::messages;

/// What a promotion is created from (C# `CreatePromotionRequest` once validated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionRequest {
    pub employee_id: String,
    pub from_role: String,
    pub to_role: String,
    pub technology: Technology,
    pub promotion_holder_id: String,
}

/// C# `GetTargetLevels`: the levels above `from_role` that have criteria and weren't reached yet.
pub async fn target_levels(
    db: &mut PgConnection,
    employee_id: &str,
    technology: Technology,
    from_role: &str,
) -> AppResult<Vec<String>> {
    let reached = reached_level_ranks(db, employee_id).await?;
    let above = ladder::levels_above(&active_levels(db, Some(technology)).await?, from_role);
    Ok(above
        .into_iter()
        .filter(|level| !reached.contains(&ladder::rank(Some(level))))
        .collect())
}

/// C# `ValidateTargetLevel`.
pub async fn validate_target_level(
    db: &mut PgConnection,
    employee_id: &str,
    technology: Technology,
    from_role: &str,
    to_role: &str,
    to_role_field: &str,
) -> AppResult<()> {
    if ladder::rank(Some(to_role)) <= ladder::rank(Some(from_role)) {
        return Err(AppError::business_rule_for(
            messages::LEVEL_NOT_AVAILABLE,
            to_role_field,
        ));
    }
    let above = ladder::levels_above(&active_levels(db, Some(technology)).await?, from_role);
    if !above.iter().any(|l| l == to_role) {
        return Err(AppError::business_rule_for(
            messages::NO_CRITERIA_FOR_LEVEL,
            to_role_field,
        ));
    }
    if reached_level_ranks(db, employee_id)
        .await?
        .contains(&ladder::rank(Some(to_role)))
    {
        return Err(AppError::business_rule_for(
            messages::LEVEL_ALREADY_REACHED,
            to_role_field,
        ));
    }
    Ok(())
}

/// C# `GetCurrentLevel`. The Employee API can lag behind a promotion already sent from LeoHR, so start from the
/// higher level.
pub async fn current_level(db: &mut PgConnection, emp: &EmployeeRef) -> AppResult<Option<String>> {
    let last_promoted_to = sqlx::query_scalar!(
        "SELECT to_role FROM promotions
          WHERE employee_id = $1 AND status = 'Sent' AND NOT is_deleted
          ORDER BY COALESCE(reference_date, created_at) DESC, id DESC
          LIMIT 1",
        emp.id
    )
    .fetch_optional(db)
    .await?;
    Ok(ladder::higher(
        Some(&employee_api_level(emp)),
        last_promoted_to.as_deref(),
    ))
}

/// C# `GetActiveLevels`: the levels with active criteria, of one technology or all.
pub async fn active_levels(db: &mut PgConnection, technology: Option<Technology>) -> AppResult<Vec<PromotionLevel>> {
    let rows = sqlx::query!(
        r#"SELECT technology AS "technology: Technology", seniority AS "seniority: Seniority",
                  sub_level AS "sub_level: SubLevel"
             FROM promotion_criteria
            WHERE is_active AND ($1::text IS NULL OR technology = $1)
            ORDER BY id"#,
        technology.map(Technology::as_str)
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| PromotionLevel {
            technology: r.technology,
            seniority: r.seniority,
            sub_level: r.sub_level,
        })
        .collect())
}

/// C# `GetLastPromotedToRoles`: per employee, the level of their latest sent promotion.
pub async fn last_promoted_to_roles(db: &mut PgConnection) -> AppResult<HashMap<String, String>> {
    let rows = sqlx::query!(
        "SELECT DISTINCT ON (employee_id) employee_id, to_role FROM promotions
          WHERE status = 'Sent' AND NOT is_deleted
          ORDER BY employee_id, COALESCE(reference_date, created_at) DESC, id"
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.employee_id, r.to_role)).collect())
}

/// C# `BuildMissingPromotionRequest`: the next level on the employee's own track, if they have one.
pub fn missing_promotion_request(
    emp: &EmployeeRef,
    last_promoted_to: Option<&str>,
    levels: &[PromotionLevel],
    default_holder_id: &str,
) -> Option<PromotionRequest> {
    let technology = ladder::technology_from_profile(emp.profile.as_deref())?;
    let from_role = ladder::higher(Some(&employee_api_level(emp)), last_promoted_to)?;
    let track: Vec<PromotionLevel> = levels.iter().copied().filter(|l| l.technology == technology).collect();
    let to_role = ladder::find_next_level(&track, &from_role)?;
    let holder_id = if default_holder_id == emp.id {
        ""
    } else {
        default_holder_id
    };
    Some(PromotionRequest {
        employee_id: emp.id.clone(),
        from_role,
        to_role,
        technology,
        promotion_holder_id: holder_id.to_owned(),
    })
}

async fn reached_level_ranks(db: &mut PgConnection, employee_id: &str) -> AppResult<HashSet<i32>> {
    let roles = sqlx::query_scalar!(
        "SELECT to_role FROM promotions WHERE employee_id = $1 AND status = 'Sent' AND NOT is_deleted",
        employee_id
    )
    .fetch_all(db)
    .await?;
    Ok(roles.iter().map(|r| ladder::rank(Some(r))).collect())
}

fn employee_api_level(emp: &EmployeeRef) -> String {
    format!(
        "{} {}",
        emp.seniority_sub_level.as_deref().unwrap_or_default(),
        emp.seniority.as_deref().unwrap_or_default()
    )
}
