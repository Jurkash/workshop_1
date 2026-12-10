//! `api/onboarding/settings`: role defaults, responsible positions, reminders and phases.
//!
//! The settings are company-wide rows the database keeps between tests, so each test that writes one kind owns
//! it alone and runs its steps in order.

mod common;

use common::*;
use leohr_testkit::TestUser;
use serde_json::{Value, json};

#[tokio::test]
async fn settings_need_onboarding_write_and_positions_need_an_admin() {
    let app = app().await;
    let employee = TestUser::employee(app.employees.add().id);
    let writer = writer(&app);
    for url in [
        "/api/onboarding/settings/responsible-roles",
        "/api/onboarding/settings/responsible-roles/options",
        "/api/onboarding/settings/reminders",
        "/api/onboarding/settings/phases",
    ] {
        assert_eq!(app.get(url).send().await.status(), 401, "{url}");
        assert_eq!(app.get(url).user(&employee).send().await.status(), 403, "{url}");
        assert_eq!(app.get(url).user(&writer).send().await.status(), 200, "{url}");
    }
    let positions = "/api/onboarding/settings/responsible-positions";
    assert_eq!(app.get(positions).user(&writer).send().await.status(), 403);
    let body = json!({ "positions": ["HR Assistant"] });
    assert_eq!(app.put(positions).user(&writer).json(&body).send().await.status(), 403);
    assert_eq!(
        app.put(positions).user(&employee).json(&body).send().await.status(),
        403
    );
}

#[tokio::test]
async fn role_options_are_the_mappable_roles_in_order() {
    let app = app().await;
    let options = app
        .get("/api/onboarding/settings/responsible-roles/options")
        .user(&writer(&app))
        .send()
        .await
        .json_value();
    assert_eq!(
        options,
        json!([
            { "key": "hr_manager", "name": "HR Manager" },
            { "key": "hr_assistant", "name": "HR Assistant" },
            { "key": "office_manager", "name": "Office manager" },
            { "key": "system_administrator", "name": "System Administrator" },
            { "key": "accountant", "name": "Assistant accountant" },
            { "key": "english_teacher", "name": "English Teacher" },
        ])
    );
}

fn role<'a>(roles: &'a Value, key: &str) -> &'a Value {
    roles
        .as_array()
        .and_then(|all| all.iter().find(|r| r["roleKey"] == key))
        .unwrap_or(&Value::Null)
}

#[tokio::test]
async fn role_defaults_are_saved_and_only_admins_change_the_hr_manager_default() {
    let app = app().await;
    let admin = admin(&app);
    let writer = writer(&app);
    let url = "/api/onboarding/settings/responsible-roles";
    let teacher = app
        .employees
        .add_with(|e| e.position = Some(" english teacher ".to_owned()));
    let leaver = app
        .employees
        .add_with(|e| e.position = Some("English Teacher".to_owned()));
    app.employees.deactivate(&leaver.id);
    let hr_manager = app.employees.add_with(|e| e.position = Some("HR Manager".to_owned()));

    let save = |mappings: Value, user: &TestUser| {
        let request = app.put(url).user(user).json(&json!({ "mappings": mappings }));
        async move { request.send().await }
    };
    let saved = save(
        json!([{ "roleKey": "english_teacher", "defaultEmployeeId": teacher.id }]),
        &writer,
    )
    .await;
    assert_eq!(saved.status(), 204, "{}", saved.text());
    let roles = app.get(url).user(&writer).send().await.json_value();
    assert_eq!(roles.as_array().map(Vec::len), Some(6));
    let english = role(&roles, "english_teacher");
    assert_eq!(english["roleName"], "English Teacher");
    assert_eq!(english["defaultEmployeeId"], teacher.id.as_str());
    assert_eq!(english["defaultInactive"], false);
    assert_eq!(english["candidatesCount"], 1);
    assert_eq!(
        english["candidates"],
        json!([{ "id": teacher.id, "fullName": teacher.full_name }])
    );

    let to_leaver = save(
        json!([{ "roleKey": "english_teacher", "defaultEmployeeId": leaver.id }]),
        &writer,
    )
    .await;
    assert_eq!(to_leaver.status(), 204);
    let roles = app.get(url).user(&writer).send().await.json_value();
    assert_eq!(role(&roles, "english_teacher")["defaultInactive"], true);
    save(
        json!([{ "roleKey": "english_teacher", "defaultEmployeeId": "  " }]),
        &writer,
    )
    .await;
    let roles = app.get(url).user(&writer).send().await.json_value();
    assert_eq!(role(&roles, "english_teacher")["defaultEmployeeId"], Value::Null);

    let by_admin = save(
        json!([{ "roleKey": "hr_manager", "defaultEmployeeId": hr_manager.id }]),
        &admin,
    )
    .await;
    assert_eq!(by_admin.status(), 204);
    let unchanged = save(
        json!([{ "roleKey": "hr_manager", "defaultEmployeeId": hr_manager.id }]),
        &writer,
    )
    .await;
    assert_eq!(unchanged.status(), 204, "keeping the HR Manager default is allowed");
    let by_writer = save(json!([{ "roleKey": "hr_manager", "defaultEmployeeId": null }]), &writer).await;
    assert_eq!(
        first_error(by_writer.status(), &by_writer.json_value()),
        (
            403,
            "Only admins can change the default HR Manager.".to_owned(),
            Value::Null,
            Value::Null
        )
    );
    let roles = app.get(url).user(&writer).send().await.json_value();
    assert_eq!(role(&roles, "hr_manager")["defaultEmployeeId"], hr_manager.id.as_str());

    let invalid = save(json!([{ "roleKey": "ceo", "defaultEmployeeId": null }]), &admin).await;
    assert_eq!(
        first_error(invalid.status(), &invalid.json_value()),
        (
            400,
            "One or more role keys are invalid.".to_owned(),
            Value::Null,
            Value::Null
        )
    );
    let missing_key = save(json!([{ "defaultEmployeeId": null }]), &admin).await;
    assert_eq!(missing_key.status(), 400);
    assert_eq!(
        missing_key.json_value()["errors"]["Mappings[0].RoleKey"],
        json!(["The RoleKey field is required."])
    );
    let no_mappings = app.put(url).user(&admin).json(&json!({})).send().await;
    assert_eq!(
        no_mappings.json_value()["errors"]["Mappings"],
        json!(["The Mappings field is required."])
    );
}

#[tokio::test]
async fn responsible_positions_are_replaced_case_insensitively_and_list_their_people() {
    let app = app().await;
    let admin = admin(&app);
    let url = "/api/onboarding/settings/responsible-positions";
    let assistant = app.employees.add_with(|e| e.position = Some("HR Assistant".to_owned()));
    let recruiter = app.employees.add_with(|e| e.position = Some(" recruiter ".to_owned()));
    let leaver = app.employees.add_with(|e| e.position = Some("Recruiter".to_owned()));
    app.employees.deactivate(&leaver.id);
    app.employees.add_with(|e| e.position = Some("Designer".to_owned()));

    let body = json!({ "positions": ["Recruiter", " RECRUITER ", "", "HR Assistant", "Office Wizard"] });
    let saved = app.put(url).user(&admin).json(&body).send().await;
    assert_eq!(saved.status(), 204, "{}", saved.text());
    let positions = app.get(url).user(&admin).send().await.json_value();

    assert_eq!(
        positions["allowed"],
        json!([
            { "name": "HR Assistant", "employeeCount": 1 },
            { "name": "Office Wizard", "employeeCount": 0 },
            { "name": "recruiter", "employeeCount": 1 },
        ])
    );
    assert_eq!(
        positions["available"],
        json!([
            { "name": "Designer", "employeeCount": 1 },
            { "name": "HR Assistant", "employeeCount": 1 },
            { "name": "recruiter", "employeeCount": 1 },
        ])
    );
    let mut expected = vec![
        json!({ "id": assistant.id, "fullName": assistant.full_name }),
        json!({ "id": recruiter.id, "fullName": recruiter.full_name }),
    ];
    expected.sort_by_key(|c| c["fullName"].as_str().unwrap_or_default().to_lowercase());
    assert_eq!(positions["candidates"], Value::Array(expected));
    assert_eq!(positions["flowsWithWarningsCount"], FLOWS_WITH_WARNINGS);

    let blank = app
        .put(url)
        .user(&admin)
        .json(&json!({ "positions": ["  "] }))
        .send()
        .await;
    assert_eq!(
        first_error(blank.status(), &blank.json_value()),
        (
            400,
            "At least one position is required.".to_owned(),
            Value::Null,
            Value::Null
        )
    );
    let empty = app.put(url).user(&admin).json(&json!({ "positions": [] })).send().await;
    assert_eq!(
        empty.json_value()["errors"]["Positions"],
        json!(["The field Positions must be a string or array type with a minimum length of '1'."])
    );
    let missing = app.put(url).user(&admin).json(&json!({})).send().await;
    assert_eq!(
        missing.json_value()["errors"]["Positions"],
        json!(["The Positions field is required."])
    );
    let null_item = app
        .put(url)
        .user(&admin)
        .json(&json!({ "positions": [null] }))
        .send()
        .await;
    assert_eq!(null_item.status(), 500, "C# failed on a null position");

    let restored = app
        .put(url)
        .user(&admin)
        .json(&json!({ "positions": ["HR Assistant"] }))
        .send()
        .await;
    assert_eq!(restored.status(), 204);
    let positions = app.get(url).user(&admin).send().await.json_value();
    assert_eq!(
        positions["allowed"],
        json!([{ "name": "HR Assistant", "employeeCount": 1 }])
    );
}

#[tokio::test]
async fn reminders_and_phases_take_only_allowed_values_and_keep_each_other() {
    let app = app().await;
    let writer = writer(&app);
    let reminders = "/api/onboarding/settings/reminders";
    let phases = "/api/onboarding/settings/phases";

    let saved = app
        .put(reminders)
        .user(&writer)
        .json(&json!({ "daysBeforeStartToNotify": 7, "weeklyDigestEnabled": true, "overdueAlertsEnabled": false }))
        .send()
        .await;
    assert_eq!(saved.status(), 204, "{}", saved.text());
    let saved = app
        .put(phases)
        .user(&writer)
        .json(&json!({ "probationMonths": 6, "maxOnboardingHours": 40 }))
        .send()
        .await;
    assert_eq!(saved.status(), 204, "{}", saved.text());
    assert_eq!(
        app.get(reminders).user(&writer).send().await.json_value(),
        json!({ "daysBeforeStartToNotify": 7, "weeklyDigestEnabled": true, "overdueAlertsEnabled": false })
    );
    assert_eq!(
        app.get(phases).user(&writer).send().await.json_value(),
        json!({ "probationMonths": 6, "maxOnboardingHours": 40 })
    );

    let db = app.db();
    let stamp = || async move {
        sqlx::query_scalar!("SELECT updated_at FROM onboarding_settings")
            .fetch_one(db)
            .await
            .ok()
            .flatten()
    };
    let before = stamp().await;
    let same = app
        .put(phases)
        .user(&writer)
        .json(&json!({ "probationMonths": 6, "maxOnboardingHours": 40 }))
        .send()
        .await;
    assert_eq!(same.status(), 204);
    assert_eq!(stamp().await, before, "saving the same values isn't an edit");

    let bad_days = app
        .put(reminders)
        .user(&writer)
        .json(&json!({ "daysBeforeStartToNotify": 10 }))
        .send()
        .await;
    assert_eq!(
        bad_days.json_value()["errors"]["DaysBeforeStartToNotify"],
        json!([
            "The DaysBeforeStartToNotify field does not equal any of the values specified in AllowedValuesAttribute."
        ])
    );
    let bad_phases = app
        .put(phases)
        .user(&writer)
        .json(&json!({ "probationMonths": 2, "maxOnboardingHours": 201 }))
        .send()
        .await;
    assert_eq!(bad_phases.status(), 400);
    let errors = &bad_phases.json_value()["errors"];
    assert_eq!(
        errors["ProbationMonths"],
        json!(["The ProbationMonths field does not equal any of the values specified in AllowedValuesAttribute."])
    );
    assert_eq!(
        errors["MaxOnboardingHours"],
        json!(["The field MaxOnboardingHours must be between 1 and 200."])
    );
    let missing = app.put(phases).user(&writer).json(&json!({})).send().await;
    assert_eq!(missing.status(), 400, "a missing value is 0, which isn't allowed");

    let restored = app
        .put(phases)
        .user(&writer)
        .json(&json!({ "probationMonths": 3, "maxOnboardingHours": 15 }))
        .send()
        .await;
    assert_eq!(restored.status(), 204);
}
