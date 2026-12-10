//! C# `PromotionCriteriaQueries.ForPromotionAsync`: the criteria a promotion is judged by — its linked criteria
//! (or the active one of its level) merged with every level it skips.

use leohr_core::AppResult;
use leohr_core::entities::PromotionEntity;
use leohr_core::promotions::PromotionCriteriaDto;
use sqlx::PgConnection;

use super::{ladder, rules};
use crate::criteria_rows::{self, CriteriaRow};

/// The merged criteria of the promotion; `None` when its level has no criteria.
pub async fn for_promotion(
    db: &mut PgConnection,
    promotion: &PromotionEntity,
) -> AppResult<Option<PromotionCriteriaDto>> {
    let target = match promotion.promotion_criteria_id {
        Some(criteria_id) => criteria_rows::by_id(db, criteria_id).await?,
        None => find_active(db, promotion).await?,
    };
    let Some(target) = target else {
        return Ok(None);
    };
    let mut levels = intermediate(db, promotion).await?;
    levels.push(target.to_dto());
    Ok(rules::merge_criteria(levels))
}

// Levels strictly between FromRole and ToRole, lowest first: a promotion that skips them still owes their criteria.
async fn intermediate(db: &mut PgConnection, promotion: &PromotionEntity) -> AppResult<Vec<PromotionCriteriaDto>> {
    let from_rank = ladder::rank(Some(&promotion.from_role));
    let to_rank = ladder::rank(Some(&promotion.to_role));
    if from_rank < 0 {
        return Ok(Vec::new());
    }
    let active = criteria_rows::list(db, Some(promotion.technology), false).await?;
    let mut ranked: Vec<(i32, CriteriaRow)> = active
        .into_iter()
        .map(|c| (ladder::rank_of(c.entity.seniority, c.entity.sub_level), c))
        .filter(|(rank, _)| *rank > from_rank && *rank < to_rank)
        .collect();
    ranked.sort_by_key(|(rank, c)| (*rank, c.entity.id));
    Ok(ranked.iter().map(|(_, c)| c.to_dto()).collect())
}

async fn find_active(db: &mut PgConnection, promotion: &PromotionEntity) -> AppResult<Option<CriteriaRow>> {
    let (Some(seniority), sub_level) = ladder::parse_role(&promotion.to_role) else {
        return Ok(None);
    };
    criteria_rows::active_for_level(db, promotion.technology, seniority, sub_level).await
}
