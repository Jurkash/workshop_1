//! Request and response types of the `OnboardingSettings` slice
//! (C# `Features/OnboardingSettings/Dto/OnboardingSettingsDto.cs`).

use leohr_core::onboarding::EmployeeCandidateDto;
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// A responsible role with its default person and the people who could hold it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsibleRoleDto {
    pub role_key: String,
    pub role_name: String,
    pub default_employee_id: Option<String>,
    pub candidates_count: i32,
    pub default_inactive: bool,
    pub candidates: Vec<EmployeeCandidateDto>,
}

/// A role's default person to save.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoleMappingInput {
    pub role_key: Option<String>,
    pub default_employee_id: Option<String>,
}

impl Validate for RoleMappingInput {
    fn validate(&self, v: &mut Validator) {
        v.required_str("RoleKey", self.role_key.as_deref());
    }
}

/// `PUT /api/onboarding/settings/responsible-roles` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveResponsibleRolesRequest {
    pub mappings: Option<Vec<RoleMappingInput>>,
}

impl Validate for SaveResponsibleRolesRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("Mappings", &self.mappings);
        v.each("Mappings", self.mappings.as_deref());
    }
}

/// A position and how many active employees hold it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionOptionDto {
    pub name: String,
    pub employee_count: i32,
}

/// `GET /api/onboarding/settings/responsible-positions`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsiblePositionsDto {
    pub allowed: Vec<PositionOptionDto>,
    pub available: Vec<PositionOptionDto>,
    pub candidates: Vec<EmployeeCandidateDto>,
    pub flows_with_warnings_count: i32,
}

/// `PUT /api/onboarding/settings/responsible-positions` body. A `null` item is kept: C# failed on it with a 500.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveResponsiblePositionsRequest {
    pub positions: Option<Vec<Option<String>>>,
}

impl Validate for SaveResponsiblePositionsRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("Positions", &self.positions);
        v.min_items("Positions", self.positions.as_deref(), 1);
    }
}

/// Reminder settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingRemindersDto {
    pub days_before_start_to_notify: i32,
    pub weekly_digest_enabled: bool,
    pub overdue_alerts_enabled: bool,
}

/// `PUT /api/onboarding/settings/reminders` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveOnboardingRemindersRequest {
    pub days_before_start_to_notify: i32,
    pub weekly_digest_enabled: bool,
    pub overdue_alerts_enabled: bool,
}

impl Validate for SaveOnboardingRemindersRequest {
    fn validate(&self, v: &mut Validator) {
        v.allowed_values(
            "DaysBeforeStartToNotify",
            Some(&self.days_before_start_to_notify),
            &[7, 14, 30],
        );
    }
}

/// Phase settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingPhasesDto {
    pub probation_months: i32,
    pub max_onboarding_hours: i32,
}

/// `PUT /api/onboarding/settings/phases` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveOnboardingPhasesRequest {
    pub probation_months: i32,
    pub max_onboarding_hours: i32,
}

impl Validate for SaveOnboardingPhasesRequest {
    fn validate(&self, v: &mut Validator) {
        v.allowed_values("ProbationMonths", Some(&self.probation_months), &[1, 3, 6]);
        v.range("MaxOnboardingHours", Some(self.max_onboarding_hours), 1, 200);
    }
}
