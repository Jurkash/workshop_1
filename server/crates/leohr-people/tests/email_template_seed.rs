//! Port of `LeoHR.Server.IntegrationTests/EmailTemplates/EmailTemplateSeedTests.cs`.
//!
//! The test database is created by migrations alone, the same way as a new developer's or a rebuilt environment's.

use leohr_testkit::{TestApp, TestUser};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Template {
    id: String,
    subject: String,
    body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplateSettings {
    id: String,
    to_recipients: Vec<String>,
    cc_recipients: Vec<String>,
}

async fn start() -> (TestApp, TestUser) {
    let app = TestApp::start(leohr_people::router()).await;
    let hr = TestUser::hr_admin(app.employees.add().id);
    (app, hr)
}

async fn a_new_database_has_the_email_template(id: &str) {
    let (app, hr) = start().await;

    let response = app.get(&format!("/api/email-templates/{id}")).user(&hr).send().await;

    assert_eq!(response.status(), 200, "{id}: {}", response.text());
    let template: Template = response.json();
    assert_eq!(template.id, id);
    assert!(!template.subject.is_empty(), "{id}");
    assert!(!template.body.is_empty(), "{id}");
}

macro_rules! seeded_template {
    ($($name:ident => $id:literal,)*) => {$(
        #[tokio::test]
        async fn $name() {
            a_new_database_has_the_email_template($id).await;
        }
    )*};
}

seeded_template! {
    a_new_database_has_the_email_template_promotion => "promotion",
    a_new_database_has_the_email_template_promotion_ready => "promotion_ready",
    a_new_database_has_the_email_template_knowledge_evaluation_requested => "knowledge_evaluation_requested",
    a_new_database_has_the_email_template_birthday => "birthday",
    a_new_database_has_the_email_template_welcome => "welcome",
    a_new_database_has_the_email_template_first_day => "first-day",
    a_new_database_has_the_email_template_documents => "documents",
    a_new_database_has_the_email_template_tools => "tools",
    a_new_database_has_the_email_template_checkin => "checkin",
    a_new_database_has_the_email_template_employee_event => "employee_event",
    a_new_database_has_the_email_template_english_level_changed => "english_level_changed",
    a_new_database_has_the_email_template_english_group_assigned => "english_group_assigned",
}

async fn promotion_templates(app: &TestApp, hr: &TestUser) -> Vec<TemplateSettings> {
    let response = app
        .get("/api/email-templates?category=Promotions")
        .user(hr)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json()
}

#[tokio::test]
async fn a_new_database_lists_the_promotion_email_with_its_recipients() {
    let (app, hr) = start().await;

    let templates = promotion_templates(&app, &hr).await;

    let promotion: Vec<&TemplateSettings> = templates.iter().filter(|t| t.id == "promotion").collect();
    let [promotion] = promotion.as_slice() else {
        panic!("expected one promotion template: {templates:?}")
    };
    assert_eq!(
        promotion.to_recipients,
        ["Employee", "ProjectManager", "HrManager", "PromotionHolder"]
    );
    assert_eq!(promotion.cc_recipients, ["HrManagersManager", "ProjectManagersManager"]);
}

async fn a_new_database_lists_the_hr_promotion_emails_with_their_recipients(id: &str, to: &[&str]) {
    let (app, hr) = start().await;

    let templates = promotion_templates(&app, &hr).await;

    let matching: Vec<&TemplateSettings> = templates.iter().filter(|t| t.id == id).collect();
    let [template] = matching.as_slice() else {
        panic!("expected one {id} template: {templates:?}")
    };
    assert_eq!(template.to_recipients, to);
    assert!(template.cc_recipients.is_empty(), "{id}");
}

#[tokio::test]
async fn a_new_database_lists_the_hr_promotion_emails_with_their_recipients_promotion_ready() {
    a_new_database_lists_the_hr_promotion_emails_with_their_recipients("promotion_ready", &["HrManager"]).await;
}

#[tokio::test]
async fn a_new_database_lists_the_hr_promotion_emails_with_their_recipients_knowledge_evaluation_requested() {
    a_new_database_lists_the_hr_promotion_emails_with_their_recipients(
        "knowledge_evaluation_requested",
        &["HrManager", "PromotionHolder"],
    )
    .await;
}
