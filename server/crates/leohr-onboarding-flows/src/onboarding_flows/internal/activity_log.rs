//! The task activity log (C# `TaskActivityLog`): every task change is an `onboarding_flow_task_activities` row.

use chrono::{DateTime, TimeDelta, Utc};
use leohr_core::AppResult;
use leohr_core::audit::AuditStamp;
use leohr_core::entities::OnboardingTaskActivityKind;
use sqlx::PgConnection;

use super::field_values::TaskFieldChange;

/// One entry to write.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActivityEntry<'a> {
    pub from_assignee_id: Option<&'a str>,
    pub to_assignee_id: Option<&'a str>,
    pub field_label: Option<&'a str>,
    pub checklist_item_text: Option<&'a str>,
}

/// The newest entry of a task, as `continues_field_edit` needs it.
#[derive(Debug, Clone)]
pub(crate) struct LatestActivity {
    pub kind: OnboardingTaskActivityKind,
    pub field_label: Option<String>,
    pub created_by_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// `AssigneeChanged` from the task's current assignee to `to_assignee_id`.
pub(crate) async fn record_assignee_change(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    task_id: i32,
    from_assignee_id: Option<&str>,
    to_assignee_id: &str,
) -> AppResult<()> {
    let entry = ActivityEntry {
        from_assignee_id,
        to_assignee_id: Some(to_assignee_id),
        ..ActivityEntry::default()
    };
    record(db, stamp, task_id, OnboardingTaskActivityKind::AssigneeChanged, &entry).await
}

/// Writes one entry (audited: the stamp's user is the actor).
pub(crate) async fn record(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    task_id: i32,
    kind: OnboardingTaskActivityKind,
    entry: &ActivityEntry<'_>,
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO onboarding_flow_task_activities
             (task_id, kind, from_assignee_id, to_assignee_id, field_label, checklist_item_text,
              created_at, created_by_id, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $7, $8)",
        task_id,
        kind.as_str(),
        entry.from_assignee_id,
        entry.to_assignee_id,
        entry.field_label,
        entry.checklist_item_text,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The task's newest entry.
pub(crate) async fn latest(db: &mut PgConnection, task_id: i32) -> AppResult<Option<LatestActivity>> {
    Ok(sqlx::query_as!(
        LatestActivity,
        r#"SELECT kind AS "kind: OnboardingTaskActivityKind", field_label, created_by_id, created_at
           FROM onboarding_flow_task_activities
           WHERE task_id = $1
           ORDER BY created_at DESC, id DESC
           LIMIT 1"#,
        task_id
    )
    .fetch_optional(db)
    .await?)
}

// Autosave sends a typed value on every pause, so one editing session is logged once.
pub(crate) fn continues_field_edit(
    latest: Option<&LatestActivity>,
    change: &TaskFieldChange,
    field_label: &str,
    user_id: Option<&str>,
    now: DateTime<Utc>,
) -> bool {
    change.kind == OnboardingTaskActivityKind::FieldChanged
        && latest.is_some_and(|l| {
            l.kind == OnboardingTaskActivityKind::FieldChanged
                && l.field_label.as_deref() == Some(field_label)
                && l.created_by_id.as_deref() == user_id
                && now - l.created_at < TimeDelta::minutes(10)
        })
}
