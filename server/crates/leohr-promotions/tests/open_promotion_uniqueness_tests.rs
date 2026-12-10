//! C# `Promotions/OpenPromotionUniquenessTests`: one open promotion per employee, enforced by the
//! `ix_promotions_employee_id_open` index (a create race is a 409), and the migration that cleared old duplicates.

mod common;

use common::*;
use leohr_core::db::{OPEN_PROMOTION_INDEX, is_unique_violation};
use leohr_core::entities::{PromotionEntity, PromotionStatus};
use sqlx::{Connection, PgConnection};

/// The duplicate clean-up of the C# migration `AddOpenPromotionUniqueIndex`, as the baseline migration runs it.
fn soft_delete_duplicate_open_promotions_sql() -> &'static str {
    let baseline = include_str!("../../../migrations/0001_ef_baseline.sql");
    let start = baseline
        .find("UPDATE promotions AS p")
        .expect("the duplicate clean-up in the baseline");
    let end = baseline[start..].find("rank > 1;").expect("the end of the clean-up") + start + "rank > 1;".len();
    &baseline[start..end]
}

async fn insert_open(
    db: &mut PgConnection,
    existing: &PromotionEntity,
    status: PromotionStatus,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO promotions (employee_id, promotion_holder_id, from_role, to_role, status, created_at, technology,
                                 approved_criteria_labels, criteria_overrides, is_deleted)
         VALUES ($1, $2, $3, $4, $5, now(), 'Dotnet', '[]', '[]', false)
         RETURNING id",
        existing.employee_id,
        existing.promotion_holder_id,
        existing.from_role,
        existing.to_role,
        status.as_str()
    )
    .fetch_one(db)
    .await
}

#[tokio::test]
async fn creating_promotions_for_one_employee_at_once_creates_one_and_rejects_the_rest_as_already_existing() {
    let h = start().await;
    let hr = hr(&h);
    let employee = dotnet_junior(&h);
    let request = create_request(&employee.id);
    let post = || h.post("/api/promotions").user(&hr).json(&request).send();

    let (a, b, c, d, e) = tokio::join!(post(), post(), post(), post(), post());
    let responses = [a, b, c, d, e];

    assert_eq!(responses.iter().filter(|r| (200..300).contains(&r.status())).count(), 1);
    for rejected in responses.iter().filter(|r| !(200..300).contains(&r.status())) {
        assert_eq!(rejected.status(), 409, "{}", rejected.text());
        let body = rejected.json_value();
        assert!(
            body["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|e| e["errorCode"] == "DUPLICATE_RESOURCE"
                    && e["errorMessage"].as_str().is_some_and(|m| m.contains("already exists")))
        );
    }
    assert_eq!(count_open_promotions(&h, &employee.id).await, 1);
}

#[tokio::test]
async fn the_database_rejects_a_second_open_promotion_for_the_same_employee() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;
    let existing = scenario.stored_promotion().await;
    let mut conn = h.db().acquire().await.expect("connection");

    let error = insert_open(&mut conn, &existing, PromotionStatus::Ready)
        .await
        .expect_err("a second open promotion");

    assert!(is_unique_violation(&error, OPEN_PROMOTION_INDEX));
}

// Runs in a rolled-back transaction: the index is dropped to let duplicates in, as on a database migrated before it existed.
async fn resolve_duplicates(h: &Harness, promotion_id: i32, extra: &[PromotionStatus]) -> Vec<PromotionEntity> {
    let existing = stored_promotion(&h.app, promotion_id).await;
    let mut conn = h.db().acquire().await.expect("connection");
    let mut tx = Connection::begin(&mut *conn).await.expect("transaction");
    sqlx::query(&format!("DROP INDEX {OPEN_PROMOTION_INDEX}"))
        .execute(&mut *tx)
        .await
        .expect("drop index");
    for status in extra {
        insert_open(&mut tx, &existing, *status).await.expect("duplicate");
    }
    let soft_deleted = sqlx::query(soft_delete_duplicate_open_promotions_sql())
        .execute(&mut *tx)
        .await
        .expect("clean-up")
        .rows_affected();
    assert_eq!(soft_deleted, extra.len() as u64);
    let rows = sqlx::query!(
        r#"SELECT id, status AS "status: PromotionStatus", is_deleted FROM promotions WHERE employee_id = $1"#,
        existing.employee_id
    )
    .fetch_all(&mut *tx)
    .await
    .expect("rows");
    tx.rollback().await.expect("rollback");
    rows.into_iter()
        .map(|r| PromotionEntity {
            id: r.id,
            status: r.status,
            is_deleted: r.is_deleted,
            ..existing.clone()
        })
        .collect()
}

#[tokio::test]
async fn the_migration_keeps_the_ready_duplicate_and_soft_deletes_the_other_open_ones() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;

    let rows = resolve_duplicates(
        &h,
        scenario.promotion_id,
        &[PromotionStatus::InProgress, PromotionStatus::Ready],
    )
    .await;

    let kept: Vec<_> = rows.iter().filter(|p| !p.is_deleted).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].status, PromotionStatus::Ready);
}

#[tokio::test]
async fn without_a_ready_duplicate_the_migration_keeps_the_oldest_open_promotion() {
    let h = start().await;
    let scenario = Scenario::create(&h, 20, "None").await;

    let rows = resolve_duplicates(
        &h,
        scenario.promotion_id,
        &[PromotionStatus::InProgress, PromotionStatus::InProgress],
    )
    .await;

    let kept: Vec<_> = rows.iter().filter(|p| !p.is_deleted).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, scenario.promotion_id);
}
