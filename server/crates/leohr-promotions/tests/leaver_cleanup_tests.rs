//! C# `Promotions/LeaverCleanupTests`: the daily cleanup soft-deletes the open promotions of employees marked
//! inactive, with every activity on them, and stops when too many look like leavers.

mod common;

use common::*;
use leohr_promotions::jobs::MissingPromotionsJob;

async fn run_cleanup(h: &Harness) -> i32 {
    MissingPromotionsJob::delete_leavers_promotions(&h.state)
        .await
        .expect("cleanup run")
}

#[tokio::test]
async fn an_employee_marked_inactive_loses_the_open_promotion_and_its_activities() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let employee_activity_id = scenario.add_reported_activity(10).await;
    h.employees.deactivate(&scenario.employee.id);

    run_cleanup(&h).await;

    assert!(scenario.stored_promotion().await.is_deleted);
    assert!(!activity_exists(&h, employee_activity_id).await);
    let list = ok(
        h.get(&format!("/api/promotions?employeeId={}", scenario.employee.id))
            .user(&scenario.hr)
            .send()
            .await,
        "list",
    );
    assert_eq!(list["items"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn an_active_employee_keeps_the_open_promotion_and_every_activity() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let approved_id = scenario.add_reported_activity(10).await;
    ok(scenario.approve(&scenario.hr, approved_id).await, "approve");
    let planned_id = scenario.add_planned_activity(10).await;

    run_cleanup(&h).await;

    assert!(!scenario.stored_promotion().await.is_deleted);
    assert!(activity_exists(&h, approved_id).await);
    assert!(activity_exists(&h, planned_id).await);
}

#[tokio::test]
async fn an_employee_missing_from_the_employee_list_keeps_the_open_promotion_and_every_activity() {
    let h = start().await;
    let scenario = Scenario::create(&h, 60, "None").await;
    let approved_id = scenario.add_reported_activity(10).await;
    ok(scenario.approve(&scenario.hr, approved_id).await, "approve");
    h.employees.remove(&scenario.employee.id);

    run_cleanup(&h).await;

    assert!(!scenario.stored_promotion().await.is_deleted);
    assert!(activity_exists(&h, approved_id).await);
}

#[tokio::test]
async fn a_run_over_the_leaver_limit_removes_nothing() {
    let h = start().await;
    let limit = h.state.settings.promotions.max_leavers_per_cleanup;
    let mut scenarios = Vec::new();
    for _ in 0..=limit {
        scenarios.push(Scenario::create(&h, 60, "None").await);
    }
    for scenario in &scenarios {
        h.employees.deactivate(&scenario.employee.id);
    }

    let removed = run_cleanup(&h).await;

    assert_eq!(removed, 0);
    for scenario in &scenarios {
        assert!(!scenario.stored_promotion().await.is_deleted);
    }
    // Unlike the C# shared fake, this app's Employee API ends with the test, so no later run sees these leavers.
}
