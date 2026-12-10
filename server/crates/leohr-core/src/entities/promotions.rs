//! Promotions & activities tables.

use chrono::{DateTime, NaiveDate, Utc};

use super::*;
use crate::json::JsonText;

/// A row of `activities` (C# `ActivityEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ActivityEntity {
    pub id: i32,
    pub category: ActivityCategory,
    pub name: String,
    pub within_period: ActivityPeriod,
    pub points: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub technology: Option<Technology>,
}

/// A row of `employee_activities` (C# `EmployeeActivityEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct EmployeeActivityEntity {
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
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
    pub approved_by_name: Option<String>,
    pub carried_from_promotion_id: Option<i32>,
    pub planned_at: Option<DateTime<Utc>>,
}

/// A row of `employee_extensions` (C# `EmployeeExtensionEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct EmployeeExtensionEntity {
    pub employee_id: String,
    pub level_start_date: Option<DateTime<Utc>>,
    pub pdp_url: Option<String>,
}

/// A row of `knowledge_evaluations` (C# `KnowledgeEvaluationEntity`).
/// Only rows whose promotion is not soft-deleted are visible.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct KnowledgeEvaluationEntity {
    pub id: i32,
    pub promotion_id: i32,
    pub requested_date: NaiveDate,
    pub requested_option: KnowledgeEvaluationOption,
    pub comment: Option<String>,
    pub conducted_by_id: Option<String>,
    pub evaluation_date: Option<NaiveDate>,
    pub status: KnowledgeEvaluationStatus,
    pub link: Option<String>,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
}

/// A row of `promotion_criteria` (C# `PromotionCriteriaEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct PromotionCriteriaEntity {
    pub id: i32,
    pub technology: Technology,
    pub seniority: Seniority,
    pub sub_level: SubLevel,
    pub required_experience: Option<String>,
    pub english_level: EnglishLevel,
    pub ke_required: KeRequirement,
    pub activities_score: Option<i32>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub work_experience_from_months: Option<i32>,
    pub work_experience_to_months: Option<i32>,
    pub required_activity_id: Option<i32>,
}

/// A row of `promotions` (C# `PromotionEntity`).
/// Soft-deleted rows (`is_deleted`) are invisible everywhere unless the C# code ignored query filters.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct PromotionEntity {
    pub id: i32,
    pub employee_id: String,
    pub from_role: String,
    pub to_role: String,
    pub status: PromotionStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub technology: Technology,
    pub reference_date: Option<DateTime<Utc>>,
    pub approved_criteria_labels: JsonText<Vec<String>>,
    pub promotion_holder_id: String,
    pub level_start_date: Option<DateTime<Utc>>,
    pub criteria_verified_at: Option<DateTime<Utc>>,
    pub promotion_criteria_id: Option<i32>,
    pub is_deleted: bool,
    pub hr_manager: Option<String>,
    pub criteria_overrides: JsonText<Vec<CriterionOverride>>,
    pub exception_note: Option<String>,
    pub created_by_id: Option<String>,
    pub updated_by: Option<String>,
    pub email_sent_at: Option<DateTime<Utc>>,
    pub ready_email_sent_at: Option<DateTime<Utc>>,
}
