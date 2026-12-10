//! The activity catalogue (`api/activities`): reads for everyone signed in, edits for promotion admins, unique
//! active names, and deactivation/reactivation. Edits and versions are in `activity_versions.rs`.

mod common;

use common::*;
use leohr_testkit::{TestUser, unique};
use serde_json::{Value, json};

fn find(list: &Value, id: i32) -> Option<&Value> {
    list.as_array()?.iter().find(|a| a["id"] == id)
}

#[tokio::test]
async fn an_admin_creates_an_activity_and_anyone_signed_in_reads_it() {
    let h = start().await;
    let name = unique("Test course");
    let created = h
        .app
        .post("/api/activities")
        .header("Host", "leohr.example.test")
        .user(&hr())
        .json(&json!({ "category": "rnd", "name": format!("  {name} "), "withinPeriod": 1, "points": 15, "technology": "Dotnet" }))
        .send()
        .await;
    assert_eq!(created.status(), 201, "{}", created.text());
    let id = id_of(&created);
    assert_eq!(
        created.header("location"),
        Some(format!("http://leohr.example.test/api/activities/{id}").as_str())
    );
    assert_eq!(
        created.json_value(),
        json!({ "id": id, "category": "RnD", "name": name, "withinPeriod": "TwelveMonths", "points": 15,
                "isActive": true, "technology": "Dotnet", "isPromotionRequirement": false })
    );

    let employee = TestUser::employee(employee_id());
    let by_id = h.app.get(&format!("/api/activities/{id}")).user(&employee).send().await;
    assert_eq!(by_id.status(), 200);
    assert_eq!(by_id.json_value()["name"], name.as_str());

    let rnd = h.app.get("/api/activities?category=RnD").user(&employee).send().await;
    assert!(find(&rnd.json_value(), id).is_some());
    let other = h
        .app
        .get("/api/activities?category=SelfCourses")
        .user(&employee)
        .send()
        .await;
    assert!(find(&other.json_value(), id).is_none());
    let by_number = h.app.get("/api/activities?category=6").user(&employee).send().await;
    assert!(find(&by_number.json_value(), id).is_some(), "6 is RnD");
    let case_mismatch = h.app.get("/api/activities?category=rnd").user(&employee).send().await;
    assert!(
        find(&case_mismatch.json_value(), id).is_some(),
        "an unparsable category means no filter"
    );
    let undefined = h.app.get("/api/activities?category=77").user(&employee).send().await;
    assert_eq!(undefined.json_value(), json!([]));

    let grouped = h.app.get("/api/activities/group").user(&employee).send().await;
    assert_eq!(grouped.status(), 200);
    let groups = grouped.json_value();
    let categories: Vec<&str> = groups
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| g["category"].as_str())
        .collect();
    let mut sorted = categories.clone();
    sorted.sort_unstable();
    assert_eq!(categories, sorted, "groups come in category order");
    let rnd_group = groups.as_array().into_iter().flatten().find(|g| g["category"] == "RnD");
    assert!(rnd_group.is_some_and(|g| find(&g["activities"], id).is_some()));
}

#[tokio::test]
async fn reads_need_a_signed_in_caller_and_edits_need_a_promotion_admin() {
    let h = start().await;
    assert_eq!(h.app.get("/api/activities").send().await.status(), 401);
    assert_eq!(h.app.get("/api/activities/group").send().await.status(), 401);
    let body = json!({ "category": "RnD", "name": unique("Test"), "withinPeriod": "SixMonths", "points": 1 });
    let writer = TestUser {
        manage: leohr_testkit::Access::Write,
        ..TestUser::employee(employee_id())
    };
    for user in [TestUser::employee(employee_id()), writer] {
        assert_eq!(
            h.app
                .post("/api/activities")
                .user(&user)
                .json(&body)
                .send()
                .await
                .status(),
            403
        );
        assert_eq!(
            h.app
                .put("/api/activities/1")
                .user(&user)
                .json(&body)
                .send()
                .await
                .status(),
            403
        );
        assert_eq!(
            h.app
                .patch("/api/activities/1/reactivate")
                .user(&user)
                .send()
                .await
                .status(),
            403
        );
        assert_eq!(h.app.delete("/api/activities/1").user(&user).send().await.status(), 403);
    }
}

#[tokio::test]
async fn bad_input_is_a_400_and_an_unknown_activity_a_404() {
    let h = start().await;
    let invalid = h
        .app
        .post("/api/activities")
        .user(&hr())
        .json(&json!({ "category": "RnD", "name": " ", "withinPeriod": "SixMonths", "points": 1001 }))
        .send()
        .await;
    assert_eq!(invalid.status(), 400);
    let errors = &invalid.json_value()["errors"];
    assert_eq!(errors["Name"], json!(["The Name field is required."]));
    assert_eq!(
        errors["Points"],
        json!(["The field Points must be between 0 and 1000."])
    );

    let bad_id = h.app.get("/api/activities/abc").user(&hr()).send().await;
    assert_eq!(bad_id.status(), 400);
    assert_eq!(
        bad_id.json_value()["errors"]["id"],
        json!(["The value 'abc' is not valid."])
    );

    let bad_mode = h
        .app
        .put("/api/activities/1?mode=Medium")
        .user(&hr())
        .json(&json!({ "category": "RnD", "name": "x", "withinPeriod": "SixMonths", "points": 1 }))
        .send()
        .await;
    assert_eq!(bad_mode.status(), 400);
    assert_eq!(
        bad_mode.json_value()["errors"]["mode"],
        json!(["The value 'Medium' is not valid."])
    );

    let missing = h.app.get("/api/activities/2147483000").user(&hr()).send().await;
    assert_eq!(missing.status(), 404);
    assert_eq!(error_message(&missing), "Activity with id 2147483000 not found.");
    for response in [
        h.app
            .patch("/api/activities/2147483000/reactivate")
            .user(&hr())
            .send()
            .await,
        h.app.delete("/api/activities/2147483000").user(&hr()).send().await,
    ] {
        assert_eq!(response.status(), 404);
    }
}

#[tokio::test]
async fn an_active_name_is_unique_whatever_its_case_and_spaces() {
    let h = start().await;
    let name = unique("Test unique");
    let body = |name: &str| json!({ "category": "RnD", "name": name, "withinPeriod": "SixMonths", "points": 3 });
    let first = h
        .app
        .post("/api/activities")
        .user(&hr())
        .json(&body(&name))
        .send()
        .await;
    assert_eq!(first.status(), 201);
    let first_id = id_of(&first);

    let again = h
        .app
        .post("/api/activities")
        .user(&hr())
        .json(&body(&format!(" {} ", name.to_uppercase())))
        .send()
        .await;
    assert_eq!(again.status(), 409);
    assert_eq!(again.json_value()["errors"][0]["errorCode"], "DUPLICATE_RESOURCE");
    assert_eq!(
        error_message(&again),
        format!("An activity named '{}' already exists.", name.to_uppercase())
    );

    // Deactivated, the name is free again; reactivating the old one then collides with the new one.
    assert_eq!(
        h.app
            .delete(&format!("/api/activities/{first_id}"))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );
    let inactive = h
        .app
        .get(&format!("/api/activities/{first_id}"))
        .user(&hr())
        .send()
        .await;
    assert_eq!(inactive.json_value()["isActive"], false);
    let listed = h.app.get("/api/activities").user(&hr()).send().await;
    assert!(find(&listed.json_value(), first_id).is_none());
    let with_inactive = h
        .app
        .get("/api/activities?includeInactive=true")
        .user(&hr())
        .send()
        .await;
    assert!(find(&with_inactive.json_value(), first_id).is_some());

    let second = h
        .app
        .post("/api/activities")
        .user(&hr())
        .json(&body(&name))
        .send()
        .await;
    assert_eq!(second.status(), 201);
    let reactivate = h
        .app
        .patch(&format!("/api/activities/{first_id}/reactivate"))
        .user(&hr())
        .send()
        .await;
    assert_eq!(reactivate.status(), 409);

    assert_eq!(
        h.app
            .delete(&format!("/api/activities/{}", id_of(&second)))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );
    let reactivated = h
        .app
        .patch(&format!("/api/activities/{first_id}/reactivate"))
        .user(&hr())
        .send()
        .await;
    assert_eq!(reactivated.status(), 200);
    assert_eq!(reactivated.json_value()["isActive"], true);
}
