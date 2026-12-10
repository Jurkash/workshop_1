//! Use cases of the `Employees` slice (C# `EmployeesService`). People come from the Employee API; LeoHR adds only
//! its `employee_extensions` (level start, PDP link) and the completed promotions of the history timeline.

use chrono::{DateTime, NaiveDateTime, Utc};
use leohr_core::employees::{ApiDateTime, ApiEmployee, DateTimeKind, EmployeeLookup};
use leohr_core::entities::PromotionStatus;
use leohr_core::paging::PagedResult;
use leohr_core::{AppResult, AppState};
use sqlx::PgPool;

use super::dto::{EmployeeDto, EmployeeFilter, EmployeeFilterOptionsDto, EmployeeHistoryEventDto, EmployeeProjectsDto};
use super::internal::extensions;
use super::internal::history::{self, CompletedPromotion, HistoryOptions};
use super::internal::text::{contains_ignore_case, culture_cmp, culture_cmp_ignore_case};

/// Every active employee by name, unfiltered (C# `GetActive`); the level start is the start date.
pub async fn get_active(lookup: &EmployeeLookup) -> AppResult<Vec<EmployeeDto>> {
    let all = lookup.all().await?;
    Ok(by_name(all.iter().filter(|e| e.active))
        .into_iter()
        .map(|e| to_dto(e, None, None))
        .collect())
}

/// Active employees matching the filter, by name, one page (C# `Search`).
pub async fn search(
    state: &AppState,
    lookup: &EmployeeLookup,
    filter: &EmployeeFilter,
) -> AppResult<PagedResult<EmployeeDto>> {
    let all = lookup.all().await?;
    let term = filter
        .base
        .search_term
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let any_of =
        |wanted: &[String], value: Option<&String>| wanted.is_empty() || value.is_some_and(|v| wanted.contains(v));
    let ordered = by_name(all.iter().filter(|e| {
        e.active
            && term.is_none_or(|t| contains_ignore_case(&e.full_name, t))
            && any_of(&filter.seniorities, e.seniority.as_ref())
            && any_of(&filter.profiles, e.profile.as_ref())
            && (filter.projects.is_empty() || e.projects.iter().any(|p| filter.projects.contains(p)))
            && any_of(&filter.hr_managers, e.hr_manager.as_ref())
    }));

    // pageSize absent/non-positive means "no pagination requested" (return everything); once a pageSize is
    // given, an absent/non-positive pageNumber defaults to page 1 rather than also falling back to the unpaged list.
    let page_size = filter.base.page_size.unwrap_or(0);
    let page_number = filter.base.page_number.filter(|n| *n > 0).unwrap_or(1);
    let page: Vec<&ApiEmployee> = if page_size > 0 {
        let skip = (i64::from(page_number) - 1) * i64::from(page_size);
        ordered
            .iter()
            .skip(usize::try_from(skip).unwrap_or(usize::MAX))
            .take(usize::try_from(page_size).unwrap_or(usize::MAX))
            .copied()
            .collect()
    } else {
        ordered.clone()
    };

    let ids: Vec<String> = page.iter().map(|e| e.id.clone()).collect();
    let extensions = extensions::by_ids(&state.db, &ids).await?;
    let items = page
        .into_iter()
        .map(|e| {
            let extension = extensions.get(&e.id);
            to_dto(
                e,
                extension.and_then(|x| x.level_start_date),
                extension.and_then(|x| x.pdp_url.clone()),
            )
        })
        .collect();
    Ok(PagedResult {
        items,
        total_count: i32::try_from(ordered.len()).unwrap_or(i32::MAX),
    })
}

/// The distinct values the search filters offer, sorted (C# `GetFilterOptions`).
pub async fn get_filter_options(lookup: &EmployeeLookup) -> AppResult<EmployeeFilterOptionsDto> {
    let all = lookup.all().await?;
    let active: Vec<&ApiEmployee> = all.iter().filter(|e| e.active).collect();
    Ok(EmployeeFilterOptionsDto {
        seniorities: distinct_sorted(active.iter().filter_map(|e| e.seniority.as_deref())),
        profiles: distinct_sorted(active.iter().filter_map(|e| e.profile.as_deref())),
        projects: distinct_sorted(active.iter().flat_map(|e| e.projects.iter().map(String::as_str))),
        hr_managers: distinct_sorted(active.iter().filter_map(|e| e.hr_manager.as_deref())),
    })
}

/// One active employee with their extension; `None` for leavers and unknown ids (C# `GetById`).
pub async fn get_by_id(state: &AppState, lookup: &EmployeeLookup, id: &str) -> AppResult<Option<EmployeeDto>> {
    let Some(employee) = lookup.api_employee(id).await.filter(|e| e.active) else {
        return Ok(None);
    };
    let extension = extensions::by_id(&state.db, id).await?;
    Ok(Some(to_dto(
        &employee,
        extension.as_ref().and_then(|x| x.level_start_date),
        extension.and_then(|x| x.pdp_url),
    )))
}

/// The employee's timeline, newest first; the viewer's settings decide the optional changes (C# `GetHistory`).
pub async fn get_history(
    state: &AppState,
    lookup: &EmployeeLookup,
    user_id: &str,
    viewer_id: Option<&str>,
) -> AppResult<Vec<EmployeeHistoryEventDto>> {
    // Independent reads (Employee API vs LeoHR DB) — run them together.
    let (snapshots, promotions) = tokio::join!(lookup.history(user_id), completed_promotions(&state.db, user_id));
    let promotions = promotions?;
    if !snapshots.is_empty() {
        let options = history_options(&state.db, viewer_id).await?;
        return Ok(history::analyze(&snapshots, &promotions, options));
    }

    // No API history: synthesise "Joined" from StartDate — not CareerStart, which is the start of the person's IT
    // career and predates Leobit by years — then append the LeoHR promotions.
    let mut events: Vec<EmployeeHistoryEventDto> = promotions.iter().map(history::promotion_event).collect();
    if let Some(start) = lookup.api_employee(user_id).await.and_then(|e| e.start_date) {
        events.push(EmployeeHistoryEventDto::new(
            "Joined the company",
            "joined",
            history::day(start),
        ));
    }
    events.sort_by_key(|e| std::cmp::Reverse(e.date));
    Ok(events)
}

async fn history_options(db: &PgPool, viewer_id: Option<&str>) -> AppResult<HistoryOptions> {
    let Some(viewer_id) = viewer_id else {
        return Ok(HistoryOptions::default());
    };
    let options = sqlx::query_as!(
        HistoryOptions,
        "SELECT show_manager, show_mentor, show_employment FROM app_settings WHERE user_id = $1",
        viewer_id
    )
    .fetch_optional(db)
    .await?;
    Ok(options.unwrap_or_default())
}

// Same "Sent means completed" rule as the promotions slice.
async fn completed_promotions(db: &PgPool, employee_id: &str) -> AppResult<Vec<CompletedPromotion>> {
    let rows = sqlx::query!(
        r#"SELECT COALESCE(reference_date, created_at) AS "completed_on!", from_role, to_role, hr_manager
           FROM promotions
           WHERE employee_id = $1 AND status = $2 AND NOT is_deleted
           ORDER BY COALESCE(reference_date, created_at), id"#,
        employee_id,
        PromotionStatus::Sent.as_str()
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CompletedPromotion {
            completed_on: r.completed_on.naive_utc(),
            from_role: r.from_role,
            to_role: r.to_role,
            hr_manager: r.hr_manager,
        })
        .collect())
}

/// Every employee (leavers too) among `user_ids` who has projects, in API order (C# `GetProjectsForUsers`).
pub async fn get_projects_for_users(
    lookup: &EmployeeLookup,
    user_ids: &[String],
) -> AppResult<Vec<EmployeeProjectsDto>> {
    let all = lookup.all().await?;
    Ok(all
        .iter()
        .filter(|e| user_ids.contains(&e.id) && !e.projects.is_empty())
        .map(|e| EmployeeProjectsDto {
            user_id: e.id.clone(),
            projects: e.projects.clone(),
        })
        .collect())
}

/// The distinct seniority sub-levels of all employees, in API order (C# `GetLevels`).
pub async fn get_levels(lookup: &EmployeeLookup) -> AppResult<Vec<String>> {
    let all = lookup.all().await?;
    let mut levels: Vec<String> = Vec::new();
    for level in all.iter().filter_map(|e| e.seniority_sub_level.as_deref()) {
        if !level.trim().is_empty() && !levels.iter().any(|l| l == level) {
            levels.push(level.to_owned());
        }
    }
    Ok(levels)
}

/// Stores the PDP link; blank clears it (C# `UpdatePdpUrl`).
pub async fn update_pdp_url(state: &AppState, employee_id: &str, pdp_url: Option<&str>) -> AppResult<()> {
    let pdp_url = pdp_url.map(str::trim).filter(|u| !u.is_empty());
    extensions::set_pdp_url(&state.db, employee_id, pdp_url).await
}

fn by_name<'a>(employees: impl Iterator<Item = &'a ApiEmployee>) -> Vec<&'a ApiEmployee> {
    let mut sorted: Vec<&ApiEmployee> = employees.collect();
    sorted.sort_by(|a, b| culture_cmp_ignore_case(&a.full_name, &b.full_name));
    sorted
}

fn distinct_sorted<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values.filter(|v| !v.trim().is_empty()) {
        if !out.iter().any(|o| o == value) {
            out.push(value.to_owned());
        }
    }
    out.sort_by(|a, b| culture_cmp(a, b));
    out
}

fn to_dto(e: &ApiEmployee, level_start_date: Option<DateTime<Utc>>, pdp_url: Option<String>) -> EmployeeDto {
    // No promotion completed in LeoHR yet: the current level started when the employee joined.
    let level_start_date = match level_start_date {
        Some(stored) => Some(utc(stored.naive_utc())),
        None => e.start_date.map(history::day),
    };
    EmployeeDto {
        id: e.id.clone(),
        first_name: e.first_name.clone(),
        last_name: e.last_name.clone(),
        email: e.email.clone(),
        profile: e.profile.clone(),
        seniority: e.seniority.clone(),
        seniority_sub_level: e.seniority_sub_level.clone(),
        location: e.location.clone(),
        employment: e.employment.clone(),
        english_level: e.english_level.clone(),
        birthday: e.birthday,
        start_date: e.start_date,
        career_start: e.career_start,
        manager: e.manager.clone(),
        hr_manager: e.hr_manager.clone(),
        level_start_date,
        projects: e.projects.clone(),
        pdp_url,
    }
}

fn utc(value: NaiveDateTime) -> ApiDateTime {
    ApiDateTime {
        value,
        kind: DateTimeKind::Utc,
    }
}
