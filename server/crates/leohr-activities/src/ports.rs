//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//!
//! **Not ported yet:** every method answers 500 until its slice is ported. Keep each implementation in its
//! owning slice (`<slice>/ports.rs` or similar) and re-export it here.

use async_trait::async_trait;
use chrono::NaiveDate;
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{ActivityEntity, EmployeeActivityEntity, PromotionEntity};
use leohr_core::ports::{ActivityVersions, PromotionActivities};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

fn not_ported<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not ported yet")))
}

/// C# `PromotionActivitiesService` (`Features/EmployeeActivities/PromotionActivitiesService.cs`) — implements [`PromotionActivities`] for the `employee_activities` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionActivitiesService;

#[async_trait]
impl PromotionActivities for PromotionActivitiesService {
    async fn add_planned(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionEntity,
        _: &[ActivityEntity],
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeActivityEntity>> {
        not_ported("PromotionActivities")
    }
    async fn remove_planned(&self, _: &mut PgConnection, _: i32, _: i32, _: &CurrentUser) -> AppResult<()> {
        not_ported("PromotionActivities")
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
        not_ported("PromotionActivities")
    }
    async fn revert_approval(&self, _: &mut PgConnection, _: &AuditStamp, _: i32, _: i32) -> AppResult<()> {
        not_ported("PromotionActivities")
    }
    async fn add_carry_over(
        &self,
        _: &mut PgConnection,
        _: &AuditStamp,
        _: &PromotionEntity,
        _: i32,
        _: &[(EmployeeActivityEntity, i32)],
    ) -> AppResult<()> {
        not_ported("PromotionActivities")
    }
    async fn adopt_orphaned(&self, _: &mut PgConnection, _: &AuditStamp, _: &PromotionEntity) -> AppResult<()> {
        not_ported("PromotionActivities")
    }
    async fn delete_all_for_promotions(&self, _: &mut PgConnection, _: &[i32]) -> AppResult<()> {
        not_ported("PromotionActivities")
    }
}

/// C# `ActivityVersionsService` (`Features/EmployeeActivities/ActivityVersionsService.cs`) — implements [`ActivityVersions`] for the `employee_activities` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct ActivityVersionsService;

#[async_trait]
impl ActivityVersions for ActivityVersionsService {
    async fn move_open_records(&self, _: &mut PgConnection, _: &AuditStamp, _: i32, _: i32) -> AppResult<()> {
        not_ported("ActivityVersions")
    }
}
