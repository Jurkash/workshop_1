//! Request and response types of the tasks controller (C# `Dto/OnboardingTasksDto.cs`,
//! `Dto/OnboardingTaskFilterModel.cs`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::entities::{OnboardingPhase, OnboardingTaskActivityKind, TemplateFieldType};
use leohr_core::extract::QueryParams;
use leohr_core::paging::BaseFilter;
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

use super::dto::OnboardingTaskStatus;

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.OnboardingFlows.Dto.OnboardingTaskScope";
    /// Every visible task, or only the caller's own.
    pub enum OnboardingTaskScope { All, Mine }
}

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.OnboardingFlows.Dto.OnboardingTaskListStatus";
    /// Status filter of the task list.
    pub enum OnboardingTaskListStatus { Open, Overdue, Done, All }
}

/// `[FromQuery] OnboardingTaskFilterModel`. `today` is the caller's local date, so Overdue and Due today match
/// what the page shows.
#[derive(Debug, Clone, Default)]
pub struct OnboardingTaskFilter {
    /// Default `All`.
    pub scope: OnboardingTaskScope,
    /// Default `Open`.
    pub status: OnboardingTaskListStatus,
    /// The client's calendar day; the server's UTC date when absent.
    pub today: Option<NaiveDate>,
    /// Paging and search.
    pub base: BaseFilter,
}

impl OnboardingTaskFilter {
    /// Binds the model's properties (errors are collected in `q`; call `q.finish()` afterwards).
    pub fn bind(q: &mut QueryParams) -> Self {
        let scope = q.property("Scope").unwrap_or(OnboardingTaskScope::All);
        let status = q.property("Status").unwrap_or(OnboardingTaskListStatus::Open);
        let today = q.property("Today");
        Self {
            scope,
            status,
            today,
            base: BaseFilter::bind(q),
        }
    }

    /// C# `OnboardingTaskQueries.TodayFor`.
    pub fn today_or_utc(&self) -> NaiveDate {
        self.today.unwrap_or_else(|| leohr_core::time::utc_now().date_naive())
    }
}

/// A task in the task list (C# `MyOnboardingTaskDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyOnboardingTaskDto {
    /// Task id.
    pub id: i32,
    /// Title.
    pub title: String,
    /// Phase.
    pub phase: OnboardingPhase,
    /// Due day.
    pub due_date: NaiveDate,
    /// Completed.
    pub is_done: bool,
    /// Started.
    pub is_started: bool,
    /// Labels of the task's fields, in order.
    pub field_labels: Vec<String>,
    /// Assignee.
    pub assignee_id: Option<String>,
    /// Assignee's name (writers only).
    pub assignee_name: Option<String>,
    /// The role's job title.
    pub responsible_role_name: Option<String>,
    /// Assigned to the caller.
    pub is_assigned_to_me: bool,
    /// The flow.
    pub flow_id: i32,
    /// The new hire's name.
    pub flow_full_name: String,
    /// The new hire's position.
    pub flow_position: Option<String>,
    /// The new hire's first day.
    pub flow_start_date: NaiveDate,
}

/// One flow's tasks on a page (C# `OnboardingTaskFlowDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTaskFlowDto {
    /// The flow.
    pub flow_id: i32,
    /// Its visible tasks, by due date.
    pub tasks: Vec<MyOnboardingTaskDto>,
}

/// Counters of the task list (C# `OnboardingTasksSummaryDto`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTasksSummaryDto {
    /// Tasks in scope.
    pub task_count: i32,
    /// Flows of those tasks.
    pub flow_count: i32,
    /// Of those, the caller's own.
    pub mine_count: i32,
    /// Open and due before today.
    pub overdue_count: i32,
    /// Open and due today.
    pub due_today_count: i32,
    /// Tasks in the `All` scope.
    pub all_scope_count: i32,
    /// Tasks in the `Mine` scope.
    pub mine_scope_count: i32,
}

/// A checklist item of a field (C# `TaskChecklistItemDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskChecklistItemDto {
    /// Template checklist item id.
    pub id: i32,
    /// Text.
    pub text: String,
    /// Ticked on this task.
    pub is_checked: bool,
}

/// A field of a task (C# `OnboardingTaskFieldDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTaskFieldDto {
    /// Task field id.
    pub id: i32,
    /// Field type.
    pub field_type: TemplateFieldType,
    /// Label.
    pub label: String,
    /// The template field's hint.
    pub hint: Option<String>,
    /// Position a person must hold.
    pub person_restriction_key: Option<String>,
    /// Same as the key: the key is the position title.
    pub person_restriction_label: Option<String>,
    /// Note text.
    pub note_value: Option<String>,
    /// Picked person.
    pub person_id: Option<String>,
    /// Their name.
    pub person_name: Option<String>,
    /// The template's checklist with this task's ticks.
    pub checklist_items: Vec<TaskChecklistItemDto>,
}

/// A task with its fields and activity log (C# `OnboardingTaskDetailDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTaskDetailDto {
    /// Task id.
    pub id: i32,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Phase.
    pub phase: OnboardingPhase,
    /// Milestone name.
    pub milestone_name: String,
    /// Due day.
    pub due_date: NaiveDate,
    /// Derived status.
    pub status: OnboardingTaskStatus,
    /// The flow.
    pub flow_id: i32,
    /// The new hire's name.
    pub flow_full_name: String,
    /// Assignee.
    pub assignee_id: Option<String>,
    /// Assignee's name.
    pub assignee_name: Option<String>,
    /// Role key.
    pub responsible_role_key: Option<String>,
    /// The role's job title.
    pub responsible_role_name: Option<String>,
    /// Assigned to the caller.
    pub is_assigned_to_me: bool,
    /// The caller may fill fields and change the status.
    pub can_edit: bool,
    /// The caller may change the assignee.
    pub can_change_assignee: bool,
    /// Fields in order.
    pub fields: Vec<OnboardingTaskFieldDto>,
    /// Activity log, newest first.
    pub activity: Vec<TaskActivityDto>,
}

/// An activity-log entry (C# `TaskActivityDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskActivityDto {
    /// What happened.
    pub kind: OnboardingTaskActivityKind,
    /// Previous assignee's name.
    pub from_name: Option<String>,
    /// New assignee's name.
    pub to_name: Option<String>,
    /// The field changed.
    pub field_label: Option<String>,
    /// The checklist item (un)ticked.
    pub checklist_item_text: Option<String>,
    /// When.
    #[serde(with = "leohr_core::json::datetime")]
    pub at: DateTime<Utc>,
    /// Who.
    pub actor_name: Option<String>,
}

/// One field value of `PATCH …/fields` (C# `TaskFieldValueInput`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TaskFieldValueInput {
    /// Task field id.
    pub field_id: i32,
    /// Note text.
    pub note_value: Option<String>,
    /// Picked person.
    pub person_id: Option<String>,
    /// Ticked checklist item ids (the full set).
    pub checked_item_ids: Option<Vec<i32>>,
}

impl Validate for TaskFieldValueInput {
    fn validate(&self, v: &mut Validator) {
        v.max_length("NoteValue", self.note_value.as_deref(), 4000);
        v.max_length("PersonId", self.person_id.as_deref(), 100);
    }
}

/// `PATCH /api/onboarding/tasks/{taskId}/fields` body (C# `UpdateTaskFieldsRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateTaskFieldsRequest {
    /// The values to save.
    pub fields: Option<Vec<TaskFieldValueInput>>,
}

impl Validate for UpdateTaskFieldsRequest {
    fn validate(&self, v: &mut Validator) {
        v.each("Fields", self.fields.as_deref());
        v.required("Fields", &self.fields);
    }
}
