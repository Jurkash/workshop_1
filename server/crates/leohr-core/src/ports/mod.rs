//! Cross-slice traits ("ports") — the C# `Shared/<Concern>/I<Name>` interfaces through which one slice reads or
//! writes another slice's data (CLAUDE.md rule 3). Each is implemented by a dedicated `<Purpose>Service` in the
//! owning slice crate and reached through [`crate::AppState::ports`]; slices never call each other directly.
//!
//! Conventions shared by every port:
//!
//! * The first argument is `db: &mut PgConnection` — the caller's connection or open transaction
//!   (`&mut *tx`). C# shared one `DbContext` per request, so a port write landed in the caller's transaction;
//!   passing the connection keeps that. A port never commits or begins its own transaction.
//! * Writes to audited tables take the caller's [`AuditStamp`]; ports that need employee data take the caller's
//!   [`EmployeeLookup`] (one Employee API fetch per request).
//! * Errors are [`AppError`](crate::AppError)s: C# `Result` failures keep their kind; what C# let throw becomes
//!   `AppError::Internal`.
//!
//! | C# interface | Rust trait | Owning slice → crate | Used by |
//! |---|---|---|---|
//! | `IPromotionActivities` | [`PromotionActivities`] | EmployeeActivities → `leohr-activities` | Promotions |
//! | `IActivityVersions` | [`ActivityVersions`] | EmployeeActivities → `leohr-activities` | Activities |
//! | `IPromotionCriteriaHistory` | [`PromotionCriteriaHistory`] | Promotions → `leohr-promotions` | PromotionCriteria |
//! | `IPromotionCriteriaTicks` | [`PromotionCriteriaTicks`] | Promotions → `leohr-promotions` | EmployeeActivities |
//! | `IPromotionKnowledgeEvaluation` | [`PromotionKnowledgeEvaluation`] | Promotions → `leohr-promotions` | KnowledgeEvaluations |
//! | `IEmployeeLevelStart` | [`EmployeeLevelStart`] | Employees → `leohr-people` | Promotions |
//! | `IOnboardingCandidates` | [`OnboardingCandidates`] | OnboardingSettings → `leohr-onboarding-setup` | OnboardingFlows |
//! | `IOnboardingTypeArchive` | [`OnboardingTypeArchive`] | OnboardingTypes → `leohr-onboarding-setup` | OnboardingTemplates |
//! | `IOnboardingFlowWarnings` | [`OnboardingFlowWarnings`] | OnboardingFlows → `leohr-onboarding-flows` | OnboardingSettings |

mod unwired;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgConnection;

use crate::audit::AuditStamp;
use crate::auth::CurrentUser;
use crate::employees::EmployeeLookup;
use crate::entities::{ActivityEntity, EmployeeActivityEntity, PromotionCriteriaEntity, PromotionEntity};
use crate::error::AppResult;
use crate::onboarding::{AffectedTypeDto, EmployeeCandidateDto, ResponsibleCandidateDto};
use crate::promotions::PromotionKeInfo;

pub use unwired::Unwired;

/// C# `IPromotionActivities` — employee-activity rows attached to promotions. Each method writes its change.
#[async_trait]
pub trait PromotionActivities: Send + Sync + 'static {
    /// Adds `Planned` records of `activities` to the promotion; returns the inserted rows.
    async fn add_planned(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion: &PromotionEntity,
        activities: &[ActivityEntity],
        note: Option<&str>,
    ) -> AppResult<Vec<EmployeeActivityEntity>>;

    /// Removes a planned record the user created (fails for others' or non-planned records).
    async fn remove_planned(
        &self,
        db: &mut PgConnection,
        promotion_id: i32,
        employee_activity_id: i32,
        user: &CurrentUser,
    ) -> AppResult<()>;

    /// Approves an employee's record, freezing its points.
    #[allow(clippy::too_many_arguments)]
    async fn approve(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        employee_id: &str,
        employee_activity_id: i32,
        accomplished_on: NaiveDate,
        approved_by_id: Option<&str>,
        approved_by_name: Option<&str>,
    ) -> AppResult<()>;

    /// Reverts an approval on a promotion.
    async fn revert_approval(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion_id: i32,
        employee_activity_id: i32,
    ) -> AppResult<()>;

    /// Clones surplus points onto the next promotion (`carried_from_promotion_id`); `carried` is (source, points).
    async fn add_carry_over(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        to_promotion: &PromotionEntity,
        from_promotion_id: i32,
        carried: &[(EmployeeActivityEntity, i32)],
    ) -> AppResult<()>;

    /// Attaches the employee's records without a promotion to this one.
    async fn adopt_orphaned(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion: &PromotionEntity,
    ) -> AppResult<()>;

    /// Deletes every record of these promotions.
    async fn delete_all_for_promotions(&self, db: &mut PgConnection, promotion_ids: &[i32]) -> AppResult<()>;
}

/// C# `IActivityVersions`.
#[async_trait]
pub trait ActivityVersions: Send + Sync + 'static {
    /// Moves `Planned`/`SelfReported` records outside sent promotions to the activity's new version.
    async fn move_open_records(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        from_activity_id: i32,
        to_activity_id: i32,
    ) -> AppResult<()>;
}

/// C# `IPromotionCriteriaHistory`.
#[async_trait]
pub trait PromotionCriteriaHistory: Send + Sync + 'static {
    /// Links the promotions that read this criteria through its level to it, so a new version leaves them unchanged.
    async fn preserve(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        criteria: &PromotionCriteriaEntity,
    ) -> AppResult<()>;

    /// Same for sent promotions only; returns whether any was linked.
    async fn preserve_sent(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        criteria: &PromotionCriteriaEntity,
    ) -> AppResult<bool>;
}

/// C# `IPromotionCriteriaTicks`.
#[async_trait]
pub trait PromotionCriteriaTicks: Send + Sync + 'static {
    /// Ticks or unticks the activity score of an open promotion from its approved points.
    async fn sync_score(&self, db: &mut PgConnection, stamp: &AuditStamp, promotion_id: i32) -> AppResult<()>;
}

/// C# `IPromotionKnowledgeEvaluation`.
#[async_trait]
pub trait PromotionKnowledgeEvaluation: Send + Sync + 'static {
    /// `None` when the promotion doesn't exist (or is soft-deleted).
    async fn get_info(&self, db: &mut PgConnection, promotion_id: i32) -> AppResult<Option<PromotionKeInfo>>;

    /// Ticks "KE required" on an open promotion and moves it to `Ready` when that closes its criteria.
    async fn tick_knowledge_evaluation(
        &self,
        db: &mut PgConnection,
        stamp: &AuditStamp,
        promotion_id: i32,
    ) -> AppResult<()>;
}

/// C# `IEmployeeLevelStart`.
#[async_trait]
pub trait EmployeeLevelStart: Send + Sync + 'static {
    /// Sets the employee's level start (`employee_extensions`, created when missing).
    async fn set_level_start_date(
        &self,
        db: &mut PgConnection,
        employee_id: &str,
        date: DateTime<Utc>,
    ) -> AppResult<()>;
}

/// C# `IOnboardingCandidates`.
#[async_trait]
pub trait OnboardingCandidates: Send + Sync + 'static {
    /// Active employees in an allowed responsible position.
    async fn responsible_candidates(
        &self,
        db: &mut PgConnection,
        lookup: &EmployeeLookup,
    ) -> AppResult<Vec<ResponsibleCandidateDto>>;

    /// People who can be assigned a task of this role (all active employees without a role).
    async fn assignee_candidates(
        &self,
        db: &mut PgConnection,
        lookup: &EmployeeLookup,
        role_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>>;

    /// People a person field restricted to `restriction_key` (a position title) may hold.
    async fn person_field_candidates(
        &self,
        db: &mut PgConnection,
        lookup: &EmployeeLookup,
        restriction_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>>;
}

/// C# `IOnboardingTypeArchive`.
#[async_trait]
pub trait OnboardingTypeArchive: Send + Sync + 'static {
    /// Active types that would have no enabled active template without this one.
    async fn types_left_empty_by(&self, db: &mut PgConnection, template_id: i32) -> AppResult<Vec<AffectedTypeDto>>;

    /// Archives those types (no audit stamp, like the C# `ExecuteUpdateAsync`).
    async fn archive_types_left_empty_by(&self, db: &mut PgConnection, template_id: i32) -> AppResult<()>;
}

/// C# `IOnboardingFlowWarnings`.
#[async_trait]
pub trait OnboardingFlowWarnings: Send + Sync + 'static {
    /// Running flows with at least one warning (the flows the Flows page and the flow banner flag).
    async fn count_flows_with_warnings(&self, db: &mut PgConnection, lookup: &EmployeeLookup) -> AppResult<i32>;
}

/// Every port, as wired by the app (`leohr-app`) or a test.
#[derive(Clone)]
#[allow(missing_docs)]
pub struct Ports {
    pub promotion_activities: Arc<dyn PromotionActivities>,
    pub activity_versions: Arc<dyn ActivityVersions>,
    pub promotion_criteria_history: Arc<dyn PromotionCriteriaHistory>,
    pub promotion_criteria_ticks: Arc<dyn PromotionCriteriaTicks>,
    pub promotion_knowledge_evaluation: Arc<dyn PromotionKnowledgeEvaluation>,
    pub employee_level_start: Arc<dyn EmployeeLevelStart>,
    pub onboarding_candidates: Arc<dyn OnboardingCandidates>,
    pub onboarding_type_archive: Arc<dyn OnboardingTypeArchive>,
    pub onboarding_flow_warnings: Arc<dyn OnboardingFlowWarnings>,
}

impl Ports {
    /// Every port answers `AppError::Internal("… is not wired")` — for tests of a single slice; replace the
    /// ports the test needs.
    pub fn unwired() -> Self {
        let u = Arc::new(Unwired);
        Self {
            promotion_activities: u.clone(),
            activity_versions: u.clone(),
            promotion_criteria_history: u.clone(),
            promotion_criteria_ticks: u.clone(),
            promotion_knowledge_evaluation: u.clone(),
            employee_level_start: u.clone(),
            onboarding_candidates: u.clone(),
            onboarding_type_archive: u.clone(),
            onboarding_flow_warnings: u,
        }
    }
}
