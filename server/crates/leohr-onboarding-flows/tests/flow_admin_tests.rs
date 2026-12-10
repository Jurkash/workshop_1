//! HR's flow administration: change responsible, warnings (and the warnings port), unassigned tasks and recheck.

mod common;

use chrono::NaiveDate;
use common::*;
use leohr_core::ports::OnboardingFlowWarnings;
use leohr_onboarding_flows::ports::OnboardingFlowWarningsService;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

async fn change_responsible(app: &TestApp, user: &TestUser, flow_id: i64, body: &Value) -> TestResponse {
    app.put(&format!("/api/onboarding/flows/{flow_id}/responsible"))
        .user(user)
        .json(body)
        .send()
        .await
}

fn warning_kinds(flow: &Value) -> Vec<String> {
    flow["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["kind"].as_str().unwrap().to_owned())
        .collect()
}

async fn insert_legacy_flow(
    app: &TestApp,
    responsible_id: &str,
    recorded_position: Option<&str>,
    start: NaiveDate,
) -> i64 {
    let id = sqlx::query_scalar!(
        "INSERT INTO onboarding_flows
             (full_name, employment_type, start_date, responsible_person_id, created_at, probation_months,
              responsible_position)
         VALUES ('Legacy Hire', 'FullTime', $1, $2, now(), 3, $3)
         RETURNING id",
        start,
        responsible_id,
        recorded_position
    )
    .fetch_one(app.db())
    .await
    .unwrap();
    i64::from(id)
}

#[tokio::test]
async fn an_admin_hands_a_flow_over_with_the_not_started_tasks_of_the_new_persons_role() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let successor = add_with_position(&app, RESPONSIBLE_POSITION);
    let flow = flow_with_roles(&app, &admin, &responsible.id, &["hr_assistant", "office_manager"]).await;
    let flow_id = id_of(&flow);

    let as_writer = change_responsible(
        &app,
        &TestUser::onboarding_writer(responsible.id.clone()),
        flow_id,
        &json!({ "responsiblePersonId": successor.id, "reassignNotStartedTasks": true }),
    )
    .await;
    let response = change_responsible(
        &app,
        &admin,
        flow_id,
        &json!({ "responsiblePersonId": successor.id, "reassignNotStartedTasks": true }),
    )
    .await;

    assert_eq!(as_writer.status(), 403);
    assert_eq!(response.status(), 204, "{}", response.text());
    let flow = get_flow(&app, &admin, flow_id).await;
    assert_eq!(flow["responsiblePersonId"], successor.id.as_str());
    assert_eq!(flow["responsiblePersonName"], successor.full_name.as_str());
    let hr_task = task_with_role(&flow, "hr_assistant");
    assert_eq!(hr_task["assigneeId"], successor.id.as_str());
    assert!(task_with_role(&flow, "office_manager")["assigneeId"].is_null());
    let detail = get_task(&app, &admin, id_of(hr_task)).await;
    let entry = &detail["activity"][0];
    assert_eq!(entry["kind"], "AssigneeChanged");
    assert_eq!(entry["fromName"], responsible.full_name.as_str());
    assert_eq!(entry["toName"], successor.full_name.as_str());
}

#[tokio::test]
async fn change_responsible_rejects_the_same_or_a_disallowed_person_and_a_completed_flow() {
    let _serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let outsider = add_with_position(&app, OFFICE_MANAGER);
    let successor = add_with_position(&app, RESPONSIBLE_POSITION);
    let flow = flow_with_roles(&app, &admin, &responsible.id, &["hr_assistant"]).await;
    let flow_id = id_of(&flow);
    let body = |id: &str| json!({ "responsiblePersonId": id, "reassignNotStartedTasks": false });
    let rule = "Responsible person must hold one of the allowed positions, differ from the current one and cannot be the new hire.";

    for person in [&responsible.id, &outsider.id] {
        let response = change_responsible(&app, &admin, flow_id, &body(person)).await;
        assert_eq!(response.status(), 400);
        assert_eq!(error_message(&response), rule);
        assert_eq!(
            response.json_value()["errors"][0]["propertyName"],
            "responsiblePersonId"
        );
    }
    let missing = change_responsible(&app, &admin, flow_id, &json!({})).await;
    assert_eq!(missing.status(), 400);
    assert_eq!(
        missing.json_value()["errors"]["ResponsiblePersonId"][0],
        "The ResponsiblePersonId field is required."
    );
    let unknown = change_responsible(&app, &admin, i64::from(i32::MAX), &body(&successor.id)).await;
    assert_eq!(unknown.status(), 404);

    let task_id = id_of(&tasks(&flow)[0]);
    let done = app
        .put(&format!("/api/onboarding/tasks/{task_id}/done"))
        .user(&TestUser::employee(responsible.id.clone()))
        .send()
        .await;
    assert_eq!(done.status(), 204, "{}", done.text());
    let completed = change_responsible(&app, &admin, flow_id, &body(&successor.id)).await;
    assert_eq!(completed.status(), 400);
    assert_eq!(
        error_message(&completed),
        "The responsible person of a completed flow can't be changed."
    );
    let flow = get_flow(&app, &admin, flow_id).await;
    assert_eq!(flow["status"], "Completed");
    assert!(flow["completedAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(flow["warnings"], json!([]));
}

#[tokio::test]
async fn warnings_flag_the_responsible_person_and_inactive_role_defaults() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let leaver = add_with_position(&app, RESPONSIBLE_POSITION);
    let mover = add_with_position(&app, RESPONSIBLE_POSITION);
    let stayer = add_with_position(&app, OFFICE_MANAGER);
    let fine = add_with_position(&app, RESPONSIBLE_POSITION);
    let left_flow = id_of(&flow_with_roles(&app, &admin, &leaver.id, &["hr_assistant"]).await);
    let moved_flow = id_of(&flow_with_roles(&app, &admin, &mover.id, &["hr_assistant"]).await);
    let fine_flow = id_of(&flow_with_roles(&app, &admin, &fine.id, &["hr_assistant"]).await);
    let not_allowed_flow = insert_legacy_flow(&app, &stayer.id, Some(" office MANAGER "), plus_days(today(), 3)).await;
    let legacy_flow = insert_legacy_flow(&app, &stayer.id, None, plus_days(today(), 3)).await;

    assert_eq!(
        warning_kinds(&get_flow(&app, &admin, fine_flow).await),
        Vec::<String>::new()
    );
    app.employees.deactivate(&leaver.id);
    app.employees.add_with(|e| {
        e.id = mover.id.clone();
        e.full_name = mover.full_name.clone();
        e.last_name = mover.last_name.clone();
        e.position = Some(OFFICE_MANAGER.to_owned());
    });

    assert_eq!(
        warning_kinds(&get_flow(&app, &admin, left_flow).await),
        ["ResponsibleInactive"]
    );
    let moved = get_flow(&app, &admin, moved_flow).await;
    assert_eq!(warning_kinds(&moved), ["ResponsiblePositionChanged"]);
    assert_eq!(moved["responsiblePersonRoleName"], OFFICE_MANAGER);
    for flow_id in [not_allowed_flow, legacy_flow] {
        let flow = get_flow(&app, &admin, flow_id).await;
        assert_eq!(warning_kinds(&flow), ["ResponsiblePositionNotAllowed"]);
        assert_eq!(flow["status"], "Created", "a flow without tasks is not completed");
    }

    let default_leaver = add_with_position(&app, SYSTEM_ADMINISTRATOR);
    set_role_default(app.db(), "system_administrator", Some(&default_leaver.id)).await;
    set_role_default(app.db(), "accountant", Some("not-in-the-directory")).await;
    app.employees.deactivate(&default_leaver.id);
    let fine = get_flow(&app, &admin, fine_flow).await;
    clear_role_defaults(app.db()).await;
    assert_eq!(
        fine["warnings"],
        json!([{ "kind": "RoleDefaultInactive", "roleNames": ["System Administrator", "Assistant accountant"] }])
    );
}

#[tokio::test]
async fn the_warnings_port_counts_running_flows_with_a_warning() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    flow_with_roles(&app, &admin, &responsible.id, &["hr_assistant"]).await;
    let count = || async {
        let mut db = app.db().acquire().await.unwrap();
        OnboardingFlowWarningsService
            .count_flows_with_warnings(&mut db, &app.state.employee_lookup())
            .await
            .unwrap()
    };

    let before = count().await;
    app.employees.deactivate(&responsible.id);
    let after = count().await;

    assert_eq!(after, before + 1);
}

#[tokio::test]
async fn unassigned_tasks_are_listed_until_someone_takes_them() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let flow = flow_with_roles(&app, &admin, &responsible.id, &["office_manager"]).await;
    let task_id = id_of(&tasks(&flow)[0]);
    let office_manager = add_with_position(&app, OFFICE_MANAGER);
    let listed = |body: &Value| {
        body.as_array()
            .unwrap()
            .iter()
            .find(|t| t["taskId"].as_i64() == Some(task_id))
            .cloned()
    };

    let before = app
        .get("/api/onboarding/flows/unassigned-tasks")
        .user(&admin)
        .send()
        .await;
    let assigned = app
        .put(&format!("/api/onboarding/flows/tasks/{task_id}/assignee"))
        .user(&TestUser::onboarding_writer(responsible.id.clone()))
        .json(&json!({ "assigneeId": office_manager.id }))
        .send()
        .await;
    let after = app
        .get("/api/onboarding/flows/unassigned-tasks")
        .user(&admin)
        .send()
        .await;

    assert_eq!(before.status(), 200);
    let entry = listed(&before.json_value()).expect("listed before");
    assert_eq!(entry["responsibleRoleName"], "Office manager");
    assert_eq!(entry["flowId"], id_of(&flow));
    assert_eq!(entry["flowFullName"], "New Hire");
    assert_eq!(entry["phase"], "FirstDay");
    assert_eq!(assigned.status(), 204, "{}", assigned.text());
    assert!(listed(&after.json_value()).is_none());
}

#[tokio::test]
async fn recheck_offers_the_current_role_default_and_applies_only_confirmed_pairs() {
    let _serial = serial().await;
    let app = start().await;
    clear_role_defaults(app.db()).await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let first = id_of(&tasks(&flow_with_roles(&app, &admin, &responsible.id, &["office_manager"]).await)[0]);
    let second = id_of(&tasks(&flow_with_roles(&app, &admin, &responsible.id, &["office_manager"]).await)[0]);
    let office_manager = add_with_position(&app, OFFICE_MANAGER);
    set_role_default(app.db(), "office_manager", Some(&office_manager.id)).await;
    let writer = TestUser::onboarding_writer(responsible.id.clone());

    let preview = app
        .get("/api/onboarding/flows/unassigned-tasks/recheck")
        .user(&writer)
        .send()
        .await;
    let apply = app
        .post("/api/onboarding/flows/unassigned-tasks/recheck")
        .user(&writer)
        .json(&json!({ "assignments": [
            { "taskId": first, "assigneeId": office_manager.id },
            { "taskId": first, "assigneeId": "someone-else" },
            { "taskId": second, "assigneeId": "someone-else" },
        ] }))
        .send()
        .await;
    let empty = app
        .post("/api/onboarding/flows/unassigned-tasks/recheck")
        .user(&writer)
        .json(&json!({ "assignments": [] }))
        .send()
        .await;
    let bad_item = app
        .post("/api/onboarding/flows/unassigned-tasks/recheck")
        .user(&writer)
        .json(&json!({ "assignments": [{ "taskId": 0, "assigneeId": "" }] }))
        .send()
        .await;
    clear_role_defaults(app.db()).await;

    assert_eq!(preview.status(), 200);
    let offered = preview.json_value();
    let offer = offered
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["taskId"].as_i64() == Some(first))
        .expect("first task offered");
    assert_eq!(offer["assigneeId"], office_manager.id.as_str());
    assert_eq!(offer["assigneeName"], office_manager.full_name.as_str());
    assert_eq!(offer["responsibleRoleKey"], "office_manager");
    assert_eq!(apply.status(), 200, "{}", apply.text());
    assert_eq!(apply.json_value(), json!({ "assignedCount": 1 }));
    assert_eq!(
        get_task(&app, &admin, first).await["assigneeId"],
        office_manager.id.as_str()
    );
    assert!(get_task(&app, &admin, second).await["assigneeId"].is_null());
    assert_eq!(empty.status(), 400);
    assert_eq!(
        empty.json_value()["errors"]["Assignments"][0],
        "The field Assignments must be a string or array type with a minimum length of '1'."
    );
    assert_eq!(bad_item.status(), 400);
    let errors = &bad_item.json_value()["errors"];
    assert_eq!(
        errors["Assignments[0].TaskId"][0],
        "The field TaskId must be between 1 and 2147483647."
    );
    assert_eq!(
        errors["Assignments[0].AssigneeId"][0],
        "The AssigneeId field is required."
    );
}
