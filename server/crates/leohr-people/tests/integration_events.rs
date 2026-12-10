//! `POST /api/integrations/events` beyond the ported C# tests: the group email, HTML encoding of the caller's
//! values, the request rules and the error mapping.

mod common;

use common::{error_messages, single_error, validation_errors};
use leohr_core::employees::ApiEmployee;
use leohr_testkit::{SentEmail, TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

async fn start() -> TestApp {
    TestApp::start(leohr_people::router()).await
}

fn english_app() -> TestUser {
    TestUser::integration_client("english-app")
}

async fn post(app: &TestApp, body: Value) -> TestResponse {
    app.post("/api/integrations/events")
        .user(&english_app())
        .json(&body)
        .send()
        .await
}

fn only_mail(app: &TestApp) -> SentEmail {
    let sent = app.email.sent();
    let [mail] = sent.as_slice() else {
        panic!("expected one email: {sent:?}")
    };
    mail.clone()
}

fn employee_with_hr_manager(app: &TestApp) -> (ApiEmployee, ApiEmployee) {
    let hr_manager = app.employees.add();
    let employee = app.employees.add_with(|e| {
        e.hr_manager_id = Some(hr_manager.id.clone());
        e.last_name = "O'Neil <Jr>".into();
    });
    (employee, hr_manager)
}

#[tokio::test]
async fn a_level_change_email_encodes_the_callers_values_and_lists_one_item_per_line() {
    let app = start().await;
    let (employee, hr_manager) = employee_with_hr_manager(&app);

    let response = post(
        &app,
        json!({
            "eventType": 0,
            "employeeId": employee.id,
            "eventDescription": "Level changed",
            "parameters": {
                "currentLevel": "B2 <strong>",
                "strengths": "Grammar\n  <Speaking> & listening  \n\n",
                "improvementAreas": null,
            },
        }),
    )
    .await;

    assert_eq!(response.status(), 202, "{}", response.text());
    assert!(response.body.is_empty());
    let mail = only_mail(&app);
    assert_eq!(mail.recipients, std::slice::from_ref(&employee.email));
    assert_eq!(mail.cc, std::slice::from_ref(&hr_manager.email));
    assert!(mail.body.contains("Dear Test O&#39;Neil &lt;Jr&gt;,"), "{}", mail.body);
    assert!(mail.body.contains("updated to B2 &lt;strong&gt;."), "{}", mail.body);
    assert!(
        mail.body.contains("<strong>Previous Level:</strong> -"),
        "{}",
        mail.body
    );
    assert!(
        mail.body
            .contains("<ul><li>Grammar</li><li>&lt;Speaking&gt; &amp; listening</li></ul>"),
        "{}",
        mail.body
    );
    assert!(mail.body.contains("<ul></ul>"), "{}", mail.body);
}

#[tokio::test]
async fn a_group_email_names_the_teacher_and_encodes_the_group_values() {
    let app = start().await;
    let employee = app.employees.add();
    let teacher = app.employees.add_with(|e| e.last_name = "Teach & Co".into());

    let response = post(
        &app,
        json!({
            "eventType": "englishGroupAssigned",
            "employeeId": employee.id,
            "eventDescription": "Enrolled",
            "parameters": {
                "groupName": "B2 <Evening>",
                "schedule": "Mon & Wed",
                "sessionsPerWeek": "2",
                "teacherId": teacher.id,
            },
        }),
    )
    .await;

    assert_eq!(response.status(), 202, "{}", response.text());
    let mail = only_mail(&app);
    assert_eq!(mail.subject, "Confirmation of Enrollment in English Classes");
    assert_eq!(mail.recipients, std::slice::from_ref(&employee.email));
    assert!(
        mail.body.contains("<strong>B2 &lt;Evening&gt;</strong>"),
        "{}",
        mail.body
    );
    assert!(mail.body.contains("held on Mon &amp; Wed."), "{}", mail.body);
    assert!(mail.body.contains("place 2 a week"), "{}", mail.body);
    assert!(
        mail.body.contains("<strong>Teacher:</strong> Test Teach &amp; Co</p>"),
        "{}",
        mail.body
    );
}

#[tokio::test]
async fn without_a_known_teacher_the_group_email_says_tbd() {
    let app = start().await;
    let employee = app.employees.add();
    let gone = app.employees.add();
    app.employees.deactivate(&gone.id);

    for teacher_id in [json!(null), json!("  "), json!(gone.id), json!("nobody")] {
        let response = post(
            &app,
            json!({
                "eventType": "EnglishGroupAssigned",
                "employeeId": employee.id,
                "eventDescription": "Enrolled",
                "parameters": { "groupName": "G", "schedule": "S", "sessionsPerWeek": "1", "teacherId": teacher_id },
            }),
        )
        .await;
        assert_eq!(response.status(), 202, "{teacher_id}: {}", response.text());
    }

    let sent = app.email.sent();
    assert_eq!(sent.len(), 4);
    assert!(
        sent.iter()
            .all(|m| m.body.contains("<strong>Teacher:</strong> TBD</p>"))
    );
}

#[tokio::test]
async fn each_group_parameter_is_required_and_values_are_limited() {
    let app = start().await;
    let employee = app.employees.add();
    let event = |parameters: Value| {
        json!({
            "eventType": "EnglishGroupAssigned",
            "employeeId": employee.id,
            "eventDescription": "Enrolled",
            "parameters": parameters,
        })
    };

    let missing = post(&app, event(json!({ "groupName": "G", "sessionsPerWeek": "1" }))).await;
    let blank = post(
        &app,
        event(json!({ "groupName": "G", "schedule": " ", "sessionsPerWeek": "1" })),
    )
    .await;
    let long = post(
        &app,
        event(json!({ "notes": "n".repeat(4001), "groupName": "G", "schedule": "S", "sessionsPerWeek": "1" })),
    )
    .await;

    for response in [&missing, &blank] {
        assert_eq!(response.status(), 400);
        assert_eq!(
            single_error(response),
            json!({
                "errorMessage": "Parameter 'schedule' is required for EnglishGroupAssigned.",
                "propertyName": "parameters",
                "errorCode": null,
            })
        );
    }
    assert_eq!(
        error_messages(&long),
        ["Parameter 'notes' must be at most 4000 characters."]
    );
    assert!(app.email.sent().is_empty());
}

#[tokio::test]
async fn an_unknown_or_former_employee_is_a_404() {
    let app = start().await;
    let gone = app.employees.add();
    app.employees.deactivate(&gone.id);

    for id in [gone.id.as_str(), "nobody"] {
        let response = post(
            &app,
            json!({ "eventType": "EnglishLevelChanged", "employeeId": id, "eventDescription": "x",
                    "parameters": { "currentLevel": "B2" } }),
        )
        .await;

        assert_eq!(response.status(), 404);
        assert_eq!(error_messages(&response), [format!("Employee with id {id} not found.")]);
    }
}

#[tokio::test]
async fn an_email_without_a_to_recipient_is_reported_as_not_sent() {
    let app = start().await;
    let no_address = app.employees.add_with(|e| e.email = " ".into());

    let response = post(
        &app,
        json!({ "eventType": "EnglishLevelChanged", "employeeId": no_address.id, "eventDescription": "x",
                "parameters": { "currentLevel": "B2" } }),
    )
    .await;

    assert_eq!(response.status(), 400);
    assert_eq!(
        single_error(&response),
        json!({ "errorMessage": "The notification email could not be sent.", "propertyName": null, "errorCode": null })
    );
}

#[tokio::test]
async fn the_request_rules_match_the_data_annotations() {
    let app = start().await;
    let too_many: serde_json::Map<String, Value> = (0..21).map(|i| (format!("k{i}"), json!("v"))).collect();

    let empty = post(&app, json!({ "employeeId": "", "eventDescription": " " })).await;
    let long = post(
        &app,
        json!({ "eventType": "EnglishLevelChanged", "employeeId": "x", "eventDescription": "d".repeat(1001),
                "parameters": too_many }),
    )
    .await;
    let unknown_type = post(
        &app,
        json!({ "eventType": "Birthday", "employeeId": "x", "eventDescription": "d" }),
    )
    .await;

    assert_eq!(
        validation_errors(&empty, "EventType"),
        ["The EventType field is required."]
    );
    assert_eq!(
        validation_errors(&empty, "EmployeeId"),
        ["The EmployeeId field is required."]
    );
    assert_eq!(
        validation_errors(&empty, "EventDescription"),
        ["The EventDescription field is required."]
    );
    assert_eq!(
        validation_errors(&long, "EventDescription"),
        ["The field EventDescription must be a string or array type with a maximum length of '1000'."]
    );
    assert_eq!(
        validation_errors(&long, "Parameters"),
        ["The field Parameters must be a string or array type with a maximum length of '20'."]
    );
    assert_eq!(unknown_type.status(), 400);
    assert!(
        unknown_type.json_value()["errors"]["$.eventType"].is_array(),
        "{}",
        unknown_type.text()
    );
}

#[tokio::test]
async fn only_machine_clients_with_the_integrations_scope_report_events() {
    let app = start().await;
    let employee = app.employees.add();
    let body = json!({ "eventType": "EnglishLevelChanged", "employeeId": employee.id, "eventDescription": "x",
                       "parameters": { "currentLevel": "B2" } });

    let hr_admin = app
        .post("/api/integrations/events")
        .user(&TestUser::hr_admin(employee.id.clone()))
        .json(&body)
        .send()
        .await;
    let anonymous = app.post("/api/integrations/events").json(&body).send().await;

    assert_eq!(hr_admin.status(), 403);
    assert_eq!(anonymous.status(), 401);
    assert!(app.email.sent().is_empty());
}
