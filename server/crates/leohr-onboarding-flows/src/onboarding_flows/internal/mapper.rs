//! Entities → DTOs with the derived statuses (C# `OnboardingFlowMapper`).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use leohr_core::AppResult;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::onboarding::find_role;
use sqlx::PgConnection;

use super::access;
use super::flow_data::{self, FlowTaskRow, LoadedFlow, TemplateField, TypeInfo};
use super::generation::add_months;
use super::task_load::{TaskDetail, TaskFieldRow};
use super::warnings::{self, FlowWarningContext};
use crate::onboarding_flows::dto::{
    OnboardingFlowDto, OnboardingFlowStatus, OnboardingFlowTaskDto, OnboardingTaskStatus,
};
use crate::onboarding_flows::task_dto::{
    OnboardingTaskDetailDto, OnboardingTaskFieldDto, TaskActivityDto, TaskChecklistItemDto,
};

/// Every task done (and at least one task).
pub(crate) fn is_completed(tasks: &[FlowTaskRow]) -> bool {
    !tasks.is_empty() && tasks.iter().all(|t| t.done_at.is_some())
}

/// Derived from `done_at`/`started_at`.
pub(crate) fn task_status(done_at: Option<DateTime<Utc>>, started_at: Option<DateTime<Utc>>) -> OnboardingTaskStatus {
    match (done_at, started_at) {
        (Some(_), _) => OnboardingTaskStatus::Done,
        (None, None) => OnboardingTaskStatus::NotStarted,
        (None, Some(_)) => OnboardingTaskStatus::InProgress,
    }
}

// Falls back to the raw id so a log entry stays readable when the Employee API can't resolve the person.
fn display_name(employee_id: Option<&str>, names: &HashMap<String, String>) -> Option<String> {
    employee_id.map(|id| names.get(id).cloned().unwrap_or_else(|| id.to_owned()))
}

/// `names[id]` or `None`.
pub(crate) fn name_of(employee_id: Option<&str>, names: &HashMap<String, String>) -> Option<String> {
    employee_id.and_then(|id| names.get(id).cloned())
}

/// The job title of a role key (C# `OnboardingRoles.Find(key)?.ExactTitle`).
pub(crate) fn role_name(role_key: Option<&str>) -> Option<String> {
    find_role(role_key).map(|r| r.exact_title.to_owned())
}

/// Maps flows with everything their DTOs show (names, types, warnings, which tasks have fields).
pub(crate) async fn map_flows(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    flows: &[LoadedFlow],
) -> AppResult<Vec<OnboardingFlowDto>> {
    let names = flow_data::resolve_names(lookup, flows).await;
    let types = flow_data::resolve_types(db, flows).await?;
    let context = flow_data::load_warning_context(db, lookup).await;
    let with_fields = flow_data::task_ids_with_fields(db, flows).await?;
    flows
        .iter()
        .map(|f| map_flow(f, &names, &context, &types, &with_fields))
        .collect()
}

fn map_flow(
    loaded: &LoadedFlow,
    names: &HashMap<String, String>,
    context: &FlowWarningContext,
    types: &HashMap<i32, TypeInfo>,
    task_ids_with_fields: &HashSet<i32>,
) -> AppResult<OnboardingFlowDto> {
    let flow = &loaded.flow;
    let type_info = flow.onboarding_type_id.and_then(|id| types.get(&id));
    let unassigned = loaded
        .tasks
        .iter()
        .filter(|t| t.assignee_id.is_none() && t.done_at.is_none())
        .count();
    let completed = is_completed(&loaded.tasks);
    let status = if unassigned > 0 {
        OnboardingFlowStatus::CreatedUnresolved
    } else if completed {
        OnboardingFlowStatus::Completed
    } else {
        OnboardingFlowStatus::Created
    };
    let mut tasks: Vec<&FlowTaskRow> = loaded.tasks.iter().collect();
    // Tasks arrive in id order; a stable sort keeps it for equal phase and due date, like LINQ OrderBy.
    tasks.sort_by_key(|t| (t.phase, t.due_date));
    Ok(OnboardingFlowDto {
        id: flow.id,
        full_name: flow.full_name.clone(),
        position: flow.position.clone(),
        employment_type: flow.employment_type,
        start_date: flow.start_date,
        level: flow.level,
        onboarding_type_id: flow.onboarding_type_id,
        onboarding_type_name: type_info.map(|t| t.name.clone()),
        onboarding_type_is_archived: type_info.is_some_and(|t| t.is_archived),
        responsible_person_id: flow.responsible_person_id.clone(),
        responsible_person_name: names.get(&flow.responsible_person_id).cloned(),
        responsible_person_role_name: context
            .employees
            .get(&flow.responsible_person_id)
            .and_then(|e| e.position.as_deref())
            .map(|p| p.trim().to_owned())
            .or_else(|| flow.responsible_position.clone())
            .unwrap_or_default(),
        warnings: warnings::build(flow, completed, context),
        created_by_id: flow.created_by_id.clone(),
        created_by_name: name_of(flow.created_by_id.as_deref(), names),
        status,
        unassigned_task_count: i32::try_from(unassigned).unwrap_or(i32::MAX),
        completed_at: if completed {
            loaded.tasks.iter().filter_map(|t| t.done_at).max()
        } else {
            None
        },
        probation_review_date: add_months(flow.start_date, flow.probation_months)?,
        tasks: tasks
            .into_iter()
            .map(|t| OnboardingFlowTaskDto {
                id: t.id,
                title: t.title.clone(),
                description: t.description.clone(),
                phase: t.phase,
                milestone_name: t.milestone_name.clone(),
                responsible_role_key: t.responsible_role_key.clone(),
                responsible_role_name: role_name(t.responsible_role_key.as_deref()),
                assignee_id: t.assignee_id.clone(),
                assignee_name: name_of(t.assignee_id.as_deref(), names),
                due_date: t.due_date,
                due_offset_days: t.due_offset_days,
                due_direction: t.due_direction,
                due_anchor: t.due_anchor,
                status: task_status(t.done_at, t.started_at),
                has_fields: task_ids_with_fields.contains(&t.id),
            })
            .collect(),
    })
}

/// The task page: fields with their template checklist, the activity log and what the caller may do.
pub(crate) fn map_task_detail(
    task: &TaskDetail,
    user: &CurrentUser,
    template_fields: &HashMap<i32, TemplateField>,
    names: &HashMap<String, String>,
) -> OnboardingTaskDetailDto {
    let row = &task.row;
    let assignee = row.assignee_id.as_deref();
    OnboardingTaskDetailDto {
        id: row.id,
        title: row.title.clone(),
        description: row.description.clone(),
        phase: row.phase,
        milestone_name: row.milestone_name.clone(),
        due_date: row.due_date,
        status: task_status(row.done_at, row.started_at),
        flow_id: row.flow_id,
        flow_full_name: row.flow_full_name.clone(),
        assignee_id: row.assignee_id.clone(),
        assignee_name: name_of(assignee, names),
        responsible_role_key: row.responsible_role_key.clone(),
        responsible_role_name: role_name(row.responsible_role_key.as_deref()),
        is_assigned_to_me: assignee.is_some() && assignee == user.user_id(),
        can_edit: access::can_edit(assignee, user),
        can_change_assignee: row.done_at.is_none()
            && access::can_change_assignee(assignee, &row.flow_responsible_person_id, user),
        fields: task
            .fields
            .iter()
            .map(|f| map_field(f, template_fields, names))
            .collect(),
        activity: task
            .activities
            .iter()
            .map(|a| TaskActivityDto {
                kind: a.kind,
                from_name: display_name(a.from_assignee_id.as_deref(), names),
                to_name: display_name(a.to_assignee_id.as_deref(), names),
                field_label: a.field_label.clone(),
                checklist_item_text: a.checklist_item_text.clone(),
                at: a.created_at,
                actor_name: display_name(a.created_by_id.as_deref(), names),
            })
            .collect(),
    }
}

fn map_field(
    field: &TaskFieldRow,
    template_fields: &HashMap<i32, TemplateField>,
    names: &HashMap<String, String>,
) -> OnboardingTaskFieldDto {
    let template_field = template_fields.get(&field.template_field_id.unwrap_or(0));
    OnboardingTaskFieldDto {
        id: field.id,
        field_type: field.field_type,
        label: field.label.clone(),
        hint: template_field.and_then(|t| t.hint.clone()),
        person_restriction_key: template_field.and_then(|t| t.person_restriction_key.clone()),
        person_restriction_label: template_field.and_then(|t| t.person_restriction_key.clone()),
        note_value: field.note_value.clone(),
        person_id: field.person_id.clone(),
        person_name: name_of(field.person_id.as_deref(), names),
        checklist_items: template_field
            .map(|t| {
                t.checklist_items
                    .iter()
                    .map(|(id, text)| TaskChecklistItemDto {
                        id: *id,
                        text: text.clone(),
                        is_checked: field.checked_item_ids.contains(id),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}
