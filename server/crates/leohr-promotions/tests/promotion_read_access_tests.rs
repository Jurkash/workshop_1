//! C# `Promotions/PromotionReadAccessTests`: besides HR and the employee, the employee's PM (`ManagerId`) and the
//! PM's manager (Delivery) can read a promotion, but not change it.

mod common;

use common::*;
use leohr_testkit::{TestApp, TestResponse, TestUser};
use serde_json::json;

#[derive(Clone, Copy)]
enum Read {
    Detail,
    Active,
    List,
    KnowledgeEvaluation,
}

struct Chain<'a> {
    scenario: Scenario<'a>,
    pm_id: String,
    pm: TestUser,
    delivery: TestUser,
    stranger: TestUser,
}

impl<'a> Chain<'a> {
    async fn create(app: &'a TestApp) -> Chain<'a> {
        let scenario = Scenario::create(app, 100, "None").await;
        let delivery = app.employees.add();
        let pm = app.employees.add_with(|e| e.manager_id = Some(delivery.id.clone()));
        let stranger = app.employees.add();
        app.employees.set_manager(&scenario.employee.id, Some(&pm.id));
        Chain {
            scenario,
            pm_id: pm.id.clone(),
            pm: TestUser::employee(pm.id),
            delivery: TestUser::employee(delivery.id),
            stranger: TestUser::employee(stranger.id),
        }
    }

    fn url(&self, read: Read) -> String {
        let s = &self.scenario;
        match read {
            Read::Detail => format!("/api/promotions/{}", s.promotion_id),
            Read::Active => format!("/api/promotions/active/{}", s.employee.id),
            Read::List => format!("/api/promotions?employeeId={}", s.employee.id),
            Read::KnowledgeEvaluation => format!("/api/knowledge-evaluations/promotion/{}", s.promotion_id),
        }
    }

    async fn read(&self, user: &TestUser, read: Read) -> TestResponse {
        self.scenario.app.get(&self.url(read)).user(user).send().await
    }
}

fn assert_allowed(response: &TestResponse) {
    assert!(
        (200..300).contains(&response.status()),
        "Expected a success status but got {}: {}",
        response.status(),
        response.text()
    );
}

async fn the_pm_can_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    assert_allowed(&chain.read(&chain.pm, read).await);
}

async fn the_delivery_can_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    assert_allowed(&chain.read(&chain.delivery, read).await);
}

async fn hr_and_the_employee_can_still_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    assert_allowed(&chain.read(&chain.scenario.hr, read).await);
    assert_allowed(&chain.read(&chain.scenario.employee_user(), read).await);
}

async fn an_unrelated_user_cannot_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    assert_eq!(chain.read(&chain.stranger, read).await.status(), 403);
}

async fn without_a_manager_id_neither_the_pm_nor_the_delivery_can_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    h.employees.set_manager(&chain.scenario.employee.id, None);
    assert_eq!(chain.read(&chain.pm, read).await.status(), 403);
    assert_eq!(chain.read(&chain.delivery, read).await.status(), 403);
}

async fn without_the_manager_id_of_the_pm_the_delivery_cannot_read_the_promotion(read: Read) {
    let h = start().await;
    let chain = Chain::create(&h).await;
    h.employees.set_manager(&chain.pm_id, None);
    assert_allowed(&chain.read(&chain.pm, read).await);
    assert_eq!(chain.read(&chain.delivery, read).await.status(), 403);
}

/// One `#[tokio::test]` per `[MemberData(nameof(Reads))]` case.
macro_rules! reads {
    ($($theory:ident),* $(,)?) => {$(
        mod $theory {
            use super::Read;

            #[tokio::test]
            async fn detail() {
                super::$theory(Read::Detail).await;
            }

            #[tokio::test]
            async fn active() {
                super::$theory(Read::Active).await;
            }

            #[tokio::test]
            async fn list() {
                super::$theory(Read::List).await;
            }

            #[tokio::test]
            async fn knowledge_evaluation() {
                super::$theory(Read::KnowledgeEvaluation).await;
            }
        }
    )*};
}

reads!(
    the_pm_can_read_the_promotion,
    the_delivery_can_read_the_promotion,
    hr_and_the_employee_can_still_read_the_promotion,
    an_unrelated_user_cannot_read_the_promotion,
    without_a_manager_id_neither_the_pm_nor_the_delivery_can_read_the_promotion,
    without_the_manager_id_of_the_pm_the_delivery_cannot_read_the_promotion,
);

#[tokio::test]
async fn the_pm_listing_an_employees_promotions_gets_that_promotion() {
    let h = start().await;
    let chain = Chain::create(&h).await;

    let page = ok(chain.read(&chain.pm, Read::List).await, "list");

    let items = page["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], chain.scenario.promotion_id);
    assert_eq!(items[0]["employeeId"], chain.scenario.employee.id.as_str());
}

#[tokio::test]
async fn listing_without_an_employee_id_still_returns_only_your_own_promotions() {
    let h = start().await;
    let chain = Chain::create(&h).await;

    let page = ok(h.get("/api/promotions").user(&chain.pm).send().await, "list");

    assert!(
        !page["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["id"] == chain.scenario.promotion_id)
    );
}

// The C# test also checks the Activities slice's self-report route; that part runs in
// `leohr-app/tests/promotions_read_access_full_app.rs`.
#[tokio::test]
async fn the_pm_and_the_delivery_cannot_write_to_the_promotion() {
    let h = start().await;
    let chain = Chain::create(&h).await;
    let activity_id = chain.scenario.create_catalog_activity(10).await;
    let planned_id = chain.scenario.add_planned_activity(10).await;
    let promotion_id = chain.scenario.promotion_id;

    for client in [&chain.pm, &chain.delivery] {
        let add = h
            .post(&format!("/api/promotions/{promotion_id}/activities"))
            .user(client)
            .json(&json!({ "activityId": activity_id, "note": null }))
            .send()
            .await;
        assert_eq!(add.status(), 403);
        let remove = h
            .delete(&format!("/api/promotions/{promotion_id}/activities/{planned_id}"))
            .user(client)
            .send()
            .await;
        assert_eq!(remove.status(), 403);
        let approve = h
            .patch(&format!(
                "/api/promotions/{promotion_id}/activities/{planned_id}/approve"
            ))
            .user(client)
            .json(&json!({ "approvedById": null, "accomplishedOn": days_from_today(0) }))
            .send()
            .await;
        assert_eq!(approve.status(), 403);
        let update = h
            .patch(&format!("/api/promotions/{promotion_id}"))
            .user(client)
            .json(&json!({ "promotionHolderId": "any", "toRole": "any" }))
            .send()
            .await;
        assert_eq!(update.status(), 403);
        let request_ke = h
            .post(&format!("/api/knowledge-evaluations/promotion/{promotion_id}"))
            .user(client)
            .json(&json!({ "requestedDate": days_from_today(7), "requestedOption": "OnDate" }))
            .send()
            .await;
        assert_eq!(request_ke.status(), 403);
    }
    assert_eq!(
        chain.scenario.detail().await["plannedActivities"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}
