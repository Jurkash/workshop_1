//! Request and response types of the `OnboardingTypes` slice (C# `Features/OnboardingTypes/Dto/OnboardingTypesDto.cs`).

use chrono::{DateTime, Utc};
use leohr_core::entities::{DueAnchor, DueDirection, OnboardingPhase, Seniority, TemplateAppliesTo, TemplateFieldType};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// C# `OnboardingTypeEntity.NameMaxLength`.
pub const NAME_MAX_LENGTH: usize = 100;

/// A type in the list; the counts are computed on every read, never stored.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTypeDto {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub is_archived: bool,
    pub enabled_template_count: i32,
    pub flow_count: i32,
    #[serde(with = "leohr_core::json::datetime::option")]
    pub last_edited_at: Option<DateTime<Utc>>,
}

/// `GET /api/onboarding/types`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTypesDto {
    pub library_template_count: i32,
    pub types: Vec<OnboardingTypeDto>,
}

/// `PUT /api/onboarding/types/{id}/archived` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SetTypeArchivedRequest {
    pub is_archived: bool,
}

impl Validate for SetTypeArchivedRequest {
    fn validate(&self, _: &mut Validator) {}
}

/// One template of a type and whether it is enabled (request item and response item).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TypeTemplateSelectionDto {
    pub template_id: i32,
    pub is_enabled: bool,
}

/// `GET /api/onboarding/types/{id}`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingTypeDetailDto {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub is_archived: bool,
    pub templates: Vec<TypeTemplateSelectionDto>,
}

/// Create/update body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveTypeRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_archived: bool,
    pub templates: Option<Vec<TypeTemplateSelectionDto>>,
}

impl SaveTypeRequest {
    /// The trimmed name (validation guarantees it is present).
    pub fn trimmed_name(&self) -> String {
        self.name.as_deref().unwrap_or_default().trim().to_owned()
    }

    /// The selected templates (validation guarantees the list is present).
    pub fn selections(&self) -> &[TypeTemplateSelectionDto] {
        self.templates.as_deref().unwrap_or_default()
    }
}

impl Validate for SaveTypeRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Name", self.name.as_deref()) {
            v.max_length("Name", self.name.as_deref(), NAME_MAX_LENGTH);
        }
        v.max_length("Description", self.description.as_deref(), 200);
        v.required("Templates", &self.templates);
    }
}

/// A field of a library template: its type and checklist size.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeLibraryFieldDto {
    pub field_type: TemplateFieldType,
    pub checklist_item_count: i32,
}

/// A template of the library, as the type editor shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeLibraryTemplateDto {
    pub id: i32,
    pub title: String,
    pub description: Option<String>,
    pub phase: OnboardingPhase,
    pub responsible_role_name: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub suggested_for: Vec<Seniority>,
    pub is_active: bool,
    pub fields: Vec<TypeLibraryFieldDto>,
}
