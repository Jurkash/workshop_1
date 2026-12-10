//! The `Employees` slice's port implementation (C# `EmployeeLevelStartService`).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use leohr_core::AppResult;
use leohr_core::ports::EmployeeLevelStart;
use sqlx::PgConnection;

use super::internal::extensions;

/// C# `EmployeeLevelStartService` — implements [`EmployeeLevelStart`]: the promotions slice moves an employee's
/// level start when it sends a promotion, inside its own transaction.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmployeeLevelStartService;

#[async_trait]
impl EmployeeLevelStart for EmployeeLevelStartService {
    async fn set_level_start_date(
        &self,
        db: &mut PgConnection,
        employee_id: &str,
        date: DateTime<Utc>,
    ) -> AppResult<()> {
        extensions::set_level_start_date(db, employee_id, date).await
    }
}
