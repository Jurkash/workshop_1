//! C# `Promotions/PromotionCriteriaAutoTickTests`: English and the activity score are ticked automatically from live
//! data; the score can't be set by hand, and a stored hand mark is undone on the next check.

mod common;

use common::*;

const ENGLISH_LEVEL: &str = "English level";
const ACTIVITY_SCORE: &str = "Activity score required";

#[tokio::test]
async fn a_new_promotion_has_the_met_english_level_ticked_and_the_score_open() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;

    let detail = scenario.detail().await;

    assert_eq!(detail["status"], "InProgress");
    assert!(has_label(&detail, ENGLISH_LEVEL));
    assert!(!has_label(&detail, ACTIVITY_SCORE));
}

#[tokio::test]
async fn an_approval_below_the_required_score_leaves_the_score_unticked() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;

    let id = scenario.add_reported_activity(12).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");

    let detail = scenario.detail().await;
    assert_eq!(detail["pointsAchieved"], 12);
    assert!(!has_label(&detail, ACTIVITY_SCORE));
    assert_eq!(detail["status"], "InProgress");
}

#[tokio::test]
async fn the_approval_that_reaches_the_required_score_ticks_it_and_makes_the_promotion_ready() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;

    for _ in 0..2 {
        let id = scenario.add_reported_activity(12).await;
        ok(scenario.approve(&scenario.hr, id).await, "approve");
    }

    let detail = scenario.detail().await;
    assert_eq!(detail["pointsAchieved"], 24);
    assert!(has_label(&detail, ACTIVITY_SCORE));
    assert_eq!(detail["status"], "Ready");
}

#[tokio::test]
async fn hr_cannot_mark_the_activity_score_as_met_by_hand() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;

    let response = scenario.set_criterion(ACTIVITY_SCORE, true).await;

    assert_eq!(response.status(), 400);
    let detail = scenario.detail().await;
    assert!(!has_label(&detail, ACTIVITY_SCORE));
    assert_eq!(detail["status"], "InProgress");
}

#[tokio::test]
async fn hr_cannot_untick_a_met_activity_score_by_hand() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");

    let response = scenario.set_criterion(ACTIVITY_SCORE, false).await;

    assert_eq!(response.status(), 400);
    let detail = scenario.detail().await;
    assert!(has_label(&detail, ACTIVITY_SCORE));
    assert_eq!(detail["status"], "Ready");
}

#[tokio::test]
async fn reverting_an_approval_that_drops_the_points_below_the_score_unticks_it_and_returns_to_in_progress() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");

    ok(scenario.revert_approval(id).await, "revert");

    let detail = scenario.detail().await;
    assert_eq!(detail["pointsAchieved"], 0);
    assert!(!has_label(&detail, ACTIVITY_SCORE));
    assert_eq!(detail["status"], "InProgress");
}

#[tokio::test]
async fn opening_a_promotion_whose_score_was_marked_by_hand_with_short_points_unticks_it() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    scenario.store_hand_marked_score().await;

    ok(
        h.put(&format!(
            "/api/promotions/{}/criteria-verification",
            scenario.promotion_id
        ))
        .user(&scenario.hr)
        .send()
        .await,
        "verify criteria",
    );

    let detail = scenario.detail().await;
    assert!(!has_label(&detail, ACTIVITY_SCORE));
    assert!(
        !detail["criteriaOverrides"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o["label"] == ACTIVITY_SCORE)
    );
    assert_eq!(detail["status"], "InProgress");
}

#[tokio::test]
async fn sending_a_promotion_whose_score_was_marked_by_hand_with_short_points_is_refused() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    scenario.store_hand_marked_score().await;

    let response = scenario.send(&scenario.hr).await;

    assert_eq!(response.status(), 400);
    assert_eq!(scenario.status().await, "InProgress");
}
