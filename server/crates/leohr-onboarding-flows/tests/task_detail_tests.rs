//! The task page: access, field values (notes, checklists, person pickers), the activity log and the status
//! lifecycle (start, undo start, done, reopen).

mod common;

use common::scenario::TaskScenario;
use common::*;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

async fn patch_fields(app: &TestApp, user: &TestUser, task_id: i64, fields: Value) -> TestResponse {
    app.patch(&format!("/api/onboarding/tasks/{task_id}/fields"))
        .user(user)
        .json(&json!({ "fields": fields }))
        .send()
        .await
}

async fn transition(app: &TestApp, user: &TestUser, task_id: i64, action: &str) -> TestResponse {
    let url = format!("/api/onboarding/tasks/{task_id}/{action}");
    let request = if action == "done" {
        app.put(&url)
    } else {
        app.post(&url)
    };
    request.user(user).send().await
}

fn activity_kinds(task: &Value) -> Vec<&str> {
    task["activity"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["kind"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_task_page_shows_the_fields_and_what_the_caller_may_do() {
    let s = TaskScenario::create().await;
    let url = format!("/api/onboarding/tasks/{}", s.fields_task);

    let as_assignee = get_task(&s.app, &s.office_manager_user(), s.fields_task).await;
    let as_responsible = get_task(&s.app, &s.responsible_user(), s.fields_task).await;
    let as_admin = get_task(&s.app, &s.admin, s.fields_task).await;
    let other_writer = TestUser::onboarding_writer(s.app.employees.add().id);
    let as_other_writer = s.app.get(&url).user(&other_writer).send().await;
    let as_stranger = s.app.get(&url).user(&TestUser::employee("nobody")).send().await;
    let anonymous = s.app.get(&url).send().await;
    let unknown = s
        .app
        .get(&format!("/api/onboarding/tasks/{}", i32::MAX))
        .user(&s.admin)
        .send()
        .await;

    assert_eq!(as_assignee["title"], s.fields_template.title.as_str());
    assert_eq!(as_assignee["status"], "NotStarted");
    assert_eq!(as_assignee["flowId"], s.flow["id"]);
    assert_eq!(as_assignee["flowFullName"], "New Hire");
    assert_eq!(as_assignee["assigneeName"], s.office_manager.full_name.as_str());
    assert_eq!(as_assignee["responsibleRoleKey"], "office_manager");
    assert_eq!(as_assignee["responsibleRoleName"], "Office manager");
    assert_eq!(as_assignee["milestoneName"], "Preboarding");
    let flags = |t: &Value| {
        (
            t["isAssignedToMe"].clone(),
            t["canEdit"].clone(),
            t["canChangeAssignee"].clone(),
        )
    };
    assert_eq!(flags(&as_assignee), (json!(true), json!(true), json!(false)));
    assert_eq!(flags(&as_responsible), (json!(false), json!(false), json!(true)));
    assert_eq!(flags(&as_admin), (json!(false), json!(true), json!(true)));
    let fields = as_assignee["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0]["fieldType"], "Note");
    assert_eq!(fields[0]["hint"], "A hint");
    assert!(fields[0]["noteValue"].is_null());
    assert_eq!(fields[1]["fieldType"], "Checklist");
    let items: Vec<(Value, Value)> = fields[1]["checklistItems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["text"].clone(), i["isChecked"].clone()))
        .collect();
    assert_eq!(
        items,
        [(json!("Unbox"), json!(false)), (json!("Install"), json!(false))]
    );
    assert_eq!(fields[2]["fieldType"], "EmployeePicker");
    assert_eq!(fields[2]["personRestrictionKey"], SYSTEM_ADMINISTRATOR);
    assert_eq!(fields[2]["personRestrictionLabel"], SYSTEM_ADMINISTRATOR);
    assert_eq!(as_assignee["activity"], json!([]));
    assert_eq!(as_other_writer.status(), 403);
    assert_eq!(error_message(&as_other_writer), "You don't have access to this task.");
    assert_eq!(as_stranger.status(), 403);
    assert_eq!(anonymous.status(), 401);
    assert_eq!(unknown.status(), 404);
    assert_eq!(
        error_message(&unknown),
        format!("Onboarding task with id {} not found.", i32::MAX)
    );
}

#[tokio::test]
async fn field_values_are_saved_and_a_field_edit_is_logged_once_per_session() {
    let s = TaskScenario::create().await;
    let user = s.office_manager_user();
    let (ids, items) = s.field_ids().await;
    let second_sysadmin = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);

    let saved = patch_fields(
        &s.app,
        &user,
        s.fields_task,
        json!([
            { "fieldId": ids[0], "noteValue": "SN-1" },
            { "fieldId": ids[1], "checkedItemIds": [items[0], items[0]] },
            { "fieldId": ids[2], "personId": s.sysadmin.id },
        ]),
    )
    .await;
    let same_field_again = patch_fields(
        &s.app,
        &user,
        s.fields_task,
        json!([{ "fieldId": ids[2], "personId": second_sysadmin.id }]),
    )
    .await;
    let other_changes = patch_fields(
        &s.app,
        &user,
        s.fields_task,
        json!([
            { "fieldId": ids[0], "noteValue": "   " },
            { "fieldId": ids[1], "checkedItemIds": [items[1]] },
        ]),
    )
    .await;

    for response in [saved, same_field_again, other_changes] {
        assert_eq!(response.status(), 204, "{}", response.text());
    }
    let task = get_task(&s.app, &user, s.fields_task).await;
    let fields = task["fields"].as_array().unwrap();
    assert!(fields[0]["noteValue"].is_null(), "a blank note is cleared");
    let checked: Vec<&Value> = fields[1]["checklistItems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["isChecked"])
        .collect();
    assert_eq!(checked, [&json!(false), &json!(true)]);
    assert_eq!(fields[2]["personId"], second_sysadmin.id.as_str());
    assert_eq!(fields[2]["personName"], second_sysadmin.full_name.as_str());
    assert_eq!(task["status"], "NotStarted", "editing fields doesn't start the task");
    let log: Vec<(Value, Value, Value)> = task["activity"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["kind"].clone(),
                a["fieldLabel"].clone(),
                a["checklistItemText"].clone(),
            )
        })
        .collect();
    assert_eq!(
        log,
        [
            (json!("ChecklistItemChecked"), json!("Steps"), json!("Install")),
            (json!("ChecklistItemUnchecked"), json!("Steps"), json!("Unbox")),
            (json!("FieldChanged"), json!("Serial number"), Value::Null),
            (json!("FieldChanged"), json!("Buddy"), Value::Null),
            (json!("ChecklistItemChecked"), json!("Steps"), json!("Unbox")),
            (json!("FieldChanged"), json!("Serial number"), Value::Null),
        ]
    );
    assert_eq!(task["activity"][0]["actorName"], s.office_manager.full_name.as_str());
    assert!(task["activity"][0]["at"].as_str().unwrap().ends_with('Z'));
}

#[tokio::test]
async fn invalid_field_values_change_nothing() {
    let s = TaskScenario::create().await;
    let user = s.office_manager_user();
    let (ids, _) = s.field_ids().await;
    let leaver = add_with_position(&s.app, SYSTEM_ADMINISTRATOR);
    s.app.employees.deactivate(&leaver.id);
    let with_note = |field: Value| json!([{ "fieldId": ids[0], "noteValue": "kept?" }, field]);

    let cases = [
        (
            with_note(json!({ "fieldId": ids[2], "personId": leaver.id })),
            "Person was not found.",
            "personId",
        ),
        (
            with_note(json!({ "fieldId": ids[2], "personId": s.office_manager.id })),
            "This person cannot be picked: System Administrator only.",
            "personId",
        ),
        (
            with_note(json!({ "fieldId": ids[1], "checkedItemIds": [i32::MAX] })),
            "Checked items must belong to this field.",
            "checkedItemIds",
        ),
    ];
    for (fields, message, property) in cases {
        let response = patch_fields(&s.app, &user, s.fields_task, fields).await;
        assert_eq!(response.status(), 400, "{message}: {}", response.text());
        assert_eq!(error_message(&response), message);
        assert_eq!(response.json_value()["errors"][0]["propertyName"], property);
    }
    let unknown_field = patch_fields(&s.app, &user, s.fields_task, with_note(json!({ "fieldId": i32::MAX }))).await;
    let too_long = patch_fields(
        &s.app,
        &user,
        s.fields_task,
        json!([{ "fieldId": ids[0], "noteValue": "x".repeat(4001) }]),
    )
    .await;
    let missing = s
        .app
        .patch(&format!("/api/onboarding/tasks/{}/fields", s.fields_task))
        .user(&user)
        .json(&json!({}))
        .send()
        .await;
    let not_the_assignee = patch_fields(&s.app, &s.responsible_user(), s.fields_task, json!([])).await;

    assert_eq!(unknown_field.status(), 404);
    assert_eq!(
        error_message(&unknown_field),
        format!("Task field with id {} not found.", i32::MAX)
    );
    assert_eq!(too_long.status(), 400);
    assert_eq!(
        too_long.json_value()["errors"]["Fields[0].NoteValue"][0],
        "The field NoteValue must be a string or array type with a maximum length of '4000'."
    );
    assert_eq!(missing.status(), 400);
    assert_eq!(
        missing.json_value()["errors"]["Fields"][0],
        "The Fields field is required."
    );
    assert_eq!(not_the_assignee.status(), 403);
    assert_eq!(
        error_message(&not_the_assignee),
        "Only the task's assignee or an Admin can update this task."
    );
    let task = get_task(&s.app, &user, s.fields_task).await;
    assert!(task["fields"][0]["noteValue"].is_null(), "nothing saved: {task}");
    assert_eq!(task["activity"], json!([]));
}

#[tokio::test]
async fn a_task_goes_through_start_undo_done_and_reopen() {
    let s = TaskScenario::create().await;
    let user = s.office_manager_user();
    let task = s.plain_task;
    let status = || async { get_task(&s.app, &s.admin, task).await["status"].clone() };
    let expect = |response: TestResponse, code: u16, message: &str| {
        assert_eq!(response.status(), code, "{}", response.text());
        if !message.is_empty() {
            assert_eq!(error_message(&response), message);
        }
    };

    expect(
        transition(&s.app, &user, task, "reopen").await,
        400,
        "Only a completed task can be reopened.",
    );
    expect(transition(&s.app, &user, task, "start").await, 204, "");
    expect(transition(&s.app, &user, task, "start").await, 204, "");
    assert_eq!(status().await, "InProgress");
    expect(transition(&s.app, &user, task, "undo-start").await, 204, "");
    expect(transition(&s.app, &user, task, "undo-start").await, 204, "");
    assert_eq!(status().await, "NotStarted");
    expect(transition(&s.app, &user, task, "done").await, 204, "");
    expect(transition(&s.app, &user, task, "done").await, 204, "");
    assert_eq!(status().await, "Done");
    expect(
        transition(&s.app, &user, task, "start").await,
        400,
        "A completed task can't be started.",
    );
    expect(
        transition(&s.app, &user, task, "undo-start").await,
        400,
        "A completed task can't be un-started.",
    );
    expect(
        patch_fields(&s.app, &user, task, json!([])).await,
        400,
        "Reopen the task to change its fields.",
    );
    let done = get_task(&s.app, &s.admin, task).await;
    assert_eq!(done["canChangeAssignee"], false, "a done task keeps its assignee");
    expect(transition(&s.app, &user, task, "reopen").await, 204, "");

    let reopened = get_task(&s.app, &user, task).await;
    assert_eq!(reopened["status"], "InProgress", "a reopened task counts as started");
    assert_eq!(
        activity_kinds(&reopened),
        ["Reopened", "Completed", "StartUndone", "Started"]
    );
    assert_eq!(
        reopened["activity"][0]["actorName"],
        s.office_manager.full_name.as_str()
    );
}

#[tokio::test]
async fn a_task_with_fields_is_done_only_when_every_field_is_filled() {
    let s = TaskScenario::create().await;
    let user = s.office_manager_user();
    let (ids, items) = s.field_ids().await;

    let too_early = transition(&s.app, &user, s.fields_task, "done").await;
    let filled = patch_fields(
        &s.app,
        &user,
        s.fields_task,
        json!([
            { "fieldId": ids[0], "noteValue": "SN-1" },
            { "fieldId": ids[1], "checkedItemIds": items },
            { "fieldId": ids[2], "personId": s.sysadmin.id },
        ]),
    )
    .await;
    let done = transition(&s.app, &user, s.fields_task, "done").await;

    assert_eq!(too_early.status(), 400);
    assert_eq!(
        error_message(&too_early),
        "Fill every field and tick every checklist item to complete this task."
    );
    assert_eq!(filled.status(), 204, "{}", filled.text());
    assert_eq!(done.status(), 204, "{}", done.text());
    let flow = get_flow(&s.app, &s.admin, id_of(&s.flow)).await;
    let task = tasks(&flow).iter().find(|t| id_of(t) == s.fields_task).unwrap();
    assert_eq!(task["status"], "Done");
    assert_eq!(flow["status"], "Created", "other tasks are still open");
}

#[tokio::test]
async fn only_the_assignee_or_an_admin_changes_a_task_and_it_needs_an_owner() {
    let s = TaskScenario::create().await;
    let template = create_template(s.app.db(), &TemplateSpec::for_role(Some("english_teacher"))).await;
    let type_id = create_type_of(s.app.db(), &[template.id]).await;
    let flow = create_flow(&s.app, &s.admin, type_id, &s.responsible.id, plus_days(today(), 12)).await;
    let unassigned = id_of(&tasks(&flow)[0]);

    let by_admin = transition(&s.app, &s.admin, s.fields_task, "start").await;
    let by_responsible = transition(&s.app, &s.responsible_user(), s.plain_task, "start").await;
    let no_owner = transition(&s.app, &s.admin, unassigned, "start").await;
    let stranger = transition(&s.app, &TestUser::employee("nobody"), s.plain_task, "start").await;
    let no_tasks_unknown_task = transition(&s.app, &TestUser::employee("x"), i64::from(i32::MAX), "done").await;
    let unknown = transition(&s.app, &s.admin, i64::from(i32::MAX), "undo-start").await;

    assert_eq!(by_admin.status(), 204, "{}", by_admin.text());
    assert_eq!(get_task(&s.app, &s.admin, s.fields_task).await["status"], "InProgress");
    assert_eq!(by_responsible.status(), 403);
    assert_eq!(
        error_message(&by_responsible),
        "Only the task's assignee or an Admin can update this task."
    );
    assert_eq!(no_owner.status(), 400);
    assert_eq!(
        error_message(&no_owner),
        "An owner must be assigned to this task first."
    );
    assert_eq!(stranger.status(), 403);
    assert!(stranger.text().is_empty(), "the policy refuses before the task is read");
    assert_eq!(no_tasks_unknown_task.status(), 403, "the policy runs before the 404");
    assert_eq!(unknown.status(), 404);
    let unauthenticated = s
        .app
        .post(&format!("/api/onboarding/tasks/{}/start", s.plain_task))
        .send()
        .await;
    assert_eq!(unauthenticated.status(), 401);
}
