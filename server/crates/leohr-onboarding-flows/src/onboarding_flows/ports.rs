//! This slice's cross-slice port: C# `OnboardingFlowWarningsService` (`IOnboardingFlowWarnings`), used by the
//! settings page of the setup slice.

use async_trait::async_trait;
use leohr_core::AppResult;
use leohr_core::employees::EmployeeLookup;
use leohr_core::ports::OnboardingFlowWarnings;
use sqlx::PgConnection;

use super::internal::{flow_data, mapper, warnings};

/// C# `OnboardingFlowWarningsService` — implements [`OnboardingFlowWarnings`].
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingFlowWarningsService;

#[async_trait]
impl OnboardingFlowWarnings for OnboardingFlowWarningsService {
    async fn count_flows_with_warnings(&self, db: &mut PgConnection, lookup: &EmployeeLookup) -> AppResult<i32> {
        let flows = flow_data::load_flows(db, None).await?;
        let context = flow_data::load_warning_context(db, lookup).await;
        let count = flows
            .iter()
            .filter(|f| !warnings::build(&f.flow, mapper::is_completed(&f.tasks), &context).is_empty())
            .count();
        Ok(i32::try_from(count).unwrap_or(i32::MAX))
    }
}
