//! C# `PromotionCriteriaTicksService` (the in-slice part): ticks the automatic criteria of an open promotion —
//! the activity score from approved points and the English level from the Employee API — and syncs its status.

use leohr_core::AppResult;
use leohr_core::employees::EmployeeRef;
use leohr_core::entities::{PromotionEntity, PromotionStatus};
use sqlx::PgConnection;

use super::messages::labels;
use super::{activity_rows, criteria, rules};

/// C# `SyncScore`: approved points affect only the score, so the English level and its Employee API call are
/// left out.
pub async fn sync_score(db: &mut PgConnection, promotion: &mut PromotionEntity) -> AppResult<bool> {
    sync_auto_criteria(db, promotion, None).await
}

/// C# `SyncAutoCriteria`. Returns false when the promotion is sent or its level has no criteria, so there is
/// nothing to sync.
pub async fn sync_auto_criteria(
    db: &mut PgConnection,
    promotion: &mut PromotionEntity,
    emp: Option<&EmployeeRef>,
) -> AppResult<bool> {
    if promotion.status == PromotionStatus::Sent {
        return Ok(false);
    }
    let Some(criteria) = criteria::for_promotion(db, promotion).await? else {
        return Ok(false);
    };
    if promotion
        .criteria_overrides
        .0
        .iter()
        .any(|o| o.label == labels::ACTIVITY_SCORE)
    {
        promotion
            .criteria_overrides
            .0
            .retain(|o| o.label != labels::ACTIVITY_SCORE);
    }
    let approved_points = approved_points(db, promotion).await?;
    let english_level = rules::resolve_english_level(emp.and_then(|e| e.english_level.as_deref()));
    promotion.approved_criteria_labels.0 = rules::evaluate_criteria(
        &promotion.approved_criteria_labels.0,
        &criteria,
        approved_points,
        english_level,
    );
    rules::sync_status(promotion, &criteria);
    Ok(true)
}

async fn approved_points(db: &mut PgConnection, promotion: &PromotionEntity) -> AppResult<i32> {
    let ref_date = promotion.reference_date.unwrap_or_else(leohr_core::time::utc_now);
    let approved = activity_rows::approved_in_promotion(db, promotion.id).await?;
    Ok(rules::valid_approved(&approved, ref_date, promotion.level_start_date)
        .iter()
        .map(|a| a.record.points_snapshot.unwrap_or(0))
        .sum())
}
