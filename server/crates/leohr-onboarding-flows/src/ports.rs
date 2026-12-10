//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//!
//! **Not ported yet:** every method answers 500 until its slice is ported. Keep each implementation in its
//! owning slice (`<slice>/ports.rs` or similar) and re-export it here.

use async_trait::async_trait;
use leohr_core::employees::EmployeeLookup;
use leohr_core::ports::OnboardingFlowWarnings;
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

fn not_ported<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not ported yet")))
}

/// C# `OnboardingFlowWarningsService` (`Features/OnboardingFlows/OnboardingFlowWarningsService.cs`) — implements [`OnboardingFlowWarnings`] for the `onboarding_flows` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingFlowWarningsService;

#[async_trait]
impl OnboardingFlowWarnings for OnboardingFlowWarningsService {
    async fn count_flows_with_warnings(&self, _: &mut PgConnection, _: &EmployeeLookup) -> AppResult<i32> {
        not_ported("OnboardingFlowWarnings")
    }
}
