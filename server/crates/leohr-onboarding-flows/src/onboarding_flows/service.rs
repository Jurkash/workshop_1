//! Flow use cases of C# `OnboardingFlowsService` (the flows controller); the task use cases are in
//! `task_service.rs`.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::onboarding::{EmployeeCandidateDto, ResponsibleCandidateDto};
use leohr_core::{AppError, AppResult, AppState};
use sqlx::Connection;

use super::dto::{
    ApplyRecheckRequest, ApplyRecheckResultDto, AssignTaskRequest, ChangeResponsibleRequest,
    CreateOnboardingFlowRequest, OnboardingFlowDto, RecheckAssignmentDto, UnassignedTaskDto,
};
use super::internal::creation::{self, NewFlow};
use super::internal::generation::{self, FlowSeed};
use super::internal::task_load::TASK_RESOURCE_NAME;
use super::internal::warnings::eq_ignore_case;
use super::internal::{access, activity_log, flow_data, mapper, recheck};
use leohr_core::entities::OnboardingPhase;

const RESOURCE_NAME: &str = "Onboarding flow";
const START_DATE_WINDOW_MONTHS: i32 = 12;
const START_DATE_OUT_OF_RANGE_MESSAGE: &str = "Start date must be within one year of today.";
/// C# `OnboardingSettingsEntity.ProbationMonths` default, used when the settings row is missing.
const DEFAULT_PROBATION_MONTHS: i32 = 3;

/// Every flow, newest start first.
pub async fn get_all(state: &AppState, lookup: &EmployeeLookup) -> AppResult<Vec<OnboardingFlowDto>> {
    let mut db = state.db.acquire().await?;
    let flows = flow_data::load_flows(&mut db, None).await?;
    mapper::map_flows(&mut db, lookup, &flows).await
}

/// One flow.
pub async fn get_by_id(state: &AppState, lookup: &EmployeeLookup, id: i32) -> AppResult<OnboardingFlowDto> {
    let mut db = state.db.acquire().await?;
    let flows = flow_data::load_flows(&mut db, Some(id)).await?;
    if flows.is_empty() {
        return Err(AppError::not_found(RESOURCE_NAME, id));
    }
    let dto = mapper::map_flows(&mut db, lookup, &flows).await?.into_iter().next();
    dto.ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))
}

/// Hands a running flow to another allowed person, optionally with the not-started tasks of their role.
pub async fn change_responsible(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: ChangeResponsibleRequest,
) -> AppResult<()> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let loaded = flow_data::load_flows(&mut tx, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))?;
    if mapper::is_completed(&loaded.tasks) {
        return Err(AppError::business_rule(
            "The responsible person of a completed flow can't be changed.",
        ));
    }

    let allowed = state
        .ports
        .onboarding_candidates
        .responsible_candidates(&mut tx, lookup)
        .await?;
    let flow = &loaded.flow;
    let chosen = allowed
        .into_iter()
        .find(|c| c.id == request.responsible_person_id)
        .filter(|c| c.id != flow.responsible_person_id && !eq_ignore_case(&c.full_name, &flow.full_name))
        .ok_or_else(|| {
            AppError::business_rule_for(
                "Responsible person must hold one of the allowed positions, differ from the current one and cannot be the new hire.",
                "ResponsiblePersonId",
            )
        })?;

    if request.reassign_not_started_tasks
        && let Some(new_role_key) = flow_data::load_role_keys_by_person(lookup)
            .await?
            .get(&chosen.id)
            .copied()
    {
        for task in loaded.tasks.iter().filter(|t| {
            t.responsible_role_key.as_deref() == Some(new_role_key)
                && t.assignee_id.as_deref() != Some(chosen.id.as_str())
                && t.started_at.is_none()
                && t.done_at.is_none()
        }) {
            activity_log::record_assignee_change(&mut tx, &stamp, task.id, task.assignee_id.as_deref(), &chosen.id)
                .await?;
            sqlx::query!(
                "UPDATE onboarding_flow_tasks SET assignee_id = $2 WHERE id = $1",
                task.id,
                chosen.id
            )
            .execute(&mut *tx)
            .await?;
        }
    }

    sqlx::query!(
        "UPDATE onboarding_flows
         SET responsible_person_id = $2, responsible_position = $3, updated_at = $4, updated_by = $5
         WHERE id = $1",
        id,
        chosen.id,
        chosen.position,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Creates a flow for a new hire with one task per applicable template of the type.
pub async fn create_flow(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: CreateOnboardingFlowRequest,
) -> AppResult<OnboardingFlowDto> {
    let today = leohr_core::time::utc_now().date_naive();
    if request.start_date < generation::add_months(today, -START_DATE_WINDOW_MONTHS)?
        || request.start_date > generation::add_months(today, START_DATE_WINDOW_MONTHS)?
    {
        return Err(AppError::business_rule_for(
            START_DATE_OUT_OF_RANGE_MESSAGE,
            "StartDate",
        ));
    }
    if lookup.get_by_id(&request.responsible_person_id).await.is_none() {
        return Err(AppError::business_rule_for(
            "Responsible person was not found.",
            "ResponsiblePersonId",
        ));
    }

    let mut db = state.db.acquire().await?;
    let full_name = request.full_name.trim();
    let chosen: ResponsibleCandidateDto = state
        .ports
        .onboarding_candidates
        .responsible_candidates(&mut db, lookup)
        .await?
        .into_iter()
        .find(|c| c.id == request.responsible_person_id)
        .filter(|c| !eq_ignore_case(&c.full_name, full_name))
        .ok_or_else(|| {
            AppError::business_rule_for(
                "Responsible person must hold one of the allowed positions and cannot be the new hire.",
                "ResponsiblePersonId",
            )
        })?;

    let templates = creation::load_templates_for_type(
        &mut db,
        request.onboarding_type_id,
        request.optional_template_ids.as_deref(),
    )
    .await?;
    let role_mappings = flow_data::load_assignable_role_mappings(&mut db, lookup).await?;
    let role_keys_by_person = flow_data::load_role_keys_by_person(lookup).await?;
    let probation_months = sqlx::query_scalar!("SELECT probation_months FROM onboarding_settings")
        .fetch_optional(&mut *db)
        .await?
        .unwrap_or(DEFAULT_PROBATION_MONTHS);

    let seed = FlowSeed {
        start_date: request.start_date,
        probation_months,
        responsible_person_id: &request.responsible_person_id,
    };
    let tasks = generation::build_tasks(&seed, &templates, &role_keys_by_person, &role_mappings)?;
    if tasks.is_empty() {
        return Err(AppError::business_rule_for(
            "A flow needs at least one task.",
            "OptionalTemplateIds",
        ));
    }

    let new_flow = NewFlow {
        full_name,
        position: request.position.as_deref().map(str::trim).filter(|p| !p.is_empty()),
        employment_type: request.employment_type,
        start_date: request.start_date,
        level: request.level,
        probation_months,
        responsible_person_id: &request.responsible_person_id,
        responsible_position: chosen.position.as_deref(),
        onboarding_type_id: request.onboarding_type_id,
    };
    let stamp = AuditStamp::for_user(user);
    let mut tx = db.begin().await?;
    let flow_id = creation::insert_flow(&mut tx, &stamp, &new_flow, &tasks).await?;
    tx.commit().await?;

    // Re-read so each task carries its milestone, which the new entities only reference by id.
    let flows = flow_data::load_flows(&mut db, Some(flow_id)).await?;
    let dto = mapper::map_flows(&mut db, lookup, &flows).await?.into_iter().next();
    dto.ok_or_else(|| AppError::internal(format!("flow {flow_id} vanished after its creation")))
}

/// Open tasks nobody is assigned to, by due date.
pub async fn get_unassigned_tasks(state: &AppState) -> AppResult<Vec<UnassignedTaskDto>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.title, t.phase AS "phase: OnboardingPhase", t.responsible_role_key, t.due_date, t.flow_id,
                  f.full_name AS flow_full_name
           FROM onboarding_flow_tasks t
           JOIN onboarding_flows f ON f.id = t.flow_id
           WHERE t.assignee_id IS NULL AND t.done_at IS NULL
           ORDER BY t.due_date, f.full_name, t.id"#
    )
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|t| UnassignedTaskDto {
            responsible_role_name: mapper::role_name(t.responsible_role_key.as_deref()),
            task_id: t.id,
            title: t.title,
            phase: t.phase,
            responsible_role_key: t.responsible_role_key,
            due_date: t.due_date,
            flow_id: t.flow_id,
            flow_full_name: t.flow_full_name,
        })
        .collect())
}

/// Gives a task to a holder of its role; a started task goes back to not started.
pub async fn assign_task(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    task_id: i32,
    request: AssignTaskRequest,
) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let task = sqlx::query!(
        "SELECT t.id, t.assignee_id, t.done_at, t.responsible_role_key, f.responsible_person_id
         FROM onboarding_flow_tasks t
         JOIN onboarding_flows f ON f.id = t.flow_id
         WHERE t.id = $1",
        task_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(TASK_RESOURCE_NAME, task_id))?;
    if task.done_at.is_some() {
        return Err(AppError::business_rule("Completed tasks can't be reassigned."));
    }
    if !access::can_change_assignee(task.assignee_id.as_deref(), &task.responsible_person_id, user) {
        return Err(AppError::forbidden(
            "Only the flow's responsible person or an Admin can change the assignee.",
        ));
    }
    if task.assignee_id.as_deref() == Some(request.assignee_id.as_str()) {
        return Ok(());
    }

    let candidates: Vec<EmployeeCandidateDto> = state
        .ports
        .onboarding_candidates
        .assignee_candidates(&mut tx, lookup, task.responsible_role_key.as_deref())
        .await?;
    if !candidates.iter().any(|c| c.id == request.assignee_id) {
        return Err(AppError::business_rule_for(
            "The assignee must hold the task's role.",
            "AssigneeId",
        ));
    }

    let stamp = AuditStamp::for_user(user);
    activity_log::record_assignee_change(
        &mut tx,
        &stamp,
        task.id,
        task.assignee_id.as_deref(),
        &request.assignee_id,
    )
    .await?;
    sqlx::query!(
        "UPDATE onboarding_flow_tasks SET assignee_id = $2, started_at = NULL WHERE id = $1",
        task.id,
        request.assignee_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Who each unassigned task would go to with the current role defaults.
pub async fn preview_recheck(state: &AppState, lookup: &EmployeeLookup) -> AppResult<Vec<RecheckAssignmentDto>> {
    let mut db = state.db.acquire().await?;
    let matches = recheck::find_matches(&mut db, lookup, None).await?;
    let names =
        flow_data::resolve_employee_names(lookup, matches.iter().map(|m| m.assignee_id.clone()).collect()).await;
    Ok(matches
        .into_iter()
        .map(|m| RecheckAssignmentDto {
            task_id: m.task_id,
            responsible_role_name: mapper::role_name(m.responsible_role_key.as_deref()),
            responsible_role_key: m.responsible_role_key,
            assignee_name: names.get(&m.assignee_id).cloned(),
            assignee_id: m.assignee_id,
        })
        .collect())
}

/// Applies the confirmed pairs that still match.
pub async fn apply_recheck(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: ApplyRecheckRequest,
) -> AppResult<ApplyRecheckResultDto> {
    // The first pair per task wins (C# DistinctBy).
    let mut confirmed: Vec<(i32, String)> = Vec::new();
    for a in request.assignments.unwrap_or_default() {
        if !confirmed.iter().any(|(id, _)| *id == a.task_id) {
            confirmed.push((a.task_id, a.assignee_id));
        }
    }
    let task_ids: Vec<i32> = confirmed.iter().map(|(id, _)| *id).collect();

    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let matches = recheck::find_matches(&mut tx, lookup, Some(&task_ids)).await?;
    // Only the pairs HR confirmed are applied; a mapping changed since the preview leaves its task listed.
    let mut assigned_count = 0;
    for m in matches.iter().filter(|m| {
        confirmed
            .iter()
            .any(|(id, assignee)| *id == m.task_id && *assignee == m.assignee_id)
    }) {
        activity_log::record_assignee_change(&mut tx, &stamp, m.task_id, None, &m.assignee_id).await?;
        sqlx::query!(
            "UPDATE onboarding_flow_tasks SET assignee_id = $2 WHERE id = $1",
            m.task_id,
            m.assignee_id
        )
        .execute(&mut *tx)
        .await?;
        assigned_count += 1;
    }
    tx.commit().await?;
    Ok(ApplyRecheckResultDto { assigned_count })
}

/// Active employees in an allowed responsible position (through the setup slice's port).
pub async fn responsible_candidates(
    state: &AppState,
    lookup: &EmployeeLookup,
) -> AppResult<Vec<ResponsibleCandidateDto>> {
    let mut db = state.db.acquire().await?;
    state
        .ports
        .onboarding_candidates
        .responsible_candidates(&mut db, lookup)
        .await
}

/// People a task of this role can go to (through the setup slice's port).
pub async fn assignee_candidates(
    state: &AppState,
    lookup: &EmployeeLookup,
    role_key: Option<&str>,
) -> AppResult<Vec<EmployeeCandidateDto>> {
    let mut db = state.db.acquire().await?;
    state
        .ports
        .onboarding_candidates
        .assignee_candidates(&mut db, lookup, role_key)
        .await
}
