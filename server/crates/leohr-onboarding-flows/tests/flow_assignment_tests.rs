//! Who may assign a task to whom: the candidate lists and the assign endpoint's checks.

mod common;

use common::*;
use leohr_testkit::TestUser;
use serde_json::{Value, json};

#[tokio::test]
async fn candidate_lists_come_from_the_directory() {
    let _serial = serial().await;
    let app = start().await;
    let writer = TestUser::onboarding_writer(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let office_manager = add_with_position(&app, OFFICE_MANAGER);

    let responsible_candidates = app
        .get("/api/onboarding/flows/responsible-candidates")
        .user(&writer)
        .send()
        .await;
    let office_managers = app
        .get("/api/onboarding/flows/assignee-candidates?roleKey=office_manager")
        .user(&writer)
        .send()
        .await;
    let anyone = app
        .get("/api/onboarding/flows/assignee-candidates")
        .user(&writer)
        .send()
        .await;
    let as_employee = app
        .get("/api/onboarding/flows/responsible-candidates")
        .user(&TestUser::employee("someone"))
        .send()
        .await;

    assert_eq!(responsible_candidates.status(), 200);
    assert_eq!(
        responsible_candidates.json_value(),
        json!([{ "id": responsible.id, "fullName": responsible.full_name, "position": RESPONSIBLE_POSITION }])
    );
    assert_eq!(
        office_managers.json_value(),
        json!([{ "id": office_manager.id, "fullName": office_manager.full_name }])
    );
    assert_eq!(anyone.json_value().as_array().unwrap().len(), 3);
    assert_eq!(as_employee.status(), 403);
}

#[tokio::test]
async fn assigning_checks_the_task_and_the_body() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let flow = flow_with_roles(&app, &admin, &responsible.id, &["hr_assistant"]).await;
    let task_id = id_of(&tasks(&flow)[0]);
    let assign = |task: String, body: Value| {
        let app = &app;
        let admin = &admin;
        async move {
            app.put(&format!("/api/onboarding/flows/tasks/{task}/assignee"))
                .user(admin)
                .json(&body)
                .send()
                .await
        }
    };

    let same = assign(task_id.to_string(), json!({ "assigneeId": responsible.id })).await;
    let unknown = assign(i32::MAX.to_string(), json!({ "assigneeId": responsible.id })).await;
    let not_a_number = assign("abc".to_owned(), json!({ "assigneeId": responsible.id })).await;
    let missing = assign(task_id.to_string(), json!({})).await;

    assert_eq!(same.status(), 204, "the current assignee is a no-op");
    assert_eq!(get_task(&app, &admin, task_id).await["activity"], json!([]));
    assert_eq!(unknown.status(), 404);
    assert_eq!(
        error_message(&unknown),
        format!("Onboarding task with id {} not found.", i32::MAX)
    );
    assert_eq!(not_a_number.status(), 404);
    assert_eq!(missing.status(), 400);
    assert_eq!(
        missing.json_value()["errors"]["AssigneeId"][0],
        "The AssigneeId field is required."
    );
}
