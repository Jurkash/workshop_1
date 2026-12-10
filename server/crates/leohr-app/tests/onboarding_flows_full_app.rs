//! `OnboardingFlowTests.cs` against the full app: the scenario is seeded through the real settings, templates and
//! types endpoints (C# `OnboardingSetup`), so the flows crate meets the setup crate's candidates port.

use leohr_testkit::{TestApp, TestResponse, TestUser, unique};
use serde_json::{Value, json};
use tokio::sync::{Mutex, MutexGuard};

// "HR Assistant" is the seeded allowed position for a flow's responsible person.
const RESPONSIBLE_POSITION: &str = "HR Assistant";
const OFFICE_MANAGER: &str = "Office manager";
const SYSTEM_ADMINISTRATOR: &str = "System Administrator";

// Role defaults are global rows, so the scenarios of this binary run one at a time (C# runs them in one collection).
static SERIAL: Mutex<()> = Mutex::const_new(());

async fn app() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

fn id_of(value: &Value) -> i64 {
    value["id"].as_i64().unwrap_or_default()
}

/// `yyyy-MM-dd`, `days` from today (UTC).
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

fn add_with_position(app: &TestApp, position: &str) -> leohr_core::employees::ApiEmployee {
    app.employees.add_with(|e| e.position = Some(position.to_owned()))
}

async fn ok(response: TestResponse, expected: u16) -> Value {
    assert_eq!(response.status(), expected, "{}", response.text());
    if expected == 204 {
        Value::Null
    } else {
        response.json_value()
    }
}

/// C# `OnboardingSetup.CreateTemplate`.
async fn create_template(app: &TestApp, admin: &TestUser, role_key: &str) -> i64 {
    let milestones = ok(
        app.get("/api/onboarding/templates/milestones").user(admin).send().await,
        200,
    )
    .await;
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
    id_of(
        &ok(
            app.post("/api/onboarding/templates")
                .user(admin)
                .json(&request)
                .send()
                .await,
            200,
        )
        .await,
    )
}

async fn set_role_defaults(app: &TestApp, admin: &TestUser, mappings: Value) {
    let response = app
        .put("/api/onboarding/settings/responsible-roles")
        .user(admin)
        .json(&json!({ "mappings": mappings }))
        .send()
        .await;
    assert!(response.status() < 300, "{}", response.text());
}

struct Scenario {
    app: TestApp,
    admin: TestUser,
    flow: Value,
    responsible: leohr_core::employees::ApiEmployee,
    office_manager_default: leohr_core::employees::ApiEmployee,
    responsible_client: TestUser,
    other_writer_client: TestUser,
    _serial: MutexGuard<'static, ()>,
}

impl Scenario {
    fn task(&self, role_key: &str) -> &Value {
        let tasks: Vec<&Value> = self.flow["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t["responsibleRoleKey"] == role_key)
            .collect();
        assert_eq!(tasks.len(), 1, "one {role_key} task");
        tasks[0]
    }

    fn task_id(&self, role_key: &str) -> i64 {
        id_of(self.task(role_key))
    }

    async fn get_flow(&self) -> Value {
        let url = format!("/api/onboarding/flows/{}", id_of(&self.flow));
        ok(self.app.get(&url).user(&self.admin).send().await, 200).await
    }

    async fn assign(&self, user: &TestUser, task_id: i64, assignee_id: &str) -> TestResponse {
        self.app
            .put(&format!("/api/onboarding/flows/tasks/{task_id}/assignee"))
            .user(user)
            .json(&json!({ "assigneeId": assignee_id }))
            .send()
            .await
    }
}

// A type with three templates: one for the responsible person's own role, one for a role with a default
// employee, and one for a role with no default.
async fn create_scenario(office_manager_default_inactive: bool) -> Scenario {
    let serial = SERIAL.lock().await;
    let app = app().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let other_writer = add_with_position(&app, RESPONSIBLE_POSITION);
    let office_manager_default = add_with_position(&app, OFFICE_MANAGER);
    set_role_defaults(
        &app,
        &admin,
        json!([
            { "roleKey": "office_manager", "defaultEmployeeId": office_manager_default.id },
            { "roleKey": "system_administrator", "defaultEmployeeId": null },
        ]),
    )
    .await;
    if office_manager_default_inactive {
        app.employees.deactivate(&office_manager_default.id);
    }
    let mut templates = Vec::new();
    for role in ["hr_assistant", "office_manager", "system_administrator"] {
        templates.push(json!({ "templateId": create_template(&app, &admin, role).await, "isEnabled": true }));
    }
    let type_request =
        json!({ "name": unique("Test type"), "description": null, "isArchived": false, "templates": templates });
    let onboarding_type = ok(
        app.post("/api/onboarding/types")
            .user(&admin)
            .json(&type_request)
            .send()
            .await,
        200,
    )
    .await;
    let flow_request = json!({
        "fullName": "New Hire", "position": null, "employmentType": "FullTime", "startDate": date_in_days(14),
        "level": null, "responsiblePersonId": responsible.id, "onboardingTypeId": id_of(&onboarding_type),
        "optionalTemplateIds": null,
    });
    let flow = ok(
        app.post("/api/onboarding/flows")
            .user(&admin)
            .json(&flow_request)
            .send()
            .await,
        200,
    )
    .await;
    Scenario {
        responsible_client: TestUser::onboarding_writer(responsible.id.clone()),
        other_writer_client: TestUser::onboarding_writer(other_writer.id),
        app,
        admin,
        flow,
        responsible,
        office_manager_default,
        _serial: serial,
    }
}

#[tokio::test]
async fn a_new_flow_gets_a_task_per_template_assigned_to_the_role_holder_or_left_empty() {
    let s = create_scenario(false).await;

    assert_eq!(s.flow["tasks"].as_array().map(Vec::len), Some(3));
    assert_eq!(s.task("hr_assistant")["assigneeId"], s.responsible.id.as_str());
    assert_eq!(
        s.task("office_manager")["assigneeId"],
        s.office_manager_default.id.as_str()
    );
    assert!(s.task("system_administrator")["assigneeId"].is_null());
    assert!(
        s.flow["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|t| t["status"] == "NotStarted")
    );
}

#[tokio::test]
async fn a_role_whose_default_person_is_inactive_leaves_its_task_unassigned() {
    let s = create_scenario(true).await;

    assert!(s.task("office_manager")["assigneeId"].is_null());
}

#[tokio::test]
async fn recheck_does_not_offer_an_unassigned_task_to_an_inactive_role_default() {
    let s = create_scenario(false).await;
    let sys_admin = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);
    set_role_defaults(
        &s.app,
        &s.admin,
        json!([{ "roleKey": "system_administrator", "defaultEmployeeId": sys_admin.id }]),
    )
    .await;
    s.app.employees.deactivate(&sys_admin.id);

    let offered = ok(
        s.app
            .get("/api/onboarding/flows/unassigned-tasks/recheck")
            .user(&s.admin)
            .send()
            .await,
        200,
    )
    .await;

    let task_id = s.task_id("system_administrator");
    assert!(
        offered
            .as_array()
            .into_iter()
            .flatten()
            .all(|a| a["taskId"].as_i64() != Some(task_id))
    );
}

#[tokio::test]
async fn any_onboarding_writer_can_fill_an_empty_assignee() {
    let s = create_scenario(false).await;
    let sys_admin = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);

    let response = s
        .assign(&s.other_writer_client, s.task_id("system_administrator"), &sys_admin.id)
        .await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let flow = s.get_flow().await;
    let task = flow["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["responsibleRoleKey"] == "system_administrator");
    assert_eq!(task.map(|t| t["assigneeId"].clone()), Some(json!(sys_admin.id)));
}

#[tokio::test]
async fn a_writer_who_is_not_the_flows_responsible_person_cannot_replace_an_assignee() {
    let s = create_scenario(false).await;
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = s
        .assign(
            &s.other_writer_client,
            s.task_id("office_manager"),
            &other_office_manager.id,
        )
        .await;

    assert_eq!(response.status(), 403);
}

#[tokio::test]
async fn the_responsible_person_replacing_an_assignee_resets_a_started_task_to_not_started() {
    let s = create_scenario(false).await;
    let task_id = s.task_id("office_manager");
    let assignee = TestUser::employee(s.office_manager_default.id.clone());
    ok(
        s.app
            .post(&format!("/api/onboarding/tasks/{task_id}/start"))
            .user(&assignee)
            .send()
            .await,
        204,
    )
    .await;
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = s.assign(&s.responsible_client, task_id, &other_office_manager.id).await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let flow = s.get_flow().await;
    let task = flow["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| id_of(t) == task_id);
    assert_eq!(
        task.map(|t| t["assigneeId"].clone()),
        Some(json!(other_office_manager.id))
    );
    assert_eq!(task.map(|t| t["status"].clone()), Some(json!("NotStarted")));
}

#[tokio::test]
async fn a_task_can_only_go_to_someone_who_holds_its_role() {
    let s = create_scenario(false).await;
    let not_an_office_manager = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);

    let response = s
        .assign(
            &s.responsible_client,
            s.task_id("office_manager"),
            &not_an_office_manager.id,
        )
        .await;

    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn a_done_task_cannot_be_reassigned_even_by_an_admin() {
    let s = create_scenario(false).await;
    let task_id = s.task_id("office_manager");
    let assignee = TestUser::employee(s.office_manager_default.id.clone());
    ok(
        s.app
            .put(&format!("/api/onboarding/tasks/{task_id}/done"))
            .user(&assignee)
            .send()
            .await,
        204,
    )
    .await;
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = s.assign(&s.admin, task_id, &other_office_manager.id).await;

    assert_eq!(response.status(), 400);
}
