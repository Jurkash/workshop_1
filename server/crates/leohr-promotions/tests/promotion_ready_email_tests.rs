//! C# `Promotions/PromotionReadyEmailTests`: the job emails HR once when a promotion becomes ready to send.

mod common;

use common::*;
use leohr_core::employees::ApiEmployee;
use leohr_promotions::jobs::PromotionReadyEmailJob;
use leohr_testkit::SentEmail;

async fn create_scenario(h: &Harness) -> (Scenario<'_>, ApiEmployee) {
    let scenario = Scenario::create(h, 20, "None").await;
    let hr_manager = h.employees.add();
    h.employees.set_hr_manager(&scenario.employee.id, Some(&hr_manager.id));
    (scenario, hr_manager)
}

async fn notify_ready_promotions(h: &Harness) {
    PromotionReadyEmailJob::notify_ready_promotions(&h.state)
        .await
        .expect("notify run");
}

fn emails_to(h: &Harness, recipient: &ApiEmployee) -> Vec<SentEmail> {
    h.email
        .sent()
        .into_iter()
        .filter(|e| e.recipients.contains(&recipient.email))
        .collect()
}

#[tokio::test]
async fn hr_is_emailed_when_a_promotion_becomes_ready_to_send() {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h).await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");

    notify_ready_promotions(&h).await;

    let emails = emails_to(&h, &hr_manager);
    assert_eq!(emails.len(), 1);
    let body = &emails[0].body;
    assert!(body.contains(&format!(
        "{} {}",
        scenario.employee.first_name, scenario.employee.last_name
    )));
    assert!(body.contains(TARGET_LEVEL));
    assert!(body.contains(&format!("/promotions/{}", scenario.promotion_id)));
}

#[tokio::test]
async fn a_promotion_back_at_ready_to_send_does_not_email_hr_again() {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h).await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    notify_ready_promotions(&h).await;

    ok(scenario.revert_approval(id).await, "revert");
    assert_eq!(scenario.status().await, "InProgress");
    ok(scenario.approve(&scenario.hr, id).await, "approve again");
    assert_eq!(scenario.status().await, "Ready");
    notify_ready_promotions(&h).await;

    assert_eq!(emails_to(&h, &hr_manager).len(), 1);
}

#[tokio::test]
async fn a_promotion_in_progress_does_not_email_hr() {
    let h = start().await;
    let (scenario, hr_manager) = create_scenario(&h).await;
    scenario.add_reported_activity(24).await;

    notify_ready_promotions(&h).await;

    assert!(emails_to(&h, &hr_manager).is_empty());
}
