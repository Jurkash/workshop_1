//! The activity, approval, sending and criteria routes of `api/promotions`: rules, validation and conflicts.

mod common;

use common::*;
use leohr_testkit::TestUser;
use serde_json::json;

#[tokio::test]
async fn pending_approvals_list_reported_activities_for_hr() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let reported = scenario.add_reported_activity(10).await;

    let all = ok(
        h.get("/api/promotions/pending-approvals")
            .user(&scenario.hr)
            .send()
            .await,
        "pending",
    );
    let pending =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM employee_activities WHERE status = 'SelfReported'"#)
            .fetch_one(h.db())
            .await
            .expect("pending count");

    // The list stops at 1000 records, oldest first; the shared test database can hold more.
    let items = all.as_array().cloned().unwrap_or_default();
    assert!(pending > 1000 || items.iter().any(|a| a["employeeActivityId"] == reported));
}

#[tokio::test]
async fn email_recipients_and_send_validation() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let path = format!("/api/promotions/{}/send", scenario.promotion_id);
    let too_many: Vec<String> = (0..21).map(|i| format!("cc-{i}")).collect();

    let recipients = ok(
        h.get(&format!("/api/promotions/{}/email-recipients", scenario.promotion_id))
            .user(&scenario.hr)
            .send()
            .await,
        "recipients",
    );
    let invalid = h
        .post(&path)
        .user(&scenario.hr)
        .json(&json!({ "extraCcEmployeeIds": too_many }))
        .send()
        .await;
    let not_ready = scenario.send(&scenario.hr).await;

    assert!(recipients["to"].as_array().is_some_and(|to| !to.is_empty()));
    assert_eq!(invalid.status(), 400);
    assert_eq!(not_ready.status(), 400);
}

#[tokio::test]
async fn set_criterion_validates_the_label() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;

    let empty = scenario.set_criterion("", true).await;
    let unknown = scenario.set_criterion("No such criterion", true).await;

    assert_eq!(empty.status(), 400);
    assert_eq!(unknown.status(), 400);
}

#[tokio::test]
async fn activities_are_added_once_listed_in_batches_and_removed_while_planned() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let base = format!("/api/promotions/{}/activities", scenario.promotion_id);
    let first = scenario.create_catalog_activity(5).await;
    let second = scenario.create_catalog_activity(5).await;

    let added = ok(
        h.post(&base)
            .user(&scenario.hr)
            .json(&json!({ "activityId": first }))
            .send()
            .await,
        "add",
    );
    let again = h
        .post(&base)
        .user(&scenario.hr)
        .json(&json!({ "activityId": first }))
        .send()
        .await;
    let unknown = h
        .post(&base)
        .user(&scenario.hr)
        .json(&json!({ "activityId": i32::MAX }))
        .send()
        .await;
    let batch = ok(
        h.post(&format!("{base}/batch"))
            .user(&scenario.hr)
            .json(&json!([second, first, i32::MAX]))
            .send()
            .await,
        "batch",
    );
    let bad_batch = h
        .post(&format!("{base}/batch"))
        .user(&scenario.hr)
        .json(&json!({ "x": 1 }))
        .send()
        .await;
    let removed = h
        .delete(&format!("{base}/{}", added["employeeActivityId"]))
        .user(&scenario.hr)
        .send()
        .await;

    assert_eq!(again.status(), 409);
    assert_eq!(unknown.status(), 404);
    assert_eq!(batch["added"].as_array().map(Vec::len), Some(1));
    assert_eq!(batch["notFound"], json!([i32::MAX]));
    assert_eq!(batch["alreadyExists"], json!([first]));
    assert_eq!(bad_batch.status(), 400);
    assert_eq!(removed.status(), 204, "{}", removed.text());
}

#[tokio::test]
async fn approval_rules_on_the_activity_routes() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let reported = scenario.add_reported_activity(10).await;
    let base = format!("/api/promotions/{}/activities/{reported}", scenario.promotion_id);

    let no_date = h
        .patch(&format!("{base}/approve"))
        .user(&scenario.hr)
        .json(&json!({}))
        .send()
        .await;
    let not_approved = scenario.revert_approval(reported).await;
    ok(scenario.approve(&scenario.hr, reported).await, "approve");
    let not_planned = h.delete(&base).user(&scenario.hr).send().await;
    let other: TestUser = somebody(&h);
    let foreign = h.delete(&base).user(&other).send().await;

    assert_eq!(no_date.status(), 400);
    assert_eq!(not_approved.status(), 400);
    assert_eq!(not_planned.status(), 400);
    assert_eq!(foreign.status(), 403);
}
