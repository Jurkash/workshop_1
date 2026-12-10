//! Templates with their levels, fields and checklist items (C# `QueryWithChildren` + `MapToDto`).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use leohr_core::AppResult;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{DueAnchor, DueDirection, OnboardingPhase, Seniority, TemplateAppliesTo, TemplateFieldType};
use leohr_core::onboarding::find_role;
use sqlx::PgConnection;

use super::super::dto::{OnboardingTemplateDto, TemplateChecklistItemDto, TemplateFieldDto};

/// A row of `onboarding_task_templates` without the audit columns the DTO doesn't show.
pub(crate) struct TemplateRow {
    pub id: i32,
    pub title: String,
    pub phase: OnboardingPhase,
    pub milestone_id: i32,
    pub responsible_role_key: Option<String>,
    pub description: Option<String>,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub applies_to: TemplateAppliesTo,
    pub is_active: bool,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
}

pub(crate) struct LevelRow {
    pub template_id: i32,
    pub level: Seniority,
}

pub(crate) struct FieldRow {
    pub id: i32,
    pub template_id: i32,
    pub field_type: TemplateFieldType,
    pub label: String,
    pub hint: Option<String>,
    pub person_restriction_key: Option<String>,
}

pub(crate) struct ItemRow {
    pub id: i32,
    pub field_id: i32,
    pub text: String,
}

/// Templates (by id) and their children (fields and items in their sort order).
pub(crate) struct Loaded {
    pub templates: Vec<TemplateRow>,
    pub levels: Vec<LevelRow>,
    pub fields: Vec<FieldRow>,
    pub items: Vec<ItemRow>,
}

impl Loaded {
    /// The ids of the template's fields, each with its checklist item ids.
    pub fn field_ids(&self, template_id: i32) -> Vec<(i32, Vec<i32>)> {
        self.fields
            .iter()
            .filter(|f| f.template_id == template_id)
            .map(|f| {
                (
                    f.id,
                    self.items.iter().filter(|i| i.field_id == f.id).map(|i| i.id).collect(),
                )
            })
            .collect()
    }
}

/// Every template (`id = None`) or one template, with children.
pub(crate) async fn load(db: &mut PgConnection, id: Option<i32>) -> AppResult<Loaded> {
    let templates = sqlx::query_as!(
        TemplateRow,
        r#"SELECT id, title, phase AS "phase: OnboardingPhase", milestone_id, responsible_role_key, description,
                  due_offset_days, due_direction AS "due_direction: DueDirection", due_anchor AS "due_anchor: DueAnchor",
                  applies_to AS "applies_to: TemplateAppliesTo", is_active, updated_at, updated_by
             FROM onboarding_task_templates
            WHERE $1::int IS NULL OR id = $1
            ORDER BY id"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let levels = sqlx::query_as!(
        LevelRow,
        r#"SELECT template_id, level AS "level: Seniority" FROM onboarding_task_template_suggested_levels
            WHERE $1::int IS NULL OR template_id = $1"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let fields = sqlx::query_as!(
        FieldRow,
        r#"SELECT id, template_id, field_type AS "field_type: TemplateFieldType", label, hint, person_restriction_key
             FROM onboarding_task_template_fields
            WHERE $1::int IS NULL OR template_id = $1
            ORDER BY sort_order, id"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let items = sqlx::query_as!(
        ItemRow,
        r#"SELECT i.id, i.field_id, i.text
             FROM onboarding_task_template_checklist_items i
             JOIN onboarding_task_template_fields f ON f.id = i.field_id
            WHERE $1::int IS NULL OR f.template_id = $1
            ORDER BY i.sort_order, i.id"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(Loaded {
        templates,
        levels,
        fields,
        items,
    })
}

/// Names of the templates' last editors; without them when the Employee API fails (C# `GetEditorNames`).
pub(crate) async fn editor_names(lookup: &EmployeeLookup, loaded: &Loaded) -> HashMap<String, String> {
    let mut ids: Vec<String> = loaded.templates.iter().filter_map(|t| t.updated_by.clone()).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return HashMap::new();
    }
    match lookup.get_by_ids(&ids).await {
        Ok(editors) => editors.iter().map(|e| (e.id.clone(), e.display_name())).collect(),
        Err(error) => {
            tracing::warn!(%error, "Could not resolve template editor names; showing templates without them");
            HashMap::new()
        }
    }
}

/// C# `MapToDto` for every loaded template.
pub(crate) fn to_dtos(loaded: Loaded, editor_names: &HashMap<String, String>) -> Vec<OnboardingTemplateDto> {
    let Loaded {
        templates,
        levels,
        fields,
        items,
    } = loaded;
    templates
        .into_iter()
        .map(|t| {
            let mut suggested_for: Vec<Seniority> = levels
                .iter()
                .filter(|l| l.template_id == t.id)
                .map(|l| l.level)
                .collect();
            suggested_for.sort();
            OnboardingTemplateDto {
                id: t.id,
                responsible_role_name: find_role(t.responsible_role_key.as_deref()).map(|r| r.exact_title.to_owned()),
                title: t.title,
                phase: t.phase,
                milestone_id: t.milestone_id,
                responsible_role_key: t.responsible_role_key,
                description: t.description,
                due_offset_days: t.due_offset_days,
                due_direction: t.due_direction,
                due_anchor: t.due_anchor,
                applies_to: t.applies_to,
                suggested_for,
                is_active: t.is_active,
                fields: fields
                    .iter()
                    .filter(|f| f.template_id == t.id)
                    .map(|f| TemplateFieldDto {
                        id: f.id,
                        field_type: f.field_type,
                        label: f.label.clone(),
                        hint: f.hint.clone(),
                        person_restriction_key: f.person_restriction_key.clone(),
                        checklist_items: items
                            .iter()
                            .filter(|i| i.field_id == f.id)
                            .map(|i| TemplateChecklistItemDto {
                                id: i.id,
                                text: i.text.clone(),
                            })
                            .collect(),
                    })
                    .collect(),
                updated_at: t.updated_at,
                updated_by_name: t.updated_by.as_ref().and_then(|id| editor_names.get(id).cloned()),
            }
        })
        .collect()
}
