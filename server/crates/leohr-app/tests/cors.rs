//! Port of `LeoHR.Server.IntegrationTests/CorsTests.cs`.

use leohr_testkit::{ALLOWED_CORS_ORIGIN, TestApp};

async fn app() -> TestApp {
    TestApp::start(leohr_app::api_router()).await
}

#[tokio::test]
async fn a_configured_origin_gets_the_cors_headers() {
    let app = app().await;
    let response = app
        .get("/api/features")
        .header("Origin", ALLOWED_CORS_ORIGIN)
        .send()
        .await;

    assert_eq!(response.status(), 200);
    assert_eq!(
        response.header("access-control-allow-origin"),
        Some(ALLOWED_CORS_ORIGIN)
    );
}

#[tokio::test]
async fn the_preflight_of_a_request_with_a_bearer_token_is_answered_for_a_configured_origin() {
    let app = app().await;
    let response = app
        .request(axum::http::Method::OPTIONS, "/api/promotions")
        .header("Origin", ALLOWED_CORS_ORIGIN)
        .header("Access-Control-Request-Method", "GET")
        .header("Access-Control-Request-Headers", "authorization")
        .send()
        .await;

    assert!(response.status.is_success(), "preflight returned {}", response.status());
    assert_eq!(response.status(), 204);
    assert_eq!(
        response.header("access-control-allow-origin"),
        Some(ALLOWED_CORS_ORIGIN)
    );
    assert!(
        response
            .header("access-control-allow-headers")
            .unwrap_or_default()
            .to_lowercase()
            .contains("authorization")
    );
}

#[tokio::test]
async fn another_origin_gets_no_cors_headers() {
    let app = app().await;
    let response = app
        .get("/api/features")
        .header("Origin", "https://other.example.test")
        .send()
        .await;

    assert!(response.header("access-control-allow-origin").is_none());
}
