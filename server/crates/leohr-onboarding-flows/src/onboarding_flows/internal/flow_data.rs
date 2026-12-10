//! Reads shared by the flow use cases (C# `OnboardingFlowData`): flows with their tasks, names, types, role
//! mappings, template fields and the warning context. Setup-owned tables are read straight from the database.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::AppResult;
use leohr_core::employees::{ApiEmployee, EmployeeLookup};
use leohr_core::entities::{DueAnchor, DueDirection, EmploymentType, OnboardingPhase, Seniority};
use leohr_core::onboarding::{MAPPABLE_ROLES, matches_position};
use sqlx::PgConnection;

use super::warnings::FlowWarningContext;

/// A row of `onboarding_flows` as the mapper needs it.
#[derive(Debug, Clone)]
pub(crate) struct FlowRow {
    pub id: i32,
    pub full_name: String,
    pub position: Option<String>,
    pub employment_type: EmploymentType,
    pub start_date: NaiveDate,
    pub level: Option<Seniority>,
    pub responsible_person_id: String,
    pub created_by_id: Option<String>,
    pub probation_months: i32,
    pub onboarding_type_id: Option<i32>,
    pub responsible_position: Option<String>,
}

/// A task of a flow with its milestone name (C# `Include(Tasks).ThenInclude(Milestone)`).
#[derive(Debug, Clone)]
pub(crate) struct FlowTaskRow {
    pub id: i32,
    pub flow_id: i32,
    pub title: String,
    pub description: Option<String>,
    pub phase: OnboardingPhase,
    pub milestone_name: String,
    pub responsible_role_key: Option<String>,
    pub assignee_id: Option<String>,
    pub due_date: NaiveDate,
    pub due_offset_days: i32,
    pub due_direction: DueDirection,
    pub due_anchor: DueAnchor,
    pub done_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
}

/// A flow with its tasks (C# `QueryWithTasks()`).
#[derive(Debug, Clone)]
pub(crate) struct LoadedFlow {
    pub flow: FlowRow,
    pub tasks: Vec<FlowTaskRow>,
}

/// An onboarding type's name and archive flag (C# `OnboardingTypeInfo`).
#[derive(Debug, Clone)]
pub(crate) struct TypeInfo {
    pub name: String,
    pub is_archived: bool,
}

/// A template field with its checklist, sorted by `sort_order`.
#[derive(Debug, Clone)]
pub(crate) struct TemplateField {
    pub hint: Option<String>,
    pub person_restriction_key: Option<String>,
    pub checklist_items: Vec<(i32, String)>,
}

/// Every flow (newest start first; the parent key breaks ties, as EF orders a collection include), or one.
pub(crate) async fn load_flows(db: &mut PgConnection, id: Option<i32>) -> AppResult<Vec<LoadedFlow>> {
    let flows = sqlx::query_as!(
        FlowRow,
        r#"SELECT id, full_name, position, employment_type AS "employment_type: EmploymentType", start_date,
                  level AS "level: Seniority", responsible_person_id, created_by_id, probation_months,
                  onboarding_type_id, responsible_position
           FROM onboarding_flows
           WHERE $1::int IS NULL OR id = $1
           ORDER BY start_date DESC, id"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let ids: Vec<i32> = flows.iter().map(|f| f.id).collect();
    let tasks = sqlx::query_as!(
        FlowTaskRow,
        r#"SELECT t.id, t.flow_id, t.title, t.description, t.phase AS "phase: OnboardingPhase",
                  m.name AS milestone_name, t.responsible_role_key, t.assignee_id, t.due_date, t.due_offset_days,
                  t.due_direction AS "due_direction: DueDirection", t.due_anchor AS "due_anchor: DueAnchor",
                  t.done_at, t.started_at
           FROM onboarding_flow_tasks t
           JOIN onboarding_milestones m ON m.id = t.milestone_id
           WHERE t.flow_id = ANY($1)
           ORDER BY t.flow_id, t.id"#,
        &ids[..]
    )
    .fetch_all(&mut *db)
    .await?;
    let mut by_flow: HashMap<i32, Vec<FlowTaskRow>> = HashMap::new();
    for task in tasks {
        by_flow.entry(task.flow_id).or_default().push(task);
    }
    Ok(flows
        .into_iter()
        .map(|flow| LoadedFlow {
            tasks: by_flow.remove(&flow.id).unwrap_or_default(),
            flow,
        })
        .collect())
}

/// Names and archive flags of the flows' types.
pub(crate) async fn resolve_types(db: &mut PgConnection, flows: &[LoadedFlow]) -> AppResult<HashMap<i32, TypeInfo>> {
    let ids: Vec<i32> = flows.iter().filter_map(|f| f.flow.onboarding_type_id).collect();
    let rows = sqlx::query!(
        "SELECT id, name, is_archived FROM onboarding_types WHERE id = ANY($1)",
        &ids[..]
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let info = TypeInfo {
                name: r.name,
                is_archived: r.is_archived,
            };
            (r.id, info)
        })
        .collect())
}

/// Ids of the flows' tasks that have at least one field.
pub(crate) async fn task_ids_with_fields(db: &mut PgConnection, flows: &[LoadedFlow]) -> AppResult<HashSet<i32>> {
    let flow_ids: Vec<i32> = flows.iter().map(|f| f.flow.id).collect();
    let ids = sqlx::query_scalar!(
        "SELECT DISTINCT f.task_id
         FROM onboarding_flow_task_fields f
         JOIN onboarding_flow_tasks t ON t.id = f.task_id
         WHERE t.flow_id = ANY($1)",
        &flow_ids[..]
    )
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Names of the flows' responsible people, task assignees and creators.
pub(crate) async fn resolve_names(lookup: &EmployeeLookup, flows: &[LoadedFlow]) -> HashMap<String, String> {
    let ids: Vec<String> = flows
        .iter()
        .map(|f| f.flow.responsible_person_id.clone())
        .chain(
            flows
                .iter()
                .flat_map(|f| f.tasks.iter().filter_map(|t| t.assignee_id.clone())),
        )
        .chain(flows.iter().filter_map(|f| f.flow.created_by_id.clone()))
        .collect();
    resolve_employee_names(lookup, ids).await
}

/// Names of active employees by id; empty (logged) when the Employee API fails.
pub(crate) async fn resolve_employee_names(lookup: &EmployeeLookup, ids: Vec<String>) -> HashMap<String, String> {
    let mut distinct: Vec<String> = Vec::new();
    for id in ids {
        if !distinct.contains(&id) {
            distinct.push(id);
        }
    }
    if distinct.is_empty() {
        return HashMap::new();
    }
    match lookup.get_by_ids(&distinct).await {
        Ok(employees) => employees.iter().map(|e| (e.id.clone(), e.display_name())).collect(),
        Err(error) => {
            tracing::warn!(%error, "Could not resolve onboarding employee names; showing records without them");
            HashMap::new()
        }
    }
}

/// Saved role defaults, `role_key → default_employee_id`.
pub(crate) async fn load_role_mappings(db: &mut PgConnection) -> AppResult<HashMap<String, Option<String>>> {
    let rows = sqlx::query!("SELECT role_key, default_employee_id FROM responsible_role_mappings")
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|r| (r.role_key, r.default_employee_id)).collect())
}

// A default who has left or is no longer in the directory counts as no default, so the task stays unassigned.
pub(crate) async fn load_assignable_role_mappings(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
) -> AppResult<HashMap<String, String>> {
    let mappings = load_role_mappings(db).await?;
    let all = lookup.all().await?;
    let active: HashSet<&str> = all.iter().filter(|e| e.active).map(|e| e.id.as_str()).collect();
    Ok(mappings
        .into_iter()
        .filter_map(|(role, id)| id.filter(|id| active.contains(id.as_str())).map(|id| (role, id)))
        .collect())
}

/// The role each employee (leavers included) holds by exact job title.
pub(crate) async fn load_role_keys_by_person(lookup: &EmployeeLookup) -> AppResult<HashMap<String, &'static str>> {
    let all = lookup.all().await?;
    Ok(all
        .iter()
        .filter_map(|e| {
            MAPPABLE_ROLES
                .iter()
                .find(|r| matches_position(e, r.exact_title))
                .map(|r| (e.id.clone(), r.key))
        })
        .collect())
}

/// Template fields with their checklists, by id.
pub(crate) async fn load_template_fields(
    db: &mut PgConnection,
    template_field_ids: &[i32],
) -> AppResult<HashMap<i32, TemplateField>> {
    let fields = sqlx::query!(
        "SELECT id, hint, person_restriction_key FROM onboarding_task_template_fields WHERE id = ANY($1)",
        template_field_ids
    )
    .fetch_all(&mut *db)
    .await?;
    let items = sqlx::query!(
        "SELECT id, field_id, text FROM onboarding_task_template_checklist_items
         WHERE field_id = ANY($1)
         ORDER BY field_id, sort_order, id",
        template_field_ids
    )
    .fetch_all(&mut *db)
    .await?;
    let mut out: HashMap<i32, TemplateField> = fields
        .into_iter()
        .map(|f| {
            let field = TemplateField {
                hint: f.hint,
                person_restriction_key: f.person_restriction_key,
                checklist_items: Vec::new(),
            };
            (f.id, field)
        })
        .collect();
    for item in items {
        if let Some(field) = out.get_mut(&item.field_id) {
            field.checklist_items.push((item.id, item.text));
        }
    }
    Ok(out)
}

/// The employee directory, allowed positions and inactive role defaults; empty (no warnings) when unavailable.
pub(crate) async fn load_warning_context(db: &mut PgConnection, lookup: &EmployeeLookup) -> FlowWarningContext {
    match try_load_warning_context(db, lookup).await {
        Ok(context) => context,
        Err(error) => {
            tracing::warn!(%error, "Could not read the employee directory; showing flows without warnings");
            FlowWarningContext::default()
        }
    }
}

async fn try_load_warning_context(db: &mut PgConnection, lookup: &EmployeeLookup) -> AppResult<FlowWarningContext> {
    let all = lookup.all().await?;
    let employees: HashMap<String, ApiEmployee> = all.iter().map(|e| (e.id.clone(), e.clone())).collect();
    let allowed_positions = sqlx::query_scalar!("SELECT position FROM responsible_positions")
        .fetch_all(&mut *db)
        .await?;
    let mappings = load_role_mappings(db).await?;
    let inactive_default_role_names = MAPPABLE_ROLES
        .iter()
        .filter(|r| {
            mappings
                .get(r.key)
                .and_then(Option::as_deref)
                .is_some_and(|id| !employees.get(id).is_some_and(|e| e.active))
        })
        .map(|r| r.exact_title.to_owned())
        .collect();
    Ok(FlowWarningContext {
        employees,
        allowed_positions,
        inactive_default_role_names,
    })
}
