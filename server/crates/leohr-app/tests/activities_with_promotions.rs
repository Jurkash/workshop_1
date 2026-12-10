//! Employee activities against the app's real wiring: the score re-check (`PromotionCriteriaTicks` of
//! `leohr-promotions`) after a record changes through the employee routes, records planned through a promotion
//! (the `PromotionActivities` port of `leohr-activities`), and what a sent promotion leaves behind: read-only
//! records and carry-over clones that stay out of the employee's own list.
//!
//! Scenario as in `people_level_start.rs` / C# `PromotionScenario.cs`: a Junior .NET employee promoted to Strong
//! Junior, whose criteria leave only the activity score (20) open.

use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

// The tests edit the shared .NET Strong Junior criteria; run them one at a time (as the promotions suite does).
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

async fn days_ago(app: &TestApp, days: i32) -> String {
    sqlx::query_scalar::<_, String>("SELECT to_char((now() AT TIME ZONE 'UTC')::date - $1, 'YYYY-MM-DD')")
        .bind(days)
        .fetch_one(app.db())
        .await
        .unwrap()
}

struct Scenario {
    hr: TestUser,
    employee_id: String,
    promotion_id: i64,
}

impl Scenario {
    fn employee(&self) -> TestUser {
        TestUser::employee(self.employee_id.clone())
    }

    fn records(&self) -> String {
        format!("/api/employees/{}/activities", self.employee_id)
    }

    async fn promotion_status(&self, app: &TestApp) -> Value {
        let detail = ok(
            app.get(&format!("/api/promotions/{}", self.promotion_id))
                .user(&self.hr)
                .send()
                .await,
            "promotion detail",
        );
        detail["status"].clone()
    }
}

// Same criteria values as the other promotion scenarios, so concurrent tests converge on the same seeded row.
async fn open_promotion(app: &TestApp) -> Scenario {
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
        .expect("seeded Junior/Strong criteria")
        .clone();
    ok(
        app.put(&format!("/api/promotion-criteria/{}?mode=Hard", target["id"]))
            .user(&hr)
            .json(&json!({
                "technology": "Dotnet", "seniority": "Junior", "subLevel": "Strong",
                "workExperienceFromMonths": null, "workExperienceToMonths": null, "requiredExperience": null,
                "englishLevel": "IntermediateLow", "requiredActivityId": null, "keRequired": "None",
                "activitiesScore": 20,
            }))
            .send()
            .await,
        "criteria update",
    );
    let employee = app.employees.add_with(|e| {
        e.profile = Some(".NET Developer".into());
        e.seniority = Some("Junior".into());
        e.english_level = Some("Advanced".into());
    });
    let promotion = ok(
        app.post("/api/promotions")
            .user(&hr)
            .json(&json!({
                "employeeId": employee.id, "fromRole": "", "toRole": "Strong Junior",
                "technology": "Dotnet", "promotionHolderId": "",
            }))
            .send()
            .await,
        "create promotion",
    );
    Scenario {
        hr,
        employee_id: employee.id,
        promotion_id: promotion["id"].as_i64().unwrap(),
    }
}

async fn create_activity(app: &TestApp, hr: &TestUser, points: i32) -> i64 {
    let activity = ok(
        app.post("/api/activities")
            .user(hr)
            .json(&json!({
                "category": "SelfCourses", "name": leohr_testkit::unique("Test course"),
                "withinPeriod": "TwelveMonths", "points": points, "technology": null,
            }))
            .send()
            .await,
        "create activity",
    );
    activity["id"].as_i64().unwrap()
}

/// HR records an approved activity through the employee routes; returns the record.
async fn record_approved(app: &TestApp, s: &Scenario, activity_id: i64) -> Value {
    let accomplished_on = days_ago(app, 7).await;
    ok(
        app.post(&s.records())
            .user(&s.hr)
            .json(&json!({ "activityId": activity_id, "status": "Approved", "accomplishedOn": accomplished_on }))
            .send()
            .await,
        "record approved activity",
    )
}

#[tokio::test]
async fn an_approved_record_from_the_employee_routes_makes_the_promotion_ready_and_deleting_it_reverts() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let s = open_promotion(&app).await;
    let activity_id = create_activity(&app, &s.hr, 24).await;
    assert_eq!(s.promotion_status(&app).await, "InProgress");

    let record = record_approved(&app, &s, activity_id).await;
    assert_eq!(
        record["promotionId"], s.promotion_id,
        "a new record joins the open promotion"
    );
    assert_eq!(record["pointsSnapshot"], 24);
    assert_eq!(s.promotion_status(&app).await, "Ready", "the score was re-checked");

    let deleted = app
        .delete(&format!("{}/{}", s.records(), record["id"]))
        .user(&s.hr)
        .send()
        .await;
    assert_eq!(deleted.status(), 204, "{}", deleted.text());
    assert_eq!(
        s.promotion_status(&app).await,
        "InProgress",
        "Ready is derived and flips back"
    );
}

#[tokio::test]
async fn a_record_planned_through_a_promotion_follows_a_soft_edit_and_is_approved_at_the_new_points() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let s = open_promotion(&app).await;
    let old_activity = create_activity(&app, &s.hr, 10).await;
    let added = ok(
        app.post(&format!("/api/promotions/{}/activities", s.promotion_id))
            .user(&s.hr)
            .json(&json!({ "activityId": old_activity, "note": null }))
            .send()
            .await,
        "plan activity",
    );
    let record_url = format!("{}/{}", s.records(), added["employeeActivityId"]);

    let planned = ok(app.get(&record_url).user(&s.employee()).send().await, "read record");
    assert_eq!(planned["status"], "Planned");
    assert_eq!(planned["promotionId"], s.promotion_id);
    assert_eq!(planned["createdById"], s.hr.id.as_str());
    let by_employee = app.delete(&record_url).user(&s.employee()).send().await;
    assert_eq!(
        by_employee.status(),
        403,
        "HR planned it, so only a manager may delete it"
    );
    assert_eq!(
        error_message(&by_employee),
        "You cannot delete an activity created by another employee."
    );

    let new_version = ok(
        app.put(&format!("/api/activities/{old_activity}"))
            .user(&s.hr)
            .json(&json!({
                "category": "SelfCourses", "name": leohr_testkit::unique("Test course v2"),
                "withinPeriod": "TwelveMonths", "points": 24, "technology": null,
            }))
            .send()
            .await,
        "soft edit",
    );
    let new_activity = new_version["id"].as_i64().unwrap();
    assert_ne!(new_activity, old_activity);
    let moved = ok(app.get(&record_url).user(&s.employee()).send().await, "read record");
    assert_eq!(
        moved["activityId"], new_activity,
        "an open record follows the new version"
    );

    let accomplished_on = days_ago(&app, 3).await;
    ok(
        app.put(&format!("{record_url}/self-report"))
            .user(&s.employee())
            .json(&json!({ "accomplishedOn": accomplished_on, "note": null }))
            .send()
            .await,
        "self-report",
    );
    let approved = ok(
        app.put(&format!("{record_url}/approve"))
            .user(&s.hr)
            .json(&json!({ "accomplishedOn": accomplished_on, "approvedById": null }))
            .send()
            .await,
        "approve",
    );
    assert_eq!(approved["pointsSnapshot"], 24);
    assert_eq!(s.promotion_status(&app).await, "Ready");
}

#[tokio::test]
async fn a_sent_promotion_locks_its_records_and_its_carry_over_clones_stay_out_of_the_employees_list() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let s = open_promotion(&app).await;
    let activity_id = create_activity(&app, &s.hr, 24).await;
    let record = record_approved(&app, &s, activity_id).await;
    let record_id = record["id"].as_i64().unwrap();
    assert_eq!(s.promotion_status(&app).await, "Ready");
    ok(
        app.post(&format!("/api/promotions/{}/send", s.promotion_id))
            .user(&s.hr)
            .json(&json!({}))
            .send()
            .await,
        "send",
    );

    // 24 approved against 20 required: the 4 surplus points are cloned onto the next promotion.
    let sent_id = i32::try_from(s.promotion_id).unwrap();
    let clones: Vec<(i32, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT id, promotion_id, points_snapshot FROM employee_activities
         WHERE employee_id = $1 AND carried_from_promotion_id = $2",
    )
    .bind(&s.employee_id)
    .bind(sent_id)
    .fetch_all(app.db())
    .await
    .unwrap();
    let [(clone_id, clone_promotion, clone_points)] = clones.as_slice() else {
        panic!("expected one carry-over clone: {clones:?}")
    };
    assert_eq!(*clone_points, Some(4));
    let next_promotion = clone_promotion.expect("the clone belongs to the next promotion");
    assert_ne!(next_promotion, sent_id);

    let list = ok(app.get(&s.records()).user(&s.employee()).send().await, "records");
    let ids: Vec<i64> = list
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["id"].as_i64())
        .collect();
    assert_eq!(
        ids,
        vec![record_id],
        "the clone is an accounting artefact, not the employee's record"
    );
    assert_eq!(list[0]["promotionId"], s.promotion_id);
    let clone_read = app.get(&format!("{}/{clone_id}", s.records())).user(&s.hr).send().await;
    assert_eq!(clone_read.status(), 404);

    let edit = app
        .put(&format!("{}/{record_id}", s.records()))
        .user(&s.hr)
        .json(&json!({ "note": "too late" }))
        .send()
        .await;
    assert_eq!(edit.status(), 400);
    assert_eq!(
        error_message(&edit),
        "The activities of a sent promotion can't be changed."
    );
    let delete = app
        .delete(&format!("{}/{record_id}", s.records()))
        .user(&s.hr)
        .send()
        .await;
    assert_eq!(delete.status(), 400);

    // A new record joins the next promotion, never the sent one.
    let planned = ok(
        app.post(&s.records())
            .user(&s.employee())
            .json(&json!({ "activityId": activity_id, "status": "Planned" }))
            .send()
            .await,
        "plan after send",
    );
    assert_eq!(planned["promotionId"], next_promotion);
}
