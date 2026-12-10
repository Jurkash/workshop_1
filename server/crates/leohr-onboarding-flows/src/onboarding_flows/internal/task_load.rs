//! Loading one task: for its page (with flow, milestone, fields, ticks, activity log) and for an edit
//! (C# `GetTask` includes and `OnboardingTaskQueries.LoadTaskForEdit`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{OnboardingPhase, OnboardingTaskActivityKind, TemplateFieldType};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::access;

/// C# `OnboardingTaskQueries.TaskResourceName`.
pub(crate) const TASK_RESOURCE_NAME: &str = "Onboarding task";

/// The task row with its flow and milestone.
#[derive(Debug, Clone)]
pub(crate) struct TaskDetailRow {
    pub id: i32,
    pub title: String,
    pub description: Option<String>,
    pub phase: OnboardingPhase,
    pub milestone_name: String,
    pub due_date: NaiveDate,
    pub done_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub flow_id: i32,
    pub flow_full_name: String,
    pub flow_responsible_person_id: String,
    pub assignee_id: Option<String>,
    pub responsible_role_key: Option<String>,
}

/// A task field with the checklist item ids ticked on it.
#[derive(Debug, Clone)]
pub(crate) struct TaskFieldRow {
    pub id: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
    pub note_value: Option<String>,
    pub person_id: Option<String>,
    pub template_field_id: Option<i32>,
    pub checked_item_ids: Vec<i32>,
}

/// An activity-log entry.
#[derive(Debug, Clone)]
pub(crate) struct TaskActivityRow {
    pub kind: OnboardingTaskActivityKind,
    pub from_assignee_id: Option<String>,
    pub to_assignee_id: Option<String>,
    pub field_label: Option<String>,
    pub checklist_item_text: Option<String>,
    pub created_at: DateTime<Utc>,
    pub created_by_id: Option<String>,
}

/// Everything the task page shows.
#[derive(Debug, Clone)]
pub(crate) struct TaskDetail {
    pub row: TaskDetailRow,
    pub fields: Vec<TaskFieldRow>,
    pub activities: Vec<TaskActivityRow>,
}

/// A task about to be changed by its assignee or an admin.
#[derive(Debug, Clone)]
pub(crate) struct EditableTask {
    pub id: i32,
    pub done_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub fields: Vec<TaskFieldRow>,
}

/// The task page data, `None` when the task doesn't exist.
pub(crate) async fn load_detail(db: &mut PgConnection, task_id: i32) -> AppResult<Option<TaskDetail>> {
    let row = sqlx::query_as!(
        TaskDetailRow,
        r#"SELECT t.id, t.title, t.description, t.phase AS "phase: OnboardingPhase", m.name AS milestone_name,
                  t.due_date, t.done_at, t.started_at, t.flow_id, f.full_name AS flow_full_name,
                  f.responsible_person_id AS flow_responsible_person_id, t.assignee_id, t.responsible_role_key
           FROM onboarding_flow_tasks t
           JOIN onboarding_flows f ON f.id = t.flow_id
           JOIN onboarding_milestones m ON m.id = t.milestone_id
           WHERE t.id = $1"#,
        task_id
    )
    .fetch_optional(&mut *db)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let fields = load_fields(db, task_id).await?;
    let activities = sqlx::query_as!(
        TaskActivityRow,
        r#"SELECT kind AS "kind: OnboardingTaskActivityKind", from_assignee_id, to_assignee_id, field_label,
                  checklist_item_text, created_at, created_by_id
           FROM onboarding_flow_task_activities
           WHERE task_id = $1
           ORDER BY created_at DESC, id DESC"#,
        task_id
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(Some(TaskDetail {
        row,
        fields,
        activities,
    }))
}

/// C# `LoadTaskForEdit`: 404, then 403 unless admin or assignee, then 400 without an assignee.
pub(crate) async fn load_for_edit(db: &mut PgConnection, task_id: i32, user: &CurrentUser) -> AppResult<EditableTask> {
    let task = sqlx::query!(
        "SELECT id, assignee_id, done_at, started_at FROM onboarding_flow_tasks WHERE id = $1",
        task_id
    )
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(|| AppError::not_found(TASK_RESOURCE_NAME, task_id))?;
    if !access::is_admin_or_assignee(task.assignee_id.as_deref(), user) {
        return Err(AppError::forbidden(
            "Only the task's assignee or an Admin can update this task.",
        ));
    }
    if task.assignee_id.is_none() {
        return Err(AppError::business_rule("An owner must be assigned to this task first."));
    }
    Ok(EditableTask {
        id: task.id,
        done_at: task.done_at,
        started_at: task.started_at,
        fields: load_fields(db, task_id).await?,
    })
}

async fn load_fields(db: &mut PgConnection, task_id: i32) -> AppResult<Vec<TaskFieldRow>> {
    let rows = sqlx::query!(
        r#"SELECT id, field_type AS "field_type: TemplateFieldType", label, note_value, person_id, template_field_id
           FROM onboarding_flow_task_fields
           WHERE task_id = $1
           ORDER BY sort_order, id"#,
        task_id
    )
    .fetch_all(&mut *db)
    .await?;
    let checked = sqlx::query!(
        "SELECT c.task_field_id, c.checklist_item_id
         FROM onboarding_flow_task_checked_items c
         JOIN onboarding_flow_task_fields f ON f.id = c.task_field_id
         WHERE f.task_id = $1
         ORDER BY c.task_field_id, c.checklist_item_id",
        task_id
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| TaskFieldRow {
            checked_item_ids: checked
                .iter()
                .filter(|c| c.task_field_id == r.id)
                .map(|c| c.checklist_item_id)
                .collect(),
            id: r.id,
            field_type: r.field_type,
            label: r.label,
            note_value: r.note_value,
            person_id: r.person_id,
            template_field_id: r.template_field_id,
        })
        .collect())
}

impl TaskFieldRow {
    /// Template field ids of these fields, for `flow_data::load_template_fields`.
    pub(crate) fn template_field_ids(fields: &[Self]) -> Vec<i32> {
        fields.iter().filter_map(|f| f.template_field_id).collect()
    }
}
