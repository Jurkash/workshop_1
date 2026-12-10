//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//!
//! **Not ported yet:** every method answers 500 until its slice is ported. Keep each implementation in its
//! owning slice (`<slice>/ports.rs` or similar) and re-export it here.

use async_trait::async_trait;
use leohr_core::employees::EmployeeLookup;
use leohr_core::onboarding::AffectedTypeDto;
use leohr_core::onboarding::{EmployeeCandidateDto, ResponsibleCandidateDto};
use leohr_core::ports::{OnboardingCandidates, OnboardingTypeArchive};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

fn not_ported<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not ported yet")))
}

/// C# `OnboardingCandidatesService` (`Features/OnboardingSettings/OnboardingCandidatesService.cs`) — implements [`OnboardingCandidates`] for the `onboarding_settings` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingCandidatesService;

#[async_trait]
impl OnboardingCandidates for OnboardingCandidatesService {
    async fn responsible_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
    ) -> AppResult<Vec<ResponsibleCandidateDto>> {
        not_ported("OnboardingCandidates")
    }
    async fn assignee_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        not_ported("OnboardingCandidates")
    }
    async fn person_field_candidates(
        &self,
        _: &mut PgConnection,
        _: &EmployeeLookup,
        _: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        not_ported("OnboardingCandidates")
    }
}

/// C# `OnboardingTypeArchiveService` (`Features/OnboardingTypes/OnboardingTypeArchiveService.cs`) — implements [`OnboardingTypeArchive`] for the `onboarding_types` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingTypeArchiveService;

#[async_trait]
impl OnboardingTypeArchive for OnboardingTypeArchiveService {
    async fn types_left_empty_by(&self, _: &mut PgConnection, _: i32) -> AppResult<Vec<AffectedTypeDto>> {
        not_ported("OnboardingTypeArchive")
    }
    async fn archive_types_left_empty_by(&self, _: &mut PgConnection, _: i32) -> AppResult<()> {
        not_ported("OnboardingTypeArchive")
    }
}
