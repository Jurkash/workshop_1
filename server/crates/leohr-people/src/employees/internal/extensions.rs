//! `employee_extensions` — what LeoHR stores per employee on top of the Employee API (C# `EmployeeExtensionQueries`).
//!
//! C# loaded the row or added a new one (`GetOrAddAsync`) and saved; an upsert has the same outcome without the
//! race of two first writes.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use leohr_core::AppResult;
use sqlx::{PgConnection, PgPool};

/// One `employee_extensions` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    pub employee_id: String,
    pub level_start_date: Option<DateTime<Utc>>,
    pub pdp_url: Option<String>,
}

/// The rows of these employees, by id.
pub async fn by_ids(db: &PgPool, ids: &[String]) -> AppResult<HashMap<String, Extension>> {
    let rows = sqlx::query_as!(
        Extension,
        "SELECT employee_id, level_start_date, pdp_url FROM employee_extensions WHERE employee_id = ANY($1)",
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.employee_id.clone(), r)).collect())
}

/// The row of one employee.
pub async fn by_id(db: &PgPool, id: &str) -> AppResult<Option<Extension>> {
    Ok(sqlx::query_as!(
        Extension,
        "SELECT employee_id, level_start_date, pdp_url FROM employee_extensions WHERE employee_id = $1",
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Sets the PDP link, creating the row when missing.
pub async fn set_pdp_url(db: &PgPool, employee_id: &str, pdp_url: Option<&str>) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO employee_extensions (employee_id, pdp_url) VALUES ($1, $2)
         ON CONFLICT (employee_id) DO UPDATE SET pdp_url = EXCLUDED.pdp_url",
        employee_id,
        pdp_url
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Sets the level start, creating the row when missing (C# `EmployeeLevelStartService`).
pub async fn set_level_start_date(db: &mut PgConnection, employee_id: &str, date: DateTime<Utc>) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO employee_extensions (employee_id, level_start_date) VALUES ($1, $2)
         ON CONFLICT (employee_id) DO UPDATE SET level_start_date = EXCLUDED.level_start_date",
        employee_id,
        date
    )
    .execute(db)
    .await?;
    Ok(())
}
