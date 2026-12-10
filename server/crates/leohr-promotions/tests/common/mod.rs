//! Shared set-up of the crate's tests (C# `LeoHrApiFactory` + `PromotionScenario`): the crate's router with its own
//! ports and local fakes for the ports of other slices. Tests of one binary run one at a time: the scenarios edit the
//! global .NET Strong Junior criteria, as the C# tests did inside one serial collection.
#![allow(dead_code, unused_imports)]

mod fakes;
mod scenario;

use std::sync::Arc;

use chrono::{Days, NaiveDate, Utc};
use leohr_core::employees::{ApiEmployee, EmployeeApiClient};
use leohr_core::entities::{CriterionOverride, PromotionEntity, PromotionStatus, Technology};
use leohr_core::json::JsonText;
use leohr_core::ports::Ports;
use leohr_promotions::ports::{
    PromotionCriteriaHistoryService, PromotionCriteriaTicksService, PromotionKnowledgeEvaluationService,
};
use leohr_testkit::{TestApp, TestResponse, TestUser, unique};
use serde_json::Value;

pub use fakes::{FakeLevelStart, FakePromotionActivities};
pub use scenario::{Scenario, TARGET_LEVEL, create_promotion, create_request, criteria_row};

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The running app, its level-start fake, and this test's turn.
pub struct Harness {
    pub app: TestApp,
    pub level_start: Arc<FakeLevelStart>,
    _serial: tokio::sync::MutexGuard<'static, ()>,
}

impl std::ops::Deref for Harness {
    type Target = TestApp;

    fn deref(&self) -> &TestApp {
        &self.app
    }
}

/// Waits for this test's turn, then starts the app with default configuration.
pub async fn start() -> Harness {
    let serial = SERIAL.lock().await;
    let (app, level_start) = build(&[]).await;
    Harness {
        app,
        level_start,
        _serial: serial,
    }
}

/// A second app on the same database with other configuration (C# `factory.WithWebHostBuilder`), seeing the
/// employees `of` knows now.
pub async fn another_app(of: &TestApp, config: &[(&str, &str)]) -> TestApp {
    let (app, _) = build(config).await;
    for employee in of.employees.get_all().await.expect("fake employees").iter() {
        app.employees.add_with(|e| *e = employee.clone());
    }
    app
}

async fn build(config: &[(&str, &str)]) -> (TestApp, Arc<FakeLevelStart>) {
    let level_start = Arc::new(FakeLevelStart::default());
    let mut ports = Ports::unwired();
    ports.promotion_activities = Arc::new(FakePromotionActivities);
    ports.employee_level_start = level_start.clone();
    ports.promotion_criteria_history = Arc::new(PromotionCriteriaHistoryService);
    ports.promotion_criteria_ticks = Arc::new(PromotionCriteriaTicksService);
    ports.promotion_knowledge_evaluation = Arc::new(PromotionKnowledgeEvaluationService);
    let mut builder = TestApp::builder().ports(ports);
    for (key, value) in config {
        builder = builder.config(key, value);
    }
    (builder.start(leohr_promotions::router()).await, level_start)
}

/// An HR admin (`LeoHRManage` read-write) known to the Employee API.
pub fn hr(app: &TestApp) -> TestUser {
    TestUser::hr_admin(app.employees.add().id)
}

/// A plain employee known to the Employee API.
pub fn somebody(app: &TestApp) -> TestUser {
    TestUser::employee(app.employees.add().id)
}

/// A Junior .NET developer with Advanced English.
pub fn dotnet_junior(app: &TestApp) -> ApiEmployee {
    app.employees.add_with(|e| {
        e.profile = Some(".NET Developer".to_owned());
        e.seniority = Some("Junior".to_owned());
        e.english_level = Some("Advanced".to_owned());
    })
}

/// The body of a 2xx response (`Null` when empty); panics with the status and body otherwise.
pub fn ok(response: TestResponse, what: &str) -> Value {
    assert!(
        (200..300).contains(&response.status()),
        "{what}: {} {}",
        response.status(),
        response.text()
    );
    if response.body.is_empty() {
        Value::Null
    } else {
        response.json_value()
    }
}

/// The first `errorMessage` of an `ErrorResponse`.
pub fn error_message(response: &TestResponse) -> String {
    response.json_value()["errors"][0]["errorMessage"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The first `errorCode` of an `ErrorResponse`.
pub fn error_code(response: &TestResponse) -> String {
    response.json_value()["errors"][0]["errorCode"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Today (UTC) moved by `days`.
pub fn days_from_today(days: i64) -> NaiveDate {
    let today = Utc::now().date_naive();
    let shift = Days::new(days.unsigned_abs());
    if days >= 0 {
        today.checked_add_days(shift)
    } else {
        today.checked_sub_days(shift)
    }
    .unwrap_or(today)
}

/// `labels` of a detail contain `label`.
pub fn has_label(detail: &Value, label: &str) -> bool {
    detail["approvedCriteriaLabels"]
        .as_array()
        .is_some_and(|labels| labels.iter().any(|l| l == label))
}

/// A catalogue activity worth `points` for every technology (the Activities slice's table, written directly).
pub async fn create_catalog_activity(app: &TestApp, points: i32) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO activities (category, name, within_period, points, is_active, created_at, updated_at, technology)
         VALUES ('SelfCourses', $1, 'TwelveMonths', $2, true, now(), now(), NULL)
         RETURNING id",
        unique("Test course"),
        points
    )
    .fetch_one(app.db())
    .await
    .expect("catalogue activity")
}

/// The stored promotion, soft-deleted or not.
pub async fn stored_promotion(app: &TestApp, id: i32) -> PromotionEntity {
    sqlx::query_as!(
        PromotionEntity,
        r#"SELECT id, employee_id, from_role, to_role, status AS "status: PromotionStatus", created_at, updated_at,
                  technology AS "technology: Technology", reference_date,
                  approved_criteria_labels AS "approved_criteria_labels: JsonText<Vec<String>>",
                  promotion_holder_id, level_start_date, criteria_verified_at, promotion_criteria_id, is_deleted,
                  hr_manager, criteria_overrides AS "criteria_overrides: JsonText<Vec<CriterionOverride>>",
                  exception_note, created_by_id, updated_by, email_sent_at, ready_email_sent_at
             FROM promotions WHERE id = $1"#,
        id
    )
    .fetch_one(app.db())
    .await
    .expect("stored promotion")
}

/// How many `InProgress`/`Ready` promotions the employee has (soft-deleted ones excluded).
pub async fn count_open_promotions(app: &TestApp, employee_id: &str) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM promotions
            WHERE employee_id = $1 AND status IN ('InProgress', 'Ready') AND NOT is_deleted"#,
        employee_id
    )
    .fetch_one(app.db())
    .await
    .expect("open promotions")
}

/// The employee activity row still exists.
pub async fn activity_exists(app: &TestApp, id: i32) -> bool {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM employee_activities WHERE id = $1) AS "x!""#,
        id
    )
    .fetch_one(app.db())
    .await
    .expect("activity exists")
}

/// A knowledge evaluation stored straight away (C# `StoreEvaluation`), requested for today.
pub async fn store_evaluation(app: &TestApp, promotion_id: i32, status: &str) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO knowledge_evaluations (promotion_id, requested_date, requested_option, status, created_at)
         VALUES ($1, $2, 'OnDate', $3, now())
         RETURNING id",
        promotion_id,
        days_from_today(0),
        status
    )
    .fetch_one(app.db())
    .await
    .expect("stored evaluation")
}
