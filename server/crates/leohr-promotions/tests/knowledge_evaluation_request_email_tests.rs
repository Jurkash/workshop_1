//! C# `KnowledgeEvaluations/KnowledgeEvaluationRequestEmailTests`: an employee's request emails HR and the
//! promotion holder.

mod common;

use common::*;
use leohr_core::employees::ApiEmployee;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::json;

fn requested_date() -> chrono::NaiveDate {
    days_from_today(3)
}

fn formatted_date() -> String {
    requested_date().format("%-d %b %Y").to_string()
}

async fn create_scenario<'a>(h: &'a Harness, ke_requirement: &str) -> (Scenario<'a>, ApiEmployee) {
    let scenario = Scenario::create(h, 20, ke_requirement).await;
    let hr_manager = h.employees.add();
    h.employees.set_hr_manager(&scenario.employee.id, Some(&hr_manager.id));
    (scenario, hr_manager)
}

async fn request(
    app: &TestApp,
    user: &TestUser,
    promotion_id: i32,
    option: &str,
    comment: Option<&str>,
) -> TestResponse {
    app.post(&format!("/api/knowledge-evaluations/promotion/{promotion_id}"))
        .user(user)
        .json(&json!({ "requestedDate": requested_date(), "requestedOption": option, "comment": comment }))
        .send()
        .await
}

async fn a_request_emails_hr_and_the_promotion_holder(option: &str, date_wording: &str) {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h, "Junior").await;
    let holder = h.employees.add();
    ok(
        h.patch(&format!("/api/promotions/{}", scenario.promotion_id))
            .user(&scenario.hr)
            .json(&json!({ "promotionHolderId": holder.id, "toRole": TARGET_LEVEL }))
            .send()
            .await,
        "set holder",
    );

    ok(
        request(
            &h,
            &scenario.employee_user(),
            scenario.promotion_id,
            option,
            Some("Ready after the release"),
        )
        .await,
        "request",
    );

    let emails: Vec<_> = h
        .email
        .sent()
        .into_iter()
        .filter(|e| e.recipients.contains(&hr_manager.email))
        .collect();
    assert_eq!(emails.len(), 1);
    let email = &emails[0];
    assert!(email.recipients.contains(&holder.email));
    assert!(email.body.contains(&format!(
        "{} {}",
        scenario.employee.first_name, scenario.employee.last_name
    )));
    assert!(
        email.body.contains(&format!("{date_wording} {}", formatted_date())),
        "{}",
        email.body
    );
    assert!(email.body.contains("Ready after the release"));
    assert!(email.body.contains(&format!("/promotions/{}", scenario.promotion_id)));
}

mod a_request_emails_hr_and_the_promotion_holder {
    #[tokio::test]
    async fn on_date() {
        super::a_request_emails_hr_and_the_promotion_holder("OnDate", "on").await;
    }

    #[tokio::test]
    async fn any_time_after() {
        super::a_request_emails_hr_and_the_promotion_holder("AnyTimeAfter", "any time after").await;
    }
}

#[tokio::test]
async fn a_request_on_a_promotion_without_a_holder_emails_the_default_holder() {
    let h = start().await;
    let (scenario, _) = create_scenario(&h, "Junior").await;
    assert!(scenario.stored_promotion().await.promotion_holder_id.is_empty());
    let default_holder = h.employees.add_with(|e| e.id = "sh".to_owned());

    ok(
        request(&h, &scenario.employee_user(), scenario.promotion_id, "OnDate", None).await,
        "request",
    );

    assert!(
        h.email
            .sent()
            .iter()
            .any(|e| e.recipients.contains(&default_holder.email)
                && e.body.contains(&format!("/promotions/{}", scenario.promotion_id)))
    );
}

#[tokio::test]
async fn a_request_for_a_sent_promotion_is_rejected_without_an_email() {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    ok(scenario.send(&scenario.hr).await, "send");

    let response = request(&h, &scenario.employee_user(), scenario.promotion_id, "OnDate", None).await;

    assert_eq!(response.status(), 400);
    assert!(response.text().contains("can't be planned for a sent promotion"));
    assert!(
        !h.email
            .sent()
            .iter()
            .any(|e| e.subject.contains("knowledge evaluation") && e.recipients.contains(&hr_manager.email))
    );
}

#[tokio::test]
async fn no_email_is_sent_while_knowledge_evaluation_is_turned_off() {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h, "Junior").await;
    let feature_off = another_app(&h, &[("FeatureManagement:KnowledgeEvaluation", "false")]).await;

    let response = request(
        &feature_off,
        &scenario.employee_user(),
        scenario.promotion_id,
        "OnDate",
        None,
    )
    .await;

    assert_eq!(response.status(), 404);
    assert!(
        !feature_off
            .email
            .sent()
            .iter()
            .any(|e| e.recipients.contains(&hr_manager.email))
    );
    assert!(!h.email.sent().iter().any(|e| e.recipients.contains(&hr_manager.email)));
}
