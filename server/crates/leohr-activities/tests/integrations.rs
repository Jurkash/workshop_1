//! The integrations API (`api/integrations/*`): other internal apps record accomplished activities, which are
//! approved at once and owned by the recording app (`approvedByName`).

mod common;

use common::*;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

const ACADEMY_CLIENT: &str = "leobit.academy.service";

fn client() -> TestUser {
    TestUser::integration_client(format!("client-{}", leohr_testkit::unique_token()))
}

async fn record(app: &TestApp, client_id: Option<&str>, body: Value) -> TestResponse {
    let request = app
        .post("/api/integrations/employee-activities")
        .user(&client())
        .json(&body);
    match client_id {
        Some(id) => request.header(CLIENT_ID_HEADER, id),
        None => request,
    }
    .send()
    .await
}

async fn owned(app: &TestApp, client_id: &str, query: &str) -> TestResponse {
    app.get(&format!("/api/integrations/employee-activities?{query}"))
        .user(&client())
        .header(CLIENT_ID_HEADER, client_id)
        .send()
        .await
}

#[tokio::test]
async fn only_integration_clients_reach_the_integrations_api() {
    let h = start().await;
    let hr_user = hr();
    assert_eq!(h.app.get("/api/integrations/activities").send().await.status(), 401);
    assert_eq!(
        h.app
            .get("/api/integrations/activities")
            .user(&hr_user)
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        h.app
            .post("/api/integrations/employee-activities")
            .user(&hr_user)
            .json(&json!({}))
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        h.app
            .get("/api/integrations/employee-activities")
            .user(&hr_user)
            .send()
            .await
            .status(),
        403
    );
    assert_eq!(
        h.app
            .put("/api/integrations/employee-activities/1")
            .user(&hr_user)
            .json(&json!({}))
            .send()
            .await
            .status(),
        403
    );
    // {id:int}: a non-number is no route at all.
    assert_eq!(
        h.app
            .put("/api/integrations/employee-activities/x")
            .user(&client())
            .json(&json!({}))
            .send()
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn integrations_see_the_active_activities_of_their_categories() {
    let h = start().await;
    let rnd = create_activity(&h.app, "RnD", "TwelveMonths", 7).await;
    let mentorship = create_activity(&h.app, "Mentorship", "TwelveMonths", 7).await;
    let inactive = create_activity(&h.app, "Certifications", "OverallActive", 7).await;
    assert_eq!(
        h.app
            .delete(&format!("/api/activities/{inactive}"))
            .user(&hr())
            .send()
            .await
            .status(),
        204
    );

    let response = h.app.get("/api/integrations/activities").user(&client()).send().await;
    assert_eq!(response.status(), 200);
    let list = response.json_value();
    let listed = ids(&list);
    assert!(listed.contains(&i64::from(rnd)));
    assert!(!listed.contains(&i64::from(mentorship)));
    assert!(!listed.contains(&i64::from(inactive)));
    let entry = list.as_array().into_iter().flatten().find(|a| a["id"] == rnd).cloned();
    assert_eq!(
        entry.map(|e| (e["category"].clone(), e["points"].clone(), e["withinPeriod"].clone())),
        Some((json!("RnD"), json!(7), json!("TwelveMonths")))
    );
    let categories: Vec<&str> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["category"].as_str())
        .collect();
    assert!(
        categories
            .iter()
            .all(|c| ["SelfCourses", "Certifications", "RnD"].contains(c))
    );
    let mut sorted = categories.clone();
    sorted.sort_unstable();
    assert_eq!(categories, sorted);
}

#[tokio::test]
async fn recording_validates_the_request_the_activity_and_the_employee() {
    let h = start().await;
    let employee = h.app.employees.add();
    let course = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let mentorship = create_activity(&h.app, "Mentorship", "TwelveMonths", 5).await;

    let invalid = record(&h.app, None, json!({ "employeeId": null, "activityId": 0 })).await;
    assert_eq!(invalid.status(), 400);
    let errors = &invalid.json_value()["errors"];
    assert_eq!(errors["EmployeeId"], json!(["The EmployeeId field is required."]));
    assert_eq!(
        errors["ActivityId"],
        json!(["The field ActivityId must be between 1 and 2147483647."])
    );
    assert_eq!(
        errors["AccomplishedOn"],
        json!(["The AccomplishedOn field is required."])
    );

    let body = |employee: &str, activity: i32, on| json!({ "employeeId": employee, "activityId": activity, "accomplishedOn": on });
    let future = record(&h.app, None, body(&employee.id, course, tomorrow())).await;
    assert_eq!(future.status(), 400);
    assert_eq!(error_message(&future), "Date accomplished cannot be in the future.");
    let other_category = record(&h.app, None, body(&employee.id, mentorship, days_ago(1))).await;
    assert_eq!(other_category.status(), 404);
    assert_eq!(
        error_message(&other_category),
        format!("Activity with id {mentorship} not found.")
    );
    let unknown = record(&h.app, None, body("nobody", course, days_ago(1))).await;
    assert_eq!(unknown.status(), 404);
    assert_eq!(error_message(&unknown), "Employee with id nobody not found.");
    h.app.employees.deactivate(&employee.id);
    assert_eq!(
        record(&h.app, None, body(&employee.id, course, days_ago(1)))
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn a_recorded_activity_is_approved_once_per_day_and_completes_a_pending_record() {
    let h = start().await;
    let employee = h.app.employees.add();
    let promotion = insert_promotion(&h.app, &employee.id, "InProgress").await;
    let course = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let planned = plan(&h.app, &employee.id, course).await;

    let body = json!({ "employeeId": employee.id, "activityId": course, "accomplishedOn": days_ago(4), "note": "via academy" });
    let first = record(&h.app, Some(ACADEMY_CLIENT), body.clone()).await;
    assert_eq!(first.status(), 201, "{}", first.text());
    assert!(first.body.is_empty());
    assert_eq!(h.ticks.count(promotion), 1);

    let records = h
        .app
        .get(&format!("/api/employees/{}/activities", employee.id))
        .user(&hr())
        .send()
        .await
        .json_value();
    assert_eq!(
        ids(&records),
        vec![i64::from(planned)],
        "the pending record was completed, not duplicated"
    );
    assert_eq!(records[0]["status"], "Approved");
    assert_eq!(records[0]["pointsSnapshot"], 5);
    assert_eq!(records[0]["approvedByName"], "Leobit Academy");
    assert_eq!(records[0]["approvedById"], Value::Null);
    assert_eq!(records[0]["note"], "via academy");

    let again = record(&h.app, Some(ACADEMY_CLIENT), body).await;
    assert_eq!(again.status(), 201, "the same activity on the same day is idempotent");
    assert_eq!(h.ticks.count(promotion), 1);

    let other_day = record(
        &h.app,
        None,
        json!({ "employeeId": employee.id, "activityId": course, "accomplishedOn": days_ago(1) }),
    )
    .await;
    assert_eq!(other_day.status(), 201);
    let records = h
        .app
        .get(&format!("/api/employees/{}/activities", employee.id))
        .user(&hr())
        .send()
        .await
        .json_value();
    assert_eq!(records.as_array().map(Vec::len), Some(2));
    assert_eq!(
        records[0]["approvedByName"], "External integration",
        "no client_id keeps the old shared marker"
    );
    assert_eq!(records[0]["promotionId"], promotion);
    assert_eq!(h.ticks.count(promotion), 2);

    // An OverallActive activity counts once ever, also for integrations.
    let certification = create_activity(&h.app, "Certifications", "OverallActive", 9).await;
    let once = json!({ "employeeId": employee.id, "activityId": certification, "accomplishedOn": days_ago(3) });
    assert_eq!(record(&h.app, None, once).await.status(), 201);
    let twice = record(
        &h.app,
        None,
        json!({ "employeeId": employee.id, "activityId": certification, "accomplishedOn": days_ago(2) }),
    )
    .await;
    assert_eq!(twice.status(), 400);
}

#[tokio::test]
async fn an_integration_lists_and_corrects_only_its_own_records() {
    let h = start().await;
    let employee = h.app.employees.add();
    let course = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let rnd = create_activity(&h.app, "RnD", "TwelveMonths", 8).await;
    let mine_client = format!("mine-{}", leohr_testkit::unique_token());
    let other_client = format!("other-{}", leohr_testkit::unique_token());
    for (client_id, activity, day) in [
        (&mine_client, course, 5),
        (&mine_client, rnd, 6),
        (&other_client, course, 2),
    ] {
        let body = json!({ "employeeId": employee.id, "activityId": activity, "accomplishedOn": days_ago(day) });
        assert_eq!(record(&h.app, Some(client_id), body).await.status(), 201);
    }

    let without_client = h
        .app
        .get(&format!(
            "/api/integrations/employee-activities?employeeId={}",
            employee.id
        ))
        .user(&client())
        .send()
        .await;
    assert_eq!(without_client.status(), 403);
    assert_eq!(
        error_message(&without_client),
        "The calling integration could not be identified."
    );
    let no_employee = owned(&h.app, &mine_client, "activityId=x").await;
    assert_eq!(no_employee.status(), 400);
    let errors = &no_employee.json_value()["errors"];
    assert_eq!(errors["EmployeeId"], json!(["The EmployeeId field is required."]));
    assert_eq!(
        errors["ActivityId"],
        json!(["The value 'x' is not valid for ActivityId."])
    );

    let list = owned(&h.app, &mine_client, &format!("employeeId={}", employee.id)).await;
    assert_eq!(list.status(), 200);
    let list = list.json_value();
    assert_eq!(list.as_array().map(Vec::len), Some(2));
    assert_eq!(list[0]["activityId"], rnd, "oldest accomplishment first");
    assert_eq!(list[0]["pointsSnapshot"], 8);
    assert_eq!(list[0]["editable"], true);
    assert_eq!(list[1]["accomplishedOn"], days_ago(5).to_string());
    let course_record = list[1]["id"].as_i64().unwrap_or_default();
    let by_activity = owned(
        &h.app,
        &mine_client,
        &format!("employeeId={}&activityId={course}", employee.id),
    )
    .await;
    assert_eq!(ids(&by_activity.json_value()), vec![course_record]);
    let by_day = owned(
        &h.app,
        &mine_client,
        &format!("employeeId={}&accomplishedOn={}", employee.id, days_ago(6)),
    )
    .await;
    assert_eq!(by_day.json_value()[0]["activityId"], rnd);

    let other = owned(&h.app, &other_client, &format!("employeeId={}", employee.id))
        .await
        .json_value();
    let other_record = other[0]["id"].as_i64().unwrap_or_default();
    let put = |id: i64, client_id: &str, body: Value| {
        h.app
            .put(&format!("/api/integrations/employee-activities/{id}"))
            .user(&client())
            .header(CLIENT_ID_HEADER, client_id)
            .json(&body)
    };
    let foreign = put(
        other_record,
        &mine_client,
        json!({ "activityId": course, "accomplishedOn": days_ago(1) }),
    )
    .send()
    .await;
    assert_eq!(foreign.status(), 404);
    assert_eq!(
        error_message(&foreign),
        format!("Employee activity with id {other_record} not found.")
    );

    let corrected = put(
        course_record,
        &mine_client,
        json!({ "activityId": rnd, "accomplishedOn": days_ago(1), "note": "fixed" }),
    )
    .send()
    .await;
    assert_eq!(corrected.status(), 204, "{}", corrected.text());
    let after = owned(
        &h.app,
        &mine_client,
        &format!("employeeId={}&accomplishedOn={}", employee.id, days_ago(1)),
    )
    .await
    .json_value();
    assert_eq!(after[0]["activityId"], rnd);
    assert_eq!(after[0]["pointsSnapshot"], 8, "a new activity takes its points");
    assert_eq!(after[0]["note"], "fixed");
    let invalid = put(course_record, &mine_client, json!({ "activityId": 0 }))
        .send()
        .await;
    assert_eq!(invalid.status(), 400);
    let future = put(
        course_record,
        &mine_client,
        json!({ "activityId": rnd, "accomplishedOn": tomorrow() }),
    )
    .send()
    .await;
    assert_eq!(future.status(), 400);

    // A sent promotion freezes the record.
    let sent = insert_promotion(&h.app, &employee.id, "Sent").await;
    sqlx::query!(
        "UPDATE employee_activities SET promotion_id = $1 WHERE id = $2",
        sent,
        i32::try_from(course_record).unwrap_or_default()
    )
    .execute(h.app.db())
    .await
    .ok();
    let frozen = owned(
        &h.app,
        &mine_client,
        &format!("employeeId={}&accomplishedOn={}", employee.id, days_ago(1)),
    )
    .await
    .json_value();
    assert_eq!(frozen[0]["editable"], false);
    let locked = put(
        course_record,
        &mine_client,
        json!({ "activityId": rnd, "accomplishedOn": days_ago(1) }),
    )
    .send()
    .await;
    assert_eq!(locked.status(), 400);
    assert_eq!(
        error_message(&locked),
        "The activities of a sent promotion can't be changed."
    );
}
