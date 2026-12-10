//! Database rows and the string enums stored in them (C# `Models/Entities/LeoHr`).
//!
//! One struct per table, named like the C# entity, one field per column (same name, same nullability). Slices
//! usually select only the columns they need into their own row structs; these are the reference mapping and a
//! convenient target for `query_as!` when a whole row is needed:
//!
//! ```ignore
//! let promotion = sqlx::query_as!(
//!     PromotionEntity,
//!     r#"SELECT id, employee_id, from_role, to_role, status AS "status: PromotionStatus", …
//!        FROM promotions WHERE id = $1 AND NOT is_deleted"#,
//!     id
//! ).fetch_optional(&mut *tx).await?;
//! ```
//!
//! Every enum column is `varchar` holding the member name (`HasConversion<string>()`): adding a member needs no
//! migration. `promotions.approved_criteria_labels` / `criteria_overrides` are **text** columns holding C#
//! `JsonSerializer` output ([`JsonText`](crate::json::JsonText)); `email_templates.checklist` is `jsonb` with
//! PascalCase keys.

mod admin;
mod onboarding;
mod promotions;

use serde::{Deserialize, Serialize};

pub use crate::email::RecipientRole;
pub use admin::*;
pub use onboarding::*;
pub use promotions::*;

crate::string_enum! {
    /// Activity catalogue category.
    pub enum ActivityCategory {
        SelfCourses, Certifications, Mentorship, Presentations, Workshop, SdoActivities, RnD, KeConducting, Interview,
    }
}

crate::string_enum! {
    /// Validity window of an activity's points.
    pub enum ActivityPeriod { SixMonths, TwelveMonths, OverallActive, OverallInLevel }
}

crate::string_enum! {
    /// English level required by promotion criteria.
    pub enum EnglishLevel { IntermediateLow, Intermediate, IntermediateStrong, UpperIntermediate, Advanced }
}

crate::string_enum! {
    /// Knowledge-evaluation level a criteria requires.
    pub enum KeRequirement { None, Junior, Middle, Senior, Lead }
}

crate::string_enum! {
    /// How a knowledge evaluation's date was requested.
    pub enum KnowledgeEvaluationOption { OnDate, AnyTimeAfter }
}

crate::string_enum! {
    /// Knowledge evaluation lifecycle.
    pub enum KnowledgeEvaluationStatus { Planned, Successful, Unsuccessful }
}

crate::string_enum! {
    /// Employee activity lifecycle: `Planned → SelfReported → Approved`.
    pub enum EmployeeActivityStatus { Planned, SelfReported, Approved }
}

crate::string_enum! {
    /// Promotion lifecycle: `InProgress ⇄ Ready → Sent`.
    pub enum PromotionStatus { InProgress, Ready, Sent }
}

crate::string_enum! {
    /// Seniority level (also the level of onboarding flows and suggested template levels).
    pub enum Seniority { Trainee, Junior, Intermediate, Senior, Lead }
}

crate::string_enum! {
    /// Sub-level within a seniority.
    pub enum SubLevel { Associate, None, Strong }
}

crate::string_enum! {
    /// Technology track. Adding one is a one-line change here and in the client; no migration.
    pub enum Technology { Dotnet, WebUi, Ruby, Flutter, Php, Ios, Android }
}

crate::string_enum! {
    /// Employment type of an onboarding flow.
    pub enum EmploymentType { FullTime, PartTime }
}

crate::string_enum! {
    /// What an onboarding task activity-log entry records.
    pub enum OnboardingTaskActivityKind {
        AssigneeChanged, Started, StartUndone, FieldChanged, ChecklistItemChecked, ChecklistItemUnchecked, Completed,
        Reopened,
    }
}

crate::string_enum! {
    /// Onboarding phase, in chronological order.
    pub enum OnboardingPhase { BeforeFirstDay, FirstDay, FirstWeek, SecondWeek, FirstMonth, ThirdMonth }
}

crate::string_enum! {
    /// Due date before or after the anchor.
    pub enum DueDirection { Before, After }
}

crate::string_enum! {
    /// What a due offset is relative to.
    pub enum DueAnchor { StartDate, EndOfProbation }
}

crate::string_enum! {
    /// Whether a template is always included or picked per flow.
    pub enum TemplateAppliesTo { AllHires, Optional }
}

crate::string_enum! {
    /// Field type of a task template / flow task field.
    pub enum TemplateFieldType { Note, Checklist, EmployeePicker }
}

crate::string_enum! {
    clr = "LeoHR.Server.Shared.EditMode";
    /// "Preserve history" (`Soft`: new version) or in-place (`Hard`) edit.
    pub enum EditMode { Soft, Hard }
}

/// An item of `promotions.criteria_overrides` (C# `CriterionOverride`; PascalCase keys in the stored JSON).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CriterionOverride {
    /// The criteria label overridden.
    pub label: String,
    /// The text shown instead.
    pub text: String,
}

/// An item of `email_templates.checklist` (jsonb, PascalCase keys as Npgsql wrote them).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EmailTemplateChecklistItem {
    /// Stable item id.
    #[serde(alias = "id")]
    pub id: String,
    /// Display label.
    #[serde(alias = "label")]
    pub label: String,
}
