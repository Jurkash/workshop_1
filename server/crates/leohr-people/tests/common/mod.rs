//! Helpers shared by this crate's integration tests.
#![allow(dead_code)]

use chrono::NaiveDate;
use leohr_testkit::{Access, TestApp, TestResponse, TestUser};
use serde_json::Value;

/// The crate's router behind the production middleware, with unwired ports.
pub async fn start() -> TestApp {
    TestApp::start(leohr_people::router()).await
}

/// `LeoHRManage` read only.
pub fn manage_reader(id: &str) -> TestUser {
    TestUser {
        manage: Access::Read,
        ..TestUser::employee(id)
    }
}

/// `LeoHRManage` write (passes `Manage`, not `ManageAdmin`).
pub fn manage_writer(id: &str) -> TestUser {
    TestUser {
        manage: Access::Write,
        ..TestUser::employee(id)
    }
}

/// A HR admin who is not in the fake Employee API (keeps employee lists to what a test adds).
pub fn hr() -> TestUser {
    TestUser::hr_admin(leohr_testkit::unique("hr").replace(' ', "-"))
}

pub fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// `errors[].errorMessage` of a C# `ErrorResponse`.
pub fn error_messages(response: &TestResponse) -> Vec<String> {
    response.json_value()["errors"]
        .as_array()
        .unwrap_or_else(|| panic!("not an ErrorResponse: {}", response.text()))
        .iter()
        .map(|e| e["errorMessage"].as_str().unwrap().to_owned())
        .collect()
}

/// The single entry of a C# `ErrorResponse`.
pub fn single_error(response: &TestResponse) -> Value {
    let errors = response.json_value()["errors"].clone();
    assert_eq!(errors.as_array().map(Vec::len), Some(1), "{}", response.text());
    errors[0].clone()
}

/// `errors[key]` of a `ValidationProblemDetails`.
pub fn validation_errors(response: &TestResponse, key: &str) -> Vec<String> {
    assert_eq!(response.status(), 400, "{}", response.text());
    response.json_value()["errors"][key]
        .as_array()
        .unwrap_or_else(|| panic!("no validation error for {key}: {}", response.text()))
        .iter()
        .map(|e| e.as_str().unwrap().to_owned())
        .collect()
}
