//! Port of `LeoHR.Server.IntegrationTests/AnonymousAccessTests.cs` (the `openapi/v1.json` case is dropped: the Rust
//! server has no OpenAPI document).

use axum::Router;
use axum::routing::get;
use leohr_core::AppState;
use leohr_testkit::{TestApp, TestUser};

async fn app() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

#[tokio::test]
async fn a_public_endpoint_answers_without_sign_in() {
    let app = app().await;
    for url in ["/api/health/db", "/api/features"] {
        let response = app.get(url).send().await;
        assert_eq!(response.status(), 200, "{url}: {}", response.text());
    }
}

#[tokio::test]
async fn the_health_check_and_feature_flags_keep_their_bodies() {
    let app = app().await;
    let health = app.get("/api/health/db").send().await;
    assert_eq!(health.text(), r#""Connected""#);
    let features = app.get("/api/features").send().await;
    assert_eq!(features.text(), r#"{"knowledgeEvaluation":true}"#);
    assert_eq!(features.header("content-type"), Some("application/json; charset=utf-8"));
}

// The test build has no compiled SPA, so a page can be a 404 here, but never behind sign-in.
#[tokio::test]
async fn the_app_s_pages_do_not_require_sign_in() {
    let app = app().await;
    for url in ["/", "/promotions/123"] {
        let status = app.get(url).send().await.status();
        assert!(status != 401 && status != 403, "{url} answered {status}");
    }
}

#[tokio::test]
async fn an_endpoint_without_an_access_rule_requires_sign_in() {
    // A slice route whose handler names no policy: the authenticated wrapper is the C# fallback policy.
    let unattributed: Router<AppState> =
        leohr_core::http::authenticated(Router::new().route("/api/test/unattributed", get(|| async { "reached" })));
    let app = TestApp::start(leohr_app::api_router().merge(unattributed)).await;
    let employee = app.employees.add();

    let anonymous = app.get("/api/test/unattributed").send().await;
    let signed_in = app
        .get("/api/test/unattributed")
        .user(&TestUser::employee(&employee.id))
        .send()
        .await;

    assert_eq!(anonymous.status(), 401);
    assert_eq!(signed_in.status(), 200);
}

#[tokio::test]
async fn every_slice_route_requires_sign_in_and_its_policy() {
    let app = app().await;
    for url in [
        "/api/promotions",
        "/api/employees",
        "/api/onboarding/types",
        "/api/activities",
    ] {
        assert_eq!(app.get(url).send().await.status(), 401, "{url}");
    }
    let employee = TestUser::employee("not-hr");
    assert_eq!(app.get("/api/employees").user(&employee).send().await.status(), 403);
    assert_eq!(
        app.get("/api/onboarding/types").user(&employee).send().await.status(),
        403
    );
}
