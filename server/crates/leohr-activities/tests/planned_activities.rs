//! HR's planned-activities list and planned-date correction, plus editing and deleting a record.

mod common;

use common::*;
use leohr_testkit::{Access, TestUser, unique};
use serde_json::{Value, json};

fn planned_ids(list: &Value) -> Vec<i64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["employeeActivityId"].as_i64())
        .collect()
}

#[tokio::test]
async fn hr_sees_the_planned_records_of_active_employees_outside_sent_promotions() {
    let h = start().await;
    let alice = h.app.employees.add_with(|e| e.hr_manager = Some("HR One".to_owned()));
    let bob = h.app.employees.add_with(|e| e.hr_manager = Some("HR Two".to_owned()));
    let leaver = h.app.employees.add();
    let course = create_activity(&h.app, "SelfCourses", "TwelveMonths", 3).await;
    let talk = create_activity(&h.app, "Presentations", "TwelveMonths", 3).await;

    let alice_course = plan(&h.app, &alice.id, course).await;
    let bob_talk = plan(&h.app, &bob.id, talk).await;
    let leaver_course = plan(&h.app, &leaver.id, course).await;
    h.app.employees.deactivate(&leaver.id);
    let reported = post_record(
        &h.app,
        &TestUser::employee(&alice.id),
        &alice.id,
        json!({ "activityId": talk, "status": "SelfReported", "accomplishedOn": days_ago(1) }),
    )
    .await;
    assert_eq!(reported.status(), 201);
    let in_sent = plan(&h.app, &bob.id, course).await;
    let sent = insert_promotion(&h.app, &bob.id, "Sent").await;
    sqlx::query!(
        "UPDATE employee_activities SET promotion_id = $1 WHERE id = $2",
        sent,
        in_sent
    )
    .execute(h.app.db())
    .await
    .ok();

    let reader = TestUser {
        manage: Access::Read,
        ..TestUser::employee(employee_id())
    };
    let list = h.app.get("/api/planned-activities").user(&reader).send().await;
    assert_eq!(list.status(), 200, "{}", list.text());
    let body = list.json_value();
    assert_eq!(planned_ids(&body), vec![i64::from(alice_course), i64::from(bob_talk)]);
    assert!(!planned_ids(&body).contains(&i64::from(leaver_course)));
    assert_eq!(body[0]["employeeId"], alice.id.as_str());
    assert_eq!(body[0]["employeeName"], alice.full_name.as_str());
    assert_eq!(body[0]["category"], "SelfCourses");
    assert_eq!(body[0]["hrManager"], "HR One");
    assert!(body[0]["plannedAt"].as_str().is_some_and(|t| t.ends_with('Z')));

    let by_hr = h
        .app
        .get("/api/planned-activities?hrManagers=HR%20Two")
        .user(&reader)
        .send()
        .await;
    assert_eq!(planned_ids(&by_hr.json_value()), vec![i64::from(bob_talk)]);
    let by_category = h
        .app
        .get("/api/planned-activities?categories=Presentations")
        .user(&reader)
        .send()
        .await;
    assert_eq!(planned_ids(&by_category.json_value()), vec![i64::from(bob_talk)]);
    let by_name = h
        .app
        .get(&format!(
            "/api/planned-activities?searchTerm={}",
            alice.last_name.to_uppercase()
        ))
        .user(&reader)
        .send()
        .await;
    assert_eq!(planned_ids(&by_name.json_value()), vec![i64::from(alice_course)]);
    let talk_name = h
        .app
        .get(&format!("/api/activities/{talk}"))
        .user(&reader)
        .send()
        .await
        .json_value()["name"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let by_activity = h
        .app
        .get(&format!(
            "/api/planned-activities?searchTerm=%20{}%20",
            talk_name.replace(' ', "%20")
        ))
        .user(&reader)
        .send()
        .await;
    assert_eq!(planned_ids(&by_activity.json_value()), vec![i64::from(bob_talk)]);
    let bad = h
        .app
        .get("/api/planned-activities?categories=Nope")
        .user(&reader)
        .send()
        .await;
    assert_eq!(bad.status(), 400);

    assert_eq!(
        h.app
            .get("/api/planned-activities")
            .user(&TestUser::employee(&alice.id))
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(h.app.get("/api/planned-activities").send().await.status(), 401);
}

#[tokio::test]
async fn an_admin_corrects_when_an_activity_was_planned() {
    let h = start().await;
    let alice = h.app.employees.add();
    let bob = h.app.employees.add();
    let activity = create_activity(&h.app, "RnD", "TwelveMonths", 3).await;
    let first = plan(&h.app, &alice.id, activity).await;
    let second = plan(&h.app, &bob.id, activity).await;

    let url = format!("/api/employees/{}/activities/{second}/planned-date", bob.id);
    let writer = TestUser {
        manage: Access::Write,
        ..TestUser::employee(employee_id())
    };
    assert_eq!(
        h.app
            .patch(&url)
            .user(&writer)
            .json(&json!({ "plannedAt": days_ago(30) }))
            .send()
            .await
            .status(),
        403
    );
    let missing = h.app.patch(&url).user(&hr()).json(&json!({})).send().await;
    assert_eq!(missing.status(), 400);
    assert_eq!(
        missing.json_value()["errors"]["PlannedAt"],
        json!(["The PlannedAt field is required."])
    );
    let future = h
        .app
        .patch(&url)
        .user(&hr())
        .json(&json!({ "plannedAt": tomorrow() }))
        .send()
        .await;
    assert_eq!(future.status(), 400);
    assert_eq!(error_message(&future), "Planned date cannot be in the future.");

    let moved = h
        .app
        .patch(&url)
        .user(&hr())
        .json(&json!({ "plannedAt": days_ago(30) }))
        .send()
        .await;
    assert_eq!(moved.status(), 204, "{}", moved.text());
    let list = h
        .app
        .get("/api/planned-activities")
        .user(&hr())
        .send()
        .await
        .json_value();
    assert_eq!(
        planned_ids(&list),
        vec![i64::from(second), i64::from(first)],
        "ordered by planned date"
    );
    assert_eq!(list[0]["plannedAt"], format!("{}T00:00:00Z", days_ago(30)));

    let reported = post_record(
        &h.app,
        &TestUser::employee(&alice.id),
        &alice.id,
        json!({ "activityId": activity, "status": "SelfReported", "accomplishedOn": days_ago(1) }),
    )
    .await;
    let not_planned = h
        .app
        .patch(&format!(
            "/api/employees/{}/activities/{}/planned-date",
            alice.id,
            id_of(&reported)
        ))
        .user(&hr())
        .json(&json!({ "plannedAt": days_ago(3) }))
        .send()
        .await;
    assert_eq!(not_planned.status(), 404);
    assert_eq!(
        error_message(&not_planned),
        format!("Planned activity with id {} not found.", id_of(&reported))
    );
}

#[tokio::test]
async fn editing_a_record_changes_only_what_was_sent() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let first = create_activity(&h.app, "SdoActivities", "TwelveMonths", 6).await;
    let second = create_activity(&h.app, "SdoActivities", "TwelveMonths", 9).await;
    let id = plan(&h.app, &employee, first).await;
    let url = format!("/api/employees/{employee}/activities/{id}");

    let edited = h
        .app
        .put(&url)
        .user(&me)
        .json(&json!({ "activityId": second, "note": "changed" }))
        .send()
        .await;
    assert_eq!(edited.status(), 200, "{}", edited.text());
    let dto = edited.json_value();
    assert_eq!(dto["activityId"], second);
    assert_eq!(dto["note"], "changed");
    assert_eq!(
        dto["pointsSnapshot"],
        Value::Null,
        "only an approved record carries a snapshot"
    );
    assert_eq!(dto["accomplishedOn"], Value::Null);

    let unknown = h
        .app
        .put(&url)
        .user(&me)
        .json(&json!({ "activityId": 2147483000 }))
        .send()
        .await;
    assert_eq!(unknown.status(), 404);
    let future_plan = h
        .app
        .put(&url)
        .user(&me)
        .json(&json!({ "accomplishedOn": tomorrow() }))
        .send()
        .await;
    assert_eq!(future_plan.status(), 200, "a planned record may be dated in the future");

    // An approved record edited by HR takes the new activity's points.
    let open = insert_promotion(&h.app, &employee, "InProgress").await;
    let approved = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": first, "status": "Approved", "accomplishedOn": days_ago(2) }),
    )
    .await;
    let approved_id = id_of(&approved);
    let approved_url = format!("/api/employees/{employee}/activities/{approved_id}");
    let future = h
        .app
        .put(&approved_url)
        .user(&hr())
        .json(&json!({ "accomplishedOn": tomorrow() }))
        .send()
        .await;
    assert_eq!(future.status(), 400);
    let changed = h
        .app
        .put(&approved_url)
        .user(&hr())
        .json(&json!({ "activityId": second }))
        .send()
        .await;
    assert_eq!(changed.status(), 200);
    assert_eq!(changed.json_value()["pointsSnapshot"], 9);
    assert_eq!(changed.json_value()["accomplishedOn"], days_ago(2).to_string());
    assert_eq!(
        h.ticks.count(open),
        2,
        "the approved create and the edit re-check the score; the rejected edit doesn't"
    );
}

#[tokio::test]
async fn a_record_is_deleted_by_its_creator_or_a_manager_unless_its_promotion_was_sent() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let activity = create_activity(&h.app, "KeConducting", "TwelveMonths", 6).await;
    let by_hr = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": activity, "status": "Planned", "note": unique("n") }),
    )
    .await;
    let by_hr_id = id_of(&by_hr);

    let others = h
        .app
        .delete(&format!("/api/employees/{employee}/activities/{by_hr_id}"))
        .user(&me)
        .send()
        .await;
    assert_eq!(others.status(), 403);
    assert_eq!(
        error_message(&others),
        "You cannot delete an activity created by another employee."
    );

    let own = plan(&h.app, &employee, activity).await;
    assert_eq!(
        h.app
            .delete(&format!("/api/employees/{employee}/activities/{own}"))
            .user(&me)
            .send()
            .await
            .status(),
        204
    );
    assert_eq!(
        h.app
            .get(&format!("/api/employees/{employee}/activities/{own}"))
            .user(&me)
            .send()
            .await
            .status(),
        404
    );

    let open = insert_promotion(&h.app, &employee, "InProgress").await;
    let approved = post_record(
        &h.app,
        &hr(),
        &employee,
        json!({ "activityId": activity, "status": "Approved", "accomplishedOn": days_ago(1) }),
    )
    .await;
    let approved_id = id_of(&approved);
    assert_eq!(
        h.app
            .delete(&format!("/api/employees/{employee}/activities/{approved_id}"))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );
    assert_eq!(
        h.ticks.count(open),
        2,
        "deleting an approved record re-checks the score"
    );

    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    sqlx::query!(
        "UPDATE employee_activities SET promotion_id = $1 WHERE id = $2",
        sent,
        by_hr_id
    )
    .execute(h.app.db())
    .await
    .ok();
    let in_sent = h
        .app
        .delete(&format!("/api/employees/{employee}/activities/{by_hr_id}"))
        .user(&hr())
        .send()
        .await;
    assert_eq!(in_sent.status(), 400);
    assert_eq!(
        error_message(&in_sent),
        "The activities of a sent promotion can't be changed."
    );
    // A soft-deleted promotion is invisible, so it no longer locks its records.
    soft_delete_promotion(&h.app, sent).await;
    assert_eq!(
        h.app
            .delete(&format!("/api/employees/{employee}/activities/{by_hr_id}"))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );
}
