//! C# `Promotions/PromotionSendKnowledgeEvaluationTests`: a planned knowledge evaluation blocks sending, and the
//! detail carries the evaluation's status — both only while the `KnowledgeEvaluation` feature is on.

mod common;

use common::*;

const FEATURE_OFF: &[(&str, &str)] = &[("FeatureManagement:KnowledgeEvaluation", "false")];

async fn ready_promotion(h: &Harness) -> Scenario<'_> {
    let scenario = Scenario::create(h, 20, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    scenario
}

#[tokio::test]
async fn sending_is_refused_while_a_knowledge_evaluation_is_planned() {
    let h = start().await;
    let scenario = ready_promotion(&h).await;
    store_evaluation(&h, scenario.promotion_id, "Planned").await;

    let response = scenario.send(&scenario.hr).await;

    assert_eq!(response.status(), 400);
    assert_eq!(scenario.status().await, "Ready");
}

async fn sending_works_once_the_knowledge_evaluation_is_done(status: &str) {
    let h = start().await;
    let scenario = ready_promotion(&h).await;
    store_evaluation(&h, scenario.promotion_id, status).await;

    ok(scenario.send(&scenario.hr).await, "send");

    assert_eq!(scenario.status().await, "Sent");
}

mod sending_works_once_the_knowledge_evaluation_is_done {
    #[tokio::test]
    async fn successful() {
        super::sending_works_once_the_knowledge_evaluation_is_done("Successful").await;
    }

    #[tokio::test]
    async fn unsuccessful() {
        super::sending_works_once_the_knowledge_evaluation_is_done("Unsuccessful").await;
    }
}

#[tokio::test]
async fn sending_ignores_a_planned_knowledge_evaluation_when_the_feature_is_off() {
    let h = start().await;
    let scenario = ready_promotion(&h).await;
    store_evaluation(&h, scenario.promotion_id, "Planned").await;
    let feature_off = another_app(&h, FEATURE_OFF).await;

    ok(
        feature_off
            .post(&format!("/api/promotions/{}/send", scenario.promotion_id))
            .user(&hr(&feature_off))
            .json(&serde_json::json!({}))
            .send()
            .await,
        "send",
    );

    assert_eq!(scenario.status().await, "Sent");
}

async fn the_promotion_detail_carries_the_knowledge_evaluation_status(status: &str) {
    let h = start().await;
    let scenario = ready_promotion(&h).await;
    store_evaluation(&h, scenario.promotion_id, status).await;

    assert_eq!(scenario.detail().await["keStatus"], status);
}

mod the_promotion_detail_carries_the_knowledge_evaluation_status {
    #[tokio::test]
    async fn planned() {
        super::the_promotion_detail_carries_the_knowledge_evaluation_status("Planned").await;
    }

    #[tokio::test]
    async fn successful() {
        super::the_promotion_detail_carries_the_knowledge_evaluation_status("Successful").await;
    }

    #[tokio::test]
    async fn unsuccessful() {
        super::the_promotion_detail_carries_the_knowledge_evaluation_status("Unsuccessful").await;
    }
}

#[tokio::test]
async fn the_promotion_detail_has_no_knowledge_evaluation_status_without_an_evaluation() {
    let h = start().await;
    let scenario = ready_promotion(&h).await;

    assert!(scenario.detail().await["keStatus"].is_null());
}

#[tokio::test]
async fn the_promotion_detail_has_no_knowledge_evaluation_status_when_the_feature_is_off() {
    let h = start().await;
    let scenario = ready_promotion(&h).await;
    store_evaluation(&h, scenario.promotion_id, "Planned").await;
    let feature_off = another_app(&h, FEATURE_OFF).await;

    let detail = ok(
        feature_off
            .get(&format!("/api/promotions/{}", scenario.promotion_id))
            .user(&hr(&feature_off))
            .send()
            .await,
        "detail",
    );

    assert!(detail["keStatus"].is_null());
}
