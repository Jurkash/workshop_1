//! An employee's activity records (`api/employees/{employeeId}/activities`): who may do what (owner or manager),
//! the `Planned → SelfReported → Approved` transitions and the points snapshot at approval.

mod common;

use common::*;
use leohr_testkit::{Access, TestUser};
use serde_json::{Value, json};

fn manager_reader(id: &str) -> TestUser {
    TestUser {
        manage: Access::Read,
        ..TestUser::employee(id)
    }
}

#[tokio::test]
async fn the_employee_plans_reports_and_hr_approves_freezing_the_points() {
    let h = start().await;
    let employee = employee_id();
    let me = TestUser::employee(&employee);
    let promotion = insert_promotion(&h.app, &employee, "InProgress").await;
    let activity = create_activity(&h.app, "SelfCourses", "TwelveMonths", 15).await;

    let created = post_record(
        &h.app,
        &me,
        &employee,
        json!({ "activityId": activity, "status": "Planned", "note": "soon" }),
    )
    .await;
    assert_eq!(created.status(), 201, "{}", created.text());
    let id = id_of(&created);
    let location = format!("http://localhost/api/employees/{employee}/activities/{id}");
    assert_eq!(created.header("location"), Some(location.as_str()));
    let dto = created.json_value();
    assert_eq!(dto["status"], "Planned");
    assert_eq!(dto["promotionId"], promotion, "a new record joins the open promotion");
    assert_eq!(
        dto["promotionInfo"],
        json!({ "fromRole": "Junior", "toRole": "Strong Junior" })
    );
    assert_eq!(dto["createdById"], employee.as_str());
    assert_eq!(dto["pointsSnapshot"], Value::Null);
    assert_eq!(dto["createdByName"], Value::Null);

    let reported = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}/self-report"))
        .user(&me)
        .json(&json!({ "accomplishedOn": days_ago(2) }))
        .send()
        .await;
    assert_eq!(reported.status(), 200, "{}", reported.text());
    assert_eq!(reported.json_value()["status"], "SelfReported");
    assert_eq!(
        reported.json_value()["note"],
        "soon",
        "a missing note keeps the old one"
    );
    assert!(reported.json_value()["updatedAt"].is_string());
    assert_eq!(h.ticks.count(promotion), 0);

    let again = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}/self-report"))
        .user(&me)
        .json(&json!({ "accomplishedOn": days_ago(2) }))
        .send()
        .await;
    assert_eq!(again.status(), 400);
    assert_eq!(error_message(&again), "Activity is already SelfReported or Approved.");

    let approve_body = json!({ "accomplishedOn": days_ago(1), "approvedById": "hr-1" });
    let by_owner = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}/approve"))
        .user(&me)
        .json(&approve_body)
        .send()
        .await;
    assert_eq!(by_owner.status(), 403, "the employee cannot approve their own record");

    // The catalogue's points at approval are frozen; a later catalogue edit doesn't change them.
    sqlx::query!("UPDATE activities SET points = 17 WHERE id = $1", activity)
        .execute(h.app.db())
        .await
        .ok();
    let approved = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}/approve"))
        .user(&hr())
        .json(&approve_body)
        .send()
        .await;
    assert_eq!(approved.status(), 200, "{}", approved.text());
    let dto = approved.json_value();
    assert_eq!(dto["status"], "Approved");
    assert_eq!(dto["pointsSnapshot"], 17);
    assert_eq!(dto["approvedById"], "hr-1");
    assert_eq!(dto["accomplishedOn"], days_ago(1).to_string());
    assert!(dto["approvedAt"].as_str().is_some_and(|t| t.ends_with('Z')));
    assert_eq!(h.ticks.count(promotion), 1, "Promotions re-checks the score");
    sqlx::query!("UPDATE activities SET points = 30 WHERE id = $1", activity)
        .execute(h.app.db())
        .await
        .ok();
    let read = h
        .app
        .get(&format!("/api/employees/{employee}/activities/{id}"))
        .user(&me)
        .send()
        .await;
    assert_eq!(read.json_value()["pointsSnapshot"], 17);

    let twice = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}/approve"))
        .user(&hr())
        .json(&approve_body)
        .send()
        .await;
    assert_eq!(twice.status(), 400);
    assert_eq!(error_message(&twice), "Activity is already Approved.");

    let edit = h
        .app
        .put(&format!("/api/employees/{employee}/activities/{id}"))
        .user(&me)
        .json(&json!({ "note": "x" }))
        .send()
        .await;
    assert_eq!(edit.status(), 403);
    assert_eq!(
        error_message(&edit),
        "An approved activity cannot be edited by non-admin."
    );
}

#[tokio::test]
async fn a_planned_record_cannot_be_approved_and_the_body_needs_a_date() {
    let h = start().await;
    let employee = employee_id();
    let activity = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let id = plan(&h.app, &employee, activity).await;
    let url = format!("/api/employees/{employee}/activities/{id}/approve");

    let no_date = h.app.put(&url).user(&hr()).json(&json!({})).send().await;
    assert_eq!(no_date.status(), 400);
    assert_eq!(
        no_date.json_value()["errors"]["AccomplishedOn"],
        json!(["The AccomplishedOn field is required."])
    );

    let planned = h
        .app
        .put(&url)
        .user(&hr())
        .json(&json!({ "accomplishedOn": days_ago(1) }))
        .send()
        .await;
    assert_eq!(planned.status(), 400);
    assert_eq!(
        error_message(&planned),
        "A planned activity must be marked as done before it can be approved."
    );

    let reader = h
        .app
        .put(&url)
        .user(&manager_reader("r"))
        .json(&json!({ "accomplishedOn": days_ago(1) }))
        .send()
        .await;
    assert_eq!(reader.status(), 403);
    assert_eq!(h.app.put(&url).json(&json!({})).send().await.status(), 401);
}

#[tokio::test]
async fn only_the_owner_or_a_manager_reaches_an_employees_records() {
    let h = start().await;
    let employee = employee_id();
    let activity = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let id = plan(&h.app, &employee, activity).await;
    let list = format!("/api/employees/{employee}/activities");
    let one = format!("{list}/{id}");
    let colleague = TestUser::employee(employee_id());

    assert_eq!(h.app.get(&list).send().await.status(), 401);
    assert_eq!(h.app.get(&list).user(&colleague).send().await.status(), 403);
    assert_eq!(h.app.get(&one).user(&colleague).send().await.status(), 403);
    // An invalid body still gets the 403 first: the check runs before model binding.
    let forbidden = h
        .app
        .post(&list)
        .user(&colleague)
        .json(&json!({ "note": "x".repeat(600) }))
        .send()
        .await;
    assert_eq!(forbidden.status(), 403);
    assert!(forbidden.body.is_empty());
    assert_eq!(
        h.app.put(&one).user(&colleague).json(&json!({})).send().await.status(),
        403
    );
    assert_eq!(
        h.app
            .put(&format!("{one}/self-report"))
            .user(&colleague)
            .json(&json!({}))
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(h.app.delete(&one).user(&colleague).send().await.status(), 403);

    // LeoHRManage read lets managers read, not write.
    let reader = manager_reader("reader");
    assert_eq!(h.app.get(&list).user(&reader).send().await.status(), 200);
    assert_eq!(h.app.get(&one).user(&reader).send().await.status(), 200);
    assert_eq!(
        h.app.put(&one).user(&reader).json(&json!({})).send().await.status(),
        403
    );
    assert_eq!(h.app.delete(&one).user(&reader).send().await.status(), 403);
}
