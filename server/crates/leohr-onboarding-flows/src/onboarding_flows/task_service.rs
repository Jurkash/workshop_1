//! Task use cases of C# `OnboardingFlowsService` (the tasks controller, "My tasks"). The service scopes the tasks
//! to the caller unless they are an onboarding admin.

use std::collections::{HashMap, HashSet};

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{OnboardingTaskActivityKind, TemplateFieldType};
use leohr_core::onboarding::EmployeeCandidateDto;
use leohr_core::paging::PagedResult;
use leohr_core::{AppError, AppResult, AppState};

use super::internal::activity_log::{self, ActivityEntry};
use super::internal::task_load::{self, EditableTask, TASK_RESOURCE_NAME, TaskFieldRow};
use super::internal::{access, field_values, flow_data, mapper, task_queries};
use super::task_dto::{
    OnboardingTaskDetailDto, OnboardingTaskFilter, OnboardingTaskFlowDto, OnboardingTaskScope,
    OnboardingTasksSummaryDto, UpdateTaskFieldsRequest,
};

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Whether any task is (or was) assigned to the caller.
pub async fn has_assigned_tasks(state: &AppState, user: &CurrentUser) -> AppResult<bool> {
    let Some(user_id) = user.user_id() else {
        return Ok(false);
    };
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_flow_tasks WHERE assignee_id = $1) AS "exists!""#,
        user_id
    )
    .fetch_one(&state.db)
    .await?)
}

/// People a person field may hold.
pub async fn person_field_candidates(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    restriction_key: Option<&str>,
) -> AppResult<Vec<EmployeeCandidateDto>> {
    let mut db = state.db.acquire().await?;
    // Without the claim, the list is only needed to fill a person field on one's own unfinished task.
    let can_pick = user.can_read_onboarding()
        || match user.user_id() {
            Some(user_id) => {
                sqlx::query_scalar!(
                    r#"SELECT EXISTS (
                       SELECT 1 FROM onboarding_flow_tasks t
                       WHERE t.assignee_id = $1 AND t.done_at IS NULL
                         AND EXISTS (SELECT 1 FROM onboarding_flow_task_fields f
                                     WHERE f.task_id = t.id AND f.field_type = $2)
                   ) AS "exists!""#,
                    user_id,
                    TemplateFieldType::EmployeePicker.as_str()
                )
                .fetch_one(&mut *db)
                .await?
            }
            None => false,
        };
    if !can_pick {
        return Err(AppError::forbidden("You have no task that needs a person picked."));
    }
    state
        .ports
        .onboarding_candidates
        .person_field_candidates(&mut db, lookup, restriction_key)
        .await
}

/// A page of flows with the caller's visible tasks.
pub async fn get_my_tasks(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    filter: &OnboardingTaskFilter,
) -> AppResult<PagedResult<OnboardingTaskFlowDto>> {
    let mut db = state.db.acquire().await?;
    let Some(visible) = task_queries::visible_tasks(&mut db, lookup, filter, user).await? else {
        return Ok(PagedResult {
            items: Vec::new(),
            total_count: 0,
        });
    };
    let user_id = user.user_id();
    let rows = match filter.scope {
        OnboardingTaskScope::Mine => visible.into_iter().filter(|t| t.is_mine(user_id)).collect(),
        OnboardingTaskScope::All => visible,
    };
    task_queries::load_page(&mut db, lookup, rows, filter, user).await
}

/// The counters of the task list.
pub async fn get_my_tasks_summary(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    filter: &OnboardingTaskFilter,
) -> AppResult<OnboardingTasksSummaryDto> {
    let mut db = state.db.acquire().await?;
    let Some(rows) = task_queries::visible_tasks(&mut db, lookup, filter, user).await? else {
        return Ok(OnboardingTasksSummaryDto::default());
    };
    let user_id = user.user_id();
    let mine: Vec<_> = rows.iter().filter(|r| r.is_mine(user_id)).collect();
    let scoped: Vec<_> = match filter.scope {
        OnboardingTaskScope::Mine => mine.clone(),
        OnboardingTaskScope::All => rows.iter().collect(),
    };
    let today = filter.today_or_utc();
    Ok(OnboardingTasksSummaryDto {
        task_count: count(scoped.len()),
        flow_count: count(scoped.iter().map(|r| r.flow_id).collect::<HashSet<_>>().len()),
        mine_count: count(scoped.iter().filter(|r| r.is_mine(user_id)).count()),
        overdue_count: count(
            scoped
                .iter()
                .filter(|r| r.done_at.is_none() && r.due_date < today)
                .count(),
        ),
        due_today_count: count(
            scoped
                .iter()
                .filter(|r| r.done_at.is_none() && r.due_date == today)
                .count(),
        ),
        all_scope_count: count(rows.len()),
        mine_scope_count: count(mine.len()),
    })
}

/// The task page.
pub async fn get_task(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    task_id: i32,
) -> AppResult<OnboardingTaskDetailDto> {
    let mut db = state.db.acquire().await?;
    let task = task_load::load_detail(&mut db, task_id)
        .await?
        .ok_or_else(|| AppError::not_found(TASK_RESOURCE_NAME, task_id))?;
    if !access::can_access(
        task.row.assignee_id.as_deref(),
        &task.row.flow_responsible_person_id,
        user,
    ) {
        return Err(AppError::forbidden("You don't have access to this task."));
    }
    let template_fields =
        flow_data::load_template_fields(&mut db, &TaskFieldRow::template_field_ids(&task.fields)).await?;
    let ids: Vec<String> = task
        .fields
        .iter()
        .filter_map(|f| f.person_id.clone())
        .chain(task.row.assignee_id.clone())
        .chain(task.activities.iter().flat_map(|a| {
            [
                a.from_assignee_id.clone(),
                a.to_assignee_id.clone(),
                a.created_by_id.clone(),
            ]
            .into_iter()
            .flatten()
        }))
        .collect();
    let names = flow_data::resolve_employee_names(lookup, ids).await;
    Ok(mapper::map_task_detail(&task, user, &template_fields, &names))
}

/// Saves field values (all or nothing) and logs each change once per editing session.
pub async fn update_task_fields(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    task_id: i32,
    request: UpdateTaskFieldsRequest,
) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let mut task = task_load::load_for_edit(&mut tx, task_id, user).await?;
    if task.done_at.is_some() {
        return Err(AppError::business_rule("Reopen the task to change its fields."));
    }
    let original = task.fields.clone();
    let template_fields =
        flow_data::load_template_fields(&mut tx, &TaskFieldRow::template_field_ids(&task.fields)).await?;
    let latest = activity_log::latest(&mut tx, task_id).await?;
    let stamp = AuditStamp::for_user(user);

    let mut log: Vec<(OnboardingTaskActivityKind, String, Option<String>)> = Vec::new();
    for input in request.fields.unwrap_or_default() {
        let field = task
            .fields
            .iter_mut()
            .find(|f| f.id == input.field_id)
            .ok_or_else(|| AppError::not_found("Task field", input.field_id))?;
        for change in field_values::apply(field, &input, &template_fields, lookup).await? {
            if !activity_log::continues_field_edit(latest.as_ref(), &change, &field.label, user.user_id(), stamp.at) {
                log.push((change.kind, field.label.clone(), change.checklist_item_text));
            }
        }
    }

    save_field_changes(&mut tx, &original, &task.fields).await?;
    for (kind, label, item_text) in &log {
        let entry = ActivityEntry {
            field_label: Some(label),
            checklist_item_text: item_text.as_deref(),
            ..ActivityEntry::default()
        };
        activity_log::record(&mut tx, &stamp, task_id, *kind, &entry).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn save_field_changes(
    db: &mut sqlx::PgConnection,
    original: &[TaskFieldRow],
    current: &[TaskFieldRow],
) -> AppResult<()> {
    let before: HashMap<i32, &TaskFieldRow> = original.iter().map(|f| (f.id, f)).collect();
    for field in current {
        let Some(old) = before.get(&field.id) else { continue };
        if old.note_value != field.note_value || old.person_id != field.person_id {
            sqlx::query!(
                "UPDATE onboarding_flow_task_fields SET note_value = $2, person_id = $3 WHERE id = $1",
                field.id,
                field.note_value,
                field.person_id
            )
            .execute(&mut *db)
            .await?;
        }
        for item in old
            .checked_item_ids
            .iter()
            .filter(|i| !field.checked_item_ids.contains(i))
        {
            sqlx::query!(
                "DELETE FROM onboarding_flow_task_checked_items WHERE task_field_id = $1 AND checklist_item_id = $2",
                field.id,
                item
            )
            .execute(&mut *db)
            .await?;
        }
        for item in field
            .checked_item_ids
            .iter()
            .filter(|i| !old.checked_item_ids.contains(i))
        {
            sqlx::query!(
                "INSERT INTO onboarding_flow_task_checked_items (task_field_id, checklist_item_id) VALUES ($1, $2)",
                field.id,
                item
            )
            .execute(&mut *db)
            .await?;
        }
    }
    Ok(())
}

/// Marks the task started (no-op when it already is).
pub async fn start_task(state: &AppState, user: &CurrentUser, task_id: i32) -> AppResult<()> {
    change_status(state, user, task_id, TaskTransition::Start).await
}

/// Takes the start back (no-op when it isn't started).
pub async fn undo_start_task(state: &AppState, user: &CurrentUser, task_id: i32) -> AppResult<()> {
    change_status(state, user, task_id, TaskTransition::UndoStart).await
}

/// Completes the task once every field is filled (no-op when it already is done).
pub async fn complete_task(state: &AppState, user: &CurrentUser, task_id: i32) -> AppResult<()> {
    change_status(state, user, task_id, TaskTransition::Complete).await
}

/// Reopens a completed task; it counts as started.
pub async fn reopen_task(state: &AppState, user: &CurrentUser, task_id: i32) -> AppResult<()> {
    change_status(state, user, task_id, TaskTransition::Reopen).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskTransition {
    Start,
    UndoStart,
    Complete,
    Reopen,
}

// The status changes share the edit checks: assignee or admin, an assignee set.
async fn change_status(
    state: &AppState,
    user: &CurrentUser,
    task_id: i32,
    transition: TaskTransition,
) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let task = task_load::load_for_edit(&mut tx, task_id, user).await?;
    let stamp = AuditStamp::for_user(user);
    let Some((done_at, started_at, kind)) = next_state(&mut tx, &task, transition, &stamp).await? else {
        return Ok(());
    };
    sqlx::query!(
        "UPDATE onboarding_flow_tasks SET done_at = $2, started_at = $3 WHERE id = $1",
        task.id,
        done_at,
        started_at
    )
    .execute(&mut *tx)
    .await?;
    activity_log::record(&mut tx, &stamp, task.id, kind, &ActivityEntry::default()).await?;
    tx.commit().await?;
    Ok(())
}

type NextState = (
    Option<chrono::DateTime<chrono::Utc>>,
    Option<chrono::DateTime<chrono::Utc>>,
    OnboardingTaskActivityKind,
);

// None: nothing changes (already started, not started, already done).
async fn next_state(
    db: &mut sqlx::PgConnection,
    task: &EditableTask,
    transition: TaskTransition,
    stamp: &AuditStamp,
) -> AppResult<Option<NextState>> {
    let now = Some(stamp.at);
    Ok(match transition {
        TaskTransition::Start => {
            if task.done_at.is_some() {
                return Err(AppError::business_rule("A completed task can't be started."));
            }
            task.started_at
                .is_none()
                .then_some((None, now, OnboardingTaskActivityKind::Started))
        }
        TaskTransition::UndoStart => {
            if task.done_at.is_some() {
                return Err(AppError::business_rule("A completed task can't be un-started."));
            }
            task.started_at
                .is_some()
                .then_some((None, None, OnboardingTaskActivityKind::StartUndone))
        }
        TaskTransition::Complete => {
            if task.done_at.is_some() {
                return Ok(None);
            }
            let template_fields =
                flow_data::load_template_fields(db, &TaskFieldRow::template_field_ids(&task.fields)).await?;
            let all_filled = task
                .fields
                .iter()
                .all(|f| field_values::is_filled(f, template_fields.get(&f.template_field_id.unwrap_or(0))));
            if !all_filled {
                return Err(AppError::business_rule(
                    "Fill every field and tick every checklist item to complete this task.",
                ));
            }
            Some((now, task.started_at, OnboardingTaskActivityKind::Completed))
        }
        TaskTransition::Reopen => {
            if task.done_at.is_none() {
                return Err(AppError::business_rule("Only a completed task can be reopened."));
            }
            Some((None, task.started_at.or(now), OnboardingTaskActivityKind::Reopened))
        }
    })
}
