//! Saving a template's request onto the database (C# `ApplyRequest` / `ApplyFields` / `ApplyChecklistItems`).
//!
//! The ids in the request are checked first ([`check_ids`]), so a bad id fails before anything is written — as
//! in C#, where the tracked changes were simply never saved.

use std::collections::HashSet;

use leohr_core::entities::{Seniority, TemplateAppliesTo, TemplateFieldType};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::super::dto::{SaveChecklistItemInput, SaveFieldInput, SaveTemplateRequest};
use crate::text::clean;

/// The checklist items a field input keeps: only a checklist field has any.
fn items_of(input: &SaveFieldInput) -> &[SaveChecklistItemInput] {
    if input.field_type == TemplateFieldType::Checklist {
        input.checklist_items.as_deref().unwrap_or_default()
    } else {
        &[]
    }
}

/// Every field id must be one of the template's fields, every item id one of that field's items, each once.
/// `existing` holds the template's field ids with their item ids (empty for a new template).
pub(crate) fn check_ids(existing: &[(i32, Vec<i32>)], inputs: &[SaveFieldInput]) -> AppResult<()> {
    let mut kept_fields = HashSet::new();
    for input in inputs {
        let existing_items: &[i32] = match input.id {
            Some(id) => match existing.iter().find(|(field_id, _)| *field_id == id) {
                Some((_, items)) if kept_fields.insert(id) => items,
                _ => {
                    return Err(AppError::business_rule_for(
                        format!("Field {id} does not belong to this template."),
                        "Id",
                    ));
                }
            },
            None => &[],
        };
        let mut kept_items = HashSet::new();
        for item_id in items_of(input).iter().filter_map(|i| i.id) {
            if !existing_items.contains(&item_id) || !kept_items.insert(item_id) {
                return Err(AppError::business_rule_for(
                    format!("Checklist item {item_id} does not belong to this field."),
                    "Id",
                ));
            }
        }
    }
    Ok(())
}

/// Replaces the suggested levels and saves the fields and items of an already checked request.
pub(crate) async fn write_children(
    db: &mut PgConnection,
    template_id: i32,
    request: &SaveTemplateRequest,
) -> AppResult<()> {
    let mut levels: Vec<Seniority> = Vec::new();
    if request.applies_to == TemplateAppliesTo::Optional {
        for level in request.suggested_for.as_deref().unwrap_or_default() {
            if !levels.contains(level) {
                levels.push(*level);
            }
        }
    }
    let levels: Vec<String> = levels.iter().map(|l| l.as_str().to_owned()).collect();
    sqlx::query!(
        "DELETE FROM onboarding_task_template_suggested_levels WHERE template_id = $1",
        template_id
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "INSERT INTO onboarding_task_template_suggested_levels (template_id, level)
         SELECT $1, level FROM UNNEST($2::text[]) AS l(level)",
        template_id,
        &levels[..],
    )
    .execute(&mut *db)
    .await?;

    let inputs = request.fields.as_deref().unwrap_or_default();
    let kept: Vec<i32> = inputs.iter().filter_map(|f| f.id).collect();
    sqlx::query!(
        "DELETE FROM onboarding_task_template_fields WHERE template_id = $1 AND NOT (id = ANY($2))",
        template_id,
        &kept[..]
    )
    .execute(&mut *db)
    .await?;
    for (sort_order, input) in (0_i32..).zip(inputs) {
        write_field(db, template_id, sort_order, input).await?;
    }
    Ok(())
}

async fn write_field(
    db: &mut PgConnection,
    template_id: i32,
    sort_order: i32,
    input: &SaveFieldInput,
) -> AppResult<()> {
    let label = input.label.as_deref().unwrap_or_default().trim();
    let hint = clean(input.hint.as_deref());
    let restriction = if input.field_type == TemplateFieldType::EmployeePicker {
        clean(input.person_restriction_key.as_deref())
    } else {
        None
    };
    let field_id = match input.id {
        Some(id) => {
            sqlx::query!(
                "UPDATE onboarding_task_template_fields
                    SET sort_order = $2, field_type = $3, label = $4, hint = $5, person_restriction_key = $6
                  WHERE id = $1",
                id,
                sort_order,
                input.field_type.as_str(),
                label,
                hint,
                restriction,
            )
            .execute(&mut *db)
            .await?;
            id
        }
        None => {
            sqlx::query_scalar!(
                "INSERT INTO onboarding_task_template_fields
                        (template_id, sort_order, field_type, label, hint, person_restriction_key)
                 VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
                template_id,
                sort_order,
                input.field_type.as_str(),
                label,
                hint,
                restriction,
            )
            .fetch_one(&mut *db)
            .await?
        }
    };

    let items = items_of(input);
    let kept: Vec<i32> = items.iter().filter_map(|i| i.id).collect();
    sqlx::query!(
        "DELETE FROM onboarding_task_template_checklist_items WHERE field_id = $1 AND NOT (id = ANY($2))",
        field_id,
        &kept[..]
    )
    .execute(&mut *db)
    .await?;
    for (sort_order, item) in (0_i32..).zip(items) {
        let text = item.text.as_deref().unwrap_or_default().trim();
        match item.id {
            Some(id) => {
                sqlx::query!(
                    "UPDATE onboarding_task_template_checklist_items SET sort_order = $2, text = $3 WHERE id = $1",
                    id,
                    sort_order,
                    text
                )
                .execute(&mut *db)
                .await?;
            }
            None => {
                sqlx::query!(
                    "INSERT INTO onboarding_task_template_checklist_items (field_id, sort_order, text)
                     VALUES ($1, $2, $3)",
                    field_id,
                    sort_order,
                    text
                )
                .execute(&mut *db)
                .await?;
            }
        }
    }
    Ok(())
}
