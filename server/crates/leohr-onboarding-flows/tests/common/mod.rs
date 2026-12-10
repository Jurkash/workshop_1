//! Test helpers (C# `OnboardingSetup` + the scenario plumbing of the onboarding tests). Types, templates and role
//! defaults belong to the setup slice (another crate), so they are seeded with SQL; candidate lists come from a
//! local copy of the setup slice's `OnboardingCandidatesService`.
#![allow(dead_code)]

pub mod scenario;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Days, NaiveDate, Utc};
use leohr_core::AppResult;
use leohr_core::employees::{ApiEmployee, EmployeeLookup};
use leohr_core::onboarding::{
    EmployeeCandidateDto, ResponsibleCandidateDto, active_with_position, candidates_for_role, find_role,
    matches_position, to_candidates,
};
use leohr_core::ports::{OnboardingCandidates, Ports};
use leohr_testkit::{TestApp, TestResponse, TestUser, unique};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use tokio::sync::{Mutex, MutexGuard};

/// The seeded allowed position for a flow's responsible person.
pub const RESPONSIBLE_POSITION: &str = "HR Assistant";
pub const OFFICE_MANAGER: &str = "Office manager";
pub const SYSTEM_ADMINISTRATOR: &str = "System Administrator";

static SERIAL: Mutex<()> = Mutex::const_new(());

/// Role defaults are global rows, so the tests of one binary run one at a time.
pub async fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().await
}

/// The crate's router with a local candidates port.
pub async fn start() -> TestApp {
    let mut ports = Ports::unwired();
    ports.onboarding_candidates = Arc::new(LocalCandidates);
    TestApp::builder()
        .ports(ports)
        .start(leohr_onboarding_flows::router())
        .await
}

/// The server's UTC day.
pub fn today() -> NaiveDate {
    Utc::now().date_naive()
}

pub fn plus_days(date: NaiveDate, days: i64) -> NaiveDate {
    if days >= 0 {
        date + Days::new(days.unsigned_abs())
    } else {
        date - Days::new(days.unsigned_abs())
    }
}

/// An active employee holding `position`.
pub fn add_with_position(app: &TestApp, position: &str) -> ApiEmployee {
    app.employees.add_with(|e| e.position = Some(position.to_owned()))
}

/// A field of a seeded template.
#[derive(Debug, Clone)]
pub enum FieldSpec {
    Note(&'static str),
    Checklist(&'static str, Vec<&'static str>),
    Person(&'static str, Option<&'static str>),
}

/// A template to seed (C# `OnboardingSetup.CreateTemplate` defaults: first day, due on the start date).
#[derive(Debug, Clone)]
pub struct TemplateSpec {
    pub role_key: Option<&'static str>,
    pub phase: &'static str,
    pub offset: i32,
    pub direction: &'static str,
    pub anchor: &'static str,
    pub applies_to: &'static str,
    pub active: bool,
    pub description: Option<&'static str>,
    pub fields: Vec<FieldSpec>,
}

impl TemplateSpec {
    pub fn for_role(role_key: Option<&'static str>) -> Self {
        Self {
            role_key,
            phase: "FirstDay",
            offset: 0,
            direction: "After",
            anchor: "StartDate",
            applies_to: "AllHires",
            active: true,
            description: None,
            fields: Vec::new(),
        }
    }
}

/// A seeded template: its id and the ids of its fields and checklist items, in order.
#[derive(Debug, Clone)]
pub struct SeededTemplate {
    pub id: i32,
    pub title: String,
    pub field_ids: Vec<i32>,
    pub item_ids: Vec<Vec<i32>>,
}

pub async fn create_template(db: &PgPool, spec: &TemplateSpec) -> SeededTemplate {
    let milestone_id = sqlx::query_scalar!("SELECT id FROM onboarding_milestones ORDER BY sort_order, id LIMIT 1")
        .fetch_one(db)
        .await
        .expect("a seeded milestone");
    let title = unique("Test task");
    let id = sqlx::query_scalar!(
        "INSERT INTO onboarding_task_templates
             (title, phase, description, due_offset_days, due_direction, due_anchor, applies_to, is_active,
              responsible_role_key, created_at, milestone_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now(), $10)
         RETURNING id",
        title,
        spec.phase,
        spec.description,
        spec.offset,
        spec.direction,
        spec.anchor,
        spec.applies_to,
        spec.active,
        spec.role_key,
        milestone_id,
    )
    .fetch_one(db)
    .await
    .expect("insert template");
    let mut field_ids = Vec::new();
    let mut item_ids = Vec::new();
    for (sort_order, field) in (0..).zip(&spec.fields) {
        let (field_type, label, restriction) = match field {
            FieldSpec::Note(label) => ("Note", *label, None),
            FieldSpec::Checklist(label, _) => ("Checklist", *label, None),
            FieldSpec::Person(label, restriction) => ("EmployeePicker", *label, *restriction),
        };
        let field_id = sqlx::query_scalar!(
            "INSERT INTO onboarding_task_template_fields
                 (template_id, sort_order, field_type, label, hint, person_restriction_key)
             VALUES ($1, $2, $3, $4, 'A hint', $5)
             RETURNING id",
            id,
            sort_order,
            field_type,
            label,
            restriction,
        )
        .fetch_one(db)
        .await
        .expect("insert template field");
        let mut items = Vec::new();
        if let FieldSpec::Checklist(_, texts) = field {
            for (item_order, text) in (0..).zip(texts) {
                let item_id = sqlx::query_scalar!(
                    "INSERT INTO onboarding_task_template_checklist_items (field_id, sort_order, text)
                     VALUES ($1, $2, $3) RETURNING id",
                    field_id,
                    item_order,
                    *text,
                )
                .fetch_one(db)
                .await
                .expect("insert checklist item");
                items.push(item_id);
            }
        }
        field_ids.push(field_id);
        item_ids.push(items);
    }
    SeededTemplate {
        id,
        title,
        field_ids,
        item_ids,
    }
}

/// A type with these templates, each `(template id, enabled)`.
pub async fn create_type(db: &PgPool, templates: &[(i32, bool)]) -> i32 {
    let id = sqlx::query_scalar!(
        "INSERT INTO onboarding_types (name, is_archived, created_at) VALUES ($1, false, now()) RETURNING id",
        unique("Test type")
    )
    .fetch_one(db)
    .await
    .expect("insert type");
    for (template_id, enabled) in templates {
        sqlx::query!(
            "INSERT INTO onboarding_type_templates (type_id, template_id, is_enabled) VALUES ($1, $2, $3)",
            id,
            template_id,
            enabled
        )
        .execute(db)
        .await
        .expect("insert type template");
    }
    id
}

/// A type with the given templates, all enabled.
pub async fn create_type_of(db: &PgPool, template_ids: &[i32]) -> i32 {
    let pairs: Vec<(i32, bool)> = template_ids.iter().map(|id| (*id, true)).collect();
    create_type(db, &pairs).await
}

pub async fn archive_type(db: &PgPool, type_id: i32) {
    sqlx::query!("UPDATE onboarding_types SET is_archived = true WHERE id = $1", type_id)
        .execute(db)
        .await
        .expect("archive type");
}

/// Upserts a role's default person (C# `PUT api/onboarding/settings/responsible-roles`).
pub async fn set_role_default(db: &PgPool, role_key: &str, employee_id: Option<&str>) {
    sqlx::query!(
        "INSERT INTO responsible_role_mappings (role_key, default_employee_id) VALUES ($1, $2)
         ON CONFLICT (role_key) DO UPDATE SET default_employee_id = EXCLUDED.default_employee_id",
        role_key,
        employee_id
    )
    .execute(db)
    .await
    .expect("upsert role mapping");
}

/// No role has a default (earlier tests leave defaults that are unknown to this app's fake directory).
pub async fn clear_role_defaults(db: &PgPool) {
    sqlx::query!("UPDATE responsible_role_mappings SET default_employee_id = NULL")
        .execute(db)
        .await
        .expect("clear role mappings");
}

/// A flow owned by `responsible` with one task per role, created by an onboarding admin.
pub async fn flow_with_roles(app: &TestApp, admin: &TestUser, responsible_id: &str, roles: &[&'static str]) -> Value {
    let mut ids = Vec::new();
    for role in roles {
        ids.push(create_template(app.db(), &TemplateSpec::for_role(Some(role))).await.id);
    }
    let type_id = create_type_of(app.db(), &ids).await;
    create_flow(app, admin, type_id, responsible_id, plus_days(today(), 15)).await
}

/// The body of `POST /api/onboarding/flows`.
pub fn flow_request(type_id: i32, responsible_id: &str, start_date: NaiveDate) -> Value {
    json!({
        "fullName": "New Hire",
        "position": null,
        "employmentType": "FullTime",
        "startDate": start_date,
        "level": null,
        "responsiblePersonId": responsible_id,
        "onboardingTypeId": type_id,
        "optionalTemplateIds": null,
    })
}

pub async fn post_flow(app: &TestApp, user: &TestUser, body: &Value) -> TestResponse {
    app.post("/api/onboarding/flows").user(user).json(body).send().await
}

/// Creates a flow and returns its DTO.
pub async fn create_flow(
    app: &TestApp,
    user: &TestUser,
    type_id: i32,
    responsible_id: &str,
    start_date: NaiveDate,
) -> Value {
    let response = post_flow(app, user, &flow_request(type_id, responsible_id, start_date)).await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

pub async fn get_flow(app: &TestApp, user: &TestUser, id: i64) -> Value {
    let response = app.get(&format!("/api/onboarding/flows/{id}")).user(user).send().await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

pub async fn get_task(app: &TestApp, user: &TestUser, id: i64) -> Value {
    let response = app.get(&format!("/api/onboarding/tasks/{id}")).user(user).send().await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

/// The only task of the flow with this role.
pub fn task_with_role<'a>(flow: &'a Value, role_key: &str) -> &'a Value {
    let tasks: Vec<&Value> = tasks(flow)
        .iter()
        .filter(|t| t["responsibleRoleKey"] == role_key)
        .collect();
    assert_eq!(tasks.len(), 1, "one {role_key} task in {flow}");
    tasks[0]
}

pub fn tasks(flow: &Value) -> &Vec<Value> {
    flow["tasks"].as_array().expect("tasks")
}

pub fn id_of(value: &Value) -> i64 {
    value["id"].as_i64().expect("id")
}

/// The first error message of a `{ errors: [...] }` body.
pub fn error_message(response: &TestResponse) -> String {
    response.json_value()["errors"][0]["errorMessage"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// C# `OnboardingCandidatesService` (setup slice), for this crate's tests.
pub struct LocalCandidates;

#[async_trait]
impl OnboardingCandidates for LocalCandidates {
    async fn responsible_candidates(
        &self,
        db: &mut PgConnection,
        lookup: &EmployeeLookup,
    ) -> AppResult<Vec<ResponsibleCandidateDto>> {
        let all = lookup.all().await?;
        let allowed = sqlx::query_scalar!("SELECT position FROM responsible_positions")
            .fetch_all(db)
            .await?;
        let mut out: Vec<ResponsibleCandidateDto> = active_with_position(&all, &allowed)
            .into_iter()
            .map(|e| ResponsibleCandidateDto {
                id: e.id.clone(),
                full_name: format!("{} {}", e.first_name, e.last_name).trim().to_owned(),
                position: e.position.as_deref().map(|p| p.trim().to_owned()),
            })
            .collect();
        out.sort_by_key(|c| c.full_name.to_lowercase());
        Ok(out)
    }

    async fn assignee_candidates(
        &self,
        _db: &mut PgConnection,
        lookup: &EmployeeLookup,
        role_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        let all = lookup.all().await?;
        let active = all.iter().filter(|e| e.active);
        Ok(match role_key {
            None => to_candidates(active),
            Some(key) => find_role(Some(key)).map_or_else(Vec::new, |role| candidates_for_role(role, active)),
        })
    }

    async fn person_field_candidates(
        &self,
        _db: &mut PgConnection,
        lookup: &EmployeeLookup,
        restriction_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        let all = lookup.all().await?;
        let restriction = restriction_key.filter(|r| !r.trim().is_empty());
        Ok(to_candidates(all.iter().filter(|e| {
            e.active && restriction.is_none_or(|r| matches_position(e, r))
        })))
    }
}
