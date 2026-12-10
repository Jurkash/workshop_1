//! An employee event meeting the real SMTP transport with the whitelist on (every environment but Production): a
//! recipient missing from `email_whitelist` is dropped and nothing is sent, so the event still counts as handled;
//! a whitelisted one reaches the relay, whose unavailability is reported as 503.

use std::sync::Arc;

use leohr_core::AppState;
use leohr_core::config::SmtpSettings;
use leohr_core::email::SmtpEmailTransport;
use leohr_core::error::FailureKind;
use leohr_people::notifications::{EmployeeEventRequest, EmployeeEventType, EventParameters, handle_employee_event};
use leohr_testkit::TestApp;

fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn smtp_state(app: &TestApp) -> AppState {
    let mut email = app.state.settings.email.clone();
    email.whitelist_enabled = true;
    email.credentials = None;
    email.smtp = SmtpSettings {
        host: "127.0.0.1".to_owned(),
        port: closed_port(),
        enable_ssl: false,
    };
    let transport = SmtpEmailTransport::new(email, app.db().clone()).expect("SMTP transport");
    AppState {
        email: Arc::new(transport),
        ..app.state.clone()
    }
}

fn level_changed(employee_id: &str) -> EmployeeEventRequest {
    EmployeeEventRequest {
        event_type: Some(EmployeeEventType::EnglishLevelChanged),
        employee_id: Some(employee_id.to_owned()),
        event_description: Some("English level changed".to_owned()),
        parameters: Some(EventParameters(vec![(
            "currentLevel".to_owned(),
            Some("B2".to_owned()),
        )])),
    }
}

#[tokio::test]
async fn a_recipient_missing_from_the_whitelist_is_skipped_and_the_event_is_handled() {
    let app = TestApp::start(leohr_people::router()).await;
    let employee = app.employees.add();
    let state = smtp_state(&app);

    let result = handle_employee_event(&state, &state.employee_lookup(), &level_changed(&employee.id)).await;

    assert!(result.is_ok(), "{result:?}");
}

#[tokio::test]
async fn a_whitelisted_recipient_reaches_the_relay_and_an_unreachable_relay_is_a_503() {
    let app = TestApp::start(leohr_people::router()).await;
    let employee = app.employees.add();
    sqlx::query("INSERT INTO email_whitelist (email) VALUES ($1)")
        .bind(&employee.email)
        .execute(app.db())
        .await
        .unwrap();
    let state = smtp_state(&app);

    let result = handle_employee_event(&state, &state.employee_lookup(), &level_changed(&employee.id)).await;

    sqlx::query("DELETE FROM email_whitelist WHERE email = $1")
        .bind(&employee.email)
        .execute(app.db())
        .await
        .unwrap();
    let error = result.expect_err("the relay is unreachable");
    assert!(error.is_kind(FailureKind::ServiceUnavailable), "{error:?}");
    assert_eq!(error.to_string(), "The email server is unavailable. Try again later.");
}
