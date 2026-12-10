//! The promotion background jobs (C# `MissingPromotionsJob`, `PromotionReadyEmailJob`): run at startup, then daily.
//! The runner (`leohr_core::jobs::spawn`) gives the schedule and the catch-and-log behaviour; a failed run is
//! retried on the next tick.

use async_trait::async_trait;
use leohr_core::jobs::BackgroundJob;
use leohr_core::{AppResult, AppState};

use crate::promotions::service;

/// C# `Features/Promotions/MissingPromotionsJob.cs`: soft-deletes leavers' open promotions, then creates the
/// missing open promotion of every active employee.
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingPromotionsJob;

impl MissingPromotionsJob {
    /// C# `IPromotionsService.DeleteLeaversPromotions`: one cleanup pass; returns how many promotions were removed.
    pub async fn delete_leavers_promotions(state: &AppState) -> AppResult<i32> {
        service::delete_leavers_promotions(state, &state.employee_lookup()).await
    }

    /// C# `IPromotionsService.CreateMissingPromotions`: returns how many promotions were created.
    pub async fn create_missing_promotions(state: &AppState) -> AppResult<i32> {
        service::create_missing_promotions(state, &state.employee_lookup()).await
    }
}

#[async_trait]
impl BackgroundJob for MissingPromotionsJob {
    fn name(&self) -> &'static str {
        "MissingPromotionsJob"
    }

    async fn run_once(&self, state: &AppState) -> AppResult<()> {
        let lookup = state.employee_lookup();
        let deleted = service::delete_leavers_promotions(state, &lookup).await?;
        tracing::info!(count = deleted, "Deleted open promotions of employees who left");
        let created = service::create_missing_promotions(state, &lookup).await?;
        tracing::info!(count = created, "Created missing promotions");
        Ok(())
    }
}

/// C# `Features/Promotions/PromotionReadyEmailJob.cs`: emails HR once about every promotion that became ready.
/// Polled rather than sent where the status changes: Ready is set in many places, several inside transactions.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionReadyEmailJob;

impl PromotionReadyEmailJob {
    /// C# `IPromotionsService.NotifyReadyPromotions`: returns how many emails went out.
    pub async fn notify_ready_promotions(state: &AppState) -> AppResult<i32> {
        service::notify_ready_promotions(state, &state.employee_lookup()).await
    }
}

#[async_trait]
impl BackgroundJob for PromotionReadyEmailJob {
    fn name(&self) -> &'static str {
        "PromotionReadyEmailJob"
    }

    async fn run_once(&self, state: &AppState) -> AppResult<()> {
        let sent = Self::notify_ready_promotions(state).await?;
        if sent > 0 {
            tracing::info!(count = sent, "Emailed HR about promotions ready to send");
        }
        Ok(())
    }
}
