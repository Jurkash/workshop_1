//! C# `Promotions/PromotionAuditTests`: who changed a promotion and when, and hand-set criteria ticks with comments.

mod common;

use common::*;
use serde_json::json;

const KE_REQUIRED: &str = "KE required";

#[tokio::test]
async fn a_successful_knowledge_evaluation_records_who_changed_the_promotion_and_when() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let evaluation = ok(
        h.post(&format!(
            "/api/knowledge-evaluations/promotion/{}",
            scenario.promotion_id
        ))
        .user(&scenario.employee_user())
        .json(&json!({ "requestedDate": days_from_today(1), "requestedOption": "OnDate" }))
        .send()
        .await,
        "request evaluation",
    );
    let before = scenario.stored_promotion().await;
    let evaluator = hr(&h);

    ok(
        h.patch(&format!("/api/knowledge-evaluations/{}", evaluation["id"]))
            .user(&evaluator)
            .json(&json!({ "status": "Successful" }))
            .send()
            .await,
        "record result",
    );

    let after = scenario.stored_promotion().await;
    assert!(after.approved_criteria_labels.0.iter().any(|l| l == KE_REQUIRED));
    assert_eq!(after.updated_by.as_deref(), Some(evaluator.id.as_str()));
    assert!(after.updated_at > before.updated_at);
}

#[tokio::test]
async fn marking_a_criterion_as_met_by_hand_saves_the_tick_and_the_comment() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;

    ok(
        h.put(&format!("/api/promotions/{}/criteria", scenario.promotion_id))
            .user(&scenario.hr)
            .json(&json!({ "label": KE_REQUIRED, "met": true, "comment": "Passed last year" }))
            .send()
            .await,
        "set criterion",
    );

    let detail = scenario.detail().await;
    assert!(has_label(&detail, KE_REQUIRED));
    assert!(
        detail["criteriaOverrides"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o["label"] == KE_REQUIRED && o["text"] == "Passed last year")
    );
}

#[tokio::test]
async fn unmarking_a_criterion_saves_the_removed_tick_and_comment() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    ok(scenario.set_criterion(KE_REQUIRED, true).await, "tick");

    ok(scenario.set_criterion(KE_REQUIRED, false).await, "untick");

    let detail = scenario.detail().await;
    assert!(!has_label(&detail, KE_REQUIRED));
    assert!(
        !detail["criteriaOverrides"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o["label"] == KE_REQUIRED)
    );
}
