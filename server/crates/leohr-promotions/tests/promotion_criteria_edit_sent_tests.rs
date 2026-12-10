//! C# `Promotions/PromotionCriteriaEditSentTests`: editing criteria keeps every sent promotion on the version it was
//! judged by; open promotions follow a Hard edit, and each keeps the version it read across later edits.

mod common;

use common::*;
use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

const OLD_SCORE: i32 = 20;
const NEW_SCORE: i32 = 50;

async fn create_sent_scenario(h: &Harness) -> Scenario<'_> {
    let scenario = Scenario::create(h, OLD_SCORE, "None").await;
    let id = scenario.add_reported_activity(24).await;
    ok(scenario.approve(&scenario.hr, id).await, "approve");
    ok(scenario.send(&scenario.hr).await, "send");
    assert_eq!(scenario.status().await, "Sent");
    scenario
}

async fn create_open_promotion(app: &TestApp, hr: &TestUser) -> i32 {
    let employee = dotnet_junior(app);
    create_promotion(app, hr, &employee.id).await
}

async fn detail(app: &TestApp, hr: &TestUser, promotion_id: i32) -> Value {
    ok(
        app.get(&format!("/api/promotions/{promotion_id}"))
            .user(hr)
            .send()
            .await,
        "detail",
    )
}

fn score(detail: &Value) -> Value {
    detail["criteria"]["activitiesScore"].clone()
}

async fn edit_score(app: &TestApp, hr: &TestUser, seniority: &str, sub_level: &str, score: i32, mode: &str) {
    let row = criteria_row(app, hr, seniority, sub_level).await;
    let request = json!({
        "technology": "Dotnet", "seniority": seniority, "subLevel": sub_level,
        "workExperienceFromMonths": row["workExperienceFromMonths"],
        "workExperienceToMonths": row["workExperienceToMonths"],
        "requiredExperience": row["requiredExperience"], "englishLevel": row["englishLevel"],
        "requiredActivityId": row["requiredActivityId"], "keRequired": row["keRequired"], "activitiesScore": score
    });
    ok(
        app.put(&format!("/api/promotion-criteria/{}?mode={mode}", row["id"]))
            .user(hr)
            .json(&request)
            .send()
            .await,
        "edit criteria",
    );
}

async fn editing_the_criteria_leaves_a_sent_promotion_on_its_old_values_and_ticks(mode: &str) {
    let h = start().await;
    let scenario = create_sent_scenario(&h).await;
    let before = scenario.detail().await;

    edit_score(&h, &scenario.hr, "Junior", "Strong", NEW_SCORE, mode).await;

    let after = scenario.detail().await;
    assert_eq!(after["status"], "Sent");
    assert_eq!(score(&after), OLD_SCORE);
    assert_eq!(after["approvedCriteriaLabels"], before["approvedCriteriaLabels"]);
}

mod editing_the_criteria_leaves_a_sent_promotion_on_its_old_values_and_ticks {
    #[tokio::test]
    async fn hard() {
        super::editing_the_criteria_leaves_a_sent_promotion_on_its_old_values_and_ticks("Hard").await;
    }

    #[tokio::test]
    async fn soft() {
        super::editing_the_criteria_leaves_a_sent_promotion_on_its_old_values_and_ticks("Soft").await;
    }
}

#[tokio::test]
async fn hard_edit_gives_open_promotions_of_the_level_the_new_values_and_leaves_the_sent_one() {
    let h = start().await;
    let sent = create_sent_scenario(&h).await;
    let open_id = create_open_promotion(&h, &sent.hr).await;

    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE, "Hard").await;

    assert_eq!(score(&detail(&h, &sent.hr, open_id).await), NEW_SCORE);
    assert_eq!(score(&sent.detail().await), OLD_SCORE);
}

#[tokio::test]
async fn a_promotion_created_after_a_hard_edit_gets_the_new_values() {
    let h = start().await;
    let sent = create_sent_scenario(&h).await;
    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE, "Hard").await;

    let created_after_id = create_open_promotion(&h, &sent.hr).await;

    assert_eq!(score(&detail(&h, &sent.hr, created_after_id).await), NEW_SCORE);
}

#[tokio::test]
async fn hard_edit_of_another_level_leaves_a_sent_promotion_unchanged() {
    let h = start().await;
    let scenario = create_sent_scenario(&h).await;

    edit_score(&h, &scenario.hr, "Intermediate", "None", NEW_SCORE, "Hard").await;

    assert_eq!(score(&scenario.detail().await), OLD_SCORE);
}

#[tokio::test]
async fn a_hard_edit_then_a_soft_edit_keeps_each_promotion_on_the_version_it_read() {
    let h = start().await;
    let sent = create_sent_scenario(&h).await;
    let open_id = create_open_promotion(&h, &sent.hr).await;

    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE, "Hard").await;
    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE + 20, "Soft").await;
    let created_after_id = create_open_promotion(&h, &sent.hr).await;

    assert_eq!(score(&sent.detail().await), OLD_SCORE);
    assert_eq!(score(&detail(&h, &sent.hr, open_id).await), NEW_SCORE);
    assert_eq!(score(&detail(&h, &sent.hr, created_after_id).await), NEW_SCORE + 20);
}

#[tokio::test]
async fn a_soft_edit_then_a_hard_edit_keeps_each_promotion_on_the_version_it_read() {
    let h = start().await;
    let sent = create_sent_scenario(&h).await;
    let open_id = create_open_promotion(&h, &sent.hr).await;

    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE, "Soft").await;
    edit_score(&h, &sent.hr, "Junior", "Strong", NEW_SCORE + 20, "Hard").await;
    let created_after_id = create_open_promotion(&h, &sent.hr).await;

    assert_eq!(score(&sent.detail().await), OLD_SCORE);
    assert_eq!(score(&detail(&h, &sent.hr, open_id).await), OLD_SCORE);
    assert_eq!(score(&detail(&h, &sent.hr, created_after_id).await), NEW_SCORE + 20);
}
