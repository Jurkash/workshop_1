//! `api/onboarding/templates`: access, a new template with its children, and validation.

mod common;

use common::*;
use leohr_testkit::{TestUser, unique};
use serde_json::{Value, json};

#[tokio::test]
async fn templates_are_for_onboarding_admins_only() {
    let app = app().await;
    let writer = writer(&app);
    assert_eq!(app.get("/api/onboarding/templates").send().await.status(), 401);
    for url in [
        "/api/onboarding/templates",
        "/api/onboarding/templates/1",
        "/api/onboarding/templates/1/archive-impact",
        "/api/onboarding/templates/milestones",
        "/api/onboarding/templates/person-restrictions",
    ] {
        assert_eq!(app.get(url).user(&writer).send().await.status(), 403, "{url}");
    }
    let body = template_request();
    assert_eq!(
        app.post("/api/onboarding/templates")
            .user(&writer)
            .json(&body)
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        app.put("/api/onboarding/templates/1")
            .user(&writer)
            .json(&body)
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        app.delete("/api/onboarding/templates/1")
            .user(&writer)
            .send()
            .await
            .status(),
        403
    );
    let status = json!({ "isActive": true });
    assert_eq!(
        app.put("/api/onboarding/templates/1/status")
            .user(&writer)
            .json(&status)
            .send()
            .await
            .status(),
        403
    );
}

#[tokio::test]
async fn a_new_template_saves_its_levels_fields_and_checklists() {
    let app = app().await;
    let admin = admin(&app);
    let editor = app.employees.add();
    let admin_with_name = TestUser::onboarding_admin(editor.id.clone());
    let title = unique("Test task");
    let mut request = template_request();
    request["title"] = json!(format!("  {title} "));
    request["responsibleRoleKey"] = json!("office_manager");
    request["description"] = json!("  Prepare the desk ");
    request["dueOffsetDays"] = json!(3);
    request["dueDirection"] = json!("before");
    request["appliesTo"] = json!("Optional");
    request["suggestedFor"] = json!(["Senior", "Junior", "Senior"]);
    request["fields"] = json!([
        { "fieldType": "EmployeePicker", "label": " Buddy ", "hint": "  ", "personRestrictionKey": " Developer " },
        { "fieldType": "Note", "label": "Notes", "personRestrictionKey": "Ignored" },
        { "fieldType": "Checklist", "label": "Accounts", "checklistItems": [{ "text": " Email " }, { "text": "VPN" }] },
    ]);

    let created = app
        .post("/api/onboarding/templates")
        .user(&admin_with_name)
        .json(&request)
        .send()
        .await;

    assert_eq!(created.status(), 200, "{}", created.text());
    let created = created.json_value();
    assert_eq!(created["title"], title.as_str());
    assert_eq!(created["phase"], "FirstDay");
    assert_eq!(created["responsibleRoleName"], "Office manager");
    assert_eq!(created["description"], "Prepare the desk");
    assert_eq!(created["dueDirection"], "Before");
    assert_eq!(created["suggestedFor"], json!(["Junior", "Senior"]));
    assert_eq!(created["isActive"], true);
    assert_eq!(created["updatedByName"], editor.full_name.as_str());
    let fields = &created["fields"];
    assert_eq!(fields[0]["label"], "Buddy");
    assert_eq!(fields[0]["hint"], Value::Null);
    assert_eq!(fields[0]["personRestrictionKey"], "Developer");
    assert_eq!(fields[1]["personRestrictionKey"], Value::Null);
    assert_eq!(fields[1]["checklistItems"], json!([]));
    let items: Vec<&str> = fields[2]["checklistItems"]
        .as_array()
        .map(|i| i.iter().filter_map(|x| x["text"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(items, ["Email", "VPN"]);

    let id = id_of(&created);
    let by_id = app
        .get(&format!("/api/onboarding/templates/{id}"))
        .user(&admin)
        .send()
        .await
        .json_value();
    assert_eq!(by_id, created);
    let all = app
        .get("/api/onboarding/templates")
        .user(&admin)
        .send()
        .await
        .json_value();
    assert!(all.as_array().is_some_and(|a| a.contains(&created)));
    assert_eq!(
        app.get("/api/onboarding/templates/2147483647")
            .user(&admin)
            .send()
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn data_annotations_reject_a_bad_template_body() {
    let app = app().await;
    let admin = admin(&app);
    let body = json!({
        "title": "",
        "milestoneId": 0,
        "dueOffsetDays": 366,
        "fields": [{ "fieldType": "Checklist", "label": null, "checklistItems": [{ "text": " " }] }],
    });

    let response = app
        .post("/api/onboarding/templates")
        .user(&admin)
        .json(&body)
        .send()
        .await;

    assert_eq!(response.status(), 400);
    let errors = &response.json_value()["errors"];
    assert_eq!(errors["Title"], json!(["The Title field is required."]));
    assert_eq!(
        errors["MilestoneId"],
        json!(["The field MilestoneId must be between 1 and 2147483647."])
    );
    assert_eq!(
        errors["DueOffsetDays"],
        json!(["The field DueOffsetDays must be between 0 and 365."])
    );
    assert_eq!(errors["Fields[0].Label"], json!(["The Label field is required."]));
    assert_eq!(
        errors["Fields[0].ChecklistItems[0].Text"],
        json!(["The Text field is required."])
    );

    let mut bad_enum = template_request();
    bad_enum["phase"] = json!("Someday");
    let response = app
        .post("/api/onboarding/templates")
        .user(&admin)
        .json(&bad_enum)
        .send()
        .await;
    assert_eq!(response.status(), 400);
    assert!(response.json_value()["errors"]["$.phase"].is_array());
}

#[tokio::test]
async fn template_rules_reject_unknown_roles_milestones_levels_and_ids() {
    let app = app().await;
    let admin = admin(&app);
    let with = |key: &str, value: Value| {
        let mut request = template_request();
        request[key] = value;
        request
    };
    let cases = [
        (
            with("responsibleRoleKey", json!("ceo")),
            "Unknown responsible role 'ceo'.",
            "responsibleRoleKey",
        ),
        (
            with("appliesTo", json!("Optional")),
            "An optional template needs at least one suggested level.",
            "suggestedFor",
        ),
        (
            with(
                "fields",
                json!([{ "fieldType": "Checklist", "label": "Docs", "checklistItems": [] }]),
            ),
            "Checklist field 'Docs' needs at least one item.",
            "checklistItems",
        ),
        (
            with("milestoneId", json!(i32::MAX)),
            "Unknown milestone.",
            "milestoneId",
        ),
        (
            with("fields", json!([{ "id": 5, "fieldType": "Note", "label": "Docs" }])),
            "Field 5 does not belong to this template.",
            "id",
        ),
        (
            with(
                "fields",
                json!([{ "fieldType": "Checklist", "label": "Docs", "checklistItems": [{ "id": 9, "text": "a" }] }]),
            ),
            "Checklist item 9 does not belong to this field.",
            "id",
        ),
    ];
    for (request, message, property) in cases {
        let response = app
            .post("/api/onboarding/templates")
            .user(&admin)
            .json(&request)
            .send()
            .await;
        assert_eq!(
            first_error(response.status(), &response.json_value()),
            (400, message.to_owned(), json!(property), Value::Null)
        );
    }
}
