//! "Recheck assignments": who each open, unassigned task would go to now (C# `FindRecheckMatches`).

use leohr_core::AppResult;
use leohr_core::employees::EmployeeLookup;
use sqlx::PgConnection;

use super::{flow_data, generation};

/// An unassigned task and the person it would go to.
#[derive(Debug, Clone)]
pub(crate) struct RecheckMatch {
    pub task_id: i32,
    pub responsible_role_key: Option<String>,
    pub assignee_id: String,
}

/// Matches for every open unassigned task, or only those among `task_ids`; by due date.
pub(crate) async fn find_matches(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    task_ids: Option<&[i32]>,
) -> AppResult<Vec<RecheckMatch>> {
    let role_mappings = flow_data::load_assignable_role_mappings(db, lookup).await?;
    let role_keys_by_person = flow_data::load_role_keys_by_person(lookup).await?;
    let unassigned = sqlx::query!(
        "SELECT t.id, t.responsible_role_key, f.responsible_person_id
         FROM onboarding_flow_tasks t
         JOIN onboarding_flows f ON f.id = t.flow_id
         WHERE t.assignee_id IS NULL AND t.done_at IS NULL AND ($1::int[] IS NULL OR t.id = ANY($1))
         ORDER BY t.due_date, t.id",
        task_ids
    )
    .fetch_all(db)
    .await?;
    Ok(unassigned
        .into_iter()
        .filter_map(|t| {
            generation::resolve_assignee(
                t.responsible_role_key.as_deref(),
                &t.responsible_person_id,
                &role_keys_by_person,
                &role_mappings,
            )
            .map(|assignee_id| RecheckMatch {
                task_id: t.id,
                responsible_role_key: t.responsible_role_key,
                assignee_id,
            })
        })
        .collect())
}
