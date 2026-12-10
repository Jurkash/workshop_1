//! Onboarding helpers shared by the onboarding slices (C# `Shared/Onboarding/`): responsible roles,
//! person restrictions, candidate lists and the shared DTOs.

use serde::Serialize;

use crate::employees::ApiEmployee;

/// A responsible role and the exact job title that holds it (C# `OnboardingRoleDefinition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingRoleDefinition {
    /// Stable key stored on templates and tasks (`hr_manager`, …).
    pub key: &'static str,
    /// Job title from the Employee API, matched exactly (case-insensitive, trimmed).
    pub exact_title: &'static str,
}

/// `hr_manager` — always the flow's responsible person.
pub const HR_MANAGER: OnboardingRoleDefinition = OnboardingRoleDefinition {
    key: "hr_manager",
    exact_title: "HR Manager",
};

/// Every role a template can name, in display order.
pub const MAPPABLE_ROLES: &[OnboardingRoleDefinition] = &[
    HR_MANAGER,
    OnboardingRoleDefinition {
        key: "hr_assistant",
        exact_title: "HR Assistant",
    },
    OnboardingRoleDefinition {
        key: "office_manager",
        exact_title: "Office manager",
    },
    OnboardingRoleDefinition {
        key: "system_administrator",
        exact_title: "System Administrator",
    },
    OnboardingRoleDefinition {
        key: "accountant",
        exact_title: "Assistant accountant",
    },
    OnboardingRoleDefinition {
        key: "english_teacher",
        exact_title: "English Teacher",
    },
];

/// The role with this key (C# `OnboardingRoles.Find`, case-sensitive).
pub fn find_role(key: Option<&str>) -> Option<&'static OnboardingRoleDefinition> {
    let key = key?;
    MAPPABLE_ROLES.iter().find(|r| r.key == key)
}

/// Positions of active employees, trimmed, distinct and sorted case-insensitively (C# `PersonRestrictions.Positions`).
pub fn positions(employees: &[ApiEmployee]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for position in employees
        .iter()
        .filter(|e| e.active)
        .filter_map(|e| e.position.as_deref())
        .map(str::trim)
    {
        if !position.is_empty() && !out.iter().any(|p| p.to_lowercase() == position.to_lowercase()) {
            out.push(position.to_owned());
        }
    }
    out.sort_by_key(|p| p.to_uppercase());
    out
}

/// Whether the employee holds `position` (trimmed, case-insensitive) — C# `PersonRestrictions.Matches`.
pub fn matches_position(employee: &ApiEmployee, position: &str) -> bool {
    employee
        .position
        .as_deref()
        .is_some_and(|p| p.trim().to_lowercase() == position.trim().to_lowercase())
}

/// Active employees holding any of `positions` (C# `OnboardingCandidates.ActiveWithPosition`).
pub fn active_with_position<'a>(employees: &'a [ApiEmployee], positions: &[String]) -> Vec<&'a ApiEmployee> {
    employees
        .iter()
        .filter(|e| e.active && positions.iter().any(|p| matches_position(e, p)))
        .collect()
}

/// Candidates for a role among active employees (C# `OnboardingCandidates.ForRole`).
pub fn candidates_for_role<'a>(
    role: &OnboardingRoleDefinition,
    active: impl IntoIterator<Item = &'a ApiEmployee>,
) -> Vec<EmployeeCandidateDto> {
    to_candidates(active.into_iter().filter(|e| matches_position(e, role.exact_title)))
}

/// Employees → candidates sorted by full name, case-insensitively (C# `OnboardingCandidates.ToCandidates`).
pub fn to_candidates<'a>(employees: impl IntoIterator<Item = &'a ApiEmployee>) -> Vec<EmployeeCandidateDto> {
    let mut out: Vec<EmployeeCandidateDto> = employees
        .into_iter()
        .map(|e| EmployeeCandidateDto {
            id: e.id.clone(),
            full_name: format!("{} {}", e.first_name, e.last_name).trim().to_owned(),
        })
        .collect();
    // Stable sort, like LINQ OrderBy.
    out.sort_by_key(|c| c.full_name.to_lowercase());
    out
}

/// A person who can be picked (`{ id, fullName }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeCandidateDto {
    /// Employee id.
    pub id: String,
    /// Display name.
    pub full_name: String,
}

/// A person who can own a flow (`{ id, fullName, position }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsibleCandidateDto {
    /// Employee id.
    pub id: String,
    /// Display name.
    pub full_name: String,
    /// Job title.
    pub position: Option<String>,
}

/// A role option (`{ key, name }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsibleRoleOptionDto {
    /// Role key.
    pub key: String,
    /// Display name.
    pub name: String,
}

/// An onboarding type affected by a template change (`{ id, name }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AffectedTypeDto {
    /// Type id.
    pub id: i32,
    /// Type name.
    pub name: String,
}
