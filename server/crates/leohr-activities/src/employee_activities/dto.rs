//! Request and response types of the slice (C# `EmployeeActivityDto.cs`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::entities::{ActivityCategory, ActivityPeriod, EmployeeActivityStatus};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

use super::internal::rows::ActivityRow;

const NOTE_MAX_LENGTH: usize = 500;

/// An employee's activity record (C# `EmployeeActivityDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeActivityDto {
    pub id: i32,
    pub employee_id: String,
    pub activity_id: i32,
    pub status: EmployeeActivityStatus,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
    pub promotion_id: Option<i32>,
    pub points_snapshot: Option<i32>,
    pub created_by_id: Option<String>,
    pub approved_by_id: Option<String>,
    pub approved_by_name: Option<String>,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub approved_at: Option<DateTime<Utc>>,
    #[serde(with = "leohr_core::json::datetime")]
    pub created_at: DateTime<Utc>,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub updated_at: Option<DateTime<Utc>>,
    pub promotion_info: Option<ActivityPromotionInfo>,
    pub created_by_name: Option<String>,
}

/// The promotion a record belongs to (C# `ActivityPromotionInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPromotionInfo {
    pub from_role: String,
    pub to_role: String,
}

impl From<&ActivityRow> for EmployeeActivityDto {
    /// C# `EmployeeActivityMapper.MapToDto` (without the creator's name).
    fn from(e: &ActivityRow) -> Self {
        let promotion_info = match (&e.from_role, &e.to_role) {
            (Some(from_role), Some(to_role)) => Some(ActivityPromotionInfo {
                from_role: from_role.clone(),
                to_role: to_role.clone(),
            }),
            _ => None,
        };
        Self {
            id: e.id,
            employee_id: e.employee_id.clone(),
            activity_id: e.activity_id,
            status: e.status,
            accomplished_on: e.accomplished_on,
            note: e.note.clone(),
            promotion_id: e.promotion_id,
            points_snapshot: e.points_snapshot,
            created_by_id: e.created_by_id.clone(),
            approved_by_id: e.approved_by_id.clone(),
            approved_by_name: e.approved_by_name.clone(),
            approved_at: e.approved_at,
            created_at: e.created_at,
            updated_at: e.updated_at,
            promotion_info,
            created_by_name: None,
        }
    }
}

/// `POST /api/employees/{employeeId}/activities` (C# `CreateEmployeeActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreateEmployeeActivityRequest {
    pub activity_id: i32,
    pub status: EmployeeActivityStatus,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
    pub promotion_id: Option<i32>,
    pub created_by_id: Option<String>,
}

impl Validate for CreateEmployeeActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_length("Note", self.note.as_deref(), NOTE_MAX_LENGTH);
    }
}

/// `PUT /api/employees/{employeeId}/activities/{id}` (C# `UpdateEmployeeActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateEmployeeActivityRequest {
    pub activity_id: Option<i32>,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
}

impl Validate for UpdateEmployeeActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_length("Note", self.note.as_deref(), NOTE_MAX_LENGTH);
    }
}

/// `PUT …/activities/{id}/approve` (C# `ApproveEmployeeActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApproveEmployeeActivityRequest {
    pub approved_by_id: Option<String>,
    pub accomplished_on: Option<NaiveDate>,
}

impl Validate for ApproveEmployeeActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("AccomplishedOn", &self.accomplished_on);
    }
}

/// `PUT …/activities/{id}/self-report` (C# `SelfReportRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SelfReportRequest {
    pub accomplished_on: NaiveDate,
    pub note: Option<String>,
}

impl Validate for SelfReportRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_length("Note", self.note.as_deref(), NOTE_MAX_LENGTH);
    }
}

/// `PATCH …/activities/{id}/planned-date` (C# `UpdatePlannedDateRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdatePlannedDateRequest {
    pub planned_at: Option<NaiveDate>,
}

impl Validate for UpdatePlannedDateRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("PlannedAt", &self.planned_at);
    }
}

/// The query of `GET /api/planned-activities` (C# `PlannedActivityFilter`).
#[derive(Debug, Clone, Default)]
pub struct PlannedActivityFilter {
    pub search_term: Option<String>,
    pub hr_managers: Vec<String>,
    pub categories: Vec<ActivityCategory>,
}

/// A planned activity of an active employee (C# `PlannedActivityDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedActivityDto {
    pub employee_activity_id: i32,
    pub employee_id: String,
    pub promotion_id: Option<i32>,
    pub employee_name: String,
    pub category: String,
    pub name: String,
    #[serde(with = "leohr_core::json::datetime")]
    pub planned_at: DateTime<Utc>,
    pub hr_manager: Option<String>,
}

/// An activity integrations may record (C# `IntegrationActivityDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationActivityDto {
    pub id: i32,
    pub category: ActivityCategory,
    pub name: String,
    pub points: i32,
    pub within_period: ActivityPeriod,
}

/// `POST /api/integrations/employee-activities` (C# `RecordEmployeeActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordEmployeeActivityRequest {
    pub employee_id: Option<String>,
    pub activity_id: i32,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
}

impl Validate for RecordEmployeeActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("EmployeeId", self.employee_id.as_deref());
        v.range("ActivityId", Some(self.activity_id), 1, i32::MAX);
        v.required("AccomplishedOn", &self.accomplished_on);
        v.max_length("Note", self.note.as_deref(), NOTE_MAX_LENGTH);
    }
}

/// The query of `GET /api/integrations/employee-activities` (C# `IntegrationEmployeeActivitiesFilter`).
#[derive(Debug, Clone, Default)]
pub struct IntegrationEmployeeActivitiesFilter {
    pub employee_id: String,
    pub activity_id: Option<i32>,
    pub accomplished_on: Option<NaiveDate>,
}

/// A record the calling integration owns (C# `IntegrationEmployeeActivityDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationEmployeeActivityDto {
    pub id: i32,
    pub activity_id: i32,
    pub activity_name: String,
    pub accomplished_on: Option<NaiveDate>,
    pub points_snapshot: Option<i32>,
    pub note: Option<String>,
    pub editable: bool,
}

/// `PUT /api/integrations/employee-activities/{id}` (C# `UpdateIntegrationEmployeeActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateIntegrationEmployeeActivityRequest {
    pub activity_id: i32,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
}

impl Validate for UpdateIntegrationEmployeeActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.range("ActivityId", Some(self.activity_id), 1, i32::MAX);
        v.required("AccomplishedOn", &self.accomplished_on);
        v.max_length("Note", self.note.as_deref(), NOTE_MAX_LENGTH);
    }
}
