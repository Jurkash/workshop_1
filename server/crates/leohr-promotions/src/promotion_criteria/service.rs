//! Use cases of the `PromotionCriteria` slice (C# `PromotionCriteriaService`). Editing criteria that promotions
//! were judged by creates a new version; the promotions side links the old version first (`PromotionCriteriaHistory`).

use leohr_core::audit::AuditStamp;
use leohr_core::entities::{EditMode, PromotionCriteriaEntity, Technology};
use leohr_core::promotions::PromotionCriteriaDto;
use leohr_core::{AppError, AppResult, AppState, NoContent};
use sqlx::{Connection, PgConnection};

use super::dto::PromotionCriteriaRequest;
use crate::criteria_rows::{self, CriteriaRow};

const CRITERIA_RESOURCE: &str = "Promotion criteria";
const DUPLICATE_MESSAGE: &str = "A criteria for this level already exists on this technology.";
const DUPLICATE_ACTIVE_MESSAGE: &str = "An active criteria for this level already exists on this technology.";
const INVALID_REQUIRED_ACTIVITY_MESSAGE: &str =
    "The required achievement must be an active activity available for this technology.";

/// `GET /api/promotion-criteria`: by technology, seniority and sub-level.
pub async fn get_all(
    state: &AppState,
    technology: Option<&str>,
    include_inactive: bool,
) -> AppResult<Vec<PromotionCriteriaDto>> {
    let technology = match parse_technology(technology) {
        TechnologyFilter::Any => None,
        TechnologyFilter::Only(t) => Some(t),
        TechnologyFilter::Nothing => return Ok(Vec::new()),
    };
    let mut rows = criteria_rows::list(&mut *state.db.acquire().await?, technology, include_inactive).await?;
    rows.sort_by_key(|r| {
        (
            r.entity.technology.ordinal(),
            r.entity.seniority.ordinal(),
            r.entity.sub_level.ordinal(),
            r.entity.id,
        )
    });
    Ok(rows.iter().map(CriteriaRow::to_dto).collect())
}

/// `GET /api/promotion-criteria/{id}`.
pub async fn get_by_id(state: &AppState, id: i32) -> AppResult<PromotionCriteriaDto> {
    let row = criteria_rows::by_id(&mut *state.db.acquire().await?, id)
        .await?
        .ok_or_else(|| AppError::not_found(CRITERIA_RESOURCE, id))?;
    Ok(row.to_dto())
}

/// `POST /api/promotion-criteria`.
pub async fn create(state: &AppState, request: PromotionCriteriaRequest) -> AppResult<PromotionCriteriaDto> {
    let mut conn = state.db.acquire().await?;
    if active_level_taken(&mut conn, None, &request).await? {
        return Err(AppError::duplicate(DUPLICATE_MESSAGE));
    }
    let required = resolve_required_activity(&mut conn, request.required_activity_id, request.technology).await?;
    let row = insert(&mut conn, &request, required).await?;
    Ok(row.to_dto())
}

/// `PUT /api/promotion-criteria/{id}?mode=`: `Hard` edits in place unless a sent promotion was judged by it;
/// otherwise (and always in `Soft`) the criteria gets a new version.
pub async fn update(
    state: &AppState,
    stamp: &AuditStamp,
    id: i32,
    request: PromotionCriteriaRequest,
    mode: EditMode,
) -> AppResult<PromotionCriteriaDto> {
    let mut conn = state.db.acquire().await?;
    let existing = criteria_rows::by_id(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(CRITERIA_RESOURCE, id))?
        .entity;
    let required = resolve_required_activity(&mut conn, request.required_activity_id, request.technology).await?;
    let now = leohr_core::time::utc_now();
    let history = &state.ports.promotion_criteria_history;
    let mut tx = Connection::begin(&mut *conn).await?;
    if mode == EditMode::Hard && !history.preserve_sent(&mut tx, stamp, &existing).await? {
        sqlx::query!(
            "UPDATE promotion_criteria SET technology = $2, seniority = $3, sub_level = $4,
                    work_experience_from_months = $5, work_experience_to_months = $6, required_experience = $7,
                    english_level = $8, required_activity_id = $9, ke_required = $10, activities_score = $11,
                    updated_at = $12
              WHERE id = $1",
            id,
            request.technology.as_str(),
            request.seniority.as_str(),
            request.sub_level.as_str(),
            request.work_experience_from_months,
            request.work_experience_to_months,
            request.required_experience,
            request.english_level.as_str(),
            request.required_activity_id,
            request.ke_required.as_str(),
            request.activities_score,
            now
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(CriteriaRow {
            entity: apply(&request, existing.is_active, existing.created_at, now, id),
            required_activity_name: required.map(|(_, name)| name),
        }
        .to_dto());
    }

    if active_level_taken(&mut tx, Some(id), &request).await? {
        return Err(AppError::duplicate(DUPLICATE_MESSAGE));
    }
    if mode == EditMode::Soft {
        history.preserve(&mut tx, stamp, &existing).await?;
    }
    sqlx::query!(
        "UPDATE promotion_criteria SET is_active = false, updated_at = $2 WHERE id = $1",
        id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let row = insert(&mut tx, &request, required).await?;
    tx.commit().await?;
    Ok(row.to_dto())
}

/// `PATCH /api/promotion-criteria/{id}/reactivate`.
pub async fn reactivate(state: &AppState, id: i32) -> AppResult<PromotionCriteriaDto> {
    let mut conn = state.db.acquire().await?;
    let mut row = criteria_rows::by_id(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(CRITERIA_RESOURCE, id))?;
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM promotion_criteria
                           WHERE id <> $1 AND is_active AND technology = $2 AND seniority = $3
                             AND sub_level = $4) AS "x!""#,
        id,
        row.entity.technology.as_str(),
        row.entity.seniority.as_str(),
        row.entity.sub_level.as_str()
    )
    .fetch_one(&mut *conn)
    .await?;
    if taken {
        return Err(AppError::duplicate(DUPLICATE_ACTIVE_MESSAGE));
    }
    let now = leohr_core::time::utc_now();
    sqlx::query!(
        "UPDATE promotion_criteria SET is_active = true, updated_at = $2 WHERE id = $1",
        id,
        now
    )
    .execute(&mut *conn)
    .await?;
    row.entity.is_active = true;
    row.entity.updated_at = now;
    Ok(row.to_dto())
}

/// `DELETE /api/promotion-criteria/{id}`: deactivates it, keeping the promotions judged by it on it.
pub async fn delete(state: &AppState, stamp: &AuditStamp, id: i32) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let entity = criteria_rows::by_id(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(CRITERIA_RESOURCE, id))?
        .entity;
    let mut tx = Connection::begin(&mut *conn).await?;
    state
        .ports
        .promotion_criteria_history
        .preserve(&mut tx, stamp, &entity)
        .await?;
    sqlx::query!(
        "UPDATE promotion_criteria SET is_active = false, updated_at = $2 WHERE id = $1",
        id,
        leohr_core::time::utc_now()
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(NoContent)
}

enum TechnologyFilter {
    Any,
    Only(Technology),
    Nothing,
}

/// C# `Enum.TryParse<Technology>(technology, out tech)`: exact member name or any number; a number that is no
/// member still filters (and matches nothing).
fn parse_technology(raw: Option<&str>) -> TechnologyFilter {
    let Some(raw) = raw.filter(|r| !r.is_empty()) else {
        return TechnologyFilter::Any;
    };
    let text = raw.trim();
    if text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
        return match text.parse::<i32>() {
            Ok(n) => usize::try_from(n)
                .ok()
                .and_then(|i| Technology::ALL.get(i).copied())
                .map_or(TechnologyFilter::Nothing, TechnologyFilter::Only),
            Err(_) => TechnologyFilter::Any,
        };
    }
    Technology::from_name(text).map_or(TechnologyFilter::Any, TechnologyFilter::Only)
}

async fn active_level_taken(
    db: &mut PgConnection,
    except_id: Option<i32>,
    request: &PromotionCriteriaRequest,
) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM promotion_criteria
                           WHERE ($1::int IS NULL OR id <> $1) AND is_active AND technology = $2
                             AND seniority = $3 AND sub_level = $4) AS "x!""#,
        except_id,
        request.technology.as_str(),
        request.seniority.as_str(),
        request.sub_level.as_str()
    )
    .fetch_one(db)
    .await?)
}

/// The required activity must be active and available for the technology; returns its `(id, name)`.
async fn resolve_required_activity(
    db: &mut PgConnection,
    required_activity_id: Option<i32>,
    technology: Technology,
) -> AppResult<Option<(i32, String)>> {
    let Some(activity_id) = required_activity_id else {
        return Ok(None);
    };
    let name = sqlx::query_scalar!(
        "SELECT name FROM activities
          WHERE id = $1 AND is_active AND (technology IS NULL OR technology = $2)",
        activity_id,
        technology.as_str()
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::business_rule(INVALID_REQUIRED_ACTIVITY_MESSAGE))?;
    Ok(Some((activity_id, name)))
}

async fn insert(
    db: &mut PgConnection,
    request: &PromotionCriteriaRequest,
    required: Option<(i32, String)>,
) -> AppResult<CriteriaRow> {
    let now = leohr_core::time::utc_now();
    let id = sqlx::query_scalar!(
        "INSERT INTO promotion_criteria (technology, seniority, sub_level, required_experience, english_level,
                                         ke_required, activities_score, is_active, created_at, updated_at,
                                         work_experience_from_months, work_experience_to_months,
                                         required_activity_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8, $8, $9, $10, $11)
         RETURNING id",
        request.technology.as_str(),
        request.seniority.as_str(),
        request.sub_level.as_str(),
        request.required_experience,
        request.english_level.as_str(),
        request.ke_required.as_str(),
        request.activities_score,
        now,
        request.work_experience_from_months,
        request.work_experience_to_months,
        request.required_activity_id
    )
    .fetch_one(db)
    .await?;
    Ok(CriteriaRow {
        entity: apply(request, true, now, now, id),
        required_activity_name: required.map(|(_, name)| name),
    })
}

/// C# `ApplyPromotionCriteriaFields` on an entity with the given identity and dates.
fn apply(
    request: &PromotionCriteriaRequest,
    is_active: bool,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    id: i32,
) -> PromotionCriteriaEntity {
    PromotionCriteriaEntity {
        id,
        technology: request.technology,
        seniority: request.seniority,
        sub_level: request.sub_level,
        required_experience: request.required_experience.clone(),
        english_level: request.english_level,
        ke_required: request.ke_required,
        activities_score: request.activities_score,
        is_active,
        created_at,
        updated_at,
        work_experience_from_months: request.work_experience_from_months,
        work_experience_to_months: request.work_experience_to_months,
        required_activity_id: request.required_activity_id,
    }
}
