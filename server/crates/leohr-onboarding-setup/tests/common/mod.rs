//! Shared setup of this crate's integration tests (C# `OnboardingSetup`).
// Each test binary uses a different subset of the helpers.
#![allow(dead_code)]

use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use leohr_core::AppResult;
use leohr_core::employees::EmployeeLookup;
use leohr_core::ports::{OnboardingFlowWarnings, Ports};
use leohr_onboarding_setup::ports::{OnboardingCandidatesService, OnboardingTypeArchiveService};
use leohr_testkit::{TestApp, TestUser, unique};
use serde_json::{Value, json};
use sqlx::PgConnection;

/// What the fake flow-warnings port answers.
pub const FLOWS_WITH_WARNINGS: i32 = 7;

/// `IOnboardingFlowWarnings` belongs to the flows crate; a fixed count stands in for it here.
struct FixedFlowWarnings;

#[async_trait]
impl OnboardingFlowWarnings for FixedFlowWarnings {
    async fn count_flows_with_warnings(&self, _: &mut PgConnection, _: &EmployeeLookup) -> AppResult<i32> {
        Ok(FLOWS_WITH_WARNINGS)
    }
}

/// The crate's router with its own ports wired and a fake for the flows crate's port.
pub async fn app() -> TestApp {
    let mut ports = Ports::unwired();
    ports.onboarding_type_archive = Arc::new(OnboardingTypeArchiveService);
    ports.onboarding_candidates = Arc::new(OnboardingCandidatesService);
    ports.onboarding_flow_warnings = Arc::new(FixedFlowWarnings);
    TestApp::builder()
        .ports(ports)
        .start(leohr_onboarding_setup::router())
        .await
}

/// An onboarding admin known to the fake Employee API.
pub fn admin(app: &TestApp) -> TestUser {
    TestUser::onboarding_admin(app.employees.add().id)
}

/// Onboarding HR without admin rights.
pub fn writer(app: &TestApp) -> TestUser {
    TestUser::onboarding_writer(app.employees.add().id)
}

/// A minimal valid template request with a unique title.
pub fn template_request() -> Value {
    json!({
        "title": unique("Test task"),
        "phase": "FirstDay",
        "milestoneId": 1,
        "responsibleRoleKey": null,
        "description": null,
        "dueOffsetDays": 0,
        "dueDirection": "After",
        "dueAnchor": "StartDate",
        "appliesTo": "AllHires",
        "suggestedFor": null,
        "fields": null,
    })
}

/// Creates a template from `request`; returns its id.
pub async fn create_template_from(app: &TestApp, admin: &TestUser, request: &Value) -> i32 {
    let response = app
        .post("/api/onboarding/templates")
        .user(admin)
        .json(request)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    id_of(&response.json_value())
}

/// Creates a minimal active template; returns its id.
pub async fn create_template(app: &TestApp, admin: &TestUser) -> i32 {
    create_template_from(app, admin, &template_request()).await
}

/// A type request selecting `templates` as `(id, enabled)`.
pub fn type_request(name: &str, templates: &[(i32, bool)]) -> Value {
    let templates: Vec<Value> = templates
        .iter()
        .map(|(id, enabled)| json!({ "templateId": id, "isEnabled": enabled }))
        .collect();
    json!({ "name": name, "description": null, "isArchived": false, "templates": templates })
}

/// Creates a type over enabled `templates`; returns its summary.
pub async fn create_type(app: &TestApp, user: &TestUser, templates: &[i32]) -> Value {
    let selections: Vec<(i32, bool)> = templates.iter().map(|id| (*id, true)).collect();
    let response = app
        .post("/api/onboarding/types")
        .user(user)
        .json(&type_request(&unique("Test type"), &selections))
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

/// Inserts a flow of the type straight into the database (the flows crate owns their creation).
pub async fn seed_flow(app: &TestApp, type_id: i32, start_date: NaiveDate) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO onboarding_flows
                (full_name, employment_type, start_date, responsible_person_id, created_at, probation_months,
                 onboarding_type_id)
         VALUES ($1, 'FullTime', $2, 'test-responsible', now(), 3, $3) RETURNING id",
        unique("New Hire"),
        start_date,
        type_id
    )
    .fetch_one(app.db())
    .await
    .expect("seeding a flow")
}

/// The `id` of a DTO.
pub fn id_of(value: &Value) -> i32 {
    value["id"]
        .as_i64()
        .and_then(|id| i32::try_from(id).ok())
        .expect("an id")
}

/// The type with this id in `GET /api/onboarding/types`.
pub async fn type_summary(app: &TestApp, user: &TestUser, id: i32) -> Value {
    let all = app.get("/api/onboarding/types").user(user).send().await.json_value();
    all["types"]
        .as_array()
        .and_then(|types| types.iter().find(|t| id_of(t) == id).cloned())
        .expect("the type in the list")
}

/// The first error of an `ErrorResponse` body as `(status, errorMessage, propertyName, errorCode)`.
pub fn first_error(status: u16, body: &Value) -> (u16, String, Value, Value) {
    let error = &body["errors"][0];
    (
        status,
        error["errorMessage"].as_str().unwrap_or_default().to_owned(),
        error["propertyName"].clone(),
        error["errorCode"].clone(),
    )
}
