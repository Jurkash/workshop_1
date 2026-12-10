//! Request and response types of the `Promotions` slice (C# `Features/Promotions/PromotionDto.cs`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::email::RecipientRole;
use leohr_core::entities::{EmployeeActivityStatus, KnowledgeEvaluationStatus, PromotionStatus, Technology};
use leohr_core::promotions::PromotionCriteriaDto;
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// A promotion in lists (C# `PromotionDto`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionDto {
    pub id: i32,
    pub employee_id: String,
    pub first_name: String,
    pub last_name: String,
    pub from_role: String,
    pub to_role: String,
    pub status: PromotionStatus,
    pub has_pending_activities: bool,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub sent_at: Option<DateTime<Utc>>,
}

/// `POST /api/promotions` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreatePromotionRequest {
    pub employee_id: Option<String>,
    pub from_role: Option<String>,
    pub to_role: Option<String>,
    pub technology: Technology,
    pub promotion_holder_id: Option<String>,
}

impl Validate for CreatePromotionRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("EmployeeId", self.employee_id.as_deref()) {
            v.max_length("EmployeeId", self.employee_id.as_deref(), 100);
        }
        // Non-nullable C# strings are implicitly [Required], which only rejects null.
        v.required("FromRole", &self.from_role);
        if v.required_str("ToRole", self.to_role.as_deref()) {
            v.max_length("ToRole", self.to_role.as_deref(), 200);
        }
        if v.required("PromotionHolderId", &self.promotion_holder_id) {
            v.max_length("PromotionHolderId", self.promotion_holder_id.as_deref(), 100);
        }
    }
}

/// `GET /api/promotions/target-levels`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionTargetLevelsDto {
    pub from_role: Option<String>,
    pub technology: Option<Technology>,
    pub levels: Vec<String>,
}

/// `GET /api/promotions/my-level`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeLevelDto {
    pub seniority: Option<String>,
    pub technology: Option<String>,
}

/// An employee activity on a promotion.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionActivityDto {
    pub employee_activity_id: i32,
    pub activity_id: i32,
    pub category: String,
    pub name: String,
    pub within_period: String,
    pub points_snapshot: i32,
    pub note: Option<String>,
    pub accomplished_on: Option<NaiveDate>,
    #[serde(with = "leohr_core::json::datetime")]
    pub added_at: DateTime<Utc>,
    pub status: EmployeeActivityStatus,
    pub created_by_id: Option<String>,
    pub is_carried_over: bool,
}

/// `POST /api/promotions/{id}/activities/batch`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddActivitiesResult {
    pub added: Vec<PromotionActivityDto>,
    pub not_found: Vec<i32>,
    pub already_exists: Vec<i32>,
}

/// `GET /api/promotions/{id}` and the other detail reads.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionDetailDto {
    pub id: i32,
    pub employee_id: String,
    pub first_name: String,
    pub last_name: String,
    pub from_role: String,
    pub to_role: String,
    pub status: PromotionStatus,
    pub technology: String,
    #[serde(with = "leohr_core::json::datetime")]
    pub created_at: DateTime<Utc>,
    pub criteria: Option<PromotionCriteriaDto>,
    pub activities: Vec<PromotionActivityDto>,
    pub planned_activities: Vec<PromotionActivityDto>,
    pub self_reported_activities: Vec<PromotionActivityDto>,
    pub points_achieved: i32,
    pub points_planned: i32,
    pub points_required: Option<i32>,
    pub promotion_holder_id: String,
    pub promotion_history: Vec<PromotionHistoryItem>,
    pub approved_criteria_labels: Vec<String>,
    pub employee_english_level: Option<String>,
    pub promotion_holder_name: Option<String>,
    pub needs_criteria_verification: bool,
    pub hr_manager: Option<String>,
    pub target_levels: Vec<String>,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub sent_at: Option<DateTime<Utc>>,
    pub exception_note: Option<String>,
    pub criteria_overrides: Vec<CriterionOverrideDto>,
    pub required_criteria_labels: Vec<String>,
    pub hr_manager_id: Option<String>,
    pub ke_status: Option<KnowledgeEvaluationStatus>,
}

/// A criterion HR marked as met by hand, with the comment.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CriterionOverrideDto {
    pub label: String,
    pub text: String,
}

/// `PUT /api/promotions/{id}/criteria` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SetCriterionRequest {
    pub label: Option<String>,
    pub met: bool,
    pub comment: Option<String>,
}

impl Validate for SetCriterionRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Label", self.label.as_deref()) {
            v.max_length("Label", self.label.as_deref(), 200);
        }
        v.max_length("Comment", self.comment.as_deref(), 500);
    }
}

/// `PATCH /api/promotions/{id}` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdatePromotionRequest {
    pub promotion_holder_id: Option<String>,
    pub to_role: Option<String>,
}

impl Validate for UpdatePromotionRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("PromotionHolderId", self.promotion_holder_id.as_deref()) {
            v.max_length("PromotionHolderId", self.promotion_holder_id.as_deref(), 100);
        }
        if v.required_str("ToRole", self.to_role.as_deref()) {
            v.max_length("ToRole", self.to_role.as_deref(), 200);
        }
    }
}

/// `GET /api/promotions/pending-approvals` item.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingApprovalDto {
    pub employee_activity_id: i32,
    pub employee_id: String,
    pub promotion_id: Option<i32>,
    pub employee_name: String,
    pub from_role: Option<String>,
    pub to_role: Option<String>,
    pub category: String,
    pub name: String,
    pub within_period: String,
    pub points_snapshot: i32,
    pub status: EmployeeActivityStatus,
    pub accomplished_on: Option<NaiveDate>,
    pub note: Option<String>,
}

/// One of the employee's earlier sent promotions.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionHistoryItem {
    pub id: i32,
    pub from_role: String,
    pub to_role: String,
    pub status: PromotionStatus,
    #[serde(with = "leohr_core::json::datetime")]
    pub created_at: DateTime<Utc>,
}

/// `POST /api/promotions/{id}/activities` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AddActivityRequest {
    pub activity_id: i32,
    pub note: Option<String>,
}

impl Validate for AddActivityRequest {
    fn validate(&self, _: &mut Validator) {}
}

/// `POST /api/promotions/{id}/send` body (optional).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SendPromotionRequest {
    pub extra_cc_employee_ids: Option<Vec<String>>,
}

impl Validate for SendPromotionRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_items("ExtraCcEmployeeIds", self.extra_cc_employee_ids.as_deref(), 20);
    }
}

/// `PATCH …/activities/{employeeActivityId}/approve` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApproveActivityRequest {
    pub approved_by_id: Option<String>,
    pub accomplished_on: Option<NaiveDate>,
}

impl Validate for ApproveActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("AccomplishedOn", &self.accomplished_on);
    }
}

/// `GET /api/promotions/{id}/email-recipients` (C# `EmailRecipients`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailRecipientsDto {
    pub to: Vec<EmailRecipientDto>,
    pub cc: Vec<EmailRecipientDto>,
    pub unresolved: Vec<RecipientRole>,
}

/// One resolved recipient (C# `EmailRecipient`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailRecipientDto {
    pub name: String,
    pub email: String,
    pub roles: Vec<RecipientRole>,
}
