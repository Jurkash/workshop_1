//! Task generation at flow creation (C# `FlowTaskGeneration`): due dates, assignees, copied template values.

use std::collections::HashMap;

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use leohr_core::entities::{DueAnchor, DueDirection, OnboardingPhase, TemplateAppliesTo, TemplateFieldType};
use leohr_core::{AppError, AppResult};

/// A template as a flow copies it.
#[derive(Debug, Clone)]
pub(crate) struct FlowTemplate {
    pub id: i32,
    pub title: String,
    pub description: Option<String>,
    pub phase: OnboardingPhase,
    pub milestone_id: i32,
    pub responsible_role_key: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub fields: Vec<FlowTemplateField>,
}

/// A template field as a task copies it.
#[derive(Debug, Clone)]
pub(crate) struct FlowTemplateField {
    pub id: i32,
    pub sort_order: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
}

/// A task to insert.
#[derive(Debug, Clone)]
pub(crate) struct NewTask {
    pub template_id: i32,
    pub title: String,
    pub description: Option<String>,
    pub phase: OnboardingPhase,
    pub milestone_id: i32,
    pub responsible_role_key: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub due_date: NaiveDate,
    pub assignee_id: Option<String>,
    pub fields: Vec<FlowTemplateField>,
}

/// The flow values task generation reads.
pub(crate) struct FlowSeed<'a> {
    pub start_date: NaiveDate,
    pub probation_months: i32,
    pub responsible_person_id: &'a str,
}

/// One task per template, in template order.
pub(crate) fn build_tasks(
    flow: &FlowSeed<'_>,
    templates: &[FlowTemplate],
    role_keys_by_person: &HashMap<String, &'static str>,
    role_mappings: &HashMap<String, String>,
) -> AppResult<Vec<NewTask>> {
    templates
        .iter()
        .map(|template| {
            let anchor_date = match template.due_anchor {
                DueAnchor::StartDate => flow.start_date,
                DueAnchor::EndOfProbation => add_months(flow.start_date, flow.probation_months)?,
            };
            Ok(NewTask {
                template_id: template.id,
                title: template.title.clone(),
                description: template.description.clone(),
                phase: template.phase,
                milestone_id: template.milestone_id,
                responsible_role_key: template.responsible_role_key.clone(),
                due_offset_days: template.due_offset_days,
                due_direction: template.due_direction,
                due_anchor: template.due_anchor,
                due_date: compute_due_date(anchor_date, template.due_offset_days, template.due_direction)?,
                assignee_id: resolve_assignee(
                    template.responsible_role_key.as_deref(),
                    flow.responsible_person_id,
                    role_keys_by_person,
                    role_mappings,
                ),
                fields: template.fields.clone(),
            })
        })
        .collect()
}

/// The responsible person when they hold the role, else the role's (active) default, else nobody.
pub(crate) fn resolve_assignee(
    role_key: Option<&str>,
    responsible_person_id: &str,
    role_keys_by_person: &HashMap<String, &'static str>,
    role_mappings: &HashMap<String, String>,
) -> Option<String> {
    let role_key = role_key?;
    if role_keys_by_person.get(responsible_person_id).copied() == Some(role_key) {
        return Some(responsible_person_id.to_owned());
    }
    role_mappings.get(role_key).cloned()
}

/// Anchor ± offset; a Saturday moves to Friday, a Sunday to Monday.
pub(crate) fn compute_due_date(anchor: NaiveDate, offset_days: i32, direction: DueDirection) -> AppResult<NaiveDate> {
    let offset = match direction {
        DueDirection::Before => -i64::from(offset_days),
        DueDirection::After => i64::from(offset_days),
    };
    let date = add_days(anchor, offset)?;
    match date.weekday() {
        Weekday::Sat => add_days(date, -1),
        Weekday::Sun => add_days(date, 1),
        _ => Ok(date),
    }
}

/// .NET `DateOnly.AddMonths`: the day is clamped to the end of the target month.
pub(crate) fn add_months(date: NaiveDate, months: i32) -> AppResult<NaiveDate> {
    let shifted = if months >= 0 {
        date.checked_add_months(Months::new(months.unsigned_abs()))
    } else {
        date.checked_sub_months(Months::new(months.unsigned_abs()))
    };
    shifted.ok_or_else(|| AppError::internal(format!("{date} plus {months} months is out of range")))
}

/// .NET `DateOnly.AddDays`.
pub(crate) fn add_days(date: NaiveDate, days: i64) -> AppResult<NaiveDate> {
    let shifted = if days >= 0 {
        date.checked_add_days(Days::new(days.unsigned_abs()))
    } else {
        date.checked_sub_days(Days::new(days.unsigned_abs()))
    };
    shifted.ok_or_else(|| AppError::internal(format!("{date} plus {days} days is out of range")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_due_date_on_a_weekend_moves_to_the_nearest_weekday() {
        // 2027-03-01 is a Monday.
        let monday = day("2027-03-01");
        assert_eq!(
            compute_due_date(monday, 2, DueDirection::Before).unwrap(),
            day("2027-02-26")
        );
        assert_eq!(
            compute_due_date(monday, 1, DueDirection::Before).unwrap(),
            day("2027-03-01")
        );
        assert_eq!(
            compute_due_date(monday, 4, DueDirection::After).unwrap(),
            day("2027-03-05")
        );
        assert_eq!(
            compute_due_date(monday, 5, DueDirection::After).unwrap(),
            day("2027-03-05")
        );
        assert_eq!(
            compute_due_date(monday, 6, DueDirection::After).unwrap(),
            day("2027-03-08")
        );
    }

    #[test]
    fn add_months_clamps_to_the_end_of_the_month_like_dotnet() {
        assert_eq!(add_months(day("2027-01-31"), 1).unwrap(), day("2027-02-28"));
        assert_eq!(add_months(day("2028-02-29"), -12).unwrap(), day("2027-02-28"));
        assert_eq!(add_months(day("2027-11-30"), 3).unwrap(), day("2028-02-29"));
    }

    #[test]
    fn the_responsible_person_wins_over_the_role_default() {
        let holder = HashMap::from([("hr".to_owned(), "hr_assistant")]);
        let defaults = HashMap::from([("hr_assistant".to_owned(), "other".to_owned())]);
        assert_eq!(
            resolve_assignee(Some("hr_assistant"), "hr", &holder, &defaults).as_deref(),
            Some("hr")
        );
        assert_eq!(
            resolve_assignee(Some("hr_assistant"), "x", &holder, &defaults).as_deref(),
            Some("other")
        );
        assert_eq!(resolve_assignee(Some("office_manager"), "hr", &holder, &defaults), None);
        assert_eq!(resolve_assignee(None, "hr", &holder, &defaults), None);
    }
}
