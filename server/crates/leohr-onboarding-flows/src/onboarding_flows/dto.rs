//! Request and response types of the flows controller (C# `Dto/OnboardingFlowsDto.cs`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::entities::{DueAnchor, DueDirection, EmploymentType, OnboardingPhase, Seniority};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.OnboardingFlows.Dto.OnboardingFlowStatus";
    /// Computed from the flow's tasks on every read, never stored.
    pub enum OnboardingFlowStatus { Created, CreatedUnresolved, Completed }
}

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.OnboardingFlows.Dto.OnboardingTaskStatus";
    /// Derived from the task's `started_at`/`done_at` timestamps, never stored.
    pub enum OnboardingTaskStatus { NotStarted, InProgress, Done }
}

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.OnboardingFlows.Dto.FlowWarningKind";
    /// Why a running flow needs HR's attention.
    pub enum FlowWarningKind {
        ResponsiblePositionNotAllowed, ResponsiblePositionChanged, ResponsibleInactive, RoleDefaultInactive,
    }
}

/// A task of a flow (C# `OnboardingFlowTaskDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingFlowTaskDto {
    /// Task id.
    pub id: i32,
    /// Copied from the template.
    pub title: String,
    /// Copied from the template.
    pub description: Option<String>,
    /// Copied from the template.
    pub phase: OnboardingPhase,
    /// The milestone's name.
    pub milestone_name: String,
    /// Role key copied from the template.
    pub responsible_role_key: Option<String>,
    /// The role's job title.
    pub responsible_role_name: Option<String>,
    /// Assigned employee.
    pub assignee_id: Option<String>,
    /// Assigned employee's name.
    pub assignee_name: Option<String>,
    /// Calendar day the task is due.
    pub due_date: NaiveDate,
    /// Due rule: offset.
    pub due_offset_days: i32,
    /// Due rule: direction.
    pub due_direction: DueDirection,
    /// Due rule: anchor.
    pub due_anchor: DueAnchor,
    /// Derived status.
    pub status: OnboardingTaskStatus,
    /// Whether the task has fields to fill.
    pub has_fields: bool,
}

/// A warning on a running flow (C# `FlowWarningDto`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowWarningDto {
    /// What is wrong.
    pub kind: FlowWarningKind,
    /// The roles concerned (`RoleDefaultInactive`), otherwise empty.
    pub role_names: Vec<String>,
}

/// `PUT /api/onboarding/flows/{id}/responsible` body (C# `ChangeResponsibleRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChangeResponsibleRequest {
    /// The new responsible person.
    pub responsible_person_id: String,
    /// Also move not-started tasks of the new person's role to them.
    pub reassign_not_started_tasks: bool,
}

impl Validate for ChangeResponsibleRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("ResponsiblePersonId", Some(&self.responsible_person_id));
        v.max_length("ResponsiblePersonId", Some(&self.responsible_person_id), 100);
    }
}

/// A flow with its tasks (C# `OnboardingFlowDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingFlowDto {
    /// Flow id.
    pub id: i32,
    /// New hire's full name.
    pub full_name: String,
    /// New hire's position.
    pub position: Option<String>,
    /// Employment type.
    pub employment_type: EmploymentType,
    /// First working day.
    pub start_date: NaiveDate,
    /// Seniority level.
    pub level: Option<Seniority>,
    /// The type the flow was created from (null for flows older than types).
    pub onboarding_type_id: Option<i32>,
    /// The type's name.
    pub onboarding_type_name: Option<String>,
    /// Whether the type is archived.
    pub onboarding_type_is_archived: bool,
    /// The HR person who owns the flow.
    pub responsible_person_id: String,
    /// Their name.
    pub responsible_person_name: Option<String>,
    /// Their current position, else the one recorded at creation.
    pub responsible_person_role_name: String,
    /// Computed on read for running flows.
    pub warnings: Vec<FlowWarningDto>,
    /// Who created the flow.
    pub created_by_id: Option<String>,
    /// Their name.
    pub created_by_name: Option<String>,
    /// Derived status.
    pub status: OnboardingFlowStatus,
    /// Open tasks without an assignee.
    pub unassigned_task_count: i32,
    /// The last completion moment, once every task is done.
    #[serde(with = "leohr_core::json::datetime::option")]
    pub completed_at: Option<DateTime<Utc>>,
    /// Start date plus the probation snapshot.
    pub probation_review_date: NaiveDate,
    /// Tasks by phase, then due date.
    pub tasks: Vec<OnboardingFlowTaskDto>,
}

/// `POST /api/onboarding/flows` body (C# `CreateOnboardingFlowRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreateOnboardingFlowRequest {
    /// New hire's full name.
    pub full_name: String,
    /// New hire's position.
    pub position: Option<String>,
    /// Employment type.
    pub employment_type: EmploymentType,
    /// First working day.
    pub start_date: NaiveDate,
    /// Seniority level.
    pub level: Option<Seniority>,
    /// The HR person who owns the flow.
    pub responsible_person_id: String,
    /// The type whose templates generate the tasks.
    pub onboarding_type_id: i32,
    /// Optional templates picked in the wizard.
    pub optional_template_ids: Option<Vec<i32>>,
}

impl Validate for CreateOnboardingFlowRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("FullName", Some(&self.full_name));
        v.max_length("FullName", Some(&self.full_name), 200);
        v.max_length("Position", self.position.as_deref(), 200);
        v.required_str("ResponsiblePersonId", Some(&self.responsible_person_id));
        v.max_length("ResponsiblePersonId", Some(&self.responsible_person_id), 100);
        v.range("OnboardingTypeId", Some(self.onboarding_type_id), 1, i32::MAX);
    }
}

/// An open task nobody is assigned to (C# `UnassignedTaskDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnassignedTaskDto {
    /// Task id.
    pub task_id: i32,
    /// Task title.
    pub title: String,
    /// Phase.
    pub phase: OnboardingPhase,
    /// Role key.
    pub responsible_role_key: Option<String>,
    /// The role's job title.
    pub responsible_role_name: Option<String>,
    /// Due day.
    pub due_date: NaiveDate,
    /// The flow.
    pub flow_id: i32,
    /// The new hire's name.
    pub flow_full_name: String,
}

/// `PUT /api/onboarding/flows/tasks/{taskId}/assignee` body (C# `AssignTaskRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AssignTaskRequest {
    /// The new assignee.
    pub assignee_id: String,
}

impl Validate for AssignTaskRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("AssigneeId", Some(&self.assignee_id));
        v.max_length("AssigneeId", Some(&self.assignee_id), 100);
    }
}

/// A proposed assignment for an unassigned task (C# `RecheckAssignmentDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecheckAssignmentDto {
    /// Task id.
    pub task_id: i32,
    /// Role key.
    pub responsible_role_key: Option<String>,
    /// The role's job title.
    pub responsible_role_name: Option<String>,
    /// The person the task would go to.
    pub assignee_id: String,
    /// Their name.
    pub assignee_name: Option<String>,
}

/// One confirmed pair of `POST …/unassigned-tasks/recheck` (C# `RecheckAssignmentInput`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecheckAssignmentInput {
    /// Task id.
    pub task_id: i32,
    /// The assignee HR confirmed.
    pub assignee_id: String,
}

impl Validate for RecheckAssignmentInput {
    fn validate(&self, v: &mut Validator) {
        v.range("TaskId", Some(self.task_id), 1, i32::MAX);
        v.required_str("AssigneeId", Some(&self.assignee_id));
        v.max_length("AssigneeId", Some(&self.assignee_id), 100);
    }
}

/// `POST /api/onboarding/flows/unassigned-tasks/recheck` body (C# `ApplyRecheckRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApplyRecheckRequest {
    /// The pairs HR confirmed.
    pub assignments: Option<Vec<RecheckAssignmentInput>>,
}

impl Validate for ApplyRecheckRequest {
    fn validate(&self, v: &mut Validator) {
        v.each("Assignments", self.assignments.as_deref());
        v.required("Assignments", &self.assignments);
        v.min_items("Assignments", self.assignments.as_deref(), 1);
    }
}

/// `{ assignedCount }` (C# `ApplyRecheckResultDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRecheckResultDto {
    /// Tasks that got an assignee.
    pub assigned_count: i32,
}
