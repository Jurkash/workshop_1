//! Shared set-up of the crate's tests: the app with this crate's ports and a recording criteria-ticks fake, rows of
//! other slices written straight to the database, and a way to give a test caller a `client_id`.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use chrono::{Days, NaiveDate, Utc};
use leohr_activities::ports::{ActivityVersionsService, PromotionActivitiesService};
use leohr_core::AppResult;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::{AuthState, CurrentUser};
use leohr_core::ports::{Ports, PromotionCriteriaTicks};
use leohr_testkit::{TestApp, TestResponse, TestUser, unique};
use serde_json::{Value, json};
use sqlx::PgConnection;

/// Header the test middleware turns into a `client_id` claim (the testkit's `X-Test-User` has none).
pub const CLIENT_ID_HEADER: &str = "X-Test-Client-Id";

/// Records every promotion whose score the slice asked Promotions to re-check.
#[derive(Debug, Default)]
pub struct RecordingTicks(Mutex<Vec<i32>>);

impl RecordingTicks {
    /// How often `promotion_id` was re-checked.
    pub fn count(&self, promotion_id: i32) -> usize {
        self.0
            .lock()
            .map(|c| c.iter().filter(|id| **id == promotion_id).count())
            .unwrap_or(0)
    }
}

#[async_trait]
impl PromotionCriteriaTicks for RecordingTicks {
    async fn sync_score(&self, _: &mut PgConnection, _: &AuditStamp, promotion_id: i32) -> AppResult<()> {
        if let Ok(mut calls) = self.0.lock() {
            calls.push(promotion_id);
        }
        Ok(())
    }
}

/// The running app plus the ticks fake.
pub struct Harness {
    pub app: TestApp,
    pub ticks: Arc<RecordingTicks>,
}

async fn add_client_id(mut request: Request, next: Next) -> Response {
    let client_id = request
        .headers()
        .get(CLIENT_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if let (Some(client_id), Some(AuthState::Authenticated(user))) =
        (client_id, request.extensions().get::<AuthState>().cloned())
    {
        let mut claims = user.claims().to_vec();
        claims.push(("client_id".to_owned(), client_id));
        request
            .extensions_mut()
            .insert(AuthState::Authenticated(CurrentUser::new(claims)));
    }
    next.run(request).await
}

/// Starts the crate's router with its own ports and the ticks fake.
pub async fn start() -> Harness {
    let ticks = Arc::new(RecordingTicks::default());
    let mut ports = Ports::unwired();
    ports.promotion_criteria_ticks = ticks.clone();
    ports.activity_versions = Arc::new(ActivityVersionsService);
    ports.promotion_activities = Arc::new(PromotionActivitiesService);
    let router = leohr_activities::router().layer(from_fn(add_client_id));
    let app = TestApp::builder().ports(ports).start(router).await;
    Harness { app, ticks }
}

/// An HR admin (`LeoHRManage` read-write).
pub fn hr() -> TestUser {
    TestUser::hr_admin(format!("hr-{}", leohr_testkit::unique_token()))
}

/// A fresh employee id (not in the fake Employee API).
pub fn employee_id() -> String {
    format!("emp-{}", leohr_testkit::unique_token())
}

/// `days` days before today (UTC).
pub fn days_ago(days: u64) -> NaiveDate {
    Utc::now()
        .date_naive()
        .checked_sub_days(Days::new(days))
        .unwrap_or_default()
}

/// Tomorrow (UTC).
pub fn tomorrow() -> NaiveDate {
    Utc::now()
        .date_naive()
        .checked_add_days(Days::new(1))
        .unwrap_or_default()
}

/// Creates a catalogue activity through the API; returns its id.
pub async fn create_activity(app: &TestApp, category: &str, period: &str, points: i32) -> i32 {
    let response = app
        .post("/api/activities")
        .user(&hr())
        .json(
            &json!({ "category": category, "name": unique("Test activity"), "withinPeriod": period, "points": points }),
        )
        .send()
        .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    id_of(&response)
}

/// The `id` of a JSON response.
pub fn id_of(response: &TestResponse) -> i32 {
    response.json_value()["id"]
        .as_i64()
        .and_then(|id| i32::try_from(id).ok())
        .unwrap_or_default()
}

/// Inserts a promotion of another slice straight into the database; returns its id.
pub async fn insert_promotion(app: &TestApp, employee_id: &str, status: &str) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO promotions (employee_id, from_role, to_role, status, created_at, promotion_holder_id)
         VALUES ($1, 'Junior', 'Strong Junior', $2, now(), '') RETURNING id",
        employee_id,
        status
    )
    .fetch_one(app.db())
    .await
    .unwrap_or_default()
}

/// Soft-deletes a promotion.
pub async fn soft_delete_promotion(app: &TestApp, promotion_id: i32) {
    sqlx::query!("UPDATE promotions SET is_deleted = true WHERE id = $1", promotion_id)
        .execute(app.db())
        .await
        .ok();
}

/// Records an activity for the employee through the API; returns the response.
pub async fn post_record(app: &TestApp, user: &TestUser, employee_id: &str, body: Value) -> TestResponse {
    app.post(&format!("/api/employees/{employee_id}/activities"))
        .user(user)
        .json(&body)
        .send()
        .await
}

/// Records an activity the employee plans; returns the record id.
pub async fn plan(app: &TestApp, employee_id: &str, activity_id: i32) -> i32 {
    let response = post_record(
        app,
        &TestUser::employee(employee_id),
        employee_id,
        json!({ "activityId": activity_id, "status": "Planned" }),
    )
    .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    id_of(&response)
}

/// Inserts a carry-over clone of `activity_id` for the employee (what Promotions writes when it carries points).
pub async fn insert_carry_over_clone(
    app: &TestApp,
    employee_id: &str,
    activity_id: i32,
    promotion_id: i32,
    from: i32,
) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO employee_activities
             (employee_id, activity_id, status, accomplished_on, promotion_id, points_snapshot, created_at,
              carried_from_promotion_id)
         VALUES ($1, $2, 'Approved', CURRENT_DATE, $3, 5, now(), $4) RETURNING id",
        employee_id,
        activity_id,
        promotion_id,
        from
    )
    .fetch_one(app.db())
    .await
    .unwrap_or_default()
}

/// Makes an active promotion criteria require `activity_id`. Each test passes its own technology: Lead levels are
/// not seeded, and only one active criteria may exist per level.
pub async fn require_in_criteria(app: &TestApp, technology: &str, activity_id: i32) {
    sqlx::query!(
        "UPDATE promotion_criteria SET is_active = false
         WHERE technology = $1 AND seniority = 'Lead' AND sub_level = 'None' AND is_active",
        technology
    )
    .execute(app.db())
    .await
    .ok();
    sqlx::query!(
        "INSERT INTO promotion_criteria
             (technology, seniority, sub_level, english_level, ke_required, is_active, created_at, updated_at,
              required_activity_id)
         VALUES ($1, 'Lead', 'None', 'Advanced', 'None', true, now(), now(), $2)",
        technology,
        activity_id
    )
    .execute(app.db())
    .await
    .ok();
}

/// Ends what [`require_in_criteria`] started.
pub async fn release_criteria(app: &TestApp, technology: &str) {
    sqlx::query!(
        "UPDATE promotion_criteria SET is_active = false
         WHERE technology = $1 AND seniority = 'Lead' AND sub_level = 'None' AND is_active",
        technology
    )
    .execute(app.db())
    .await
    .ok();
}

/// The first `errorMessage` of a result-failure body.
pub fn error_message(response: &TestResponse) -> String {
    response.json_value()["errors"][0]["errorMessage"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The `id`s of a JSON list, in order.
pub fn ids(list: &Value) -> Vec<i64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["id"].as_i64())
        .collect()
}
