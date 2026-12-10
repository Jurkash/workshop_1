//! C# `Promotions/PromotionSendTests`: sending survives double clicks and a failure after the email went out.

mod common;

use std::time::Duration;

use common::*;
use leohr_core::entities::PromotionStatus;

async fn create_ready_scenario(h: &Harness) -> Scenario<'_> {
    let scenario = Scenario::create(h, 20, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    assert_eq!(scenario.status().await, "Ready");
    scenario
}

#[tokio::test]
async fn two_clicks_on_send_send_one_email_and_create_one_next_promotion() {
    let h = start().await;
    let scenario = create_ready_scenario(&h).await;
    let emails_before = h.email.sent().len();
    h.email.set_delay(Duration::from_millis(500));

    let (first, second) = tokio::join!(scenario.send(&scenario.hr), scenario.send(&scenario.hr));
    h.email.set_delay(Duration::ZERO);

    let succeeded = [&first, &second]
        .iter()
        .filter(|r| (200..300).contains(&r.status()))
        .count();
    assert_eq!(
        succeeded,
        1,
        "{} {} / {} {}",
        first.status(),
        first.text(),
        second.status(),
        second.text()
    );
    assert_eq!(h.email.sent().len() - emails_before, 1);
    assert_eq!(scenario.stored_promotion().await.status, PromotionStatus::Sent);
    assert_eq!(count_open_promotions(&h, &scenario.employee.id).await, 1);
}

#[tokio::test]
async fn a_send_that_fails_after_the_email_went_out_is_finished_by_the_retry_without_a_second_email() {
    let h = start().await;
    let scenario = create_ready_scenario(&h).await;
    let emails_before = h.email.sent().len();
    h.level_start.fail(true);

    let failed = scenario.send(&hr(&h)).await;
    h.level_start.fail(false);

    assert!(!(200..300).contains(&failed.status()));
    let after_failure = scenario.stored_promotion().await;
    assert_eq!(h.email.sent().len() - emails_before, 1);
    assert_eq!(after_failure.status, PromotionStatus::Ready);
    assert!(after_failure.email_sent_at.is_some());

    ok(scenario.send(&scenario.hr).await, "retry");

    assert_eq!(h.email.sent().len() - emails_before, 1);
    assert_eq!(scenario.stored_promotion().await.status, PromotionStatus::Sent);
    assert_eq!(count_open_promotions(&h, &scenario.employee.id).await, 1);
}
