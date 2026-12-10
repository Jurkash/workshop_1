//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//!
//! **Not ported yet:** every method answers 500 until its slice is ported. Keep each implementation in its
//! owning slice (`<slice>/ports.rs` or similar) and re-export it here.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use leohr_core::ports::EmployeeLevelStart;
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

fn not_ported<T>(port: &str) -> AppResult<T> {
    Err(AppError::internal(format!("{port} is not ported yet")))
}

/// C# `EmployeeLevelStartService` (`Features/Employees/EmployeeLevelStartService.cs`) — implements [`EmployeeLevelStart`] for the `employees` slice.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmployeeLevelStartService;

#[async_trait]
impl EmployeeLevelStart for EmployeeLevelStartService {
    async fn set_level_start_date(&self, _: &mut PgConnection, _: &str, _: DateTime<Utc>) -> AppResult<()> {
        not_ported("EmployeeLevelStart")
    }
}
