//! Use cases of the `OnboardingSettings` slice (C# `OnboardingSettingsService`), one function per C# method.

use std::collections::{HashMap, HashSet};

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::{ApiEmployee, EmployeeLookup};
use leohr_core::onboarding::{
    HR_MANAGER, MAPPABLE_ROLES, ResponsibleRoleOptionDto, active_with_position, candidates_for_role, matches_position,
    positions, to_candidates,
};
use leohr_core::{AppError, AppResult, AppState, NoContent};

use super::dto::{
    OnboardingPhasesDto, OnboardingRemindersDto, PositionOptionDto, ResponsiblePositionsDto, ResponsibleRoleDto,
    RoleMappingInput, SaveOnboardingPhasesRequest, SaveOnboardingRemindersRequest, SaveResponsiblePositionsRequest,
    SaveResponsibleRolesRequest,
};
use super::internal::settings_row;
use crate::text::{eq_ignore_case, ignore_case_key};

const ONLY_ADMINS_CHANGE_HR_MANAGER_DEFAULT: &str = "Only admins can change the default HR Manager.";

/// `GET /api/onboarding/settings/responsible-roles`: every mappable role with its default and candidates.
pub async fn get_responsible_roles(state: &AppState, lookup: &EmployeeLookup) -> AppResult<Vec<ResponsibleRoleDto>> {
    let saved: HashMap<String, Option<String>> =
        sqlx::query!("SELECT role_key, default_employee_id FROM responsible_role_mappings")
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .map(|m| (m.role_key, m.default_employee_id))
            .collect();
    let employees = lookup.all().await?;
    let active: Vec<&ApiEmployee> = employees.iter().filter(|e| e.active).collect();

    Ok(MAPPABLE_ROLES
        .iter()
        .map(|role| {
            let candidates = candidates_for_role(role, active.iter().copied());
            let default_employee_id = saved.get(role.key).cloned().flatten();
            ResponsibleRoleDto {
                role_key: role.key.to_owned(),
                role_name: role.exact_title.to_owned(),
                default_inactive: default_employee_id
                    .as_deref()
                    .is_some_and(|id| !active.iter().any(|e| e.id == id)),
                default_employee_id,
                candidates_count: i32::try_from(candidates.len()).unwrap_or(i32::MAX),
                candidates,
            }
        })
        .collect())
}

/// `GET /api/onboarding/settings/responsible-roles/options`: the roles a template can name.
pub fn get_template_role_options() -> Vec<ResponsibleRoleOptionDto> {
    MAPPABLE_ROLES
        .iter()
        .map(|r| ResponsibleRoleOptionDto {
            key: r.key.to_owned(),
            name: r.exact_title.to_owned(),
        })
        .collect()
}

/// `PUT /api/onboarding/settings/responsible-roles`: only admins may change the HR Manager default.
pub async fn save_responsible_roles(
    state: &AppState,
    user: &CurrentUser,
    request: SaveResponsibleRolesRequest,
) -> AppResult<NoContent> {
    let inputs = request.mappings.unwrap_or_default();
    let role_key = |m: &RoleMappingInput| m.role_key.clone().unwrap_or_default();
    if inputs
        .iter()
        .any(|m| !MAPPABLE_ROLES.iter().any(|r| r.key == role_key(m)))
    {
        return Err(AppError::generic("One or more role keys are invalid."));
    }

    let mut tx = state.db.begin().await?;
    let existing: HashMap<String, Option<String>> =
        sqlx::query!("SELECT role_key, default_employee_id FROM responsible_role_mappings")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|m| (m.role_key, m.default_employee_id))
            .collect();

    let hr_manager_input = inputs.iter().find(|m| role_key(m) == HR_MANAGER.key);
    let current_hr_manager = existing.get(HR_MANAGER.key).cloned().flatten();
    if !user.is_onboarding_admin() && hr_manager_input.is_some_and(|m| m.default_employee_id != current_hr_manager) {
        return Err(AppError::forbidden(ONLY_ADMINS_CHANGE_HR_MANAGER_DEFAULT));
    }

    let mut added: HashSet<String> = HashSet::new();
    for input in &inputs {
        let key = role_key(input);
        let employee_id = input.default_employee_id.as_deref().filter(|id| !id.trim().is_empty());
        if existing.contains_key(&key) {
            sqlx::query!(
                "UPDATE responsible_role_mappings SET default_employee_id = $2 WHERE role_key = $1",
                key,
                employee_id
            )
            .execute(&mut *tx)
            .await?;
        } else if added.insert(key.clone()) {
            sqlx::query!(
                "INSERT INTO responsible_role_mappings (role_key, default_employee_id) VALUES ($1, $2)",
                key,
                employee_id
            )
            .execute(&mut *tx)
            .await?;
        } else {
            // C# tracked two new entities with one key and failed before saving.
            return Err(AppError::internal(format!("role {key} is mapped twice in one request")));
        }
    }
    tx.commit().await?;
    Ok(NoContent)
}

/// `GET /api/onboarding/settings/responsible-positions`: who may own a flow.
pub async fn get_responsible_positions(
    state: &AppState,
    lookup: &EmployeeLookup,
) -> AppResult<ResponsiblePositionsDto> {
    let employees = lookup.all().await?;
    let active: Vec<&ApiEmployee> = employees.iter().filter(|e| e.active).collect();
    let mut conn = state.db.acquire().await?;
    let allowed = sqlx::query_scalar!("SELECT position FROM responsible_positions")
        .fetch_all(&mut *conn)
        .await?;

    let available: Vec<PositionOptionDto> = positions(&employees)
        .into_iter()
        .map(|p| PositionOptionDto {
            employee_count: count(active.iter().filter(|e| matches_position(e, &p))),
            name: p,
        })
        .collect();
    let mut allowed_options: Vec<PositionOptionDto> = allowed
        .iter()
        .map(|p| {
            available
                .iter()
                .find(|o| eq_ignore_case(&o.name, p))
                .cloned()
                .unwrap_or_else(|| PositionOptionDto {
                    name: p.clone(),
                    employee_count: 0,
                })
        })
        .collect();
    allowed_options.sort_by_key(|o| ignore_case_key(&o.name));
    let candidates = to_candidates(active_with_position(&employees, &allowed));
    let flows_with_warnings_count = state
        .ports
        .onboarding_flow_warnings
        .count_flows_with_warnings(&mut conn, lookup)
        .await?;

    Ok(ResponsiblePositionsDto {
        allowed: allowed_options,
        available,
        candidates,
        flows_with_warnings_count,
    })
}

/// `PUT /api/onboarding/settings/responsible-positions`: replaces the allowed positions (case-insensitively).
pub async fn save_responsible_positions(
    state: &AppState,
    request: SaveResponsiblePositionsRequest,
) -> AppResult<NoContent> {
    let mut wanted: Vec<String> = Vec::new();
    for position in request.positions.unwrap_or_default() {
        // C# called Trim() on the null item: an unhandled exception.
        let position = position.ok_or_else(|| AppError::internal("a null responsible position"))?;
        let position = position.trim();
        if !position.is_empty() && !wanted.iter().any(|p| eq_ignore_case(p, position)) {
            wanted.push(position.to_owned());
        }
    }
    if wanted.is_empty() {
        return Err(AppError::generic("At least one position is required."));
    }

    let mut tx = state.db.begin().await?;
    let existing = sqlx::query_scalar!("SELECT position FROM responsible_positions")
        .fetch_all(&mut *tx)
        .await?;
    let removed: Vec<String> = existing
        .iter()
        .filter(|e| !wanted.iter().any(|p| eq_ignore_case(p, e)))
        .cloned()
        .collect();
    let added: Vec<String> = wanted
        .into_iter()
        .filter(|p| !existing.iter().any(|e| eq_ignore_case(e, p)))
        .collect();
    sqlx::query!(
        "DELETE FROM responsible_positions WHERE position = ANY($1)",
        &removed[..]
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO responsible_positions (position) SELECT * FROM UNNEST($1::text[])",
        &added[..]
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(NoContent)
}

/// `GET /api/onboarding/settings/reminders`.
pub async fn get_reminders(state: &AppState) -> AppResult<OnboardingRemindersDto> {
    let settings = settings_row::read(&state.db).await?;
    Ok(OnboardingRemindersDto {
        days_before_start_to_notify: settings.days_before_start_to_notify,
        weekly_digest_enabled: settings.weekly_digest_enabled,
        overdue_alerts_enabled: settings.overdue_alerts_enabled,
    })
}

/// `PUT /api/onboarding/settings/reminders`.
pub async fn save_reminders(
    state: &AppState,
    user: &CurrentUser,
    request: SaveOnboardingRemindersRequest,
) -> AppResult<NoContent> {
    settings_row::save_reminders(
        &state.db,
        &AuditStamp::for_user(user),
        request.days_before_start_to_notify,
        request.weekly_digest_enabled,
        request.overdue_alerts_enabled,
    )
    .await?;
    Ok(NoContent)
}

/// `GET /api/onboarding/settings/phases`.
pub async fn get_phases(state: &AppState) -> AppResult<OnboardingPhasesDto> {
    let settings = settings_row::read(&state.db).await?;
    Ok(OnboardingPhasesDto {
        probation_months: settings.probation_months,
        max_onboarding_hours: settings.max_onboarding_hours,
    })
}

/// `PUT /api/onboarding/settings/phases`.
pub async fn save_phases(
    state: &AppState,
    user: &CurrentUser,
    request: SaveOnboardingPhasesRequest,
) -> AppResult<NoContent> {
    settings_row::save_phases(
        &state.db,
        &AuditStamp::for_user(user),
        request.probation_months,
        request.max_onboarding_hours,
    )
    .await?;
    Ok(NoContent)
}

fn count<T>(items: impl Iterator<Item = T>) -> i32 {
    i32::try_from(items.count()).unwrap_or(i32::MAX)
}
