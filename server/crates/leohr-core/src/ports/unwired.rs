//! [`Unwired`] — a port implementation that fails every call, for tests that don't exercise a port.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgConnection;

use super::*;
use crate::error::AppError;

/// Implements every port with `AppError::Internal("<port> is not wired")`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unwired;

fn unwired<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not wired")))
}

#[async_trait]
impl PromotionActivities for Unwired {
    async fn add_planned(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionEntity,
        _: &[ActivityEntity],
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeActivityEntity>> {
        unwired("PromotionActivities")
    }
    async fn remove_planned(&self, _: &mut PgConnection, _: i32, _: i32, _: &CurrentUser) -> AppResult<()> {
        unwired("PromotionActivities")
    }
    async fn approve(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &str,
        _: i32,
        _: NaiveDate,
        _: Option<&str>,
        _: Option<&str>,
    ) -> AppResult<()> {
        unwired("PromotionActivities")
    }
    async fn revert_approval(&self, _: &mut PgConnection, _: &AuditStamp, _: i32, _: i32) -> AppResult<()> {
        unwired("PromotionActivities")
    }
    async fn add_carry_over(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionEntity,
        _: i32,
        _: &[(EmployeeActivityEntity, i32)],
    ) -> AppResult<()> {
        unwired("PromotionActivities")
    }
    async fn adopt_orphaned(&self, _: &mut PgConnection, _: &AuditStamp, _: &PromotionEntity) -> AppResult<()> {
        unwired("PromotionActivities")
    }
    async fn delete_all_for_promotions(&self, _: &mut PgConnection, _: &[i32]) -> AppResult<()> {
        unwired("PromotionActivities")
    }
}

#[async_trait]
impl ActivityVersions for Unwired {
    async fn move_open_records(&self, _: &mut PgConnection, _: &AuditStamp, _: i32, _: i32) -> AppResult<()> {
        unwired("ActivityVersions")
    }
}

#[async_trait]
impl PromotionCriteriaHistory for Unwired {
    async fn preserve(&self, _: &mut PgConnection, _: &AuditStamp, _: &PromotionCriteriaEntity) -> AppResult<()> {
        unwired("PromotionCriteriaHistory")
    }
    async fn preserve_sent(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionCriteriaEntity,
    ) -> AppResult<bool> {
        unwired("PromotionCriteriaHistory")
    }
}

#[async_trait]
impl PromotionCriteriaTicks for Unwired {
    async fn sync_score(&self, _: &mut PgConnection, _: &AuditStamp, _: i32) -> AppResult<()> {
        unwired("PromotionCriteriaTicks")
    }
}

#[async_trait]
impl PromotionKnowledgeEvaluation for Unwired {
    async fn get_info(&self, _: &mut PgConnection, _: i32) -> AppResult<Option<PromotionKeInfo>> {
        unwired("PromotionKnowledgeEvaluation")
    }
    async fn tick_knowledge_evaluation(&self, _: &mut PgConnection, _: &AuditStamp, _: i32) -> AppResult<()> {
        unwired("PromotionKnowledgeEvaluation")
    }
}

#[async_trait]
impl EmployeeLevelStart for Unwired {
    async fn set_level_start_date(&self, _: &mut PgConnection, _: &str, _: DateTime<Utc>) -> AppResult<()> {
        unwired("EmployeeLevelStart")
    }
}

#[async_trait]
impl OnboardingCandidates for Unwired {
    async fn responsible_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
    ) -> AppResult<Vec<ResponsibleCandidateDto>> {
        unwired("OnboardingCandidates")
    }
    async fn assignee_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        unwired("OnboardingCandidates")
    }
    async fn person_field_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        unwired("OnboardingCandidates")
    }
}

#[async_trait]
impl OnboardingTypeArchive for Unwired {
    async fn types_left_empty_by(&self, _: &mut PgConnection, _: i32) -> AppResult<Vec<AffectedTypeDto>> {
        unwired("OnboardingTypeArchive")
    }
    async fn archive_types_left_empty_by(&self, _: &mut PgConnection, _: i32) -> AppResult<()> {
        unwired("OnboardingTypeArchive")
    }
}

#[async_trait]
impl OnboardingFlowWarnings for Unwired {
    async fn count_flows_with_warnings(&self, _: &mut PgConnection, _: &EmployeeLookup) -> AppResult<i32> {
        unwired("OnboardingFlowWarnings")
    }
}
