//! Request and response types of the `Employees` slice (C# `EmployeeDto.cs`, `EmployeeFilterModel`).

use chrono::NaiveDate;
use leohr_core::employees::ApiDateTime;
use leohr_core::extract::QueryParams;
use leohr_core::paging::BaseFilter;
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// C# `EmployeeDto`, fields in record order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub profile: Option<String>,
    pub seniority: Option<String>,
    pub seniority_sub_level: Option<String>,
    pub location: Option<String>,
    pub employment: String,
    pub english_level: Option<String>,
    pub birthday: Option<NaiveDate>,
    pub start_date: Option<NaiveDate>,
    pub career_start: Option<NaiveDate>,
    pub manager: Option<String>,
    pub hr_manager: Option<String>,
    /// A C# `DateTime`: the stored level start is UTC (`…Z`), the start-date fallback has no zone.
    pub level_start_date: Option<ApiDateTime>,
    pub projects: Vec<String>,
    pub pdp_url: Option<String>,
}

/// C# `EmployeeFilterOptionsDto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeFilterOptionsDto {
    pub seniorities: Vec<String>,
    pub profiles: Vec<String>,
    pub projects: Vec<String>,
    pub hr_managers: Vec<String>,
}

/// C# `EmployeeHistoryEventDto`. `date` keeps the C# `DateTimeKind` of its source (see `history`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeHistoryEventDto {
    pub description: String,
    pub category: String,
    pub date: ApiDateTime,
    pub detail: Option<String>,
    pub hr_manager: Option<String>,
}

impl EmployeeHistoryEventDto {
    /// An event without detail or HR manager.
    pub fn new(description: impl Into<String>, category: &str, date: ApiDateTime) -> Self {
        Self {
            description: description.into(),
            category: category.to_owned(),
            date,
            detail: None,
            hr_manager: None,
        }
    }
}

/// C# `EmployeeProjectsDto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeProjectsDto {
    pub user_id: String,
    pub projects: Vec<String>,
}

/// C# `UpdatePdpUrlRequest`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdatePdpUrlRequest {
    pub pdp_url: Option<String>,
}

impl Validate for UpdatePdpUrlRequest {
    fn validate(&self, v: &mut Validator) {
        v.url("PdpUrl", self.pdp_url.as_deref());
        v.max_length("PdpUrl", self.pdp_url.as_deref(), 2048);
    }
}

/// C# `EmployeeFilterModel` bound `[FromQuery]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmployeeFilter {
    /// `PageNumber`, `PageSize`, `SearchTerm`.
    pub base: BaseFilter,
    pub seniorities: Vec<String>,
    pub profiles: Vec<String>,
    pub projects: Vec<String>,
    pub hr_managers: Vec<String>,
}

impl EmployeeFilter {
    /// Binds the model's properties; call `q.finish()` afterwards.
    pub fn bind(q: &mut QueryParams) -> Self {
        Self {
            base: BaseFilter::bind(q),
            seniorities: q.property_list("Seniorities"),
            profiles: q.property_list("Profiles"),
            projects: q.property_list("Projects"),
            hr_managers: q.property_list("HrManagers"),
        }
    }
}
