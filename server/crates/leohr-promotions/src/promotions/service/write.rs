//! The edit use cases of C# `PromotionsService`: create, update, criteria ticks and verification.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{CriterionOverride, PromotionStatus};
use leohr_core::{AppError, AppResult, AppState, NoContent};
use sqlx::PgConnection;

use crate::promotions::dto::{CreatePromotionRequest, PromotionDto, SetCriterionRequest, UpdatePromotionRequest};
use crate::promotions::internal::creation::{self, CreateError};
use crate::promotions::internal::levels::{self, PromotionRequest};
use crate::promotions::internal::messages::{self, labels};
use crate::promotions::internal::store::{self, Tracked};
use crate::promotions::internal::{access, criteria, data, ladder, mapper, rules, ticks};

/// `POST /api/promotions`: the next level on the employee's own track, starting from their current level.
pub async fn create(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: CreatePromotionRequest,
) -> AppResult<PromotionDto> {
    let employee_id = request.employee_id.unwrap_or_default();
    let emp = lookup
        .get_by_id(&employee_id)
        .await
        .ok_or_else(|| AppError::not_found_for(messages::EMPLOYEE, &employee_id, "EmployeeId"))?;
    let open_promotion_exists = || {
        AppError::duplicate(format!(
            "{} for {} already exists.",
            messages::PROMOTION,
            emp.display_name()
        ))
    };

    let mut conn = state.db.acquire().await?;
    if store::has_open(&mut conn, &employee_id).await? {
        return Err(open_promotion_exists());
    }
    let technology = ladder::technology_from_profile(emp.profile.as_deref())
        .ok_or_else(|| AppError::business_rule(messages::NO_PROMOTION_TRACK))?;
    if technology != request.technology {
        return Err(AppError::business_rule_for(messages::NOT_EMPLOYEES_TRACK, "Technology"));
    }
    let from_role = levels::current_level(&mut conn, &emp)
        .await?
        .ok_or_else(|| AppError::business_rule(messages::CURRENT_LEVEL_UNKNOWN))?;
    let to_role = request.to_role.unwrap_or_default();
    levels::validate_target_level(&mut conn, &emp.id, request.technology, &from_role, &to_role, "ToRole").await?;

    let requested_holder = request.promotion_holder_id.unwrap_or_default();
    let promotion_holder_id = if requested_holder.trim().is_empty() {
        data::default_holder_id(&mut conn, lookup, Some(user), &emp.id).await?
    } else {
        requested_holder
    };
    let request = PromotionRequest {
        employee_id,
        from_role,
        to_role,
        technology: request.technology,
        promotion_holder_id,
    };
    match creation::create(state, &mut conn, &AuditStamp::for_user(user), &request, Some(&emp)).await {
        Ok(promotion) => Ok(mapper::summary(&promotion, Some(&emp))),
        Err(CreateError::OpenPromotionExists) => Err(open_promotion_exists()),
        Err(CreateError::Failed(e)) => Err(e),
    }
}

/// `PATCH /api/promotions/{id}`: holder and target level of an unsent promotion.
pub async fn update(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: UpdatePromotionRequest,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let mut promotion = Tracked::new(
        store::find(&mut conn, id)
            .await?
            .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?,
    );
    if promotion.status == PromotionStatus::Sent {
        return Err(AppError::business_rule(messages::SENT_PROMOTION_NOT_EDITABLE));
    }

    let holder_id = request.promotion_holder_id.unwrap_or_default();
    if holder_id != promotion.promotion_holder_id {
        validate_holder(lookup, &promotion.employee_id, &holder_id).await?;
        promotion.promotion_holder_id = holder_id;
    }

    let to_role = request.to_role.unwrap_or_default();
    if to_role != promotion.to_role {
        levels::validate_target_level(
            &mut conn,
            &promotion.employee_id,
            promotion.technology,
            &promotion.from_role,
            &to_role,
            "ToRole",
        )
        .await?;
        promotion.to_role = to_role;
        // The old level's ticks and criteria may not hold for the new one, so the labels and the criteria link
        // start over.
        promotion.approved_criteria_labels.0.clear();
        promotion.criteria_overrides.0.clear();
        promotion.promotion_criteria_id = None;
        let emp = lookup.get_by_id(&promotion.employee_id).await;
        ticks::sync_auto_criteria(&mut conn, &mut promotion, emp.as_ref()).await?;
        if let Some(criteria) = criteria::for_promotion(&mut conn, &promotion).await? {
            rules::sync_status(&mut promotion, &criteria);
        }
    }

    promotion.save(&mut conn, &AuditStamp::for_user(user)).await?;
    Ok(NoContent)
}

/// `PUT /api/promotions/{id}/criteria`: HR ticks or unticks a criterion by hand, with a comment.
pub async fn set_criterion(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    request: SetCriterionRequest,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let mut promotion = load_unsent(&mut conn, id).await?;
    let label = request.label.unwrap_or_default();
    let known = criteria::for_promotion(&mut conn, &promotion)
        .await?
        .is_some_and(|c| rules::required_criteria_labels(&c).contains(&label));
    if !known {
        return Err(AppError::business_rule_for(messages::UNKNOWN_CRITERION, "Label"));
    }
    if label == labels::ACTIVITY_SCORE {
        return Err(AppError::business_rule_for(messages::ACTIVITY_SCORE_AUTOMATIC, "Label"));
    }
    // The tick comes from a Successful knowledge evaluation, which can't be edited afterwards.
    if !request.met && label == labels::KE_REQUIRED && has_successful_ke(&mut conn, id).await? {
        return Err(AppError::business_rule(messages::KE_SUCCESSFUL_LOCKED));
    }
    // Marking again would drop the comment of whoever marked it first, e.g. from a stale page.
    if request.met && promotion.criteria_overrides.0.iter().any(|o| o.label == label) {
        return Ok(NoContent);
    }

    promotion.approved_criteria_labels.0.retain(|l| *l != label);
    promotion.criteria_overrides.0.retain(|o| o.label != label);
    if request.met {
        promotion.approved_criteria_labels.0.push(label.clone());
        promotion.criteria_overrides.0.push(CriterionOverride {
            label,
            text: request.comment.as_deref().map(str::trim).unwrap_or_default().to_owned(),
        });
    }
    ticks::sync_score(&mut conn, &mut promotion).await?;
    promotion.save(&mut conn, &AuditStamp::for_user(user)).await?;
    Ok(NoContent)
}

/// `PUT /api/promotions/{id}/criteria-verification`: the one automatic check of a promotion's criteria.
pub async fn verify_criteria(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
) -> AppResult<NoContent> {
    let mut conn = state.db.acquire().await?;
    let mut promotion = Tracked::new(
        store::find(&mut conn, id)
            .await?
            .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?,
    );
    access::ensure_can_modify(&promotion, user)?;
    let stamp = AuditStamp::for_user(user);
    if !rules::needs_criteria_verification(&promotion) {
        ticks::sync_score(&mut conn, &mut promotion).await?;
        promotion.save(&mut conn, &stamp).await?;
        return Ok(NoContent);
    }

    // Without criteria for the level there is nothing to verify yet; the stamp waits for them.
    let emp = lookup.get_by_id(&promotion.employee_id).await;
    if !ticks::sync_auto_criteria(&mut conn, &mut promotion, emp.as_ref()).await? {
        return Ok(NoContent);
    }
    promotion.criteria_verified_at = Some(leohr_core::time::utc_now());
    promotion.save(&mut conn, &stamp).await?;
    Ok(NoContent)
}

/// Loads a promotion whose criteria and activities can still change (404, or 400 once sent).
pub(super) async fn load_unsent(db: &mut PgConnection, id: i32) -> AppResult<Tracked> {
    let promotion = store::find(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?;
    if promotion.status == PromotionStatus::Sent {
        return Err(AppError::business_rule(messages::SENT_PROMOTION_READ_ONLY));
    }
    Ok(Tracked::new(promotion))
}

async fn validate_holder(lookup: &EmployeeLookup, employee_id: &str, holder_id: &str) -> AppResult<()> {
    if holder_id == employee_id {
        return Err(AppError::business_rule_for(
            messages::HOLDER_IS_PROMOTED_EMPLOYEE,
            "PromotionHolderId",
        ));
    }
    if lookup.get_by_id(holder_id).await.is_none() {
        return Err(AppError::not_found_for(
            messages::EMPLOYEE,
            holder_id,
            "PromotionHolderId",
        ));
    }
    Ok(())
}

async fn has_successful_ke(db: &mut PgConnection, promotion_id: i32) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM knowledge_evaluations ke
                            JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
                           WHERE ke.promotion_id = $1 AND ke.status = 'Successful') AS "x!""#,
        promotion_id
    )
    .fetch_one(db)
    .await?)
}
