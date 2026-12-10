//! Onboarding tables.

use chrono::{DateTime, NaiveDate, Utc};

use super::*;

/// A row of `onboarding_flow_task_activities` (C# `OnboardingFlowTaskActivityEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingFlowTaskActivityEntity {
    pub id: i32,
    pub task_id: i32,
    pub kind: OnboardingTaskActivityKind,
    pub from_assignee_id: Option<String>,
    pub to_assignee_id: Option<String>,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
    pub checklist_item_text: Option<String>,
    pub field_label: Option<String>,
}

/// A row of `onboarding_flow_task_checked_items` (C# `OnboardingFlowTaskCheckedItemEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingFlowTaskCheckedItemEntity {
    pub task_field_id: i32,
    pub checklist_item_id: i32,
}

/// A row of `onboarding_flow_task_fields` (C# `OnboardingFlowTaskFieldEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingFlowTaskFieldEntity {
    pub id: i32,
    pub task_id: i32,
    pub sort_order: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
    pub note_value: Option<String>,
    pub person_id: Option<String>,
    pub template_field_id: Option<i32>,
}

/// A row of `onboarding_flow_tasks` (C# `OnboardingFlowTaskEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingFlowTaskEntity {
    pub id: i32,
    pub flow_id: i32,
    pub template_id: Option<i32>,
    pub title: String,
    pub phase: OnboardingPhase,
    pub responsible_role_key: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub due_date: NaiveDate,
    pub assignee_id: Option<String>,
    pub done_at: Option<DateTime<Utc>>,
    pub description: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub milestone_id: i32,
}

/// A row of `onboarding_flows` (C# `OnboardingFlowEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingFlowEntity {
    pub id: i32,
    pub full_name: String,
    pub position: Option<String>,
    pub employment_type: EmploymentType,
    pub start_date: NaiveDate,
    pub level: Option<Seniority>,
    pub responsible_person_id: String,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
    pub probation_months: i32,
    pub onboarding_type_id: Option<i32>,
    pub responsible_position: Option<String>,
}

/// A row of `onboarding_milestones` (C# `OnboardingMilestoneEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingMilestoneEntity {
    pub id: i32,
    pub name: String,
    pub sort_order: i32,
}

/// A row of `onboarding_settings` (C# `OnboardingSettingsEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingSettingsEntity {
    pub id: i32,
    pub days_before_start_to_notify: i32,
    pub weekly_digest_enabled: bool,
    pub overdue_alerts_enabled: bool,
    pub probation_months: i32,
    pub max_onboarding_hours: i32,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
}

/// A row of `onboarding_task_template_checklist_items` (C# `OnboardingTaskTemplateChecklistItemEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTaskTemplateChecklistItemEntity {
    pub id: i32,
    pub field_id: i32,
    pub sort_order: i32,
    pub text: String,
}

/// A row of `onboarding_task_template_fields` (C# `OnboardingTaskTemplateFieldEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTaskTemplateFieldEntity {
    pub id: i32,
    pub template_id: i32,
    pub sort_order: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
    pub hint: Option<String>,
    pub person_restriction_key: Option<String>,
}

/// A row of `onboarding_task_template_suggested_levels` (C# `OnboardingTaskTemplateSuggestedLevelEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTaskTemplateSuggestedLevelEntity {
    pub id: i32,
    pub template_id: i32,
    pub level: Seniority,
}

/// A row of `onboarding_task_templates` (C# `OnboardingTaskTemplateEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTaskTemplateEntity {
    pub id: i32,
    pub title: String,
    pub phase: OnboardingPhase,
    pub description: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub is_active: bool,
    pub responsible_role_key: Option<String>,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
    pub milestone_id: i32,
}

/// A row of `onboarding_type_templates` (C# `OnboardingTypeTemplateEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTypeTemplateEntity {
    pub type_id: i32,
    pub template_id: i32,
    pub is_enabled: bool,
}

/// A row of `onboarding_types` (C# `OnboardingTypeEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct OnboardingTypeEntity {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub is_archived: bool,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
}

/// A row of `responsible_positions` (C# `ResponsiblePositionEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ResponsiblePositionEntity {
    pub position: String,
}

/// A row of `responsible_role_mappings` (C# `ResponsibleRoleMappingEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ResponsibleRoleMappingEntity {
    pub role_key: String,
    pub default_employee_id: Option<String>,
}
