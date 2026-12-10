//! Onboarding setup against the full app, where it meets the flows crate: a type's flow count, the
//! `DuplicateHandlingTests` onboarding-type case, deleting a template with running flows and the real flow-warning
//! port behind the responsible-positions page.

use leohr_testkit::{TestApp, TestUser, unique};
use serde_json::{Value, json};

// "HR Assistant" is the seeded allowed position for a flow's responsible person.
const RESPONSIBLE_POSITION: &str = "HR Assistant";

async fn app() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

fn admin(app: &TestApp) -> TestUser {
    TestUser::onboarding_admin(app.employees.add().id)
}

fn id_of(value: &Value) -> i64 {
    value["id"].as_i64().unwrap_or_default()
}

/// `yyyy-MM-dd`, `days` from today (UTC); far enough ahead that no other test's flows share the dates.
fn date_in_days(days: i64) -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = i64::try_from(seconds / 86_400).unwrap_or_default() + days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

async fn create_template(app: &TestApp, admin: &TestUser, role_key: Option<&str>) -> i64 {
    let milestones = app
        .get("/api/onboarding/templates/milestones")
        .user(admin)
        .send()
        .await
        .json_value();
    let request = json!({
        "title": unique("Test task"),
        "phase": "FirstDay",
        "milestoneId": milestones[0]["id"],
        "responsibleRoleKey": role_key,
        "description": null,
        "dueOffsetDays": 0,
        "dueDirection": "After",
        "dueAnchor": "StartDate",
        "appliesTo": "AllHires",
        "suggestedFor": null,
        "fields": null,
    });
    let response = app
        .post("/api/onboarding/templates")
        .user(admin)
        .json(&request)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    id_of(&response.json_value())
}

fn type_request(name: &str, template_ids: &[i64]) -> Value {
    let templates: Vec<Value> = template_ids
        .iter()
        .map(|id| json!({ "templateId": id, "isEnabled": true }))
        .collect();
    json!({ "name": name, "description": null, "isArchived": false, "templates": templates })
}

async fn create_type(app: &TestApp, admin: &TestUser, template_ids: &[i64]) -> i64 {
    let request = type_request(&unique("Test type"), template_ids);
    let response = app
        .post("/api/onboarding/types")
        .user(admin)
        .json(&request)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    id_of(&response.json_value())
}

async fn create_flow(app: &TestApp, admin: &TestUser, type_id: i64, responsible_id: &str, start_date: &str) -> Value {
    let request = json!({
        "fullName": "New Hire",
        "position": null,
        "employmentType": "FullTime",
        "startDate": start_date,
        "level": null,
        "responsiblePersonId": responsible_id,
        "onboardingTypeId": type_id,
        "optionalTemplateIds": null,
    });
    let response = app
        .post("/api/onboarding/flows")
        .user(admin)
        .json(&request)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

#[tokio::test]
async fn a_second_onboarding_type_with_the_same_name_is_a_409() {
    let app = app().await;
    let admin = admin(&app);
    let template = create_template(&app, &admin, None).await;
    let name = unique("Test type");
    let first = app
        .post("/api/onboarding/types")
        .user(&admin)
        .json(&type_request(&name, &[template]))
        .send()
        .await;
    assert_eq!(first.status(), 200, "{}", first.text());

    let second = app
        .post("/api/onboarding/types")
        .user(&admin)
        .json(&type_request(&name.to_uppercase(), &[template]))
        .send()
        .await;

    assert_eq!(second.status(), 409);
    assert_eq!(second.json_value()["errors"][0]["errorCode"], "DUPLICATE_RESOURCE");
}

#[tokio::test]
async fn a_type_counts_the_flows_created_from_it() {
    let app = app().await;
    let admin = admin(&app);
    let responsible = app
        .employees
        .add_with(|e| e.position = Some(RESPONSIBLE_POSITION.to_owned()));
    let template = create_template(&app, &admin, Some("hr_assistant")).await;
    let type_id = create_type(&app, &admin, &[template]).await;
    let other_type = create_type(&app, &admin, &[template]).await;
    create_flow(&app, &admin, type_id, &responsible.id, &date_in_days(210)).await;
    create_flow(&app, &admin, type_id, &responsible.id, &date_in_days(220)).await;
    create_flow(&app, &admin, other_type, &responsible.id, &date_in_days(215)).await;

    let types = app.get("/api/onboarding/types").user(&admin).send().await.json_value();

    let flow_count = |id: i64| {
        types["types"]
            .as_array()
            .and_then(|all| all.iter().find(|t| id_of(t) == id))
            .map(|t| t["flowCount"].clone())
            .unwrap_or_default()
    };
    assert_eq!(flow_count(type_id), 2);
    assert_eq!(flow_count(other_type), 1);
}

#[tokio::test]
async fn deleting_a_template_keeps_the_tasks_of_running_flows() {
    let app = app().await;
    let admin = admin(&app);
    let responsible = app
        .employees
        .add_with(|e| e.position = Some(RESPONSIBLE_POSITION.to_owned()));
    let template = create_template(&app, &admin, Some("hr_assistant")).await;
    let type_id = create_type(&app, &admin, &[template]).await;
    let flow = create_flow(&app, &admin, type_id, &responsible.id, &date_in_days(230)).await;
    let title = flow["tasks"][0]["title"].clone();

    let deleted = app
        .delete(&format!("/api/onboarding/templates/{template}"))
        .user(&admin)
        .send()
        .await;

    assert_eq!(deleted.status(), 204, "{}", deleted.text());
    let after = app
        .get(&format!("/api/onboarding/flows/{}", id_of(&flow)))
        .user(&admin)
        .send()
        .await;
    assert_eq!(after.status(), 200, "{}", after.text());
    let after = after.json_value();
    assert_eq!(after["tasks"].as_array().map(Vec::len), Some(1));
    assert_eq!(after["tasks"][0]["title"], title);
    assert_eq!(
        after["onboardingTypeIsArchived"], true,
        "the type lost its only template"
    );
}

#[tokio::test]
async fn responsible_positions_count_flows_with_warnings_through_the_flows_crate() {
    let app = app().await;
    let admin = admin(&app);

    let positions = app
        .get("/api/onboarding/settings/responsible-positions")
        .user(&admin)
        .send()
        .await;

    assert_eq!(positions.status(), 200, "{}", positions.text());
    assert!(
        positions.json_value()["flowsWithWarningsCount"]
            .as_i64()
            .is_some_and(|n| n >= 0)
    );
}
