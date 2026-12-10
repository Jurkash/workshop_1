//! The HTTP behaviours the C# server showed (probed against it) that every slice inherits from `leohr-core`:
//! policy answers, model binding and validation errors, 404/405 shapes.

use axum::Router;
use axum::routing::{get, post};
use leohr_core::auth::{RequireManage, RequireOnboardingTasks};
use leohr_core::extract::{IntRoute, QueryParams};
use leohr_core::json::{Json, JsonBody};
use leohr_core::validation::{Validate, Validator};
use leohr_core::{AppResult, AppState};
use leohr_testkit::{TestApp, TestUser};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateRequest {
    name: Option<String>,
    points: i32,
    #[serde(default)]
    employee_id: Option<String>,
}

impl Validate for CreateRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("Name", self.name.as_deref());
        v.range("Points", Some(self.points), 0, 1000);
        v.max_length("EmployeeId", self.employee_id.as_deref(), 100);
    }
}

async fn create(_: RequireManage, JsonBody(request): JsonBody<CreateRequest>) -> Json<i32> {
    Json(request.points)
}

async fn list(_: RequireManage, mut q: QueryParams) -> AppResult<Json<Vec<String>>> {
    let employee_id: Option<String> = q.required("employeeId");
    let include_inactive = q.or_default("includeInactive", false);
    q.finish()?;
    Ok(Json(vec![
        employee_id.unwrap_or_default(),
        include_inactive.to_string(),
    ]))
}

async fn by_id(_: RequireManage, IntRoute(id): IntRoute) -> Json<i32> {
    Json(id)
}

async fn my_tasks(user: RequireOnboardingTasks) -> Json<String> {
    Json(user.user_id().unwrap_or_default().to_owned())
}

async fn app() -> TestApp {
    let routes: Router<AppState> = leohr_core::http::authenticated(
        Router::new()
            .route("/api/test/items", post(create).get(list))
            .route("/api/test/items/{id}", get(by_id))
            .route("/api/test/my-tasks", get(my_tasks)),
    );
    TestApp::start(routes).await
}

fn hr() -> TestUser {
    TestUser::hr_admin("hr")
}

#[tokio::test]
async fn policies_answer_401_and_403_with_empty_bodies() {
    let app = app().await;
    let anonymous = app.get("/api/test/items?employeeId=x").send().await;
    let employee = app
        .get("/api/test/items?employeeId=x")
        .user(&TestUser::employee("e1"))
        .send()
        .await;

    assert_eq!((anonymous.status(), anonymous.text().as_str()), (401, ""));
    assert_eq!((employee.status(), employee.text().as_str()), (403, ""));
}

#[tokio::test]
async fn onboarding_tasks_needs_the_claim_or_an_assigned_task() {
    let app = app().await;
    let reader = app
        .get("/api/test/my-tasks")
        .user(&TestUser::onboarding_writer("w1"))
        .send()
        .await;
    let stranger = app
        .get("/api/test/my-tasks")
        .user(&TestUser::employee(leohr_testkit::unique_token()))
        .send()
        .await;

    assert_eq!(reader.status(), 200);
    assert_eq!(stranger.status(), 403);
}

#[tokio::test]
async fn body_validation_errors_are_validation_problem_details() {
    let app = app().await;
    let long_id = "x".repeat(101);
    let response = app
        .post("/api/test/items")
        .user(&hr())
        .json(&serde_json::json!({ "name": " ", "points": 1001, "employeeId": long_id }))
        .send()
        .await;

    assert_eq!(response.status(), 400);
    assert_eq!(
        response.header("content-type"),
        Some("application/problem+json; charset=utf-8")
    );
    let body = response.json_value();
    assert_eq!(body["title"], "One or more validation errors occurred.");
    assert_eq!(body["errors"]["Name"][0], "The Name field is required.");
    assert_eq!(
        body["errors"]["Points"][0],
        "The field Points must be between 0 and 1000."
    );
    assert_eq!(
        body["errors"]["EmployeeId"][0],
        "The field EmployeeId must be a string or array type with a maximum length of '100'."
    );
}

#[tokio::test]
async fn system_text_json_leniency_is_kept() {
    let app = app().await;
    let response = app
        .post("/api/test/items")
        .user(&hr())
        .json(&serde_json::json!({ "NAME": "x", "Points": "10", "unknown": true }))
        .send()
        .await;

    assert_eq!((response.status(), response.text().as_str()), (200, "10"));
}

#[tokio::test]
async fn unreadable_bodies_are_400_or_415() {
    let app = app().await;
    let bad_json = app
        .post("/api/test/items")
        .user(&hr())
        .raw_body("application/json", "{bad")
        .send()
        .await;
    let empty = app
        .post("/api/test/items")
        .user(&hr())
        .raw_body("application/json", "")
        .send()
        .await;
    let wrong_type = app
        .post("/api/test/items")
        .user(&hr())
        .raw_body("text/plain", "{}")
        .send()
        .await;
    let not_a_number = app
        .post("/api/test/items")
        .user(&hr())
        .json(&serde_json::json!({ "name": "x", "points": "abc" }))
        .send()
        .await;

    assert_eq!(bad_json.status(), 400);
    assert!(bad_json.json_value()["errors"]["$"].is_array());
    assert_eq!(
        bad_json.json_value()["errors"]["request"][0],
        "The request field is required."
    );
    assert_eq!(
        empty.json_value()["errors"][""][0],
        "A non-empty request body is required."
    );
    assert_eq!(wrong_type.status(), 415);
    assert_eq!(not_a_number.status(), 400);
    assert!(
        not_a_number.json_value()["errors"]["$.points"][0]
            .as_str()
            .unwrap()
            .contains("System.Int32")
    );
}

#[tokio::test]
async fn query_binding_errors_use_mvc_messages() {
    let app = app().await;
    let response = app.get("/api/test/items?includeInactive=yes").user(&hr()).send().await;

    assert_eq!(response.status(), 400);
    let errors = &response.json_value()["errors"];
    assert_eq!(
        errors["employeeId"][0],
        "A value for the 'employeeId' parameter or property was not provided."
    );
    assert_eq!(errors["includeInactive"][0], "The value 'yes' is not valid.");
}

#[tokio::test]
async fn routing_misses_are_404_and_405_like_aspnet() {
    let app = app().await;
    let constraint = app.get("/api/test/items/abc").user(&hr()).send().await;
    let unknown = app.get("/api/does-not-exist").user(&hr()).send().await;
    let wrong_method_anonymous = app.delete("/api/test/items").send().await;
    let wrong_method = app.delete("/api/test/items").user(&hr()).send().await;
    let trailing_slash = app.get("/api/test/items/7/").user(&hr()).send().await;

    assert_eq!((constraint.status(), constraint.text().as_str()), (404, ""));
    assert_eq!(unknown.status(), 404);
    assert_eq!(wrong_method_anonymous.status(), 401);
    assert_eq!(wrong_method.status(), 405);
    assert_eq!((trailing_slash.status(), trailing_slash.text().as_str()), (200, "7"));
}
