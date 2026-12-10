//! The promotion background jobs (C# `MissingPromotionsJob`, `PromotionReadyEmailJob`): run at startup, then daily.
//!
//! **Not ported yet:** each run only logs. Port `run_once` from the C# job; the runner
//! (`leohr_core::jobs::spawn`) already gives the startup + daily schedule and the catch-and-log behaviour.

use async_trait::async_trait;
use leohr_core::jobs::BackgroundJob;
use leohr_core::{AppResult, AppState};

/// C# `Features/Promotions/MissingPromotionsJob.cs`: soft-deletes leavers' open promotions, then creates the
/// missing open promotion of every active employee.
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingPromotionsJob;

#[async_trait]
impl BackgroundJob for MissingPromotionsJob {
    fn name(&self) -> &'static str {
        "MissingPromotionsJob"
    }

    async fn run_once(&self, _state: &AppState) -> AppResult<()> {
        tracing::debug!("MissingPromotionsJob is not ported yet");
        Ok(())
    }
}

/// C# `Features/Promotions/PromotionReadyEmailJob.cs`: emails HR once about every promotion that became ready.
#[derive(Debug, Clone, Copy, Default)]
pub struct PromotionReadyEmailJob;

#[async_trait]
impl BackgroundJob for PromotionReadyEmailJob {
    fn name(&self) -> &'static str {
        "PromotionReadyEmailJob"
    }

    async fn run_once(&self, _state: &AppState) -> AppResult<()> {
        tracing::debug!("PromotionReadyEmailJob is not ported yet");
        Ok(())
    }
}
