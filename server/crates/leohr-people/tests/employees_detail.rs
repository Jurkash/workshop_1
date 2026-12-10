//! `GET /api/employees/{id}`, `/{id}/history`, `PUT /{id}/pdp-url` and the `EmployeeLevelStart` port.

mod common;

use chrono::{DateTime, Utc};
use common::{date, hr, manage_reader, manage_writer, start, validation_errors};
use leohr_core::ports::EmployeeLevelStart;
use leohr_people::ports::EmployeeLevelStartService;
use leohr_testkit::TestApp;
use serde_json::{Value, json};

async fn insert_promotion(app: &TestApp, employee_id: &str, status: &str, created: &str, reference: Option<&str>) {
    insert_promotion_row(app, employee_id, status, created, reference, false).await;
}

async fn insert_promotion_row(
    app: &TestApp,
    employee_id: &str,
    status: &str,
    created: &str,
    reference: Option<&str>,
    deleted: bool,
) {
    sqlx::query(
        "INSERT INTO promotions (employee_id, from_role, to_role, status, created_at, reference_date,
                                 promotion_holder_id, hr_manager, is_deleted)
         VALUES ($1, 'Junior', $2, $3, $4::timestamptz, $5::timestamptz, '', 'Hr One', $6)",
    )
    .bind(employee_id)
    .bind(format!("Middle ({created})"))
    .bind(status)
    .bind(created)
    .bind(reference)
    .bind(deleted)
    .execute(app.db())
    .await
    .unwrap();
}

async fn employee(app: &TestApp, id: &str) -> Value {
    let response = app.get(&format!("/api/employees/{id}")).user(&hr()).send().await;
    assert_eq!(response.status(), 200, "{}", response.text());
    response.json_value()
}

#[tokio::test]
async fn an_active_employee_is_returned_with_the_stored_extension() {
    let app = start().await;
    let person = app.employees.add_with(|e| {
        e.start_date = Some(date(2018, 9, 1));
        e.career_start = Some(date(2015, 1, 1));
        e.english_level = Some("Advanced".into());
    });
    sqlx::query("INSERT INTO employee_extensions (employee_id, pdp_url) VALUES ($1, 'https://pdp.example.test/2')")
        .bind(&person.id)
        .execute(app.db())
        .await
        .unwrap();

    let body = employee(&app, &person.id).await;

    assert_eq!(body["id"], person.id.as_str());
    assert_eq!(body["firstName"], "Test");
    assert_eq!(body["careerStart"], "2015-01-01");
    assert_eq!(body["englishLevel"], "Advanced");
    // Stored row without a level start: the start date still applies.
    assert_eq!(body["levelStartDate"], "2018-09-01T00:00:00");
    assert_eq!(body["pdpUrl"], "https://pdp.example.test/2");
}

#[tokio::test]
async fn a_leaver_or_an_unknown_id_is_a_bare_404() {
    let app = start().await;
    let gone = app.employees.add();
    app.employees.deactivate(&gone.id);

    for id in [gone.id.as_str(), "nobody-here"] {
        let response = app.get(&format!("/api/employees/{id}")).user(&hr()).send().await;

        assert_eq!(response.status(), 404, "{id}");
        assert_eq!(
            response.header("content-type"),
            Some("application/problem+json; charset=utf-8")
        );
        assert_eq!(response.json_value()["title"], "Not Found");
    }
}

#[tokio::test]
async fn without_api_history_the_timeline_is_the_start_date_and_the_sent_leohr_promotions() {
    let app = start().await;
    let person = app.employees.add_with(|e| e.start_date = Some(date(2023, 1, 10)));
    insert_promotion(
        &app,
        &person.id,
        "Sent",
        "2024-02-20T08:00:00Z",
        Some("2024-03-01T10:00:00Z"),
    )
    .await;
    insert_promotion(&app, &person.id, "Sent", "2022-05-05T12:30:00.123456Z", None).await;
    insert_promotion(&app, &person.id, "InProgress", "2024-06-01T00:00:00Z", None).await;
    insert_promotion_row(&app, &person.id, "Sent", "2021-01-01T00:00:00Z", None, true).await;

    let response = app
        .get(&format!("/api/employees/{}/history?userId=viewer", person.id))
        .user(&hr())
        .send()
        .await;

    assert_eq!(response.status(), 200, "{}", response.text());
    assert_eq!(
        response.json_value(),
        json!([
            {
                "description": "Promoted: Junior → Middle (2024-02-20T08:00:00Z)",
                "category": "promotion",
                "date": "2024-03-01T10:00:00",
                "detail": null,
                "hrManager": "Hr One",
            },
            {
                "description": "Joined the company",
                "category": "joined",
                "date": "2023-01-10T00:00:00",
                "detail": null,
                "hrManager": null,
            },
            {
                "description": "Promoted: Junior → Middle (2022-05-05T12:30:00.123456Z)",
                "category": "promotion",
                "date": "2022-05-05T12:30:00.123456",
                "detail": null,
                "hrManager": "Hr One",
            },
        ])
    );
}

#[tokio::test]
async fn a_leaver_keeps_the_joined_event_and_an_unknown_id_has_no_history() {
    let app = start().await;
    let gone = app.employees.add_with(|e| e.start_date = Some(date(2020, 6, 1)));
    app.employees.deactivate(&gone.id);

    let leaver = app
        .get(&format!("/api/employees/{}/history", gone.id))
        .user(&hr())
        .send()
        .await;
    let unknown = app.get("/api/employees/nobody-here/history").user(&hr()).send().await;

    assert_eq!(leaver.json_value()[0]["date"], "2020-06-01T00:00:00");
    assert_eq!(unknown.status(), 200);
    assert_eq!(unknown.json_value(), json!([]));
}

#[tokio::test]
async fn hr_sets_and_clears_the_pdp_link() {
    let app = start().await;
    let person = app.employees.add();
    let uri = format!("/api/employees/{}/pdp-url", person.id);

    let saved = app
        .put(&uri)
        .user(&manage_writer("writer"))
        .json(&json!({ "pdpUrl": "https://pdp.example.test/x  " }))
        .send()
        .await;
    let after_save = employee(&app, &person.id).await;
    let cleared = app.put(&uri).user(&hr()).json(&json!({ "pdpUrl": null })).send().await;
    let after_clear = employee(&app, &person.id).await;

    assert_eq!(saved.status(), 204, "{}", saved.text());
    assert!(saved.body.is_empty());
    assert_eq!(after_save["pdpUrl"], "https://pdp.example.test/x");
    assert_eq!(cleared.status(), 204);
    assert_eq!(after_clear["pdpUrl"], Value::Null);
    let level_start: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT level_start_date FROM employee_extensions WHERE employee_id = $1")
            .bind(&person.id)
            .fetch_one(app.db())
            .await
            .unwrap();
    assert_eq!(level_start, None);
}

#[tokio::test]
async fn a_pdp_link_must_be_a_full_url_of_at_most_2048_characters() {
    let app = start().await;
    let uri = format!("/api/employees/{}/pdp-url", app.employees.add().id);
    let send = |body: Value| {
        let (app, uri) = (&app, &uri);
        async move { app.put(uri).user(&hr()).json(&body).send().await }
    };
    let not_url = "The PdpUrl field is not a valid fully-qualified http, https, or ftp URL.";

    for value in ["pdp.example.test", "", " https://pdp.example.test"] {
        let response = send(json!({ "pdpUrl": value })).await;
        assert_eq!(validation_errors(&response, "PdpUrl"), [not_url], "{value:?}");
    }
    let too_long = send(json!({ "pdpUrl": format!("https://{}", "a".repeat(2041)) })).await;
    assert_eq!(
        validation_errors(&too_long, "PdpUrl"),
        ["The field PdpUrl must be a string or array type with a maximum length of '2048'."]
    );
    assert_eq!(send(json!({ "pdpUrl": "ftp://pdp.example.test" })).await.status(), 204);
}

#[tokio::test]
async fn reading_employees_is_not_enough_to_edit_the_pdp_link() {
    let app = start().await;
    let uri = format!("/api/employees/{}/pdp-url", app.employees.add().id);

    let response = app
        .put(&uri)
        .user(&manage_reader("reader"))
        .json(&json!({ "pdpUrl": "https://pdp.example.test" }))
        .send()
        .await;

    assert_eq!(response.status(), 403);
    assert!(response.body.is_empty());
}

#[tokio::test]
async fn the_level_start_port_writes_inside_the_callers_transaction() {
    let app = start().await;
    let person = app.employees.add_with(|e| e.start_date = Some(date(2017, 1, 2)));
    let committed: DateTime<Utc> = "2026-11-19T09:10:11.123456Z".parse().unwrap();
    let rolled_back: DateTime<Utc> = "2026-12-01T00:00:00Z".parse().unwrap();

    let mut tx = app.db().begin().await.unwrap();
    EmployeeLevelStartService
        .set_level_start_date(&mut tx, &person.id, committed)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let after_commit = employee(&app, &person.id).await;

    let mut tx = app.db().begin().await.unwrap();
    EmployeeLevelStartService
        .set_level_start_date(&mut tx, &person.id, rolled_back)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let after_rollback = employee(&app, &person.id).await;

    assert_eq!(after_commit["levelStartDate"], "2026-11-19T09:10:11.123456Z");
    assert_eq!(after_rollback["levelStartDate"], "2026-11-19T09:10:11.123456Z");
}

#[tokio::test]
async fn moving_the_level_start_keeps_the_pdp_link() {
    let app = start().await;
    let person = app.employees.add();
    let put = app
        .put(&format!("/api/employees/{}/pdp-url", person.id))
        .user(&hr())
        .json(&json!({ "pdpUrl": "https://pdp.example.test/keep" }))
        .send()
        .await;
    assert_eq!(put.status(), 204);

    let mut conn = app.db().acquire().await.unwrap();
    EmployeeLevelStartService
        .set_level_start_date(&mut conn, &person.id, "2025-01-01T00:00:00Z".parse().unwrap())
        .await
        .unwrap();
    drop(conn);
    let body = employee(&app, &person.id).await;

    assert_eq!(body["levelStartDate"], "2025-01-01T00:00:00Z");
    assert_eq!(body["pdpUrl"], "https://pdp.example.test/keep");
}
