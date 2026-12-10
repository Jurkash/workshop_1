//! Port of `LeoHR.Server.IntegrationTests/Notifications/EnglishLevelChangedEventTests.cs`.

use leohr_core::employees::ApiEmployee;
use leohr_testkit::{SentEmail, TestApp, TestUser};
use serde_json::json;

async fn start() -> (TestApp, TestUser) {
    let app = TestApp::start(leohr_people::router()).await;
    (app, TestUser::integration_client("english-app"))
}

fn add_employee_with_hr_manager(app: &TestApp) -> (ApiEmployee, ApiEmployee) {
    let hr_manager = app.employees.add();
    let employee = app
        .employees
        .add_with(|e| e.hr_manager_id = Some(hr_manager.id.clone()));
    (employee, hr_manager)
}

fn sent_to(mail: &SentEmail, addresses: &[&str]) -> bool {
    mail.recipients
        .iter()
        .any(|r| addresses.iter().any(|a| a.eq_ignore_ascii_case(r)))
}

#[tokio::test]
async fn an_english_level_change_without_parameters_is_rejected_and_no_email_is_sent() {
    let (app, english_app) = start().await;
    let (employee, hr_manager) = add_employee_with_hr_manager(&app);

    let response = app
        .post("/api/integrations/events")
        .user(&english_app)
        .json(&json!({
            "eventType": "EnglishLevelChanged",
            "employeeId": employee.id,
            "eventDescription": "English level changed from B1 to B2",
        }))
        .send()
        .await;

    assert_eq!(response.status(), 400);
    assert!(response.text().contains("currentLevel"), "{}", response.text());
    assert!(
        !app.email
            .sent()
            .iter()
            .any(|m| sent_to(m, &[&hr_manager.email, &employee.email]))
    );
}

#[tokio::test]
async fn an_english_level_change_without_the_current_level_is_rejected() {
    let (app, english_app) = start().await;
    let (employee, _) = add_employee_with_hr_manager(&app);

    let response = app
        .post("/api/integrations/events")
        .user(&english_app)
        .json(&json!({
            "eventType": "EnglishLevelChanged",
            "employeeId": employee.id,
            "eventDescription": "English level changed",
            "parameters": { "previousLevel": "B1" },
        }))
        .send()
        .await;

    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn an_english_level_change_with_parameters_emails_the_employee_with_the_english_template() {
    let (app, english_app) = start().await;
    let (employee, _) = add_employee_with_hr_manager(&app);

    let response = app
        .post("/api/integrations/events")
        .user(&english_app)
        .json(&json!({
            "eventType": "EnglishLevelChanged",
            "employeeId": employee.id,
            "eventDescription": "English level changed from B1 to B2",
            "parameters": { "currentLevel": "B2", "previousLevel": "B1" },
        }))
        .send()
        .await;

    assert_eq!(response.status(), 202, "{}", response.text());
    let sent: Vec<SentEmail> = app
        .email
        .sent()
        .into_iter()
        .filter(|m| sent_to(m, &[&employee.email]))
        .collect();
    let [mail] = sent.as_slice() else {
        panic!("expected one email to the employee: {sent:?}")
    };
    assert_eq!(mail.subject, "Congratulations on Your New English Level!");
}
