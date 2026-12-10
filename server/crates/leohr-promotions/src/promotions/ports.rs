//! The `promotions` slice's implementations of the cross-slice ports: C# `PromotionCriteriaHistoryService`,
//! `PromotionCriteriaTicksService` and `PromotionKnowledgeEvaluationService`.

use async_trait::async_trait;
use leohr_core::AppResult;
use leohr_core::audit::AuditStamp;
use leohr_core::entities::{PromotionCriteriaEntity, PromotionStatus};
use leohr_core::ports::{PromotionCriteriaHistory, PromotionCriteriaTicks, PromotionKnowledgeEvaluation};
use leohr_core::promotions::PromotionKeInfo;
use sqlx::PgConnection;

use super::internal::messages::labels;
use super::internal::store::{self, Tracked};
use super::internal::{criteria, ladder, rules, ticks};

/// C# `PromotionCriteriaHistoryService` — implements [`PromotionCriteriaHistory`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionCriteriaHistoryService;

#[async_trait]
impl PromotionCriteriaHistory for PromotionCriteriaHistoryService {
    async fn preserve(
        &self,
        db: &mut PgConnection,
        _: &AuditStamp,
        criteria: &PromotionCriteriaEntity,
    ) -> AppResult<()> {
        link(db, criteria, true).await
    }

    async fn preserve_sent(
        &self,
        db: &mut PgConnection,
        _: &AuditStamp,
        criteria: &PromotionCriteriaEntity,
    ) -> AppResult<bool> {
        link(db, criteria, false).await?;
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM promotions
                               WHERE promotion_criteria_id = $1 AND status = 'Sent' AND NOT is_deleted) AS "x!""#,
            criteria.id
        )
        .fetch_one(db)
        .await?)
    }
}

/// Links the promotions that read `criteria` through its level to it, so a new version leaves them unchanged.
async fn link(db: &mut PgConnection, criteria: &PromotionCriteriaEntity, include_unsent: bool) -> AppResult<()> {
    // Promotions read only an active criteria through its level.
    if !criteria.is_active {
        return Ok(());
    }
    let unlinked = sqlx::query!(
        "SELECT id, to_role FROM promotions
          WHERE promotion_criteria_id IS NULL AND technology = $1 AND ($2 OR status = 'Sent') AND NOT is_deleted",
        criteria.technology.as_str(),
        include_unsent
    )
    .fetch_all(&mut *db)
    .await?;
    let ids: Vec<i32> = unlinked
        .into_iter()
        .filter(|p| ladder::parse_role(&p.to_role) == (Some(criteria.seniority), criteria.sub_level))
        .map(|p| p.id)
        .collect();
    // A direct update, like C# ExecuteUpdateAsync: linking to the criteria doesn't move "last edited".
    sqlx::query!(
        "UPDATE promotions SET promotion_criteria_id = $1 WHERE id = ANY($2) AND NOT is_deleted",
        criteria.id,
        &ids[..]
    )
    .execute(db)
    .await?;
    Ok(())
}

/// C# `PromotionCriteriaTicksService` — implements [`PromotionCriteriaTicks`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionCriteriaTicksService;

#[async_trait]
impl PromotionCriteriaTicks for PromotionCriteriaTicksService {
    async fn sync_score(&self, db: &mut PgConnection, stamp: &AuditStamp, promotion_id: i32) -> AppResult<()> {
        let Some(promotion) = store::find(db, promotion_id).await? else {
            return Ok(());
        };
        let mut promotion = Tracked::new(promotion);
        ticks::sync_score(db, &mut promotion).await?;
        promotion.save(db, stamp).await?;
        Ok(())
    }
}

/// C# `PromotionKnowledgeEvaluationService` — implements [`PromotionKnowledgeEvaluation`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionKnowledgeEvaluationService;

#[async_trait]
impl PromotionKnowledgeEvaluation for PromotionKnowledgeEvaluationService {
    async fn get_info(&self, db: &mut PgConnection, promotion_id: i32) -> AppResult<Option<PromotionKeInfo>> {
        let Some(promotion) = store::find(db, promotion_id).await? else {
            return Ok(None);
        };
        let requires_ke = criteria::for_promotion(db, &promotion).await?.is_some_and(|c| {
            rules::required_criteria_labels(&c)
                .iter()
                .any(|l| l == labels::KE_REQUIRED)
        });
        let ke_ticked = promotion
            .approved_criteria_labels
            .0
            .iter()
            .any(|l| l == labels::KE_REQUIRED);
        Ok(Some(PromotionKeInfo {
            is_sent: promotion.status == PromotionStatus::Sent,
            employee_id: promotion.employee_id,
            promotion_holder_id: promotion.promotion_holder_id,
            requires_ke,
            ke_ticked,
        }))
    }

    async fn tick_knowledge_evaluation(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion_id: i32,
    ) -> AppResult<()> {
        let Some(promotion) = store::find(db, promotion_id).await? else {
            return Ok(());
        };
        if promotion.status == PromotionStatus::Sent {
            return Ok(());
        }
        let requires_ke = criteria::for_promotion(db, &promotion).await?.is_some_and(|c| {
            rules::required_criteria_labels(&c)
                .iter()
                .any(|l| l == labels::KE_REQUIRED)
        });
        let mut promotion = Tracked::new(promotion);
        if !requires_ke
            || promotion
                .approved_criteria_labels
                .0
                .iter()
                .any(|l| l == labels::KE_REQUIRED)
        {
            return Ok(());
        }
        promotion
            .approved_criteria_labels
            .0
            .push(labels::KE_REQUIRED.to_owned());
        ticks::sync_score(db, &mut promotion).await?;
        promotion.save(db, stamp).await?;
        Ok(())
    }
}
