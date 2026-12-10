//! Request and response types of the `OnboardingTemplates` slice
//! (C# `Features/OnboardingTemplates/Dto/OnboardingTemplatesDto.cs`).

use chrono::{DateTime, Utc};
use leohr_core::entities::{DueAnchor, DueDirection, OnboardingPhase, Seniority, TemplateAppliesTo, TemplateFieldType};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// A checklist item of a template field.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateChecklistItemDto {
    pub id: i32,
    pub text: String,
}

/// A field of a template.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateFieldDto {
    pub id: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
    pub hint: Option<String>,
    pub person_restriction_key: Option<String>,
    pub checklist_items: Vec<TemplateChecklistItemDto>,
}

/// A task template of the library.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTemplateDto {
    pub id: i32,
    pub title: String,
    pub phase: OnboardingPhase,
    pub milestone_id: i32,
    pub responsible_role_key: Option<String>,
    pub responsible_role_name: Option<String>,
    pub description: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub suggested_for: Vec<Seniority>,
    pub is_active: bool,
    pub fields: Vec<TemplateFieldDto>,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by_name: Option<String>,
}

/// A checklist item to save; `id` keeps an existing item.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveChecklistItemInput {
    pub id: Option<i32>,
    pub text: Option<String>,
}

impl Validate for SaveChecklistItemInput {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Text", self.text.as_deref()) {
            v.max_length("Text", self.text.as_deref(), 300);
        }
    }
}

/// A field to save; `id` keeps an existing field.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveFieldInput {
    pub id: Option<i32>,
    pub field_type: TemplateFieldType,
    pub label: Option<String>,
    pub hint: Option<String>,
    pub person_restriction_key: Option<String>,
    pub checklist_items: Option<Vec<SaveChecklistItemInput>>,
}

impl Validate for SaveFieldInput {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Label", self.label.as_deref()) {
            v.max_length("Label", self.label.as_deref(), 200);
        }
        v.max_length("Hint", self.hint.as_deref(), 300);
        v.max_length("PersonRestrictionKey", self.person_restriction_key.as_deref(), 200);
        v.each("ChecklistItems", self.checklist_items.as_deref());
    }
}

/// Create/update body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveTemplateRequest {
    pub title: Option<String>,
    pub phase: OnboardingPhase,
    pub milestone_id: i32,
    pub responsible_role_key: Option<String>,
    pub description: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub suggested_for: Option<Vec<Seniority>>,
    pub fields: Option<Vec<SaveFieldInput>>,
}

impl SaveTemplateRequest {
    /// The trimmed title (validation guarantees it is present).
    pub fn trimmed_title(&self) -> String {
        self.title.as_deref().unwrap_or_default().trim().to_owned()
    }
}

impl Validate for SaveTemplateRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Title", self.title.as_deref()) {
            v.max_length("Title", self.title.as_deref(), 200);
        }
        v.range("MilestoneId", Some(self.milestone_id), 1, i32::MAX);
        v.max_length("ResponsibleRoleKey", self.responsible_role_key.as_deref(), 100);
        v.max_length("Description", self.description.as_deref(), 2000);
        v.range("DueOffsetDays", Some(self.due_offset_days), 0, 365);
        v.each("Fields", self.fields.as_deref());
    }
}

/// `PUT /api/onboarding/templates/{id}/status` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SetTemplateStatusRequest {
    pub is_active: bool,
}

impl Validate for SetTemplateStatusRequest {
    fn validate(&self, _: &mut Validator) {}
}

/// A milestone a template can belong to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneOptionDto {
    pub id: i32,
    pub name: String,
}
