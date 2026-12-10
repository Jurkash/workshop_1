//! Applying a submitted value to a task field and checking it is filled (C# `TaskFieldValues`).

use std::collections::HashMap;

use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{OnboardingTaskActivityKind, TemplateFieldType};
use leohr_core::onboarding::matches_position;
use leohr_core::{AppError, AppResult};

use super::flow_data::TemplateField;
use super::task_load::TaskFieldRow;
use crate::onboarding_flows::task_dto::TaskFieldValueInput;

/// One logged change of a field (C# `TaskFieldChange`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskFieldChange {
    pub kind: OnboardingTaskActivityKind,
    pub checklist_item_text: Option<String>,
}

impl TaskFieldChange {
    fn new(kind: OnboardingTaskActivityKind, checklist_item_text: Option<String>) -> Self {
        Self {
            kind,
            checklist_item_text,
        }
    }
}

fn is_blank(value: Option<&str>) -> bool {
    value.is_none_or(|s| s.trim().is_empty())
}

/// Applies `input` to `field` in memory; returns the changes to log.
pub(crate) async fn apply(
    field: &mut TaskFieldRow,
    input: &TaskFieldValueInput,
    template_fields: &HashMap<i32, TemplateField>,
    lookup: &EmployeeLookup,
) -> AppResult<Vec<TaskFieldChange>> {
    let template_field = template_fields.get(&field.template_field_id.unwrap_or(0));
    let mut changes = Vec::new();
    match field.field_type {
        TemplateFieldType::Note => {
            let note = if is_blank(input.note_value.as_deref()) {
                None
            } else {
                input.note_value.clone()
            };
            if note != field.note_value {
                field.note_value = note;
                changes.push(TaskFieldChange::new(OnboardingTaskActivityKind::FieldChanged, None));
            }
        }
        TemplateFieldType::EmployeePicker => {
            let Some(person_id) = input.person_id.as_deref().filter(|p| !p.trim().is_empty()) else {
                if field.person_id.take().is_some() {
                    changes.push(TaskFieldChange::new(OnboardingTaskActivityKind::FieldChanged, None));
                }
                return Ok(changes);
            };
            if field.person_id.as_deref() == Some(person_id) {
                return Ok(changes);
            }
            let person = lookup
                .api_employee(person_id)
                .await
                .filter(|p| p.active)
                .ok_or_else(|| AppError::business_rule_for("Person was not found.", "PersonId"))?;
            if let Some(restriction) = template_field.and_then(|t| t.person_restriction_key.as_deref())
                && !matches_position(&person, restriction)
            {
                return Err(AppError::business_rule_for(
                    format!("This person cannot be picked: {restriction} only."),
                    "PersonId",
                ));
            }
            field.person_id = Some(person_id.to_owned());
            changes.push(TaskFieldChange::new(OnboardingTaskActivityKind::FieldChanged, None));
        }
        TemplateFieldType::Checklist => {
            let item_texts: HashMap<i32, &str> = template_field
                .map(|t| {
                    t.checklist_items
                        .iter()
                        .map(|(id, text)| (*id, text.as_str()))
                        .collect()
                })
                .unwrap_or_default();
            // Distinct, in the order sent (C# HashSet enumeration).
            let mut wanted: Vec<i32> = Vec::new();
            for id in input.checked_item_ids.iter().flatten() {
                if !wanted.contains(id) {
                    wanted.push(*id);
                }
            }
            if wanted.iter().any(|id| !item_texts.contains_key(id)) {
                return Err(AppError::business_rule_for(
                    "Checked items must belong to this field.",
                    "CheckedItemIds",
                ));
            }
            let (kept, unticked): (Vec<i32>, Vec<i32>) =
                field.checked_item_ids.iter().partition(|id| wanted.contains(id));
            for id in &unticked {
                changes.push(TaskFieldChange::new(
                    OnboardingTaskActivityKind::ChecklistItemUnchecked,
                    item_texts.get(id).map(|t| (*t).to_owned()),
                ));
            }
            field.checked_item_ids = kept;
            for id in wanted {
                if !field.checked_item_ids.contains(&id) {
                    field.checked_item_ids.push(id);
                    changes.push(TaskFieldChange::new(
                        OnboardingTaskActivityKind::ChecklistItemChecked,
                        item_texts.get(&id).map(|t| (*t).to_owned()),
                    ));
                }
            }
        }
    }
    Ok(changes)
}

/// A note has text, a person is picked, every checklist item is ticked.
pub(crate) fn is_filled(field: &TaskFieldRow, template_field: Option<&TemplateField>) -> bool {
    match field.field_type {
        TemplateFieldType::Note => !is_blank(field.note_value.as_deref()),
        TemplateFieldType::EmployeePicker => field.person_id.as_deref().is_some_and(|p| !p.is_empty()),
        TemplateFieldType::Checklist => template_field.is_none_or(|t| {
            t.checklist_items
                .iter()
                .all(|(id, _)| field.checked_item_ids.contains(id))
        }),
    }
}
