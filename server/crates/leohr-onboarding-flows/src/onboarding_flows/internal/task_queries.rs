//! The task list behind "My tasks" (C# `OnboardingTaskQueries`): visibility, status and search filters, and
//! pages of whole flows.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::AppResult;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::OnboardingPhase;
use leohr_core::paging::PagedResult;
use sqlx::PgConnection;

use super::{access, flow_data, mapper};
use crate::onboarding_flows::task_dto::{MyOnboardingTaskDto, OnboardingTaskFilter, OnboardingTaskFlowDto};

/// A task the caller can see, with its flow.
#[derive(Debug, Clone)]
pub(crate) struct VisibleTaskRow {
    pub id: i32,
    pub title: String,
    pub phase: OnboardingPhase,
    pub due_date: NaiveDate,
    pub done_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub assignee_id: Option<String>,
    pub responsible_role_key: Option<String>,
    pub flow_id: i32,
    pub flow_full_name: String,
    pub flow_position: Option<String>,
    pub flow_start_date: NaiveDate,
}

impl VisibleTaskRow {
    /// Assigned to the caller.
    pub(crate) fn is_mine(&self, user_id: Option<&str>) -> bool {
        user_id.is_some() && self.assignee_id.as_deref() == user_id
    }
}

// Applies access, status and search, but not the scope. None when the caller can see no tasks.
pub(crate) async fn visible_tasks(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    filter: &OnboardingTaskFilter,
    user: &CurrentUser,
) -> AppResult<Option<Vec<VisibleTaskRow>>> {
    let user_id = user.user_id();
    let sees_all = access::sees_all_tasks(user);
    if !sees_all && user_id.is_none() {
        return Ok(None);
    }
    let today = filter.today_or_utc();
    let term = filter
        .base
        .search_term
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase);
    let assignee_ids = match &term {
        Some(term) => lookup.search_ids_by_name(term).await?,
        None => Vec::new(),
    };
    let rows = sqlx::query_as!(
        VisibleTaskRow,
        r#"SELECT t.id, t.title, t.phase AS "phase: OnboardingPhase", t.due_date, t.done_at, t.started_at,
                  t.assignee_id, t.responsible_role_key, t.flow_id, f.full_name AS flow_full_name,
                  f.position AS flow_position, f.start_date AS flow_start_date
           FROM onboarding_flow_tasks t
           JOIN onboarding_flows f ON f.id = t.flow_id
           WHERE ($1::bool OR t.assignee_id = $2 OR ($3::bool AND f.responsible_person_id = $2))
             AND CASE $4::text
                   WHEN 'Open' THEN t.done_at IS NULL
                   WHEN 'Overdue' THEN t.done_at IS NULL AND t.due_date < $5
                   WHEN 'Done' THEN t.done_at IS NOT NULL
                   ELSE TRUE
                 END
             AND ($6::text IS NULL
                  OR strpos(lower(t.title), $6) > 0
                  OR strpos(lower(f.full_name), $6) > 0
                  OR t.assignee_id = ANY($7::text[]))"#,
        sees_all,
        user_id,
        user.can_write_onboarding(),
        filter.status.as_str(),
        today,
        term,
        &assignee_ids[..],
    )
    .fetch_all(db)
    .await?;
    Ok(Some(rows))
}

// A page is a set of flows, so one flow's tasks never split across pages.
pub(crate) async fn load_page(
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    rows: Vec<VisibleTaskRow>,
    filter: &OnboardingTaskFilter,
    user: &CurrentUser,
) -> AppResult<PagedResult<OnboardingTaskFlowDto>> {
    let user_id = user.user_id();
    let mut flows: Vec<(NaiveDate, i32)> = rows.iter().map(|r| (r.flow_start_date, r.flow_id)).collect();
    flows.sort_unstable();
    flows.dedup();
    let total_count = i32::try_from(flows.len()).unwrap_or(i32::MAX);
    let flow_ids: Vec<i32> = match filter.base.page() {
        Some((offset, limit)) => flows
            .iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .map(|(_, id)| *id)
            .collect(),
        None => flows.iter().map(|(_, id)| *id).collect(),
    };

    let mut tasks: Vec<VisibleTaskRow> = rows.into_iter().filter(|r| flow_ids.contains(&r.flow_id)).collect();
    tasks.sort_by_key(|t| (t.due_date, t.id));
    let task_ids: Vec<i32> = tasks.iter().map(|t| t.id).collect();
    let labels = sqlx::query!(
        "SELECT task_id, label FROM onboarding_flow_task_fields WHERE task_id = ANY($1) ORDER BY task_id, sort_order, id",
        &task_ids[..]
    )
    .fetch_all(db)
    .await?;
    let mut labels_by_task: HashMap<i32, Vec<String>> = HashMap::new();
    for row in labels {
        labels_by_task.entry(row.task_id).or_default().push(row.label);
    }

    // Only a writer sees other assignees, so only they need the names.
    let names = if user.can_write_onboarding() {
        flow_data::resolve_employee_names(lookup, tasks.iter().filter_map(|t| t.assignee_id.clone()).collect()).await
    } else {
        HashMap::new()
    };

    let mut by_flow: HashMap<i32, Vec<MyOnboardingTaskDto>> = HashMap::new();
    for t in tasks {
        let dto = MyOnboardingTaskDto {
            id: t.id,
            is_assigned_to_me: t.is_mine(user_id),
            title: t.title,
            phase: t.phase,
            due_date: t.due_date,
            is_done: t.done_at.is_some(),
            is_started: t.started_at.is_some(),
            field_labels: labels_by_task.remove(&t.id).unwrap_or_default(),
            assignee_name: mapper::name_of(t.assignee_id.as_deref(), &names),
            assignee_id: t.assignee_id,
            responsible_role_name: mapper::role_name(t.responsible_role_key.as_deref()),
            flow_id: t.flow_id,
            flow_full_name: t.flow_full_name,
            flow_position: t.flow_position,
            flow_start_date: t.flow_start_date,
        };
        by_flow.entry(dto.flow_id).or_default().push(dto);
    }
    Ok(PagedResult {
        items: flow_ids
            .into_iter()
            .map(|flow_id| OnboardingTaskFlowDto {
                flow_id,
                tasks: by_flow.remove(&flow_id).unwrap_or_default(),
            })
            .collect(),
        total_count,
    })
}
