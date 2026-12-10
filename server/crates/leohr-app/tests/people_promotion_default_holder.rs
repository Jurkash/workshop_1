//! The default promotion holder an HR user saves in `/api/settings/promotion-default-holder` (leohr-people) is the
//! holder of the promotions they create without one (C# `PromotionData.GetDefaultHolderId`, leohr-promotions).

use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

async fn start() -> TestApp {
    TestApp::builder()
        .ports(leohr_app::ports())
        .start(leohr_app::api_router())
        .await
}

fn new_hr() -> TestUser {
    TestUser::hr_admin(format!("holder-hr-{}", leohr_testkit::unique_token()))
}

async fn save_default_holder(app: &TestApp, hr: &TestUser, holder_id: &str) {
    let response = app
        .put("/api/settings/promotion-default-holder")
        .user(hr)
        .json(&json!({ "employeeId": holder_id }))
        .send()
        .await;
    assert_eq!(response.status(), 204, "{}", response.text());
}

/// Creates a promotion without a holder for a new Junior .NET employee; returns its detail.
async fn create_promotion(app: &TestApp, hr: &TestUser, employee_id: Option<&str>) -> Value {
    let employee_id = match employee_id {
        Some(id) => id.to_owned(),
        None => {
            app.employees
                .add_with(|e| {
                    e.profile = Some(".NET Developer".into());
                    e.seniority = Some("Junior".into());
                })
                .id
        }
    };
    let created = app
        .post("/api/promotions")
        .user(hr)
        .json(&json!({
            "employeeId": employee_id,
            "fromRole": "",
            "toRole": "Strong Junior",
            "technology": "Dotnet",
            "promotionHolderId": "",
        }))
        .send()
        .await;
    assert_eq!(created.status(), 200, "{}", created.text());
    let id = created.json_value()["id"].clone();
    let detail = app.get(&format!("/api/promotions/{id}")).user(hr).send().await;
    assert_eq!(detail.status(), 200, "{}", detail.text());
    detail.json_value()
}

#[tokio::test]
async fn a_promotion_without_a_holder_gets_the_creators_saved_default() {
    let app = start().await;
    let hr = new_hr();
    let holder = app.employees.add();
    save_default_holder(&app, &hr, &holder.id).await;

    let detail = create_promotion(&app, &hr, None).await;

    assert_eq!(detail["promotionHolderId"], holder.id.as_str());
}

#[tokio::test]
async fn the_saved_default_is_not_the_holder_of_their_own_promotion() {
    let app = start().await;
    let hr = new_hr();
    let holder = app.employees.add_with(|e| {
        e.profile = Some(".NET Developer".into());
        e.seniority = Some("Junior".into());
    });
    save_default_holder(&app, &hr, &holder.id).await;

    let detail = create_promotion(&app, &hr, Some(&holder.id)).await;

    assert_eq!(detail["promotionHolderId"], "");
}

#[tokio::test]
async fn a_saved_default_who_has_left_falls_back_to_the_built_in_holder() {
    let app = start().await;
    let hr = new_hr();
    let holder = app.employees.add();
    save_default_holder(&app, &hr, &holder.id).await;
    app.employees.deactivate(&holder.id);

    let detail = create_promotion(&app, &hr, None).await;

    // The built-in default ("sh") is not an employee of the fake Employee API either.
    assert_eq!(detail["promotionHolderId"], "");
}

#[tokio::test]
async fn without_saved_settings_the_built_in_holder_applies_when_they_are_an_employee() {
    let app = start().await;
    let hr = new_hr();
    app.employees
        .add_with(|e| e.id = leohr_people::app_settings::DEFAULT_PROMOTION_HOLDER.to_owned());

    let detail = create_promotion(&app, &hr, None).await;

    assert_eq!(detail["promotionHolderId"], "sh");
}
