//! The duplicate contract of `LeoHR.Server.IntegrationTests/DuplicateHandlingTests.cs` at the foundation level
//! (the C# cases need unported slices): a unique-index violation becomes 409 with `errorCode` `DUPLICATE_RESOURCE`;
//! a business-rule failure stays 400 without it.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use leohr_core::db::{EMAIL_WHITELIST_EMAIL_INDEX, is_unique_violation};
use leohr_core::{AppError, AppResult, AppState, NoContent};
use leohr_testkit::{TestApp, TestUser, unique_token};

async fn add_to_whitelist(State(state): State<AppState>, email: String) -> AppResult<NoContent> {
    sqlx::query!("INSERT INTO email_whitelist (email) VALUES ($1)", email)
        .execute(&state.db)
        .await
        .map_err(|e| {
            if is_unique_violation(&e, EMAIL_WHITELIST_EMAIL_INDEX) {
                AppError::duplicate_resource("Email", &email, Some("Email"))
            } else {
                AppError::from(e)
            }
        })?;
    Ok(NoContent)
}

async fn reject() -> AppResult<NoContent> {
    Err(AppError::business_rule_for(
        "Only planned activities can be removed.",
        "Status",
    ))
}

async fn app() -> TestApp {
    let routes: Router<AppState> = leohr_core::http::authenticated(
        Router::new()
            .route("/api/test/whitelist", post(add_to_whitelist))
            .route("/api/test/reject", post(reject)),
    );
    TestApp::start(routes).await
}

#[tokio::test]
async fn a_second_row_with_the_same_unique_key_is_a_409() {
    let app = app().await;
    let user = TestUser::hr_admin("hr");
    let email = format!("dup-{}@example.test", unique_token());
    let first = app
        .post("/api/test/whitelist")
        .user(&user)
        .raw_body("text/plain", &email)
        .send()
        .await;
    assert_eq!(first.status(), 204, "{}", first.text());

    let second = app
        .post("/api/test/whitelist")
        .user(&user)
        .raw_body("text/plain", &email)
        .send()
        .await;

    assert_eq!(second.status(), 409);
    let body = second.json_value();
    assert_eq!(body["errors"][0]["errorCode"], "DUPLICATE_RESOURCE");
    assert_eq!(body["errors"][0]["propertyName"], "email");
    assert_eq!(
        body["errors"][0]["errorMessage"],
        format!("Email with Email '{email}' already exists.")
    );
}

#[tokio::test]
async fn a_business_rule_failure_is_a_400_not_a_duplicate() {
    let app = app().await;
    let response = app
        .post("/api/test/reject")
        .user(&TestUser::hr_admin("hr"))
        .send()
        .await;

    assert_eq!(response.status(), 400);
    assert_eq!(
        response.text(),
        r#"{"errors":[{"errorMessage":"Only planned activities can be removed.","propertyName":"status","errorCode":null}]}"#
    );
}
