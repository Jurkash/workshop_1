//! The template library as the type editor shows it (C# `OnboardingTypesService.GetLibrary`).

use leohr_core::AppResult;
use leohr_core::entities::{DueAnchor, DueDirection, OnboardingPhase, Seniority, TemplateAppliesTo, TemplateFieldType};
use leohr_core::onboarding::find_role;
use sqlx::PgConnection;

use super::super::dto::{TypeLibraryFieldDto, TypeLibraryTemplateDto};

/// Every template, active or not, by id; levels in insertion order, fields in their sort order.
pub(crate) async fn library(db: &mut PgConnection) -> AppResult<Vec<TypeLibraryTemplateDto>> {
    let templates = sqlx::query!(
        r#"SELECT id, title, description, phase AS "phase: OnboardingPhase", responsible_role_key, due_offset_days,
                  due_direction AS "due_direction: DueDirection", due_anchor AS "due_anchor: DueAnchor",
                  applies_to AS "applies_to: TemplateAppliesTo", is_active
             FROM onboarding_task_templates
            ORDER BY id"#
    )
    .fetch_all(&mut *db)
    .await?;
    let levels = sqlx::query!(
        r#"SELECT template_id, level AS "level: Seniority"
             FROM onboarding_task_template_suggested_levels
            ORDER BY template_id, id"#
    )
    .fetch_all(&mut *db)
    .await?;
    let fields = sqlx::query!(
        r#"SELECT f.template_id, f.field_type AS "field_type: TemplateFieldType",
                  (SELECT count(*) FROM onboarding_task_template_checklist_items i WHERE i.field_id = f.id)::int
                    AS "checklist_item_count!"
             FROM onboarding_task_template_fields f
            ORDER BY f.template_id, f.sort_order, f.id"#
    )
    .fetch_all(&mut *db)
    .await?;

    Ok(templates
        .into_iter()
        .map(|t| TypeLibraryTemplateDto {
            id: t.id,
            title: t.title,
            description: t.description,
            phase: t.phase,
            responsible_role_name: find_role(t.responsible_role_key.as_deref()).map(|r| r.exact_title.to_owned()),
            due_offset_days: t.due_offset_days,
            due_direction: t.due_direction,
            due_anchor: t.due_anchor,
            applies_to: t.applies_to,
            suggested_for: levels
                .iter()
                .filter(|l| l.template_id == t.id)
                .map(|l| l.level)
                .collect(),
            is_active: t.is_active,
            fields: fields
                .iter()
                .filter(|f| f.template_id == t.id)
                .map(|f| TypeLibraryFieldDto {
                    field_type: f.field_type,
                    checklist_item_count: f.checklist_item_count,
                })
                .collect(),
        })
        .collect())
}
