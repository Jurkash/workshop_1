//! The read use cases of C# `PromotionsService`: lists, details and levels.

use std::collections::{HashMap, HashSet};

use leohr_core::auth::CurrentUser;
use leohr_core::employees::{EmployeeLookup, EmployeeRef};
use leohr_core::entities::{KnowledgeEvaluationStatus, PromotionEntity, PromotionStatus};
use leohr_core::features::Feature;
use leohr_core::paging::{BaseFilter, PagedResult};
use leohr_core::{AppError, AppResult, AppState};
use sqlx::PgConnection;

use crate::promotions::dto::{
    EmployeeLevelDto, PendingApprovalDto, PromotionDetailDto, PromotionDto, PromotionTargetLevelsDto,
};
use crate::promotions::internal::mapper::{self, DetailParts};
use crate::promotions::internal::{access, activity_rows, criteria, data, ladder, levels, messages, store};

/// C# `PromotionFilterModel`.
#[derive(Debug, Default)]
pub struct PromotionFilter {
    pub base: BaseFilter,
    pub status: Option<PromotionStatus>,
    pub has_pending_activities: bool,
    pub hr_managers: Vec<String>,
    pub employee_id: Option<String>,
}

/// `GET /api/promotions`: newest first, only active employees' promotions.
pub async fn get_all(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    filter: PromotionFilter,
) -> AppResult<PagedResult<PromotionDto>> {
    let mut nobody = false;
    let employee = match filter.employee_id.as_deref().filter(|id| !id.trim().is_empty()) {
        Some(employee_id) => {
            access::ensure_can_view(employee_id, user, lookup).await?;
            Some(employee_id.to_owned())
        }
        None if user.can_read_manage() => None,
        None => {
            let own = user.user_id().filter(|id| !id.is_empty()).map(str::to_owned);
            nobody = own.is_none();
            own
        }
    };

    // Both lookups return active employees only, so a leaver's promotions drop out of the list.
    let employee_ids = match filter.base.search_term.as_deref().filter(|t| !t.trim().is_empty()) {
        None => data::active_employee_ids(lookup).await?,
        Some(term) => lookup.search_ids_by_name(term.to_lowercase().trim()).await?,
    };
    let employee_ids = data::filter_by_hr_managers(lookup, employee_ids, &filter.hr_managers).await?;
    if employee_ids.is_empty() {
        return Ok(PagedResult {
            items: Vec::new(),
            total_count: 0,
        });
    }

    let status = filter.status.map(PromotionStatus::as_str);
    let mut conn = state.db.acquire().await?;
    let total_count = sqlx::query_scalar!(
        r#"SELECT count(*)::int AS "count!" FROM promotions p
            WHERE NOT p.is_deleted AND NOT $1 AND ($2::text IS NULL OR p.employee_id = $2)
              AND ($3::text IS NULL OR p.status = $3)
              AND (NOT $4 OR EXISTS (SELECT 1 FROM employee_activities ea
                                      WHERE ea.promotion_id = p.id AND ea.status = 'SelfReported'))
              AND p.employee_id = ANY($5)"#,
        nobody,
        employee.as_deref(),
        status,
        filter.has_pending_activities,
        &employee_ids[..]
    )
    .fetch_one(&mut *conn)
    .await?;
    let (offset, limit) = filter.base.page().map_or((0, None), |(o, l)| (o, Some(l)));
    let rows = sqlx::query!(
        r#"SELECT p.id, p.employee_id, p.from_role, p.to_role, p.status AS "status: PromotionStatus",
                  EXISTS (SELECT 1 FROM employee_activities ea
                           WHERE ea.promotion_id = p.id AND ea.status = 'SelfReported') AS "has_pending!",
                  CASE WHEN p.status = 'Sent' THEN COALESCE(p.reference_date, p.created_at) END AS "sent_at?"
             FROM promotions p
            WHERE NOT p.is_deleted AND NOT $1 AND ($2::text IS NULL OR p.employee_id = $2)
              AND ($3::text IS NULL OR p.status = $3)
              AND (NOT $4 OR EXISTS (SELECT 1 FROM employee_activities ea
                                      WHERE ea.promotion_id = p.id AND ea.status = 'SelfReported'))
              AND p.employee_id = ANY($5)
            ORDER BY p.created_at DESC, p.id DESC
           OFFSET $6 LIMIT $7"#,
        nobody,
        employee.as_deref(),
        status,
        filter.has_pending_activities,
        &employee_ids[..],
        offset,
        limit
    )
    .fetch_all(&mut *conn)
    .await?;

    let ids: Vec<String> = rows
        .iter()
        .map(|r| r.employee_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let employees: HashMap<String, EmployeeRef> = lookup
        .get_by_ids(&ids)
        .await?
        .into_iter()
        .map(|e| (e.id.clone(), e))
        .collect();
    let items = rows
        .into_iter()
        .map(|r| {
            let emp = employees.get(&r.employee_id);
            PromotionDto {
                id: r.id,
                first_name: emp.map(|e| e.first_name.clone()).unwrap_or_default(),
                last_name: emp.map(|e| e.last_name.clone()).unwrap_or_default(),
                employee_id: r.employee_id,
                from_role: r.from_role,
                to_role: r.to_role,
                status: r.status,
                has_pending_activities: r.has_pending,
                sent_at: r.sent_at,
            }
        })
        .collect();
    Ok(PagedResult { items, total_count })
}

/// `GET /api/promotions/pending-approvals`.
pub async fn get_pending_approvals(
    state: &AppState,
    lookup: &EmployeeLookup,
    hr_managers: &[String],
) -> AppResult<Vec<PendingApprovalDto>> {
    let ids = data::filter_by_hr_managers(lookup, data::active_employee_ids(lookup).await?, hr_managers).await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    data::pending_approvals(&mut *state.db.acquire().await?, lookup, &ids).await
}

/// `GET /api/promotions/{id}`.
pub async fn get_detail(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
) -> AppResult<PromotionDetailDto> {
    let mut conn = state.db.acquire().await?;
    let promotion = store::find(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?;
    access::ensure_can_view(&promotion.employee_id, user, lookup).await?;
    details(state, &mut conn, lookup, &promotion).await
}

/// `GET /api/promotions/active`: the caller's own open promotion.
pub async fn get_detail_for_current_user(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
) -> AppResult<PromotionDetailDto> {
    let Some(user_id) = user.user_id().filter(|id| !id.is_empty()) else {
        return Err(AppError::not_found(messages::PROMOTION, ""));
    };
    let mut conn = state.db.acquire().await?;
    let promotion = store::find_open_for(&mut conn, user_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, user_id))?;
    details(state, &mut conn, lookup, &promotion).await
}

/// `GET /api/promotions/my-level`.
pub async fn get_current_user_level(lookup: &EmployeeLookup, user: &CurrentUser) -> AppResult<EmployeeLevelDto> {
    let user_id = user.user_id().unwrap_or_default();
    let emp = lookup
        .get_by_id(user_id)
        .await
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE, user_id))?;
    Ok(EmployeeLevelDto {
        seniority: emp.seniority,
        technology: emp.profile,
    })
}

/// `GET /api/promotions/active/{employeeId}`: `None` (204) when the employee has no open promotion.
pub async fn get_active_detail_for_employee(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    employee_id: &str,
) -> AppResult<Option<PromotionDetailDto>> {
    access::ensure_can_view(employee_id, user, lookup).await?;
    let mut conn = state.db.acquire().await?;
    match store::find_open_for(&mut conn, employee_id).await? {
        None => Ok(None),
        Some(promotion) => Ok(Some(details(state, &mut conn, lookup, &promotion).await?)),
    }
}

/// `GET /api/promotions/by-company-id/{companyId}`.
pub async fn get_by_company_id(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    company_id: &str,
) -> AppResult<Option<PromotionDetailDto>> {
    let emp = lookup
        .get_by_company_id(company_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE, company_id))?;
    get_active_detail_for_employee(state, lookup, user, &emp.id).await
}

/// `GET /api/promotions/target-levels?employeeId=`.
pub async fn get_target_levels(
    state: &AppState,
    lookup: &EmployeeLookup,
    employee_id: &str,
) -> AppResult<PromotionTargetLevelsDto> {
    let emp = lookup
        .get_by_id(employee_id)
        .await
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE, employee_id))?;
    let mut conn = state.db.acquire().await?;
    let technology = ladder::technology_from_profile(emp.profile.as_deref());
    let from_role = levels::current_level(&mut conn, &emp).await?;
    let levels = match (technology, from_role.as_deref()) {
        (Some(technology), Some(from_role)) => levels::target_levels(&mut conn, &emp.id, technology, from_role).await?,
        _ => Vec::new(),
    };
    Ok(PromotionTargetLevelsDto {
        from_role,
        technology,
        levels,
    })
}

/// C# `GetKnowledgeEvaluationStatus`: `Planned` while any evaluation is planned, else the latest one's status;
/// `None` with the feature off.
pub(super) async fn ke_status(
    state: &AppState,
    db: &mut PgConnection,
    promotion_id: i32,
) -> AppResult<Option<KnowledgeEvaluationStatus>> {
    if !state.features.is_enabled(Feature::KnowledgeEvaluation) {
        return Ok(None);
    }
    let statuses = sqlx::query_scalar!(
        r#"SELECT ke.status AS "status: KnowledgeEvaluationStatus"
             FROM knowledge_evaluations ke
             JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
            WHERE ke.promotion_id = $1
            ORDER BY ke.id DESC"#,
        promotion_id
    )
    .fetch_all(db)
    .await?;
    Ok(if statuses.contains(&KnowledgeEvaluationStatus::Planned) {
        Some(KnowledgeEvaluationStatus::Planned)
    } else {
        statuses.first().copied()
    })
}

/// C# `GetPromotionDetails`.
async fn details(
    state: &AppState,
    db: &mut PgConnection,
    lookup: &EmployeeLookup,
    promotion: &PromotionEntity,
) -> AppResult<PromotionDetailDto> {
    let emp = lookup.get_by_id(&promotion.employee_id).await;
    let criteria = criteria::for_promotion(db, promotion).await?;
    let ref_date = promotion.reference_date.unwrap_or_else(leohr_core::time::utc_now);
    let activities = activity_rows::for_promotion(db, &promotion.employee_id, promotion.id).await?;
    let buckets = mapper::buckets(&activities, ref_date, promotion.level_start_date);
    let history = data::history(db, &promotion.employee_id, promotion.id).await?;
    let holder = lookup.get_by_id(&promotion.promotion_holder_id).await;
    let target_levels = if promotion.status == PromotionStatus::Sent {
        Vec::new()
    } else {
        levels::target_levels(db, &promotion.employee_id, promotion.technology, &promotion.from_role).await?
    };
    let ke_status = ke_status(state, db, promotion.id).await?;
    Ok(mapper::detail(
        promotion,
        DetailParts {
            emp,
            criteria,
            buckets,
            history,
            holder,
            target_levels,
            ke_status,
        },
    ))
}
