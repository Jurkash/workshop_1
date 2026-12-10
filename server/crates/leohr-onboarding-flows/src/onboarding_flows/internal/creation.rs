//! Creating a flow: the type's templates (C# `OnboardingFlowData.LoadTemplatesForType`) and the inserts of the
//! flow, its tasks and their fields (one `SaveChangesAsync` in C#, one transaction here).

use std::collections::HashMap;

use chrono::NaiveDate;
use leohr_core::audit::AuditStamp;
use leohr_core::entities::{
    DueAnchor, DueDirection, EmploymentType, OnboardingPhase, Seniority, TemplateAppliesTo, TemplateFieldType,
};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::generation::{FlowTemplate, FlowTemplateField, NewTask};

/// The flow row to insert.
pub(crate) struct NewFlow<'a> {
    pub full_name: &'a str,
    pub position: Option<&'a str>,
    pub employment_type: EmploymentType,
    pub start_date: NaiveDate,
    pub level: Option<Seniority>,
    pub probation_months: i32,
    pub responsible_person_id: &'a str,
    pub responsible_position: Option<&'a str>,
    pub onboarding_type_id: i32,
}

/// The enabled, active templates of the type that apply: every `AllHires` one plus the optional ones picked.
pub(crate) async fn load_templates_for_type(
    db: &mut PgConnection,
    type_id: i32,
    optional_template_ids: Option<&[i32]>,
) -> AppResult<Vec<FlowTemplate>> {
    let archived = sqlx::query_scalar!("SELECT is_archived FROM onboarding_types WHERE id = $1", type_id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| AppError::business_rule_for("Onboarding type was not found.", "OnboardingTypeId"))?;
    if archived {
        return Err(AppError::business_rule_for(
            "An archived onboarding type can't be used for a new flow.",
            "OnboardingTypeId",
        ));
    }

    let rows = sqlx::query!(
        r#"SELECT t.id, t.title, t.description, t.phase AS "phase: OnboardingPhase", t.milestone_id,
                  t.responsible_role_key, t.due_offset_days, t.due_direction AS "due_direction: DueDirection",
                  t.due_anchor AS "due_anchor: DueAnchor", t.applies_to AS "applies_to: TemplateAppliesTo"
           FROM onboarding_task_templates t
           WHERE t.is_active
             AND t.id IN (SELECT template_id FROM onboarding_type_templates WHERE type_id = $1 AND is_enabled)
           ORDER BY t.id"#,
        type_id
    )
    .fetch_all(&mut *db)
    .await?;
    let template_ids: Vec<i32> = rows.iter().map(|r| r.id).collect();
    let field_rows = sqlx::query!(
        r#"SELECT id, template_id, sort_order, field_type AS "field_type: TemplateFieldType", label
           FROM onboarding_task_template_fields
           WHERE template_id = ANY($1)
           ORDER BY template_id, id"#,
        &template_ids[..]
    )
    .fetch_all(&mut *db)
    .await?;
    let mut fields: HashMap<i32, Vec<FlowTemplateField>> = HashMap::new();
    for f in field_rows {
        fields.entry(f.template_id).or_default().push(FlowTemplateField {
            id: f.id,
            sort_order: f.sort_order,
            field_type: f.field_type,
            label: f.label,
        });
    }
    let available: Vec<FlowTemplate> = rows
        .into_iter()
        .map(|r| FlowTemplate {
            fields: fields.remove(&r.id).unwrap_or_default(),
            id: r.id,
            title: r.title,
            description: r.description,
            phase: r.phase,
            milestone_id: r.milestone_id,
            responsible_role_key: r.responsible_role_key,
            due_offset_days: r.due_offset_days,
            due_direction: r.due_direction,
            due_anchor: r.due_anchor,
            applies_to: r.applies_to,
        })
        .collect();

    let optional_ids = optional_template_ids.unwrap_or_default();
    let is_available_optional = |id: &i32| {
        available
            .iter()
            .any(|t| t.id == *id && t.applies_to == TemplateAppliesTo::Optional)
    };
    if !optional_ids.iter().all(is_available_optional) {
        return Err(AppError::business_rule_for(
            "Optional tasks must be optional templates of the selected type.",
            "OptionalTemplateIds",
        ));
    }
    Ok(available
        .into_iter()
        .filter(|t| t.applies_to == TemplateAppliesTo::AllHires || optional_ids.contains(&t.id))
        .collect())
}

/// Inserts the flow (audited), its tasks and their fields; returns the flow id.
pub(crate) async fn insert_flow(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    flow: &NewFlow<'_>,
    tasks: &[NewTask],
) -> AppResult<i32> {
    let flow_id = sqlx::query_scalar!(
        "INSERT INTO onboarding_flows
             (full_name, position, employment_type, start_date, level, probation_months, responsible_person_id,
              responsible_position, onboarding_type_id, created_at, created_by_id, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $10, $11)
         RETURNING id",
        flow.full_name,
        flow.position,
        flow.employment_type.as_str(),
        flow.start_date,
        flow.level.map(Seniority::as_str),
        flow.probation_months,
        flow.responsible_person_id,
        flow.responsible_position,
        flow.onboarding_type_id,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .fetch_one(&mut *db)
    .await?;
    for task in tasks {
        let task_id = sqlx::query_scalar!(
            "INSERT INTO onboarding_flow_tasks
                 (flow_id, template_id, title, description, phase, milestone_id, responsible_role_key,
                  due_offset_days, due_direction, due_anchor, due_date, assignee_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             RETURNING id",
            flow_id,
            task.template_id,
            task.title,
            task.description,
            task.phase.as_str(),
            task.milestone_id,
            task.responsible_role_key,
            task.due_offset_days,
            task.due_direction.as_str(),
            task.due_anchor.as_str(),
            task.due_date,
            task.assignee_id,
        )
        .fetch_one(&mut *db)
        .await?;
        for field in &task.fields {
            sqlx::query!(
                "INSERT INTO onboarding_flow_task_fields (task_id, template_field_id, sort_order, field_type, label)
                 VALUES ($1, $2, $3, $4, $5)",
                task_id,
                field.id,
                field.sort_order,
                field.field_type.as_str(),
                field.label,
            )
            .execute(&mut *db)
            .await?;
        }
    }
    Ok(flow_id)
}
