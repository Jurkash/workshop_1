//! Every `api/promotion-criteria` route (C# `PromotionCriteriaController`): reads for any signed-in caller, changes
//! for `ManageAdmin`, versioning on edit, and the one-active-row-per-level rule. Created rows use the Android Lead
//! levels, which are not seeded, and are deactivated again so later runs start from the same state.

mod common;

use common::*;
use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

fn request(sub_level: &str, score: i32) -> Value {
    json!({
        "technology": "Android", "seniority": "Lead", "subLevel": sub_level,
        "workExperienceFromMonths": 60, "workExperienceToMonths": null, "requiredExperience": "Leads a team",
        "englishLevel": "UpperIntermediate", "requiredActivityId": null, "keRequired": "Lead", "activitiesScore": score
    })
}

async fn create(app: &TestApp, admin: &TestUser, body: &Value) -> Value {
    let response = app.post("/api/promotion-criteria").user(admin).json(body).send().await;
    assert_eq!(response.status(), 201, "{}", response.text());
    let created = response.json_value();
    let location = response.header("location").unwrap_or_default();
    assert!(
        location.ends_with(&format!("/api/promotion-criteria/{}", created["id"])),
        "{location}"
    );
    created
}

async fn delete(app: &TestApp, admin: &TestUser, id: &Value) {
    let response = app
        .delete(&format!("/api/promotion-criteria/{id}"))
        .user(admin)
        .send()
        .await;
    assert_eq!(response.status(), 204, "{}", response.text());
}

#[tokio::test]
async fn every_route_needs_a_signed_in_caller() {
    let h = start().await;
    for (method, path) in [
        ("GET", "/api/promotion-criteria"),
        ("POST", "/api/promotion-criteria"),
        ("GET", "/api/promotion-criteria/1"),
        ("PUT", "/api/promotion-criteria/1"),
        ("DELETE", "/api/promotion-criteria/1"),
        ("PATCH", "/api/promotion-criteria/1/reactivate"),
    ] {
        let response = h.request(method.parse().expect("method"), path).send().await;
        assert_eq!(response.status(), 401, "{method} {path}");
    }
}

#[tokio::test]
async fn any_caller_reads_but_only_an_admin_changes_criteria() {
    let h = start().await;
    let user = somebody(&h);
    let reader = TestUser {
        manage: leohr_testkit::Access::Write,
        ..somebody(&h)
    };

    let list = ok(h.get("/api/promotion-criteria").user(&user).send().await, "list");
    let one = ok(
        h.get(&format!("/api/promotion-criteria/{}", list[0]["id"]))
            .user(&user)
            .send()
            .await,
        "one",
    );

    assert_eq!(one["id"], list[0]["id"]);
    for caller in [&user, &reader] {
        for (method, path) in [
            ("POST", "/api/promotion-criteria"),
            ("PUT", "/api/promotion-criteria/1"),
            ("DELETE", "/api/promotion-criteria/1"),
            ("PATCH", "/api/promotion-criteria/1/reactivate"),
        ] {
            let response = h
                .request(method.parse().expect("method"), path)
                .user(caller)
                .json(&request("Strong", 1))
                .send()
                .await;
            assert_eq!(response.status(), 403, "{method} {path}");
        }
    }
}

#[tokio::test]
async fn the_list_filters_by_technology_and_activity_and_is_sorted_by_level() {
    let h = start().await;
    let user = somebody(&h);

    let dotnet = ok(
        h.get("/api/promotion-criteria?technology=Dotnet")
            .user(&user)
            .send()
            .await,
        "dotnet",
    );
    let by_number = ok(
        h.get("/api/promotion-criteria?technology=0").user(&user).send().await,
        "by number",
    );
    let undefined_number = ok(
        h.get("/api/promotion-criteria?technology=99").user(&user).send().await,
        "99",
    );
    let unparsed = ok(
        h.get("/api/promotion-criteria?technology=dotnet")
            .user(&user)
            .send()
            .await,
        "lower case",
    );
    let all = ok(h.get("/api/promotion-criteria").user(&user).send().await, "all");
    let with_inactive = ok(
        h.get("/api/promotion-criteria?includeInactive=true")
            .user(&user)
            .send()
            .await,
        "inactive",
    );
    let bad_flag = h
        .get("/api/promotion-criteria?includeInactive=maybe")
        .user(&user)
        .send()
        .await;

    let dotnet = dotnet.as_array().cloned().unwrap_or_default();
    assert!(!dotnet.is_empty());
    assert!(
        dotnet
            .iter()
            .all(|c| c["technology"] == "Dotnet" && c["isActive"] == true)
    );
    assert_eq!(by_number.as_array().map(Vec::len), Some(dotnet.len()));
    assert_eq!(undefined_number.as_array().map(Vec::len), Some(0));
    assert_eq!(unparsed.as_array().map(Vec::len), all.as_array().map(Vec::len));
    assert!(with_inactive.as_array().map(Vec::len) >= all.as_array().map(Vec::len));
    assert_eq!(bad_flag.status(), 400);
    let order: Vec<(String, String)> = dotnet
        .iter()
        .map(|c| {
            (
                c["seniority"].as_str().unwrap_or_default().to_owned(),
                c["subLevel"].to_string(),
            )
        })
        .collect();
    assert_eq!(order.first().map(|o| o.0.as_str()), Some("Trainee"));
}

#[tokio::test]
async fn an_unknown_or_malformed_id_is_not_found_or_a_bad_request() {
    let h = start().await;
    let admin = hr(&h);
    let missing = i32::MAX;

    for (method, path) in [
        ("GET", format!("/api/promotion-criteria/{missing}")),
        ("PUT", format!("/api/promotion-criteria/{missing}")),
        ("DELETE", format!("/api/promotion-criteria/{missing}")),
        ("PATCH", format!("/api/promotion-criteria/{missing}/reactivate")),
    ] {
        let response = h
            .request(method.parse().expect("method"), &path)
            .user(&admin)
            .json(&request("Strong", 1))
            .send()
            .await;
        assert_eq!(response.status(), 404, "{method} {path}");
        assert_eq!(
            error_message(&response),
            format!("Promotion criteria with id {missing} not found.")
        );
    }
    let malformed = h.get("/api/promotion-criteria/abc").user(&admin).send().await;
    assert_eq!(malformed.status(), 400);
}

#[tokio::test]
async fn create_validates_the_request_and_the_required_activity() {
    let h = start().await;
    let admin = hr(&h);
    let mut too_long = request("Strong", 1);
    too_long["workExperienceFromMonths"] = json!(601);
    too_long["requiredExperience"] = json!("x".repeat(301));
    let mut unknown_activity = request("Strong", 1);
    unknown_activity["requiredActivityId"] = json!(i32::MAX);

    let invalid = h
        .post("/api/promotion-criteria")
        .user(&admin)
        .json(&too_long)
        .send()
        .await;
    let bad_activity = h
        .post("/api/promotion-criteria")
        .user(&admin)
        .json(&unknown_activity)
        .send()
        .await;
    let seeded_level = h
        .post("/api/promotion-criteria")
        .user(&admin)
        .json(&json!({ "technology": "Android", "seniority": "Junior", "subLevel": "Strong", "englishLevel": "Intermediate", "keRequired": "None" }))
        .send()
        .await;

    assert_eq!(invalid.status(), 400);
    let fields: Vec<String> = invalid.json_value()["errors"]
        .as_object()
        .map(|e| e.keys().cloned().collect())
        .unwrap_or_default();
    assert!(fields.contains(&"WorkExperienceFromMonths".to_owned()), "{fields:?}");
    assert!(fields.contains(&"RequiredExperience".to_owned()), "{fields:?}");
    assert_eq!(bad_activity.status(), 400);
    assert_eq!(
        error_message(&bad_activity),
        "The required achievement must be an active activity available for this technology."
    );
    assert_eq!(seeded_level.status(), 409);
    assert_eq!(
        error_message(&seeded_level),
        "A criteria for this level already exists on this technology."
    );
}

#[tokio::test]
async fn created_criteria_are_read_versioned_on_edit_and_reactivated_only_when_the_level_is_free() {
    let h = start().await;
    let admin = hr(&h);
    let activity_id = create_catalog_activity(&h, 5).await;
    let mut with_activity = request("Strong", 70);
    with_activity["requiredActivityId"] = json!(activity_id);

    let first = create(&h, &admin, &with_activity).await;
    let read = ok(
        h.get(&format!("/api/promotion-criteria/{}", first["id"]))
            .user(&admin)
            .send()
            .await,
        "read",
    );
    let soft = ok(
        h.put(&format!("/api/promotion-criteria/{}", first["id"]))
            .user(&admin)
            .json(&request("Strong", 80))
            .send()
            .await,
        "soft edit",
    );
    let hard = ok(
        h.put(&format!("/api/promotion-criteria/{}?mode=Hard", soft["id"]))
            .user(&admin)
            .json(&request("Strong", 90))
            .send()
            .await,
        "hard edit",
    );
    let bad_mode = h
        .put(&format!("/api/promotion-criteria/{}?mode=Sideways", hard["id"]))
        .user(&admin)
        .json(&request("Strong", 90))
        .send()
        .await;
    let taken = h
        .put(&format!("/api/promotion-criteria/{}", first["id"]))
        .user(&admin)
        .json(&request("Strong", 1))
        .send()
        .await;
    let reactivate_taken = h
        .patch(&format!("/api/promotion-criteria/{}/reactivate", first["id"]))
        .user(&admin)
        .send()
        .await;
    delete(&h, &admin, &hard["id"]).await;
    let reactivated = ok(
        h.patch(&format!("/api/promotion-criteria/{}/reactivate", first["id"]))
            .user(&admin)
            .send()
            .await,
        "reactivate",
    );
    delete(&h, &admin, &first["id"]).await;

    assert_eq!(read["requiredActivityId"], activity_id);
    assert!(
        read["requiredActivityName"]
            .as_str()
            .is_some_and(|n| n.starts_with("Test course"))
    );
    assert_ne!(soft["id"], first["id"]);
    assert_eq!(soft["activitiesScore"], 80);
    assert_eq!(hard["id"], soft["id"]);
    assert_eq!(hard["activitiesScore"], 90);
    assert_eq!(bad_mode.status(), 400);
    assert_eq!(taken.status(), 409);
    assert_eq!(reactivate_taken.status(), 409);
    assert_eq!(
        error_message(&reactivate_taken),
        "An active criteria for this level already exists on this technology."
    );
    assert_eq!(reactivated["isActive"], true);
    let all = ok(
        h.get("/api/promotion-criteria?technology=Android&includeInactive=true")
            .user(&admin)
            .send()
            .await,
        "all",
    );
    assert!(
        all.as_array()
            .into_iter()
            .flatten()
            .any(|c| c["id"] == first["id"] && c["isActive"] == false)
    );
}
