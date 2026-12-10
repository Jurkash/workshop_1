//! `/api/settings/*`: each HR user's own settings, created with defaults on first use.

mod common;

use common::{single_error, start, validation_errors};
use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

fn new_user() -> TestUser {
    TestUser::hr_admin(format!("settings-{}", leohr_testkit::unique_token()))
}

async fn stored_row(app: &TestApp, user_id: &str) -> Option<(bool, bool, bool, String)> {
    sqlx::query_as(
        "SELECT show_manager, show_mentor, show_employment, promotion_default_holder FROM app_settings WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(app.db())
    .await
    .unwrap()
}

#[tokio::test]
async fn a_first_read_creates_the_default_settings() {
    let app = start().await;
    let user = new_user();

    let history = app.get("/api/settings/employee-history").user(&user).send().await;
    let holder = app
        .get("/api/settings/promotion-default-holder")
        .user(&user)
        .send()
        .await;

    assert_eq!(history.status(), 200);
    assert_eq!(
        history.json_value(),
        json!({ "showManager": false, "showMentor": false, "showEmployment": false })
    );
    assert_eq!(holder.json_value(), json!({ "employeeId": "sh" }));
    assert_eq!(
        stored_row(&app, &user.id).await,
        Some((false, false, false, "sh".to_owned()))
    );
}

#[tokio::test]
async fn the_history_settings_are_saved_per_user() {
    let app = start().await;
    let (user, other) = (new_user(), new_user());

    let first = app
        .put("/api/settings/employee-history")
        .user(&user)
        .json(&json!({ "showManager": true, "showMentor": false, "showEmployment": true }))
        .send()
        .await;
    // A missing flag is false, like a C# bool.
    let second = app
        .put("/api/settings/employee-history")
        .user(&user)
        .json(&json!({ "ShowMentor": true, "showEmployment": true }))
        .send()
        .await;
    let read = app.get("/api/settings/employee-history").user(&user).send().await;
    let others = app.get("/api/settings/employee-history").user(&other).send().await;

    assert_eq!((first.status(), second.status()), (204, 204));
    assert!(first.body.is_empty());
    assert_eq!(
        read.json_value(),
        json!({ "showManager": false, "showMentor": true, "showEmployment": true })
    );
    assert_eq!(others.json_value()["showMentor"], false);
    assert_eq!(stored_row(&app, &user.id).await.map(|r| r.3), Some("sh".to_owned()));
}

#[tokio::test]
async fn a_null_flag_is_a_json_error() {
    let app = start().await;

    let response = app
        .put("/api/settings/employee-history")
        .user(&new_user())
        .json(&json!({ "showManager": null }))
        .send()
        .await;

    assert_eq!(
        validation_errors(&response, "$.showManager"),
        ["The JSON value could not be converted to System.Boolean. Path: $.showManager."]
    );
}

#[tokio::test]
async fn the_default_holder_must_be_an_active_employee() {
    let app = start().await;
    let user = new_user();
    let holder = app.employees.add();
    let gone = app.employees.add();
    app.employees.deactivate(&gone.id);
    let put = |employee_id: Value| {
        let (app, user) = (&app, &user);
        async move {
            app.put("/api/settings/promotion-default-holder")
                .user(user)
                .json(&json!({ "employeeId": employee_id }))
                .send()
                .await
        }
    };

    let saved = put(json!(holder.id)).await;
    let leaver = put(json!(gone.id)).await;
    let read = app
        .get("/api/settings/promotion-default-holder")
        .user(&user)
        .send()
        .await;

    assert_eq!(saved.status(), 204, "{}", saved.text());
    assert_eq!(leaver.status(), 404);
    assert_eq!(
        single_error(&leaver),
        json!({
            "errorMessage": format!("Employee with id {} not found.", gone.id),
            "propertyName": "employeeId",
            "errorCode": null,
        })
    );
    assert_eq!(read.json_value(), json!({ "employeeId": holder.id }));
    assert_eq!(
        stored_row(&app, &user.id).await,
        Some((false, false, false, holder.id.clone()))
    );
}

#[tokio::test]
async fn the_default_holder_id_is_required_and_limited() {
    let app = start().await;
    let put = |body: Value| {
        let app = &app;
        async move {
            app.put("/api/settings/promotion-default-holder")
                .user(&new_user())
                .json(&body)
                .send()
                .await
        }
    };

    let missing = put(json!({})).await;
    let long = put(json!({ "employeeId": "x".repeat(101) })).await;

    assert_eq!(
        validation_errors(&missing, "EmployeeId"),
        ["The EmployeeId field is required."]
    );
    assert_eq!(
        validation_errors(&long, "EmployeeId"),
        ["The field EmployeeId must be a string or array type with a maximum length of '100'."]
    );
}

#[tokio::test]
async fn a_token_without_a_user_id_is_forbidden_with_a_reason() {
    let app = start().await;
    let nameless = TestUser::hr_admin("");

    let responses = [
        app.get("/api/settings/employee-history").user(&nameless).send().await,
        app.get("/api/settings/promotion-default-holder")
            .user(&nameless)
            .send()
            .await,
        app.put("/api/settings/employee-history")
            .user(&nameless)
            .json(&json!({}))
            .send()
            .await,
    ];

    for response in responses {
        assert_eq!(response.status(), 403);
        assert_eq!(single_error(&response)["errorMessage"], "The signed-in user has no id.");
    }
}
