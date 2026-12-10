//! Editing a catalogue activity: a hard edit changes it in place, a soft (history-preserving) edit creates a new
//! version and moves only the open records to it, and an activity a promotion criteria requires can't be retired.

mod common;

use common::*;
use leohr_testkit::unique;
use serde_json::{Value, json};

fn find(list: &Value, id: i32) -> Option<&Value> {
    list.as_array()?.iter().find(|a| a["id"] == id)
}

#[tokio::test]
async fn a_hard_edit_changes_the_activity_in_place() {
    let h = start().await;
    let id = create_activity(&h.app, "SelfCourses", "SixMonths", 10).await;
    let name = unique("Test renamed");
    let response = h
        .app
        .put(&format!("/api/activities/{id}?mode=hard"))
        .user(&hr())
        .json(&json!({ "category": "Certifications", "name": name, "withinPeriod": "OverallActive", "points": 20 }))
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    let dto = response.json_value();
    assert_eq!(dto["id"], id);
    assert_eq!(dto["category"], "Certifications");
    assert_eq!(dto["withinPeriod"], "OverallActive");
    assert_eq!(dto["points"], 20);
    assert_eq!(dto["technology"], Value::Null);
}

#[tokio::test]
async fn a_soft_edit_creates_a_new_version_and_moves_only_open_records() {
    let h = start().await;
    let old_id = create_activity(&h.app, "SelfCourses", "SixMonths", 10).await;
    let employee = employee_id();
    let planned = plan(&h.app, &employee, old_id).await;
    let approved = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": old_id, "status": "Approved", "accomplishedOn": days_ago(3) }),
    )
    .await;
    assert_eq!(approved.status(), 201);
    let approved_id = id_of(&approved);
    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    let in_sent = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": old_id, "status": "SelfReported", "accomplishedOn": days_ago(3) }),
    )
    .await;
    assert_eq!(in_sent.status(), 201);
    sqlx::query!(
        "UPDATE employee_activities SET promotion_id = $1 WHERE id = $2",
        sent,
        id_of(&in_sent)
    )
    .execute(h.app.db())
    .await
    .ok();

    let response = h
        .app
        .put(&format!("/api/activities/{old_id}"))
        .user(&hr())
        .json(
            &json!({ "category": "SelfCourses", "name": unique("Test v2"), "withinPeriod": "SixMonths", "points": 12 }),
        )
        .send()
        .await;
    assert_eq!(response.status(), 200, "{}", response.text());
    let new_id = id_of(&response);
    assert_ne!(new_id, old_id);
    assert_eq!(response.json_value()["isActive"], true);

    let old = h.app.get(&format!("/api/activities/{old_id}")).user(&hr()).send().await;
    assert_eq!(old.json_value()["isActive"], false);
    let activity_of = |id: i32| {
        let app = &h.app;
        let employee = employee.clone();
        async move {
            app.get(&format!("/api/employees/{employee}/activities/{id}"))
                .user(&hr())
                .send()
                .await
                .json_value()["activityId"]
                .clone()
        }
    };
    assert_eq!(
        activity_of(planned).await,
        new_id,
        "an open record follows the new version"
    );
    assert_eq!(
        activity_of(approved_id).await,
        old_id,
        "an approved record keeps the version it was judged by"
    );
    assert_eq!(
        activity_of(id_of(&in_sent)).await,
        old_id,
        "a sent promotion's record stays as it was"
    );
}

#[tokio::test]
async fn an_activity_a_criteria_requires_cannot_be_deactivated_or_versioned() {
    let h = start().await;
    let id = create_activity(&h.app, "Mentorship", "TwelveMonths", 8).await;
    require_in_criteria(&h.app, "Flutter", id).await;

    let dto = h
        .app
        .get(&format!("/api/activities/{id}"))
        .user(&hr())
        .send()
        .await
        .json_value();
    assert_eq!(dto["isPromotionRequirement"], true);
    let listed = h.app.get("/api/activities").user(&hr()).send().await.json_value();
    assert_eq!(
        find(&listed, id).map(|a| a["isPromotionRequirement"].clone()),
        Some(json!(true))
    );

    let message = "This activity is required by one or more promotion criteria and cannot be deactivated. Update those criteria first.";
    let delete = h.app.delete(&format!("/api/activities/{id}")).user(&hr()).send().await;
    assert_eq!(delete.status(), 400);
    assert_eq!(error_message(&delete), message);
    let body =
        json!({ "category": "Mentorship", "name": unique("Test v2"), "withinPeriod": "TwelveMonths", "points": 9 });
    let soft = h
        .app
        .put(&format!("/api/activities/{id}"))
        .user(&hr())
        .json(&body)
        .send()
        .await;
    assert_eq!(soft.status(), 400);
    assert_eq!(error_message(&soft), message);
    let hard = h
        .app
        .put(&format!("/api/activities/{id}?mode=Hard"))
        .user(&hr())
        .json(&body)
        .send()
        .await;
    assert_eq!(hard.status(), 200);
    assert_eq!(hard.json_value()["isPromotionRequirement"], true);

    release_criteria(&h.app, "Flutter").await;
    assert_eq!(
        h.app
            .delete(&format!("/api/activities/{id}"))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );
}
