//! People data written by the promotions slice through the app's real wiring: sending a promotion moves the
//! employee's level start (the `EmployeeLevelStart` port of `leohr-people`), and the sent promotion shows up in the
//! employee's history.
//!
//! Scenario as in `LeoHR.Server.IntegrationTests/Promotions/PromotionScenario.cs`: a Junior .NET employee promoted to
//! Strong Junior, whose criteria leave only the activity score (20) open.

use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

// The tests edit the shared .NET Strong Junior criteria; run them one at a time (as the promotions suite does).
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const TARGET_LEVEL: &str = "Strong Junior";

async fn start() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

fn ok(response: leohr_testkit::TestResponse, what: &str) -> Value {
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

async fn seven_days_ago(app: &TestApp) -> String {
    sqlx::query_scalar::<_, String>("SELECT to_char((now() AT TIME ZONE 'UTC')::date - 7, 'YYYY-MM-DD')")
        .fetch_one(app.db())
        .await
        .unwrap()
}

// Criteria are seeded for every level, so the target level's row is edited in place (same values as the C# scenario,
// so concurrent promotion tests converge on the same row).
async fn set_target_level_criteria(app: &TestApp, hr: &TestUser) {
    let all = ok(
        app.get("/api/promotion-criteria?technology=Dotnet")
            .user(hr)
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
            .user(hr)
            .json(&json!({
                "technology": "Dotnet",
                "seniority": "Junior",
                "subLevel": "Strong",
                "workExperienceFromMonths": null,
                "workExperienceToMonths": null,
                "requiredExperience": null,
                "englishLevel": "IntermediateLow",
                "requiredActivityId": null,
                "keRequired": "None",
                "activitiesScore": 20,
            }))
            .send()
            .await,
        "criteria update",
    );
}

/// Creates a Ready promotion and sends it; returns the promoted employee's id.
async fn send_a_promotion(app: &TestApp) -> String {
    let hr = TestUser::hr_admin(app.employees.add().id);
    set_target_level_criteria(app, &hr).await;
    let employee = app.employees.add_with(|e| {
        e.profile = Some(".NET Developer".into());
        e.seniority = Some("Junior".into());
        e.english_level = Some("Advanced".into());
    });
    let promotion = ok(
        app.post("/api/promotions")
            .user(&hr)
            .json(&json!({
                "employeeId": employee.id,
                "fromRole": "",
                "toRole": TARGET_LEVEL,
                "technology": "Dotnet",
                "promotionHolderId": "",
            }))
            .send()
            .await,
        "create promotion",
    );
    let promotion_id = promotion["id"].as_i64().unwrap();
    let activity = ok(
        app.post("/api/activities")
            .user(&hr)
            .json(&json!({
                "category": "SelfCourses",
                "name": leohr_testkit::unique("Test course"),
                "withinPeriod": "TwelveMonths",
                "points": 24,
                "technology": null,
            }))
            .send()
            .await,
        "create activity",
    );
    let added = ok(
        app.post(&format!("/api/promotions/{promotion_id}/activities"))
            .user(&hr)
            .json(&json!({ "activityId": activity["id"], "note": null }))
            .send()
            .await,
        "plan activity",
    );
    let employee_activity_id = added["employeeActivityId"].as_i64().unwrap();
    let accomplished_on = seven_days_ago(app).await;
    ok(
        app.put(&format!(
            "/api/employees/{}/activities/{employee_activity_id}/self-report",
            employee.id
        ))
        .user(&TestUser::employee(employee.id.clone()))
        .json(&json!({ "accomplishedOn": accomplished_on, "note": null }))
        .send()
        .await,
        "self-report",
    );
    ok(
        app.patch(&format!(
            "/api/promotions/{promotion_id}/activities/{employee_activity_id}/approve"
        ))
        .user(&hr)
        .json(&json!({ "approvedById": null, "accomplishedOn": accomplished_on }))
        .send()
        .await,
        "approve",
    );
    let detail = ok(
        app.get(&format!("/api/promotions/{promotion_id}"))
            .user(&hr)
            .send()
            .await,
        "detail",
    );
    assert_eq!(detail["status"], "Ready", "{detail}");
    ok(
        app.post(&format!("/api/promotions/{promotion_id}/send"))
            .user(&hr)
            .json(&json!({}))
            .send()
            .await,
        "send",
    );
    employee.id
}

#[tokio::test]
async fn sending_a_promotion_moves_the_level_start_to_the_send_moment() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let hr = TestUser::hr_admin("people-reader");
    let employee_id = send_a_promotion(&app).await;

    let employee = ok(
        app.get(&format!("/api/employees/{employee_id}")).user(&hr).send().await,
        "employee",
    );
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT to_char(level_start_date AT TIME ZONE 'UTC', 'YYYY-MM-DD') FROM employee_extensions WHERE employee_id = $1",
    )
    .bind(&employee_id)
    .fetch_one(app.db())
    .await
    .unwrap();
    let today: String = sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD')")
        .fetch_one(app.db())
        .await
        .unwrap();

    // A stored moment is UTC with `Z`; the start-date fallback has no zone.
    let level_start = employee["levelStartDate"].as_str().unwrap();
    assert!(level_start.ends_with('Z'), "{level_start}");
    assert_eq!(stored.as_deref(), Some(today.as_str()));
    assert!(level_start.starts_with(&today), "{level_start}");
}

#[tokio::test]
async fn a_sent_promotion_appears_in_the_employees_history() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let hr = TestUser::hr_admin("people-reader");
    let employee_id = send_a_promotion(&app).await;

    let history = ok(
        app.get(&format!("/api/employees/{employee_id}/history"))
            .user(&hr)
            .send()
            .await,
        "history",
    );

    let promotions: Vec<&Value> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["category"] == "promotion")
        .collect();
    let [promotion] = promotions.as_slice() else {
        panic!("expected one promotion event: {history}")
    };
    let description = promotion["description"].as_str().unwrap();
    assert!(description.starts_with("Promoted: "), "{description}");
    assert!(description.ends_with(&format!("→ {TARGET_LEVEL}")), "{description}");
}

#[tokio::test]
async fn the_people_routes_are_reachable_next_to_the_employee_activity_routes() {
    let _serial = SERIAL.lock().await;
    let app = start().await;
    let hr = TestUser::hr_admin("people-reader");
    let employee = app
        .employees
        .add_with(|e| e.seniority_sub_level = Some("Junior Strong".into()));

    let uris = [
        "/api/employees".to_owned(),
        "/api/employees/search".to_owned(),
        "/api/employees/filter-options".to_owned(),
        "/api/employees/seniorities".to_owned(),
        "/api/employees/projects".to_owned(),
        format!("/api/employees/{}", employee.id),
        format!("/api/employees/{}/history", employee.id),
    ];
    for uri in &uris {
        let response = app.get(uri).user(&hr).send().await;
        assert_eq!(response.status(), 200, "{uri}: {}", response.text());
    }
    let by_id = app
        .get(&format!("/api/employees/{}", employee.id))
        .user(&hr)
        .send()
        .await
        .json_value();
    assert_eq!(by_id["id"], employee.id.as_str());
}
