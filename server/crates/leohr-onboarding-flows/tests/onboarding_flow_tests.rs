//! Port of `LeoHR.Server.IntegrationTests/Onboarding/OnboardingFlowTests.cs`: task generation assigns the role holder
//! or the role default, and who may (re)assign a task.

mod common;

use common::*;
use leohr_core::employees::ApiEmployee;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};
use tokio::sync::MutexGuard;

// A type with three templates: one for the responsible person's own role, one for a role with a default
// employee, and one for a role with no default.
struct Scenario {
    app: TestApp,
    admin: TestUser,
    flow: Value,
    responsible: ApiEmployee,
    office_manager_default: ApiEmployee,
    responsible_client: TestUser,
    other_writer_client: TestUser,
    _serial: MutexGuard<'static, ()>,
}

impl Scenario {
    fn task(&self, role_key: &str) -> &Value {
        task_with_role(&self.flow, role_key)
    }

    fn task_id(&self, role_key: &str) -> i64 {
        id_of(self.task(role_key))
    }
}

async fn create_scenario(office_manager_default_inactive: bool) -> Scenario {
    let serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let other_writer = add_with_position(&app, RESPONSIBLE_POSITION);
    let office_manager_default = add_with_position(&app, OFFICE_MANAGER);

    set_role_default(app.db(), "office_manager", Some(&office_manager_default.id)).await;
    set_role_default(app.db(), "system_administrator", None).await;
    if office_manager_default_inactive {
        app.employees.deactivate(&office_manager_default.id);
    }

    let mut template_ids = Vec::new();
    for role in ["hr_assistant", "office_manager", "system_administrator"] {
        template_ids.push(create_template(app.db(), &TemplateSpec::for_role(Some(role))).await.id);
    }
    let type_id = create_type_of(app.db(), &template_ids).await;
    let flow = create_flow(&app, &admin, type_id, &responsible.id, plus_days(today(), 14)).await;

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

async fn assign(app: &TestApp, user: &TestUser, task_id: i64, assignee_id: &str) -> TestResponse {
    app.put(&format!("/api/onboarding/flows/tasks/{task_id}/assignee"))
        .user(user)
        .json(&json!({ "assigneeId": assignee_id }))
        .send()
        .await
}

#[tokio::test]
async fn a_new_flow_gets_a_task_per_template_assigned_to_the_role_holder_or_left_empty() {
    let s = create_scenario(false).await;

    assert_eq!(tasks(&s.flow).len(), 3);
    assert_eq!(s.task("hr_assistant")["assigneeId"], s.responsible.id.as_str());
    assert_eq!(
        s.task("office_manager")["assigneeId"],
        s.office_manager_default.id.as_str()
    );
    assert!(s.task("system_administrator")["assigneeId"].is_null());
    assert!(tasks(&s.flow).iter().all(|t| t["status"] == "NotStarted"));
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
    set_role_default(s.app.db(), "system_administrator", Some(&sys_admin.id)).await;
    s.app.employees.deactivate(&sys_admin.id);

    let response = s
        .app
        .get("/api/onboarding/flows/unassigned-tasks/recheck")
        .user(&s.admin)
        .send()
        .await;

    assert_eq!(response.status(), 200);
    let offered = response.json_value();
    let task_id = s.task_id("system_administrator");
    assert!(
        offered
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["taskId"].as_i64() != Some(task_id))
    );
}

#[tokio::test]
async fn any_onboarding_writer_can_fill_an_empty_assignee() {
    let s = create_scenario(false).await;
    let sys_admin = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);

    let response = assign(
        &s.app,
        &s.other_writer_client,
        s.task_id("system_administrator"),
        &sys_admin.id,
    )
    .await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let flow = get_flow(&s.app, &s.admin, id_of(&s.flow)).await;
    assert_eq!(
        task_with_role(&flow, "system_administrator")["assigneeId"],
        sys_admin.id.as_str()
    );
}

#[tokio::test]
async fn a_writer_who_is_not_the_flows_responsible_person_cannot_replace_an_assignee() {
    let s = create_scenario(false).await;
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = assign(
        &s.app,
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
    let started = s
        .app
        .post(&format!("/api/onboarding/tasks/{task_id}/start"))
        .user(&TestUser::employee(s.office_manager_default.id.clone()))
        .send()
        .await;
    assert_eq!(started.status(), 204, "{}", started.text());
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = assign(&s.app, &s.responsible_client, task_id, &other_office_manager.id).await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let flow = get_flow(&s.app, &s.admin, id_of(&s.flow)).await;
    let task = tasks(&flow).iter().find(|t| id_of(t) == task_id).unwrap();
    assert_eq!(task["assigneeId"], other_office_manager.id.as_str());
    assert_eq!(task["status"], "NotStarted");
}

#[tokio::test]
async fn a_task_can_only_go_to_someone_who_holds_its_role() {
    let s = create_scenario(false).await;
    let not_an_office_manager = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);

    let response = assign(
        &s.app,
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
    let done = s
        .app
        .put(&format!("/api/onboarding/tasks/{task_id}/done"))
        .user(&TestUser::employee(s.office_manager_default.id.clone()))
        .send()
        .await;
    assert_eq!(done.status(), 204, "{}", done.text());
    let other_office_manager = add_with_position(&s.app, OFFICE_MANAGER);

    let response = assign(&s.app, &s.admin, task_id, &other_office_manager.id).await;

    assert_eq!(response.status(), 400);
}
