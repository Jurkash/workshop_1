//! C# `Promotions/PromotionActivityApprovalTests`: HR approves a reported activity onto the promotion.

mod common;

use common::*;

#[tokio::test]
async fn hr_approving_a_reported_activity_counts_its_points_toward_the_promotion() {
    let h = start().await;
    let scenario = Scenario::create(&h, 100, "None").await;
    let employee_activity_id = scenario.add_reported_activity(15).await;

    let response = scenario.approve(&scenario.hr, employee_activity_id).await;

    assert_eq!(response.status(), 204, "{}", response.text());
    let detail = scenario.detail().await;
    let activities = detail["activities"].as_array().cloned().unwrap_or_default();
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0]["employeeActivityId"], employee_activity_id);
    assert_eq!(activities[0]["status"], "Approved");
    assert_eq!(activities[0]["pointsSnapshot"], 15);
    assert_eq!(detail["pointsAchieved"], 15);
    assert_eq!(detail["selfReportedActivities"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn the_promoted_employee_cannot_approve_their_own_activity() {
    let h = start().await;
    let scenario = Scenario::create(&h, 100, "None").await;
    let employee_activity_id = scenario.add_reported_activity(15).await;

    let response = scenario.approve(&scenario.employee_user(), employee_activity_id).await;

    assert_eq!(response.status(), 403);
    assert_eq!(scenario.detail().await["pointsAchieved"], 0);
}

#[tokio::test]
async fn a_planned_activity_the_employee_has_not_reported_cannot_be_approved() {
    let h = start().await;
    let scenario = Scenario::create(&h, 100, "None").await;
    let employee_activity_id = scenario.add_planned_activity(15).await;

    let response = scenario.approve(&scenario.hr, employee_activity_id).await;

    assert_eq!(response.status(), 400);
    assert_eq!(scenario.detail().await["pointsAchieved"], 0);
}
