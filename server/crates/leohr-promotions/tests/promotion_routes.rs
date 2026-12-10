//! The read, create, update and not-found answers of the `api/promotions` routes, and sign-in and policy on all of them.

mod common;

use common::*;
use serde_json::json;

/// Every route of the slice with a concrete path (`{id}` = `promotion`, `{employeeActivityId}` = 1).
fn routes(promotion: i32, employee_id: &str) -> Vec<(&'static str, String)> {
    vec![
        ("GET", "/api/promotions".to_owned()),
        ("POST", "/api/promotions".to_owned()),
        ("GET", format!("/api/promotions/{promotion}")),
        ("PATCH", format!("/api/promotions/{promotion}")),
        ("GET", "/api/promotions/active".to_owned()),
        ("GET", "/api/promotions/my-level".to_owned()),
        ("GET", format!("/api/promotions/active/{employee_id}")),
        ("GET", "/api/promotions/by-company-id/person".to_owned()),
        ("GET", format!("/api/promotions/target-levels?employeeId={employee_id}")),
        ("GET", "/api/promotions/pending-approvals".to_owned()),
        ("GET", format!("/api/promotions/{promotion}/email-recipients")),
        ("POST", format!("/api/promotions/{promotion}/send")),
        ("PUT", format!("/api/promotions/{promotion}/criteria")),
        ("PUT", format!("/api/promotions/{promotion}/criteria-verification")),
        ("POST", format!("/api/promotions/{promotion}/activities")),
        ("POST", format!("/api/promotions/{promotion}/activities/batch")),
        ("DELETE", format!("/api/promotions/{promotion}/activities/1")),
        ("PATCH", format!("/api/promotions/{promotion}/activities/1/approve")),
        (
            "PATCH",
            format!("/api/promotions/{promotion}/activities/1/revert-approval"),
        ),
    ]
}

#[tokio::test]
async fn every_route_needs_a_signed_in_caller() {
    let h = start().await;
    for (method, path) in routes(1, "someone") {
        let response = h.request(method.parse().expect("method"), &path).send().await;
        assert_eq!(response.status(), 401, "{method} {path}");
    }
}

#[tokio::test]
async fn the_manage_routes_refuse_a_caller_without_manage_access() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let user = somebody(&h);
    let manage_routes = [
        ("POST", "/api/promotions".to_owned()),
        ("PATCH", format!("/api/promotions/{}", scenario.promotion_id)),
        (
            "GET",
            format!("/api/promotions/target-levels?employeeId={}", scenario.employee.id),
        ),
        ("GET", "/api/promotions/pending-approvals".to_owned()),
        (
            "GET",
            format!("/api/promotions/{}/email-recipients", scenario.promotion_id),
        ),
        ("POST", format!("/api/promotions/{}/send", scenario.promotion_id)),
        ("PUT", format!("/api/promotions/{}/criteria", scenario.promotion_id)),
        (
            "PATCH",
            format!("/api/promotions/{}/activities/1/approve", scenario.promotion_id),
        ),
        (
            "PATCH",
            format!("/api/promotions/{}/activities/1/revert-approval", scenario.promotion_id),
        ),
    ];
    for (method, path) in manage_routes {
        let response = h
            .request(method.parse().expect("method"), &path)
            .user(&user)
            .json(&json!({}))
            .send()
            .await;
        assert_eq!(response.status(), 403, "{method} {path}");
    }
}

#[tokio::test]
async fn the_list_pages_by_employee_and_rejects_a_bad_page_number() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let path = format!(
        "/api/promotions?employeeId={}&pageNumber=1&pageSize=10",
        scenario.employee.id
    );

    let page = ok(h.get(&path).user(&scenario.hr).send().await, "list");
    let bad = h.get("/api/promotions?pageNumber=abc").user(&scenario.hr).send().await;

    assert_eq!(page["totalCount"], 1);
    assert_eq!(page["items"][0]["id"], scenario.promotion_id);
    assert_eq!(bad.status(), 400);
}

#[tokio::test]
async fn create_validates_the_request_and_needs_a_known_employee() {
    let h = start().await;
    let hr = hr(&h);

    let invalid = h
        .post("/api/promotions")
        .user(&hr)
        .json(&json!({ "employeeId": "", "toRole": "" }))
        .send()
        .await;
    let unknown = h
        .post("/api/promotions")
        .user(&hr)
        .json(&create_request("nobody-at-all"))
        .send()
        .await;

    assert_eq!(invalid.status(), 400);
    assert_eq!(unknown.status(), 404);
}

#[tokio::test]
async fn a_second_open_promotion_for_an_employee_is_a_conflict() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;

    let response = h
        .post("/api/promotions")
        .user(&scenario.hr)
        .json(&create_request(&scenario.employee.id))
        .send()
        .await;

    assert_eq!(response.status(), 409);
    assert_eq!(error_code(&response), "DUPLICATE_RESOURCE");
}

#[tokio::test]
async fn an_unknown_promotion_is_not_found_on_every_promotion_route() {
    let h = start().await;
    let hr = hr(&h);
    let missing = i32::MAX;
    let reads = [
        ("GET", format!("/api/promotions/{missing}"), json!({})),
        (
            "PATCH",
            format!("/api/promotions/{missing}"),
            json!({ "promotionHolderId": "x", "toRole": TARGET_LEVEL }),
        ),
        ("GET", format!("/api/promotions/{missing}/email-recipients"), json!({})),
        ("POST", format!("/api/promotions/{missing}/send"), json!({})),
        (
            "PUT",
            format!("/api/promotions/{missing}/criteria"),
            json!({ "label": "English level", "met": true }),
        ),
        (
            "PUT",
            format!("/api/promotions/{missing}/criteria-verification"),
            json!({}),
        ),
        (
            "POST",
            format!("/api/promotions/{missing}/activities"),
            json!({ "activityId": 1 }),
        ),
        (
            "POST",
            format!("/api/promotions/{missing}/activities/batch"),
            json!([1]),
        ),
    ];
    for (method, path, body) in reads {
        let response = h
            .request(method.parse().expect("method"), &path)
            .user(&hr)
            .json(&body)
            .send()
            .await;
        assert_eq!(response.status(), 404, "{method} {path}: {}", response.text());
    }
    let not_a_number = h.get("/api/promotions/abc").user(&hr).send().await;
    assert_eq!(not_a_number.status(), 404);
}

#[tokio::test]
async fn update_validates_the_request_and_changes_holder_and_level() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let holder = h.employees.add();
    let path = format!("/api/promotions/{}", scenario.promotion_id);

    let invalid = h
        .patch(&path)
        .user(&scenario.hr)
        .json(&json!({ "promotionHolderId": "", "toRole": "" }))
        .send()
        .await;
    let updated = h
        .patch(&path)
        .user(&scenario.hr)
        .json(&json!({ "promotionHolderId": holder.id, "toRole": TARGET_LEVEL }))
        .send()
        .await;

    assert_eq!(invalid.status(), 400);
    assert_eq!(updated.status(), 204, "{}", updated.text());
    assert_eq!(scenario.stored_promotion().await.promotion_holder_id, holder.id);
}

#[tokio::test]
async fn the_employee_reads_their_own_promotion_level_and_company_id() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let employee = scenario.employee_user();
    let company_id = scenario.employee.email.split('@').next().unwrap_or_default().to_owned();

    let active = ok(h.get("/api/promotions/active").user(&employee).send().await, "active");
    let level = ok(
        h.get("/api/promotions/my-level").user(&employee).send().await,
        "my level",
    );
    let by_company = ok(
        h.get(&format!("/api/promotions/by-company-id/{company_id}"))
            .user(&scenario.hr)
            .send()
            .await,
        "by company id",
    );
    let none = somebody(&h);
    let no_active = h.get("/api/promotions/active").user(&none).send().await;
    let unknown_company = h
        .get("/api/promotions/by-company-id/nobody-at-all")
        .user(&scenario.hr)
        .send()
        .await;

    assert_eq!(active["id"], scenario.promotion_id);
    assert!(level.is_object());
    assert_eq!(by_company["id"], scenario.promotion_id);
    assert_eq!(no_active.status(), 404);
    assert_eq!(unknown_company.status(), 404);
}

#[tokio::test]
async fn an_employee_without_an_open_promotion_has_no_active_one() {
    let h = start().await;
    let hr = hr(&h);
    let employee = h.employees.add();

    let response = h
        .get(&format!("/api/promotions/active/{}", employee.id))
        .user(&hr)
        .send()
        .await;

    assert_eq!(response.status(), 204);
}

#[tokio::test]
async fn target_levels_need_an_employee_id_and_a_known_employee() {
    let h = start().await;
    let hr = hr(&h);
    let employee = dotnet_junior(&h);

    let levels = ok(
        h.get(&format!("/api/promotions/target-levels?employeeId={}", employee.id))
            .user(&hr)
            .send()
            .await,
        "target levels",
    );
    let missing = h.get("/api/promotions/target-levels").user(&hr).send().await;
    let unknown = h
        .get("/api/promotions/target-levels?employeeId=nobody-at-all")
        .user(&hr)
        .send()
        .await;

    assert_eq!(levels["technology"], "Dotnet");
    assert!(levels["levels"].as_array().is_some_and(|l| !l.is_empty()));
    assert_eq!(missing.status(), 400);
    assert_eq!(unknown.status(), 404);
}
