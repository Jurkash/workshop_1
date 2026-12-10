//! The ports Promotions and Activities use to change records (`PromotionActivities`, `ActivityVersions`), called
//! directly on a connection as the other slices do.

mod common;

use chrono::{NaiveDate, Utc};
use common::*;
use leohr_activities::ports::PromotionActivitiesService;
use leohr_core::AppError;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{
    ActivityCategory, ActivityEntity, ActivityPeriod, EmployeeActivityStatus, PromotionEntity, PromotionStatus,
    Technology,
};
use leohr_core::json::JsonText;
use leohr_core::ports::PromotionActivities;
use leohr_testkit::TestApp;
use sqlx::PgConnection;

fn promotion(id: i32, employee_id: &str) -> PromotionEntity {
    PromotionEntity {
        id,
        employee_id: employee_id.to_owned(),
        from_role: "Junior".to_owned(),
        to_role: "Strong Junior".to_owned(),
        status: PromotionStatus::InProgress,
        created_at: Utc::now(),
        updated_at: None,
        technology: Technology::Dotnet,
        reference_date: None,
        approved_criteria_labels: JsonText::default(),
        promotion_holder_id: String::new(),
        level_start_date: None,
        criteria_verified_at: None,
        promotion_criteria_id: None,
        is_deleted: false,
        hr_manager: None,
        criteria_overrides: JsonText::default(),
        exception_note: None,
        created_by_id: None,
        updated_by: None,
        email_sent_at: None,
        ready_email_sent_at: None,
    }
}

fn activity(id: i32, points: i32) -> ActivityEntity {
    ActivityEntity {
        id,
        category: ActivityCategory::SelfCourses,
        name: String::new(),
        within_period: ActivityPeriod::TwelveMonths,
        points,
        is_active: true,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        technology: None,
    }
}

fn stamp(user_id: &str) -> AuditStamp {
    AuditStamp {
        user_id: Some(user_id.to_owned()),
        at: leohr_core::time::utc_now(),
    }
}

fn failure(result: Result<(), AppError>) -> (u16, String) {
    let error = result.expect_err("expected a result failure");
    let message = match &error {
        AppError::Failures(failures) => failures[0].message.clone(),
        other => panic!("expected a result failure, got {other:?}"),
    };
    (error.status().as_u16(), message)
}

async fn approve(conn: &mut PgConnection, employee_id: &str, id: i32, on: NaiveDate) -> Result<(), AppError> {
    PromotionActivitiesService
        .approve(conn, &stamp("hr-1"), employee_id, id, on, None, Some("HR Person"))
        .await
}

struct Record {
    status: EmployeeActivityStatus,
    promotion_id: Option<i32>,
    points_snapshot: Option<i32>,
    carried_from_promotion_id: Option<i32>,
    approved_by_name: Option<String>,
    updated_by: Option<String>,
}

async fn record(app: &TestApp, id: i32) -> Option<Record> {
    sqlx::query_as!(
        Record,
        r#"SELECT status AS "status: EmployeeActivityStatus", promotion_id, points_snapshot, carried_from_promotion_id,
                  approved_by_name, updated_by
           FROM employee_activities WHERE id = $1"#,
        id
    )
    .fetch_optional(app.db())
    .await
    .expect("record query")
}

async fn insert_raw(
    app: &TestApp,
    employee_id: &str,
    activity_id: i32,
    status: &str,
    promotion_id: Option<i32>,
) -> i32 {
    sqlx::query_scalar!(
        "INSERT INTO employee_activities (employee_id, activity_id, status, accomplished_on, promotion_id, created_at)
         VALUES ($1, $2, $3, CURRENT_DATE - 1, $4, now()) RETURNING id",
        employee_id,
        activity_id,
        status,
        promotion_id
    )
    .fetch_one(app.db())
    .await
    .expect("insert record")
}

#[tokio::test]
async fn planned_records_are_added_to_a_promotion_and_removed_only_by_their_creator_or_a_manager() {
    let h = start().await;
    let employee = employee_id();
    let promotion_id = insert_promotion(&h.app, &employee, "InProgress").await;
    let other_promotion = insert_promotion(&h.app, &employee_id(), "InProgress").await;
    let first = create_activity(&h.app, "SelfCourses", "TwelveMonths", 4).await;
    let second = create_activity(&h.app, "RnD", "TwelveMonths", 6).await;
    let port = PromotionActivitiesService;
    let mut conn = h.app.db().acquire().await.expect("connection");

    let added = port
        .add_planned(
            &mut conn,
            &stamp("hr-1"),
            &promotion(promotion_id, &employee),
            &[activity(first, 4), activity(second, 6)],
            Some(""),
        )
        .await
        .expect("add planned");
    assert_eq!(added.len(), 2);
    assert_eq!((added[0].activity_id, added[1].activity_id), (first, second));
    assert!(added.iter().all(|a| a.status == EmployeeActivityStatus::Planned
        && a.promotion_id == Some(promotion_id)
        && a.note.as_deref() == Some("")
        && a.created_by_id.as_deref() == Some("hr-1")
        && a.updated_by.as_deref() == Some("hr-1")));

    let employee_user = CurrentUser::new(vec![("sub".to_owned(), employee.clone())]);
    assert_eq!(
        failure(
            port.remove_planned(&mut conn, other_promotion, added[0].id, &employee_user)
                .await
        ),
        (404, format!("Activity with id {} not found.", added[0].id))
    );
    assert_eq!(
        failure(
            port.remove_planned(&mut conn, promotion_id, added[0].id, &employee_user)
                .await
        ),
        (403, "You can only remove activities you created.".to_owned())
    );
    let manager = CurrentUser::new(vec![
        ("sub".to_owned(), "hr-2".to_owned()),
        ("LeoHRManage".to_owned(), "2".to_owned()),
    ]);
    port.remove_planned(&mut conn, promotion_id, added[0].id, &manager)
        .await
        .expect("manager removes");
    assert!(record(&h.app, added[0].id).await.is_none());

    sqlx::query!(
        "UPDATE employee_activities SET status = 'SelfReported' WHERE id = $1",
        added[1].id
    )
    .execute(h.app.db())
    .await
    .expect("report");
    assert_eq!(
        failure(
            port.remove_planned(&mut conn, promotion_id, added[1].id, &manager)
                .await
        ),
        (400, "Only planned activities can be removed.".to_owned())
    );
}

#[tokio::test]
async fn approving_freezes_the_points_and_reverting_clears_them() {
    let h = start().await;
    let employee = employee_id();
    let promotion_id = insert_promotion(&h.app, &employee, "InProgress").await;
    let activity_id = create_activity(&h.app, "SelfCourses", "TwelveMonths", 11).await;
    let reported = insert_raw(&h.app, &employee, activity_id, "SelfReported", Some(promotion_id)).await;
    let planned = insert_raw(&h.app, &employee, activity_id, "Planned", Some(promotion_id)).await;
    let port = PromotionActivitiesService;
    let mut conn = h.app.db().acquire().await.expect("connection");
    let today = Utc::now().date_naive();
    assert_eq!(
        failure(approve(&mut conn, &employee, reported, tomorrow()).await),
        (
            400,
            "Date accomplished cannot be in the future for approved activities.".to_owned()
        )
    );
    assert_eq!(
        failure(approve(&mut conn, &employee, planned, today).await),
        (
            400,
            "A planned activity must be marked as done before it can be approved.".to_owned()
        )
    );
    approve(&mut conn, &employee, reported, today).await.expect("approve");
    let approved = record(&h.app, reported).await.expect("record");
    assert_eq!(approved.status, EmployeeActivityStatus::Approved);
    assert_eq!(approved.points_snapshot, Some(11));
    assert_eq!(approved.approved_by_name.as_deref(), Some("HR Person"));
    assert_eq!(approved.updated_by.as_deref(), Some("hr-1"));
    assert_eq!(
        failure(approve(&mut conn, &employee, reported, today).await),
        (400, "Activity is already approved.".to_owned())
    );
    assert_eq!(
        failure(approve(&mut conn, "someone-else", reported, today).await).0,
        404
    );

    port.revert_approval(&mut conn, &stamp("hr-1"), promotion_id, reported)
        .await
        .expect("revert");
    let reverted = record(&h.app, reported).await.expect("record");
    assert_eq!(reverted.status, EmployeeActivityStatus::SelfReported);
    assert_eq!((reverted.points_snapshot, reverted.approved_by_name), (None, None));
    assert_eq!(
        failure(
            port.revert_approval(&mut conn, &stamp("hr-1"), promotion_id, reported)
                .await
        ),
        (400, "Only approved activities can be reverted.".to_owned())
    );

    // An existing snapshot is kept on approval.
    sqlx::query!(
        "UPDATE employee_activities SET points_snapshot = 3 WHERE id = $1",
        reported
    )
    .execute(h.app.db())
    .await
    .expect("snapshot");
    port.approve(&mut conn, &stamp("hr-1"), &employee, reported, today, None, None)
        .await
        .expect("approve");
    assert_eq!(record(&h.app, reported).await.and_then(|r| r.points_snapshot), Some(3));
}

#[tokio::test]
async fn carried_over_points_are_cloned_onto_the_next_promotion_and_cannot_be_reverted() {
    let h = start().await;
    let employee = employee_id();
    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    let next = insert_promotion(&h.app, &employee, "InProgress").await;
    let activity_id = create_activity(&h.app, "Certifications", "TwelveMonths", 20).await;
    let source_id = insert_raw(&h.app, &employee, activity_id, "Approved", Some(sent)).await;
    let source = sqlx::query_as!(
        leohr_core::entities::EmployeeActivityEntity,
        r#"SELECT id, employee_id, activity_id, status AS "status: EmployeeActivityStatus", accomplished_on, note,
                  promotion_id, points_snapshot, created_by_id, approved_by_id, approved_at, created_at, updated_at,
                  updated_by, approved_by_name, carried_from_promotion_id, planned_at
           FROM employee_activities WHERE id = $1"#,
        source_id
    )
    .fetch_one(h.app.db())
    .await
    .expect("source");
    let port = PromotionActivitiesService;
    let mut conn = h.app.db().acquire().await.expect("connection");

    port.add_carry_over(
        &mut conn,
        &stamp("hr-1"),
        &promotion(next, &employee),
        sent,
        &[(source, 7)],
    )
    .await
    .expect("carry over");
    let clone_id = sqlx::query_scalar!(
        "SELECT id FROM employee_activities WHERE promotion_id = $1 AND carried_from_promotion_id = $2",
        next,
        sent
    )
    .fetch_one(h.app.db())
    .await
    .expect("clone");
    let clone = record(&h.app, clone_id).await.expect("record");
    assert_eq!(clone.status, EmployeeActivityStatus::Approved);
    assert_eq!(clone.points_snapshot, Some(7));
    assert_eq!(
        failure(port.revert_approval(&mut conn, &stamp("hr-1"), next, clone_id).await),
        (
            400,
            "An activity carried over from a previous promotion can't be reverted.".to_owned()
        )
    );

    port.delete_all_for_promotions(&mut conn, &[next])
        .await
        .expect("delete");
    assert!(record(&h.app, clone_id).await.is_none());
    assert!(
        record(&h.app, source_id).await.is_some(),
        "other promotions keep their records"
    );
}

#[tokio::test]
async fn a_new_promotion_adopts_the_employees_orphaned_records() {
    let h = start().await;
    let employee = employee_id();
    let activity_id = create_activity(&h.app, "SelfCourses", "TwelveMonths", 5).await;
    let sent = insert_promotion(&h.app, &employee, "Sent").await;
    let other_open = insert_promotion(&h.app, &employee_id(), "InProgress").await;
    let reported_alone = insert_raw(&h.app, &employee, activity_id, "SelfReported", None).await;
    let reported_in_sent = insert_raw(&h.app, &employee, activity_id, "SelfReported", Some(sent)).await;
    let reported_in_open = insert_raw(&h.app, &employee, activity_id, "SelfReported", Some(other_open)).await;
    let approved_alone = insert_raw(&h.app, &employee, activity_id, "Approved", None).await;
    let planned_alone = insert_raw(&h.app, &employee, activity_id, "Planned", None).await;
    let orphaned_clone = insert_raw(&h.app, &employee, activity_id, "Approved", None).await;
    sqlx::query!(
        "UPDATE employee_activities SET carried_from_promotion_id = $1 WHERE id = $2",
        sent,
        orphaned_clone
    )
    .execute(h.app.db())
    .await
    .expect("clone");
    let next = insert_promotion(&h.app, &employee, "InProgress").await;

    let mut conn = h.app.db().acquire().await.expect("connection");
    PromotionActivitiesService
        .adopt_orphaned(&mut conn, &stamp("hr-1"), &promotion(next, &employee))
        .await
        .expect("adopt");

    let app = &h.app;
    let state = |id| async move {
        record(app, id)
            .await
            .map(|r| (r.promotion_id, r.carried_from_promotion_id))
    };
    assert_eq!(state(reported_alone).await, Some((Some(next), None)));
    // The previous promotion is remembered — which also hides the record from the employee's own list
    // (C# EmployeeActivityData filters CarriedFromPromotionId == null); kept as in C#.
    assert_eq!(state(reported_in_sent).await, Some((Some(next), Some(sent))));
    assert_eq!(state(reported_in_open).await, Some((Some(other_open), None)));
    assert_eq!(state(approved_alone).await, Some((Some(next), None)));
    assert_eq!(state(planned_alone).await, Some((None, None)));
    assert_eq!(
        state(orphaned_clone).await,
        Some((None, Some(sent))),
        "an orphaned clone is not revived"
    );
    assert_eq!(
        record(&h.app, reported_alone)
            .await
            .and_then(|r| r.updated_by)
            .as_deref(),
        Some("hr-1")
    );
}
