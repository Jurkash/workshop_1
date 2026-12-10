//! Every `api/knowledge-evaluations` route (C# `KnowledgeEvaluationsController`): sign-in and policy first, then the
//! `KnowledgeEvaluation` feature gate (404 when off), then the request and result rules.

mod common;

use common::*;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

fn routes(promotion_id: i32, id: i32) -> Vec<(&'static str, String)> {
    vec![
        ("GET", "/api/knowledge-evaluations".to_owned()),
        ("GET", format!("/api/knowledge-evaluations/promotion/{promotion_id}")),
        ("POST", format!("/api/knowledge-evaluations/promotion/{promotion_id}")),
        ("PUT", format!("/api/knowledge-evaluations/{id}/request")),
        ("PATCH", format!("/api/knowledge-evaluations/{id}")),
    ]
}

fn request_body(days: i64, comment: Option<&str>) -> Value {
    json!({ "requestedDate": days_from_today(days), "requestedOption": "OnDate", "comment": comment })
}

async fn request(app: &TestApp, user: &TestUser, promotion_id: i32, body: &Value) -> TestResponse {
    app.post(&format!("/api/knowledge-evaluations/promotion/{promotion_id}"))
        .user(user)
        .json(body)
        .send()
        .await
}

async fn record(app: &TestApp, user: &TestUser, id: &Value, body: &Value) -> TestResponse {
    app.patch(&format!("/api/knowledge-evaluations/{id}"))
        .user(user)
        .json(body)
        .send()
        .await
}

#[tokio::test]
async fn every_route_needs_a_signed_in_caller() {
    let h = start().await;
    for (method, path) in routes(1, 1) {
        let response = h.request(method.parse().expect("method"), &path).send().await;
        assert_eq!(response.status(), 401, "{method} {path}");
    }
}

#[tokio::test]
async fn with_the_feature_off_every_route_is_not_found_after_the_policy_check() {
    let h = start().await;
    let off = another_app(&h, &[("FeatureManagement:KnowledgeEvaluation", "false")]).await;
    let admin = hr(&off);
    for (method, path) in routes(1, 1) {
        let response = off
            .request(method.parse().expect("method"), &path)
            .user(&admin)
            .json(&json!({}))
            .send()
            .await;
        assert_eq!(response.status(), 404, "{method} {path}");
    }
    let employee = somebody(&off);
    assert_eq!(
        off.get("/api/knowledge-evaluations")
            .user(&employee)
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        off.patch("/api/knowledge-evaluations/1")
            .user(&employee)
            .json(&json!({}))
            .send()
            .await
            .status(),
        403
    );
}

#[tokio::test]
async fn hr_lists_evaluations_with_planned_ones_first_and_names_resolved() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let created = ok(
        request(
            &h,
            &scenario.employee_user(),
            scenario.promotion_id,
            &request_body(2, None),
        )
        .await,
        "request",
    );

    let all = ok(
        h.get("/api/knowledge-evaluations").user(&scenario.hr).send().await,
        "list",
    );
    let forbidden = h
        .get("/api/knowledge-evaluations")
        .user(&scenario.employee_user())
        .send()
        .await;

    let items = all.as_array().cloned().unwrap_or_default();
    let mine = items
        .iter()
        .find(|e| e["id"] == created["id"])
        .expect("the new evaluation");
    assert_eq!(
        mine["employeeName"],
        format!("{} {}", scenario.employee.first_name, scenario.employee.last_name)
    );
    assert_eq!(mine["status"], "Planned");
    let first_done = items
        .iter()
        .position(|e| e["status"] != "Planned")
        .unwrap_or(items.len());
    assert!(items[first_done..].iter().all(|e| e["status"] != "Planned"));
    assert_eq!(forbidden.status(), 403);
}

#[tokio::test]
async fn the_latest_evaluation_of_a_promotion_or_none() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let path = format!("/api/knowledge-evaluations/promotion/{}", scenario.promotion_id);

    let none = h.get(&path).user(&scenario.hr).send().await;
    let created = ok(
        request(
            &h,
            &scenario.employee_user(),
            scenario.promotion_id,
            &request_body(2, None),
        )
        .await,
        "request",
    );
    let latest = ok(h.get(&path).user(&scenario.employee_user()).send().await, "latest");
    let unknown = h
        .get(&format!("/api/knowledge-evaluations/promotion/{}", i32::MAX))
        .user(&scenario.hr)
        .send()
        .await;
    let malformed = h
        .get("/api/knowledge-evaluations/promotion/abc")
        .user(&scenario.hr)
        .send()
        .await;

    assert_eq!(none.status(), 204);
    assert_eq!(latest["id"], created["id"]);
    assert_eq!(unknown.status(), 404);
    assert_eq!(malformed.status(), 404);
}

#[tokio::test]
async fn a_request_follows_the_rules_of_the_promotion_and_its_earlier_evaluations() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let employee = scenario.employee_user();
    let id = scenario.promotion_id;

    let too_long = request(&h, &employee, id, &request_body(2, Some(&"x".repeat(1001)))).await;
    let in_past = request(&h, &employee, id, &request_body(-1, None)).await;
    let unknown = request(&h, &employee, i32::MAX, &request_body(2, None)).await;
    let first = ok(
        request(&h, &employee, id, &request_body(2, Some("  After the release  "))).await,
        "request",
    );
    let planned_again = request(&h, &employee, id, &request_body(3, None)).await;

    assert_eq!(too_long.status(), 400);
    assert_eq!(in_past.status(), 400);
    assert_eq!(error_message(&in_past), "The requested date can't be in the past.");
    assert_eq!(unknown.status(), 404);
    assert_eq!(first["comment"], "After the release");
    assert_eq!(planned_again.status(), 409);
    assert_eq!(
        error_message(&planned_again),
        "A knowledge evaluation is already planned for this promotion."
    );

    ok(
        record(&h, &scenario.hr, &first["id"], &json!({ "status": "Successful" })).await,
        "successful",
    );
    let after_success = request(&h, &employee, id, &request_body(3, None)).await;
    assert_eq!(after_success.status(), 400);
    assert_eq!(
        error_message(&after_success),
        "The knowledge evaluation for this promotion is already successful."
    );
}

#[tokio::test]
async fn a_request_is_refused_when_the_level_needs_none_or_it_was_met_by_hand() {
    let h = start().await;
    let not_required = Scenario::create(&h, 60, "None").await;
    let response = request(
        &h,
        &not_required.employee_user(),
        not_required.promotion_id,
        &request_body(2, None),
    )
    .await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        error_message(&response),
        "The promotion's level doesn't require a knowledge evaluation."
    );

    let met = Scenario::create(&h, 60, "Junior").await;
    ok(met.set_criterion("KE required", true).await, "tick by hand");
    let response = request(&h, &met.employee_user(), met.promotion_id, &request_body(2, None)).await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        error_message(&response),
        "The knowledge evaluation is already marked as met for this promotion."
    );
}

#[tokio::test]
async fn the_employee_changes_a_planned_undated_request() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let employee = scenario.employee_user();
    let created = ok(
        request(&h, &employee, scenario.promotion_id, &request_body(2, None)).await,
        "request",
    );
    let path = format!("/api/knowledge-evaluations/{}/request", created["id"]);

    let changed = ok(
        h.put(&path)
            .user(&employee)
            .json(
                &json!({ "requestedDate": days_from_today(5), "requestedOption": "AnyTimeAfter", "comment": "Later" }),
            )
            .send()
            .await,
        "change request",
    );
    let in_past = h.put(&path).user(&employee).json(&request_body(-1, None)).send().await;
    let someone_else = h
        .put(&path)
        .user(&scenario.hr)
        .json(&request_body(5, None))
        .send()
        .await;
    let unknown = h
        .put(&format!("/api/knowledge-evaluations/{}/request", i32::MAX))
        .user(&employee)
        .json(&request_body(5, None))
        .send()
        .await;
    ok(
        record(
            &h,
            &scenario.hr,
            &created["id"],
            &json!({ "status": "Planned", "evaluationDate": days_from_today(4) }),
        )
        .await,
        "date",
    );
    let locked = h.put(&path).user(&employee).json(&request_body(6, None)).send().await;

    assert_eq!(changed["requestedOption"], "AnyTimeAfter");
    assert_eq!(changed["requestedDate"], days_from_today(5).to_string());
    assert_eq!(changed["comment"], "Later");
    assert_eq!(in_past.status(), 400);
    assert_eq!(someone_else.status(), 403);
    assert_eq!(unknown.status(), 404);
    assert_eq!(locked.status(), 400);
    assert_eq!(
        error_message(&locked),
        "The request can only be changed while the evaluation is planned and has no date yet."
    );
}

#[tokio::test]
async fn hr_records_the_date_examiner_link_and_result() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "Junior").await;
    let created = ok(
        request(
            &h,
            &scenario.employee_user(),
            scenario.promotion_id,
            &request_body(2, None),
        )
        .await,
        "request",
    );
    let id = &created["id"];
    let examiner = h.employees.add();

    let bad_link = record(&h, &scenario.hr, id, &json!({ "link": "ftp://example.test/x" })).await;
    let unknown_examiner = record(&h, &scenario.hr, id, &json!({ "conductedById": "nobody-at-all" })).await;
    let past_date = record(&h, &scenario.hr, id, &json!({ "evaluationDate": days_from_today(-1) })).await;
    let too_long = record(
        &h,
        &scenario.hr,
        id,
        &json!({ "link": format!("https://x.test/{}", "a".repeat(500)) }),
    )
    .await;
    let by_employee = record(&h, &scenario.employee_user(), id, &json!({})).await;
    let unknown = record(&h, &scenario.hr, &json!(i32::MAX), &json!({})).await;
    let malformed = h
        .patch("/api/knowledge-evaluations/abc")
        .user(&scenario.hr)
        .json(&json!({}))
        .send()
        .await;
    let scheduled = ok(
        record(
            &h,
            &scenario.hr,
            id,
            &json!({ "conductedById": examiner.id, "evaluationDate": days_from_today(3), "link": " https://meet.example.test/abc " }),
        )
        .await,
        "schedule",
    );
    ok(
        record(&h, &scenario.hr, id, &json!({ "status": "Unsuccessful" })).await,
        "result",
    );
    let after_result = record(&h, &scenario.hr, id, &json!({ "status": "Successful" })).await;

    assert_eq!(bad_link.status(), 400);
    assert_eq!(
        error_message(&bad_link),
        "The link must be a valid http or https address."
    );
    assert_eq!(unknown_examiner.status(), 404);
    assert_eq!(past_date.status(), 400);
    assert_eq!(too_long.status(), 400);
    assert_eq!(by_employee.status(), 403);
    assert_eq!(unknown.status(), 404);
    assert_eq!(malformed.status(), 404);
    assert_eq!(
        scheduled["conductedByName"],
        format!("{} {}", examiner.first_name, examiner.last_name)
    );
    assert_eq!(scheduled["link"], "https://meet.example.test/abc");
    assert_eq!(after_result.status(), 400);
    assert_eq!(
        error_message(&after_result),
        "A knowledge evaluation with a recorded result can't be edited."
    );
    let latest = ok(
        h.get(&format!(
            "/api/knowledge-evaluations/promotion/{}",
            scenario.promotion_id
        ))
        .user(&scenario.hr)
        .send()
        .await,
        "latest",
    );
    assert_eq!(latest["status"], "Unsuccessful");
    assert!(!has_label(&scenario.detail().await, "KE required"));
}
