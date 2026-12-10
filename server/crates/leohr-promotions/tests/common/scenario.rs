//! C# `PromotionScenario`: a Junior .NET employee with an open promotion to Strong Junior, whose criteria leave only
//! the activity score open: English is met at creation, and nothing else is required.

use leohr_core::employees::ApiEmployee;
use leohr_core::entities::PromotionEntity;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::{Value, json};

use super::{days_from_today, hr, ok};

/// The level every scenario is promoted to.
pub const TARGET_LEVEL: &str = "Strong Junior";

/// One promotion and the people around it.
pub struct Scenario<'a> {
    pub app: &'a TestApp,
    pub hr: TestUser,
    pub employee: ApiEmployee,
    pub promotion_id: i32,
}

impl<'a> Scenario<'a> {
    /// Sets the Strong Junior criteria (score, KE requirement), then has HR create the employee's promotion.
    pub async fn create(app: &'a TestApp, required_score: i32, ke_requirement: &str) -> Scenario<'a> {
        let hr = hr(app);
        set_target_level_criteria(app, &hr, required_score, ke_requirement).await;
        let employee = super::dotnet_junior(app);
        let promotion_id = create_promotion(app, &hr, &employee.id).await;
        Scenario {
            app,
            hr,
            employee,
            promotion_id,
        }
    }

    /// The promoted employee as a caller.
    pub fn employee_user(&self) -> TestUser {
        TestUser::employee(self.employee.id.clone())
    }

    /// A catalogue activity worth `points` (written straight to the Activities slice's table).
    pub async fn create_catalog_activity(&self, points: i32) -> i32 {
        super::create_catalog_activity(self.app, points).await
    }

    /// HR plans an activity on the promotion; returns the employee activity id.
    pub async fn add_planned_activity(&self, points: i32) -> i32 {
        let activity_id = self.create_catalog_activity(points).await;
        let added = ok(
            self.app
                .post(&format!("/api/promotions/{}/activities", self.promotion_id))
                .user(&self.hr)
                .json(&json!({ "activityId": activity_id, "note": null }))
                .send()
                .await,
            "add activity",
        );
        added["employeeActivityId"]
            .as_i64()
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or_default()
    }

    /// HR plans the activity; the employee then reports it as done (the Activities slice's self-report, as SQL).
    pub async fn add_reported_activity(&self, points: i32) -> i32 {
        let id = self.add_planned_activity(points).await;
        sqlx::query!(
            "UPDATE employee_activities SET status = 'SelfReported', accomplished_on = $2 WHERE id = $1",
            id,
            days_from_today(-7)
        )
        .execute(self.app.db())
        .await
        .expect("self-report");
        id
    }

    pub async fn approve(&self, user: &TestUser, employee_activity_id: i32) -> TestResponse {
        self.app
            .patch(&format!(
                "/api/promotions/{}/activities/{employee_activity_id}/approve",
                self.promotion_id
            ))
            .user(user)
            .json(&json!({ "approvedById": null, "accomplishedOn": days_from_today(-7) }))
            .send()
            .await
    }

    pub async fn revert_approval(&self, employee_activity_id: i32) -> TestResponse {
        self.app
            .patch(&format!(
                "/api/promotions/{}/activities/{employee_activity_id}/revert-approval",
                self.promotion_id
            ))
            .user(&self.hr)
            .send()
            .await
    }

    pub async fn set_criterion(&self, label: &str, met: bool) -> TestResponse {
        self.app
            .put(&format!("/api/promotions/{}/criteria", self.promotion_id))
            .user(&self.hr)
            .json(&json!({ "label": label, "met": met, "comment": null }))
            .send()
            .await
    }

    pub async fn send(&self, user: &TestUser) -> TestResponse {
        self.app
            .post(&format!("/api/promotions/{}/send", self.promotion_id))
            .user(user)
            .json(&json!({}))
            .send()
            .await
    }

    /// Straight to the database: the API refuses a hand mark on the score, but stored rows can still carry one.
    pub async fn store_hand_marked_score(&self) {
        sqlx::query!(
            r#"UPDATE promotions
                  SET approved_criteria_labels = ((approved_criteria_labels::jsonb) || '["Activity score required"]'::jsonb)::text,
                      criteria_overrides = '[{"Label":"Activity score required","Text":"Agreed with the manager"}]',
                      status = 'Ready'
                WHERE id = $1"#,
            self.promotion_id
        )
        .execute(self.app.db())
        .await
        .expect("hand-marked score");
    }

    pub async fn stored_promotion(&self) -> PromotionEntity {
        super::stored_promotion(self.app, self.promotion_id).await
    }

    /// HR's view of the promotion (`PromotionDetailDto`).
    pub async fn detail(&self) -> Value {
        ok(
            self.app
                .get(&format!("/api/promotions/{}", self.promotion_id))
                .user(&self.hr)
                .send()
                .await,
            "promotion detail",
        )
    }

    pub async fn status(&self) -> String {
        self.detail().await["status"].as_str().unwrap_or_default().to_owned()
    }
}

/// HR creates an open Strong Junior promotion for `employee_id`; returns its id.
pub async fn create_promotion(app: &TestApp, hr: &TestUser, employee_id: &str) -> i32 {
    let promotion = ok(
        app.post("/api/promotions")
            .user(hr)
            .json(&create_request(employee_id))
            .send()
            .await,
        "create promotion",
    );
    promotion["id"]
        .as_i64()
        .and_then(|id| i32::try_from(id).ok())
        .unwrap_or_default()
}

/// C# `CreatePromotionRequest(employeeId, FromRole: "", TargetLevel, Dotnet, PromotionHolderId: "")`.
pub fn create_request(employee_id: &str) -> Value {
    json!({
        "employeeId": employee_id,
        "fromRole": "",
        "toRole": TARGET_LEVEL,
        "technology": "Dotnet",
        "promotionHolderId": ""
    })
}

/// The active .NET criteria of a level.
pub async fn criteria_row(app: &TestApp, hr: &TestUser, seniority: &str, sub_level: &str) -> Value {
    let all = ok(
        app.get("/api/promotion-criteria?technology=Dotnet")
            .user(hr)
            .send()
            .await,
        "criteria list",
    );
    all.as_array()
        .into_iter()
        .flatten()
        .find(|c| c["seniority"] == seniority && c["subLevel"] == sub_level)
        .cloned()
        .expect("seeded criteria for the level")
}

// Criteria are seeded for every level, so the target level's row is edited in place rather than created.
async fn set_target_level_criteria(app: &TestApp, hr: &TestUser, required_score: i32, ke_requirement: &str) {
    let target = criteria_row(app, hr, "Junior", "Strong").await;
    let request = json!({
        "technology": "Dotnet", "seniority": "Junior", "subLevel": "Strong",
        "workExperienceFromMonths": null, "workExperienceToMonths": null, "requiredExperience": null,
        "englishLevel": "IntermediateLow", "requiredActivityId": null, "keRequired": ke_requirement,
        "activitiesScore": required_score
    });
    ok(
        app.put(&format!("/api/promotion-criteria/{}?mode=Hard", target["id"]))
            .user(hr)
            .json(&request)
            .send()
            .await,
        "set target level criteria",
    );
}
