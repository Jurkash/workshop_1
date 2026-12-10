//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//!
//! **Not ported yet:** every method answers 500 until its slice is ported. Keep each implementation in its
//! owning slice (`<slice>/ports.rs` or similar) and re-export it here.

use async_trait::async_trait;
use leohr_core::audit::AuditStamp;
use leohr_core::entities::PromotionCriteriaEntity;
use leohr_core::ports::{PromotionCriteriaHistory, PromotionCriteriaTicks, PromotionKnowledgeEvaluation};
use leohr_core::promotions::PromotionKeInfo;
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

fn not_ported<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not ported yet")))
}

/// C# `PromotionCriteriaHistoryService` (`Features/Promotions/PromotionCriteriaHistoryService.cs`) — implements [`PromotionCriteriaHistory`] for the `promotions` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionCriteriaHistoryService;

#[async_trait]
impl PromotionCriteriaHistory for PromotionCriteriaHistoryService {
    async fn preserve(&self, _: &mut PgConnection, _: &AuditStamp, _: &PromotionCriteriaEntity) -> AppResult<()> {
        not_ported("PromotionCriteriaHistory")
    }
    async fn preserve_sent(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionCriteriaEntity,
    ) -> AppResult<bool> {
        not_ported("PromotionCriteriaHistory")
    }
}

/// C# `PromotionCriteriaTicksService` (`Features/Promotions/PromotionCriteriaTicksService.cs`) — implements [`PromotionCriteriaTicks`] for the `promotions` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionCriteriaTicksService;

#[async_trait]
impl PromotionCriteriaTicks for PromotionCriteriaTicksService {
    async fn sync_score(&self, _: &mut PgConnection, _: &AuditStamp, _: i32) -> AppResult<()> {
        not_ported("PromotionCriteriaTicks")
    }
}

/// C# `PromotionKnowledgeEvaluationService` (`Features/Promotions/PromotionKnowledgeEvaluationService.cs`) — implements [`PromotionKnowledgeEvaluation`] for the `promotions` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionKnowledgeEvaluationService;

#[async_trait]
impl PromotionKnowledgeEvaluation for PromotionKnowledgeEvaluationService {
    async fn get_info(&self, _: &mut PgConnection, _: i32) -> AppResult<Option<PromotionKeInfo>> {
        not_ported("PromotionKnowledgeEvaluation")
    }
    async fn tick_knowledge_evaluation(&self, _: &mut PgConnection, _: &AuditStamp, _: i32) -> AppResult<()> {
        not_ported("PromotionKnowledgeEvaluation")
    }
}
