//! `GET/PUT /api/email-templates…`: HR reads and edits the text and recipients of the emails LeoHR sends.
//!
//! The seeded templates are shared by every test run: edits go to a test-only row, and the one recipient edit on a
//! catalog template (`employee_event`, sent by nothing reachable) is restored at the end.

mod common;

use common::{hr, single_error, start, validation_errors};
use leohr_testkit::TestApp;
use serde_json::{Value, json};

async fn add_test_template(app: &TestApp) -> String {
    let id = format!("t-{}", leohr_testkit::unique_token());
    sqlx::query(
        "INSERT INTO email_templates (id, label, subject, body, checklist, to_recipients, cc_recipients)
         VALUES ($1, 'Test template', 'Subject', 'Body',
                 '[{\"Id\": \"c1\", \"Label\": \"First check\"}]'::jsonb, '{Employee}', '{}')",
    )
    .bind(&id)
    .execute(app.db())
    .await
    .unwrap();
    id
}

async fn get(app: &TestApp, uri: &str) -> Value {
    let response = app.get(uri).user(&hr()).send().await;
    assert_eq!(response.status(), 200, "{uri}: {}", response.text());
    response.json_value()
}

#[tokio::test]
async fn a_template_is_read_with_its_checklist() {
    let app = start().await;

    let body = get(&app, "/api/email-templates/promotion").await;

    let keys: Vec<&String> = body.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "label", "subject", "body", "checklist"]);
    assert_eq!(
        body["checklist"][0],
        json!({ "id": "p1", "label": "Employee name and roles are correct" })
    );
}

#[tokio::test]
async fn an_unknown_template_is_a_bare_404() {
    let app = start().await;

    let response = app
        .get("/api/email-templates/no-such-template")
        .user(&hr())
        .send()
        .await;

    assert_eq!(response.status(), 404);
    assert_eq!(response.json_value()["status"], 404);
}

#[tokio::test]
async fn a_category_lists_its_templates_in_catalog_order_with_the_catalog_facts() {
    let app = start().await;

    let body = get(&app, "/api/email-templates?category=employeeEvents").await;

    let ids: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["english_level_changed", "english_group_assigned", "employee_event"]
    );
    let english = &body[0];
    let keys: Vec<&String> = english.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "id",
            "label",
            "subject",
            "body",
            "isHtml",
            "toRecipients",
            "ccRecipients",
            "placeholders",
            "allowedRecipients"
        ]
    );
    assert_eq!(english["isHtml"], true);
    assert_eq!(
        english["placeholders"][0],
        json!({ "token": "{employeeName}", "meaning": "the employee's full name" })
    );
    assert_eq!(
        english["allowedRecipients"],
        json!([
            "Employee",
            "ProjectManager",
            "HrManager",
            "HrManagersManager",
            "ProjectManagersManager",
            "EnglishTeacher"
        ])
    );
    assert_eq!(body[2]["isHtml"], false);
}

#[tokio::test]
async fn the_category_is_required_and_must_be_a_known_one() {
    let app = start().await;

    let missing = app.get("/api/email-templates").user(&hr()).send().await;
    let unknown = app
        .get("/api/email-templates?category=Onboarding")
        .user(&hr())
        .send()
        .await;

    assert_eq!(
        validation_errors(&missing, "category"),
        ["A value for the 'category' parameter or property was not provided."]
    );
    assert_eq!(
        validation_errors(&unknown, "category")[0],
        "The value 'Onboarding' is not valid."
    );
}

#[tokio::test]
async fn hr_edits_the_subject_and_body_and_keeps_the_recipients() {
    let app = start().await;
    let id = add_test_template(&app).await;

    let response = app
        .put(&format!("/api/email-templates/{id}"))
        .user(&hr())
        .json(&json!({ "subject": "New subject", "body": "<p>New body</p>" }))
        .send()
        .await;
    let body = get(&app, &format!("/api/email-templates/{id}")).await;

    assert_eq!(response.status(), 204, "{}", response.text());
    assert_eq!(body["subject"], "New subject");
    assert_eq!(body["body"], "<p>New body</p>");
    assert_eq!(body["checklist"], json!([{ "id": "c1", "label": "First check" }]));
    let to: Vec<String> = sqlx::query_scalar("SELECT to_recipients FROM email_templates WHERE id = $1")
        .bind(&id)
        .fetch_one(app.db())
        .await
        .unwrap();
    assert_eq!(to, ["Employee"]);
}

#[tokio::test]
async fn subject_and_body_are_required_and_the_subject_is_limited() {
    let app = start().await;
    let id = add_test_template(&app).await;
    let put = |body: Value| {
        let (app, uri) = (&app, format!("/api/email-templates/{id}"));
        async move { app.put(&uri).user(&hr()).json(&body).send().await }
    };

    let blank = put(json!({ "subject": "  ", "body": null })).await;
    let long = put(json!({ "subject": "s".repeat(301), "body": "Body" })).await;

    assert_eq!(validation_errors(&blank, "Subject"), ["The Subject field is required."]);
    assert_eq!(validation_errors(&blank, "Body"), ["The Body field is required."]);
    assert_eq!(
        validation_errors(&long, "Subject"),
        ["The field Subject must be a string or array type with a maximum length of '300'."]
    );
}

#[tokio::test]
async fn editing_an_unknown_template_is_a_404_with_the_error_body() {
    let app = start().await;

    let response = app
        .put("/api/email-templates/no-such-template")
        .user(&hr())
        .json(&json!({ "subject": "S", "body": "B" }))
        .send()
        .await;

    assert_eq!(response.status(), 404);
    assert_eq!(
        single_error(&response),
        json!({ "errorMessage": "Email template with id no-such-template not found.", "propertyName": null, "errorCode": null })
    );
}

#[tokio::test]
async fn recipients_are_checked_against_the_catalog() {
    let app = start().await;
    let test_only = add_test_template(&app).await;
    let put = |id: &str, body: Value| {
        let (app, uri) = (&app, format!("/api/email-templates/{id}"));
        async move { app.put(&uri).user(&hr()).json(&body).send().await }
    };
    let text = |to: Value, cc: Value| json!({ "subject": "S", "body": "B", "toRecipients": to, "ccRecipients": cc });

    let not_configurable = put(&test_only, text(json!(["Employee"]), Value::Null)).await;
    let no_to = put("employee_event", text(json!([]), json!(["Employee"]))).await;
    let not_allowed = put("employee_event", text(json!(["HrManager"]), json!(["PromotionHolder"]))).await;
    let both = put("employee_event", text(json!(["HrManager"]), json!(["hrManager"]))).await;
    // Only CC sent: To stays the stored list (HrManager), which then collides with it.
    let cc_only = put(
        "employee_event",
        json!({ "subject": "S", "body": "B", "ccRecipients": ["HrManager"] }),
    )
    .await;

    let expect = |response: &leohr_testkit::TestResponse, message: &str, property: Value| {
        assert_eq!(response.status(), 400, "{}", response.text());
        let error = single_error(response);
        assert_eq!(error["errorMessage"], message);
        assert_eq!(error["propertyName"], property);
    };
    expect(
        &not_configurable,
        "This email has no configurable recipients.",
        Value::Null,
    );
    expect(&no_to, "Choose at least one To recipient.", json!("toRecipients"));
    expect(
        &not_allowed,
        "A recipient isn't allowed for this email.",
        json!("toRecipients"),
    );
    expect(&both, "A recipient can't be in both To and CC.", json!("ccRecipients"));
    expect(
        &cc_only,
        "A recipient can't be in both To and CC.",
        json!("ccRecipients"),
    );
    assert_ne!(get(&app, "/api/email-templates/employee_event").await["subject"], "S");
}

#[tokio::test]
async fn recipients_are_saved_without_duplicates() {
    let app = start().await;
    let current = get(&app, "/api/email-templates?category=EmployeeEvents").await;
    let original = current
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "employee_event")
        .unwrap()
        .clone();
    let put = |body: Value| {
        let app = &app;
        async move {
            app.put("/api/email-templates/employee_event")
                .user(&hr())
                .json(&body)
                .send()
                .await
        }
    };

    let saved = put(json!({
        "subject": original["subject"],
        "body": original["body"],
        "toRecipients": ["ProjectManager", "HrManager", "ProjectManager"],
        "ccRecipients": [6, "HrManagersManager"],
    }))
    .await;
    let stored: (Vec<String>, Vec<String>) =
        sqlx::query_as("SELECT to_recipients, cc_recipients FROM email_templates WHERE id = 'employee_event'")
            .fetch_one(app.db())
            .await
            .unwrap();
    let restored = put(json!({
        "subject": original["subject"],
        "body": original["body"],
        "toRecipients": original["toRecipients"],
        "ccRecipients": original["ccRecipients"],
    }))
    .await;

    assert_eq!(saved.status(), 204, "{}", saved.text());
    assert_eq!(stored.0, ["ProjectManager", "HrManager"]);
    assert_eq!(stored.1, ["ProjectManagersManager", "HrManagersManager"]);
    assert_eq!(restored.status(), 204);
}
