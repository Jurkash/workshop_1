//! The C# promotion tests whose scenario needs the other slices' real behaviour, against the app's real wiring: the
//! Activities routes (catalogue, self-report) and the `PromotionActivities` port, and the People `EmployeeLevelStart`
//! port behind sending. `leohr-promotions/tests/` runs the same rules with local fakes of those ports.
//!
//! Scenario as in C# `PromotionScenario.cs`: a Junior .NET employee promoted to Strong Junior, whose criteria leave
//! only the activity score open.

use std::time::Duration;

use leohr_core::employees::ApiEmployee;
use leohr_promotions::jobs::MissingPromotionsJob;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

const TARGET_LEVEL: &str = "Strong Junior";

// The scenarios edit the global .NET Strong Junior criteria: one test of this binary at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn start() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

fn ok(response: TestResponse, what: &str) -> Value {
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

fn error_message(response: &TestResponse) -> String {
    response.json_value()["errors"][0]["errorMessage"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

async fn days_from_today(app: &TestApp, days: i32) -> String {
    sqlx::query_scalar::<_, String>("SELECT to_char((now() AT TIME ZONE 'UTC')::date + $1, 'YYYY-MM-DD')")
        .bind(days)
        .fetch_one(app.db())
        .await
        .unwrap()
}

struct Scenario<'a> {
    app: &'a TestApp,
    hr: TestUser,
    employee: ApiEmployee,
    promotion_id: i64,
}

impl<'a> Scenario<'a> {
    async fn create(app: &'a TestApp, required_score: i32) -> Scenario<'a> {
        let hr = TestUser::hr_admin(app.employees.add().id);
        let all = ok(
            app.get("/api/promotion-criteria?technology=Dotnet")
                .user(&hr)
                .send()
                .await,
            "criteria",
        );
        let target = all
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["seniority"] == "Junior" && c["subLevel"] == "Strong")
            .unwrap()
            .clone();
        ok(
            app.put(&format!("/api/promotion-criteria/{}?mode=Hard", target["id"]))
                .user(&hr)
                .json(&json!({
                    "technology": "Dotnet", "seniority": "Junior", "subLevel": "Strong",
                    "englishLevel": "IntermediateLow", "keRequired": "None", "activitiesScore": required_score
                }))
                .send()
                .await,
            "set criteria",
        );
        let employee = app.employees.add_with(|e| {
            e.profile = Some(".NET Developer".to_owned());
            e.seniority = Some("Junior".to_owned());
            e.english_level = Some("Advanced".to_owned());
        });
        let promotion = ok(
            app.post("/api/promotions")
                .user(&hr)
                .json(&json!({
                    "employeeId": employee.id, "fromRole": "", "toRole": TARGET_LEVEL,
                    "technology": "Dotnet", "promotionHolderId": ""
                }))
                .send()
                .await,
            "create promotion",
        );
        Scenario {
            app,
            hr,
            employee,
            promotion_id: promotion["id"].as_i64().unwrap(),
        }
    }

    fn employee_user(&self) -> TestUser {
        TestUser::employee(self.employee.id.clone())
    }

    async fn add_planned_activity(&self, points: i32) -> i64 {
        let activity = ok(
            self.app
                .post("/api/activities")
                .user(&self.hr)
                .json(&json!({
                    "category": "SelfCourses", "name": leohr_testkit::unique("Test course"),
                    "withinPeriod": "TwelveMonths", "points": points, "technology": null
                }))
                .send()
                .await,
            "catalogue activity",
        );
        let added = ok(
            self.app
                .post(&format!("/api/promotions/{}/activities", self.promotion_id))
                .user(&self.hr)
                .json(&json!({ "activityId": activity["id"], "note": null }))
                .send()
                .await,
            "plan activity",
        );
        added["employeeActivityId"].as_i64().unwrap()
    }

    async fn self_report(&self, user: &TestUser, employee_activity_id: i64) -> TestResponse {
        let on = days_from_today(self.app, -7).await;
        self.app
            .put(&format!(
                "/api/employees/{}/activities/{employee_activity_id}/self-report",
                self.employee.id
            ))
            .user(user)
            .json(&json!({ "accomplishedOn": on, "note": null }))
            .send()
            .await
    }

    async fn add_reported_activity(&self, points: i32) -> i64 {
        let id = self.add_planned_activity(points).await;
        ok(self.self_report(&self.employee_user(), id).await, "self-report");
        id
    }

    async fn approve(&self, user: &TestUser, employee_activity_id: i64) -> TestResponse {
        let on = days_from_today(self.app, -7).await;
        self.app
            .patch(&format!(
                "/api/promotions/{}/activities/{employee_activity_id}/approve",
                self.promotion_id
            ))
            .user(user)
            .json(&json!({ "approvedById": null, "accomplishedOn": on }))
            .send()
            .await
    }

    async fn send(&self) -> TestResponse {
        self.app
            .post(&format!("/api/promotions/{}/send", self.promotion_id))
            .user(&self.hr)
            .json(&json!({}))
            .send()
            .await
    }

    async fn detail(&self) -> Value {
        ok(
            self.app
                .get(&format!("/api/promotions/{}", self.promotion_id))
                .user(&self.hr)
                .send()
                .await,
            "detail",
        )
    }

    async fn open_promotions(&self) -> i64 {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM promotions
              WHERE employee_id = $1 AND status IN ('InProgress', 'Ready') AND NOT is_deleted",
        )
        .bind(&self.employee.id)
        .fetch_one(self.app.db())
        .await
        .unwrap()
    }
}

async fn activity_exists(app: &TestApp, id: i64) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM employee_activities WHERE id = $1)")
        .bind(i32::try_from(id).unwrap())
        .fetch_one(app.db())
        .await
        .unwrap()
}

// C# PromotionActivityApprovalTests.HR_approving_a_reported_activity_counts_its_points_toward_the_promotion
#[tokio::test]
async fn hr_approving_a_reported_activity_counts_its_points_toward_the_promotion() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let scenario = Scenario::create(&app, 100).await;
    let employee_activity_id = scenario.add_reported_activity(15).await;

    let response = scenario.approve(&scenario.hr, employee_activity_id).await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let detail = scenario.detail().await;
    let activities = detail["activities"].as_array().unwrap();
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0]["employeeActivityId"], employee_activity_id);
    assert_eq!(activities[0]["status"], "Approved");
    assert_eq!(activities[0]["pointsSnapshot"], 15);
    assert_eq!(detail["pointsAchieved"], 15);
    assert_eq!(detail["selfReportedActivities"].as_array().unwrap().len(), 0);
}

// C# PromotionActivityApprovalTests.A_planned_activity_the_employee_has_not_reported_cannot_be_approved
#[tokio::test]
async fn a_planned_activity_the_employee_has_not_reported_cannot_be_approved() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let scenario = Scenario::create(&app, 100).await;
    let employee_activity_id = scenario.add_planned_activity(15).await;

    let response = scenario.approve(&scenario.hr, employee_activity_id).await;

    assert_eq!(response.status(), 400);
    assert_eq!(
        error_message(&response),
        "A planned activity must be marked as done before it can be approved."
    );
    assert_eq!(scenario.detail().await["pointsAchieved"], 0);
}

// C# LeaverCleanupTests.An_employee_marked_inactive_loses_the_open_promotion_and_its_activities
#[tokio::test]
async fn an_employee_marked_inactive_loses_the_open_promotion_and_its_activities() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let scenario = Scenario::create(&app, 60).await;
    let reported = scenario.add_reported_activity(10).await;
    let planned = scenario.add_planned_activity(10).await;
    app.employees.deactivate(&scenario.employee.id);

    MissingPromotionsJob::delete_leavers_promotions(&app.state)
        .await
        .unwrap();

    assert!(!activity_exists(&app, reported).await);
    assert!(!activity_exists(&app, planned).await);
    let deleted = sqlx::query_scalar::<_, bool>("SELECT is_deleted FROM promotions WHERE id = $1")
        .bind(i32::try_from(scenario.promotion_id).unwrap())
        .fetch_one(app.db())
        .await
        .unwrap();
    assert!(deleted);
}

// C# PromotionSendTests.Two_clicks_on_Send_send_one_email_and_create_one_next_promotion
#[tokio::test]
async fn two_clicks_on_send_send_one_email_and_create_one_next_promotion() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let scenario = Scenario::create(&app, 20).await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    assert_eq!(scenario.detail().await["status"], "Ready");
    let emails_before = app.email.sent().len();
    app.email.set_delay(Duration::from_millis(500));

    let (first, second) = tokio::join!(scenario.send(), scenario.send());
    app.email.set_delay(Duration::ZERO);

    let succeeded = [&first, &second]
        .iter()
        .filter(|r| (200..300).contains(&r.status()))
        .count();
    assert_eq!(succeeded, 1);
    assert_eq!(app.email.sent().len() - emails_before, 1);
    assert_eq!(scenario.detail().await["status"], "Sent");
    assert_eq!(scenario.open_promotions().await, 1);
}

// C# PromotionReadAccessTests.The_PM_and_the_Delivery_cannot_write_to_the_promotion, with the self-report route
#[tokio::test]
async fn the_pm_and_the_delivery_cannot_write_to_the_promotion() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let scenario = Scenario::create(&app, 100).await;
    let delivery = app.employees.add();
    let pm = app.employees.add_with(|e| e.manager_id = Some(delivery.id.clone()));
    app.employees.set_manager(&scenario.employee.id, Some(&pm.id));
    let planned = scenario.add_planned_activity(10).await;
    let promotion_id = scenario.promotion_id;

    for client in [
        TestUser::employee(pm.id.clone()),
        TestUser::employee(delivery.id.clone()),
    ] {
        assert_eq!(scenario.self_report(&client, planned).await.status(), 403);
        assert_eq!(scenario.approve(&client, planned).await.status(), 403);
        let remove = app
            .delete(&format!("/api/promotions/{promotion_id}/activities/{planned}"))
            .user(&client)
            .send()
            .await;
        assert_eq!(remove.status(), 403);
        let update = app
            .patch(&format!("/api/promotions/{promotion_id}"))
            .user(&client)
            .json(&json!({ "promotionHolderId": "any", "toRole": "any" }))
            .send()
            .await;
        assert_eq!(update.status(), 403);
    }
    assert_eq!(
        scenario.detail().await["plannedActivities"].as_array().unwrap().len(),
        1
    );
}
