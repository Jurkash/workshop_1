//! Employee data from the Employee API — read-only, never stored as truth (C# `Shared/Employees/`).
//!
//! * [`EmployeeApiClient`] — the raw API (C# `IEmployeeApiClient`); production impl [`HttpEmployeeApiClient`]
//!   (OAuth2 client credentials, cache behind the `EmployeeDataCache` flag, 12 h stale copy, refresher job);
//!   tests use the fake from `leohr-testkit`.
//! * [`EmployeeLookup`] — the per-request facade slices use (C# `IEmployeeLookup`): active-only lookups, plus
//!   the few that include leavers (`names_by_ids`, `active_flags_by_id`). Create one per request or job run
//!   with `EmployeeLookup::new(state.employee_api.clone())`; it fetches the list at most once.

mod client;
mod lookup;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Serialize, Serializer};

pub use client::HttpEmployeeApiClient;
pub use lookup::EmployeeLookup;

/// Why the employee list could not be read (no cached copy to fall back to). Callers turn it into a 500,
/// like the unhandled exception of the C# server.
#[derive(Debug, Clone, thiserror::Error)]
#[error("Employee API: {0}")]
pub struct EmployeeApiError(pub String);

impl From<EmployeeApiError> for crate::AppError {
    fn from(e: EmployeeApiError) -> Self {
        Self::internal(e)
    }
}

/// An employee as LeoHR consumes it (C# `ApiEmployee`). `first_name`/`last_name` split `full_name` on the first
/// space; a blank email becomes `{id lower-cased}@leobit.com`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(missing_docs)]
pub struct ApiEmployee {
    pub id: String,
    pub full_name: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub active: bool,
    pub employment: String,
    pub profile: Option<String>,
    pub seniority: Option<String>,
    pub seniority_sub_level: Option<String>,
    pub location: Option<String>,
    pub position: Option<String>,
    pub manager: Option<String>,
    pub manager_id: Option<String>,
    pub hr_manager: Option<String>,
    pub hr_manager_id: Option<String>,
    pub mentor: Option<String>,
    pub english_level: Option<String>,
    pub birthday: Option<NaiveDate>,
    pub start_date: Option<NaiveDate>,
    pub career_start: Option<NaiveDate>,
    pub ke_info: Option<String>,
    pub level: Option<i32>,
    pub projects: Vec<String>,
}

/// How a `DateTime` read from the Employee API was tagged — System.Text.Json keeps it and writes it back the
/// same way (`Z`, an offset, or nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateTimeKind {
    /// Had a `Z`: written back with `Z`.
    Utc,
    /// Had an offset: .NET converted it to server local time (UTC on the servers), written with `+00:00`.
    Local,
    /// No zone: written back without one.
    #[default]
    Unspecified,
}

/// A .NET `DateTime` from the Employee API: the wall-clock value plus its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ApiDateTime {
    /// The value (UTC for `Utc`/`Local`).
    pub value: NaiveDateTime,
    /// The kind it serializes with.
    pub kind: DateTimeKind,
}

impl ApiDateTime {
    /// Parses what STJ parses: ISO 8601 with `Z`, with an offset, or without zone.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.ends_with('Z') || text.ends_with('z') {
            return crate::json::datetime::parse(text).map(|v| Self {
                value: v.naive_utc(),
                kind: DateTimeKind::Utc,
            });
        }
        if let Some(naive) = crate::json::datetime::parse_naive(text) {
            return Some(Self {
                value: naive,
                kind: DateTimeKind::Unspecified,
            });
        }
        crate::json::datetime::parse(text).map(|v| Self {
            value: v.naive_utc(),
            kind: DateTimeKind::Local,
        })
    }

    /// The calendar day (C# `DateOnly.FromDateTime`).
    pub fn date(&self) -> NaiveDate {
        self.value.date()
    }
}

impl PartialOrd for ApiDateTime {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ApiDateTime {
    /// .NET compares `DateTime` ticks and ignores the kind.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl Serialize for ApiDateTime {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let base = crate::json::datetime::format_naive(&self.value);
        let suffix = match self.kind {
            DateTimeKind::Utc => "Z",
            DateTimeKind::Local => "+00:00",
            DateTimeKind::Unspecified => "",
        };
        serializer.serialize_str(&format!("{base}{suffix}"))
    }
}

/// One point-in-time snapshot of an employee (C# `EmployeeHistorySnapshot`), oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(missing_docs)]
pub struct EmployeeHistorySnapshot {
    pub timestamp: ApiDateTime,
    pub active: bool,
    pub employment: Option<String>,
    pub location: Option<String>,
    pub termination_date: Option<NaiveDate>,
    pub seniority: Option<String>,
    pub seniority_sub_level: Option<String>,
    pub profile: Option<String>,
    pub position: Option<String>,
    pub manager: Option<String>,
    pub hr_manager: Option<String>,
    pub mentor: Option<String>,
    pub english_level: Option<String>,
    pub level: Option<i32>,
    pub start_date: Option<NaiveDate>,
    pub full_time_start_date: Option<NaiveDate>,
}

/// The slice of an employee most features need (C# `EmployeeRef`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(missing_docs)]
pub struct EmployeeRef {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub english_level: Option<String>,
    pub career_start: Option<NaiveDate>,
    pub ke_info: Option<String>,
    pub manager: Option<String>,
    pub hr_manager: Option<String>,
    pub profile: Option<String>,
    pub seniority: Option<String>,
    pub seniority_sub_level: Option<String>,
    pub manager_id: Option<String>,
    pub hr_manager_id: Option<String>,
}

impl EmployeeRef {
    /// `"{FirstName} {LastName}"` trimmed — how C# builds display names and email recipients.
    pub fn display_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name).trim().to_owned()
    }
}

impl From<&ApiEmployee> for EmployeeRef {
    fn from(e: &ApiEmployee) -> Self {
        Self {
            id: e.id.clone(),
            first_name: e.first_name.clone(),
            last_name: e.last_name.clone(),
            email: e.email.clone(),
            english_level: e.english_level.clone(),
            career_start: e.career_start,
            ke_info: e.ke_info.clone(),
            manager: e.manager.clone(),
            hr_manager: e.hr_manager.clone(),
            profile: e.profile.clone(),
            seniority: e.seniority.clone(),
            seniority_sub_level: e.seniority_sub_level.clone(),
            manager_id: e.manager_id.clone(),
            hr_manager_id: e.hr_manager_id.clone(),
        }
    }
}

/// C# `EmployeeRefExtensions.WithHrManagers`: no HR managers given means no filter.
pub fn with_hr_managers<'a>(
    employees: impl IntoIterator<Item = &'a EmployeeRef>,
    hr_managers: &'a [String],
) -> impl Iterator<Item = &'a EmployeeRef> {
    employees
        .into_iter()
        .filter(move |e| hr_managers.is_empty() || e.hr_manager.as_ref().is_some_and(|m| hr_managers.contains(m)))
}

/// Read access to the Employee API (C# `IEmployeeApiClient`).
#[async_trait]
pub trait EmployeeApiClient: Send + Sync + 'static {
    /// Every employee, active and inactive. With the cache on, a failed fetch serves the last good list
    /// (up to 12 h old); only a cold failure is an error.
    async fn get_all(&self) -> Result<Arc<[ApiEmployee]>, EmployeeApiError>;

    /// Re-fetches the list into the cache even when the cached copy is still valid.
    async fn refresh_all(&self) -> Result<(), EmployeeApiError>;

    /// One employee by id from the same list; `None` when unknown *or* when the API is unavailable.
    async fn get_by_id(&self, id: &str) -> Option<ApiEmployee> {
        match self.get_all().await {
            Ok(all) => all.iter().find(|e| e.id == id).cloned(),
            Err(e) => {
                tracing::warn!(error = %e, employee_id = id, "Employee API lookup failed with no cached data");
                None
            }
        }
    }

    /// History snapshots of one employee, oldest first; empty on any error (never fails).
    async fn get_history(&self, user_id: &str) -> Vec<EmployeeHistorySnapshot>;
}
