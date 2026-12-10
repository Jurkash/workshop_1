//! Request and response types of the `AppSettings` slice (C# `AppSettingsDto.cs`).

use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// C# `EmployeeHistorySettingsDto` — the optional changes the user sees on employee timelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeHistorySettingsDto {
    pub show_manager: bool,
    pub show_mentor: bool,
    pub show_employment: bool,
}

/// C# `SaveEmployeeHistorySettingsRequest` (missing flags are `false`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SaveEmployeeHistorySettingsRequest {
    pub show_manager: bool,
    pub show_mentor: bool,
    pub show_employment: bool,
}

impl Validate for SaveEmployeeHistorySettingsRequest {
    fn validate(&self, _: &mut Validator) {}
}

/// C# `PromotionDefaultHolderDto` — who new promotions are assigned to by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotionDefaultHolderDto {
    pub employee_id: String,
}

/// C# `SavePromotionDefaultHolderRequest`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavePromotionDefaultHolderRequest {
    pub employee_id: Option<String>,
}

impl Validate for SavePromotionDefaultHolderRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("EmployeeId", self.employee_id.as_deref()) {
            v.max_length("EmployeeId", self.employee_id.as_deref(), 100);
        }
    }
}
