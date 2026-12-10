//! The rules for recording an employee's activity: which status a caller may create, the date checks, the
//! promotion it joins, the validity periods, carry-over clones kept out of the lists, and the list filters.

mod common;

use common::*;
use leohr_testkit::TestUser;
use serde_json::{Value, json};

#[tokio::test]
async fn creating_follows_the_status_rules() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let activity = create_activity(&h.app, "Presentations", "SixMonths", 4).await;

    let approved_by_owner = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Approved", "accomplishedOn": days_ago(1) }),
    )
    .await;
    assert_eq!(approved_by_owner.status(), 403);
    assert_eq!(
        error_message(&approved_by_owner),
        "Only admins can create approved activities."
    );

    let without_date = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "SelfReported" }),
    )
    .await;
    assert_eq!(without_date.status(), 400);
    assert_eq!(
        error_message(&without_date),
        "AccomplishedOn is required for SelfReported and Approved status."
    );

    let future = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "SelfReported", "accomplishedOn": tomorrow() }),
    )
    .await;
    assert_eq!(future.status(), 400);
    assert_eq!(error_message(&future), "Date accomplished cannot be in the future.");
    let planned_future = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Planned", "accomplishedOn": tomorrow() }),
    )
    .await;
    assert_eq!(planned_future.status(), 201, "a plan may lie in the future");

    let unknown = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": 2147483000, "status": "Planned" }),
    )
    .await;
    assert_eq!(unknown.status(), 404);
    assert_eq!(error_message(&unknown), "Activity with id 2147483000 not found.");

    let other_promotion = insert_promotion(&h.app, &employee_id(), "InProgress").await;
    let foreign = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Planned", "promotionId": other_promotion }),
    )
    .await;
    assert_eq!(foreign.status(), 404);
    assert_eq!(
        error_message(&foreign),
        format!("Promotion with id {other_promotion} not found.")
    );
    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    let into_sent = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Planned", "promotionId": sent }),
    )
    .await;
    assert_eq!(into_sent.status(), 400);
    assert_eq!(
        error_message(&into_sent),
        "The activities of a sent promotion can't be changed."
    );
    let no_open = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Planned" }),
    )
    .await;
    assert_eq!(
        no_open.json_value()["promotionId"],
        Value::Null,
        "a sent promotion doesn't take new records"
    );

    let too_long = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "note": "x".repeat(501) }),
    )
    .await;
    assert_eq!(too_long.status(), 400);
    assert_eq!(
        too_long.json_value()["errors"]["Note"],
        json!(["The field Note must be a string or array type with a maximum length of '500'."])
    );

    // HR may record an approved activity at once; its points are snapshotted and the score re-checked.
    let open = insert_promotion(&h.app, &employee, "InProgress").await;
    let by_hr = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": activity, "status": "Approved", "accomplishedOn": days_ago(1), "createdById": "hr-7" }),
    )
    .await;
    assert_eq!(by_hr.status(), 201, "{}", by_hr.text());
    assert_eq!(by_hr.json_value()["pointsSnapshot"], 4);
    assert_eq!(by_hr.json_value()["approvedById"], "hr-7");
    assert_eq!(by_hr.json_value()["promotionId"], open);
    assert_eq!(h.ticks.count(open), 1);
}

#[tokio::test]
async fn validity_periods_limit_how_often_an_activity_counts() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let once = create_activity(&h.app, "Certifications", "OverallActive", 20).await;
    let per_level = create_activity(&h.app, "Certifications", "OverallInLevel", 20).await;
    let recurring = create_activity(&h.app, "Certifications", "SixMonths", 20).await;

    for activity in [once, per_level, recurring] {
        plan(&h.app, &employee, activity).await;
    }
    let second_once = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": once, "status": "Planned" }),
    )
    .await;
    assert_eq!(second_once.status(), 400);
    assert_eq!(
        error_message(&second_once),
        "This activity is valid for overall active period and can only be submitted once."
    );
    let second_in_level = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": per_level, "status": "Planned" }),
    )
    .await;
    assert_eq!(second_in_level.status(), 400);
    assert_eq!(
        error_message(&second_in_level),
        "This activity has already been completed in your current level."
    );
    assert_eq!(
        post_record(
            &h.app,
            &me,
            &employee,
            json!({ "activityId": recurring, "status": "Planned" })
        )
        .await
        .status(),
        201
    );

    // A new level starts the count again.
    sqlx::query!(
        "INSERT INTO employee_extensions (employee_id, level_start_date) VALUES ($1, $2)",
        employee,
        leohr_core::time::utc_now()
    )
    .execute(h.app.db())
    .await
    .ok();
    assert_eq!(
        post_record(
            &h.app,
            &me,
            &employee,
            json!({ "activityId": per_level, "status": "Planned" })
        )
        .await
        .status(),
        201
    );
    assert_eq!(
        post_record(
            &h.app,
            &me,
            &employee,
            json!({ "activityId": once, "status": "Planned" })
        )
        .await
        .status(),
        400
    );
}

#[tokio::test]
async fn carry_over_clones_are_not_the_employees_own_records() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let activity = create_activity(&h.app, "Workshop", "TwelveMonths", 10).await;
    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    let open = insert_promotion(&h.app, &employee, "InProgress").await;
    let own = plan(&h.app, &employee, activity).await;
    let clone = insert_carry_over_clone(&h.app, &employee, activity, open, sent).await;

    let list = h
        .app
        .get(&format!("/api/employees/{employee}/activities"))
        .user(&me)
        .send()
        .await;
    let ids: Vec<i64> = list
        .json_value()
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["id"].as_i64())
        .collect();
    assert_eq!(ids, vec![i64::from(own)]);

    let read = h
        .app
        .get(&format!("/api/employees/{employee}/activities/{clone}"))
        .user(&me)
        .send()
        .await;
    assert_eq!(read.status(), 404);
    assert_eq!(
        read.json_value()["title"],
        "Not Found",
        "a bare NotFound() is a ProblemDetails"
    );
    let edit = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{clone}"))
        .user(&hr())
        .json(&json!({ "note": "x" }))
        .send()
        .await;
    assert_eq!(edit.status(), 404);
    assert_eq!(
        error_message(&edit),
        format!("Employee activity with id {clone} not found.")
    );
    assert_eq!(
        h.app
            .delete(&format!("/api/employees/{employee}/activities/{clone}"))
            .user(&hr())
            .send()
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn the_list_filters_by_status_and_names_the_creators() {
    let h = start().await;
    let creator = h.app.employees.add();
    let employee = h.app.employees.add();
    let activity = create_activity(&h.app, "Interview", "TwelveMonths", 2).await;
    let planned = plan(&h.app, &employee.id, activity).await;
    let by_hr = post_record(
        &h.app,
        &TestUser::hr_admin(&creator.id),
        &employee.id,
        json!({ "activityId": activity, "status": "SelfReported", "accomplishedOn": days_ago(1) }),
    )
    .await;
    let reported = id_of(&by_hr);

    let all = h
        .app
        .get(&format!("/api/employees/{}/activities", employee.id))
        .user(&hr())
        .send()
        .await
        .json_value();
    let ids: Vec<i64> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["id"].as_i64())
        .collect();
    assert_eq!(ids, vec![i64::from(reported), i64::from(planned)], "newest first");
    assert_eq!(all[0]["createdByName"], creator.full_name.as_str());
    assert_eq!(all[1]["createdByName"], employee.full_name.as_str());

    let only_planned = h
        .app
        .get(&format!("/api/employees/{}/activities?status=planned", employee.id))
        .user(&hr())
        .send()
        .await;
    let ids: Vec<i64> = only_planned
        .json_value()
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["id"].as_i64())
        .collect();
    assert_eq!(ids, vec![i64::from(planned)]);
    let bad = h
        .app
        .get(&format!("/api/employees/{}/activities?status=Done", employee.id))
        .user(&hr())
        .send()
        .await;
    assert_eq!(bad.status(), 400);
    assert_eq!(
        bad.json_value()["errors"]["status"],
        json!(["The value 'Done' is not valid."])
    );

    let one = h
        .app
        .get(&format!("/api/employees/{}/activities/{reported}", employee.id))
        .user(&hr())
        .send()
        .await;
    assert_eq!(one.json_value()["createdByName"], creator.full_name.as_str());
    let bad_id = h
        .app
        .get(&format!("/api/employees/{}/activities/x1", employee.id))
        .user(&hr())
        .send()
        .await;
    assert_eq!(bad_id.status(), 400);
    assert_eq!(
        bad_id.json_value()["errors"]["id"],
        json!(["The value 'x1' is not valid."])
    );
}
