//! PostgreSQL access: pool from the C# connection string, embedded migrations, health check and the
//! unique-violation helper.
//!
//! Conventions every query follows (see `server/ARCHITECTURE.md`): compile-time checked `sqlx::query!` /
//! `query_as!` macros, snake_case columns, enums bound with `.as_str()`, and the global query filters the C#
//! `LeoHrDbContext` applied implicitly — written out in SQL:
//!
//! * `promotions`: `is_deleted = false` everywhere (also when joined, `LEFT JOIN promotions p ON … AND NOT
//!   p.is_deleted`) unless the C# code called `IgnoreQueryFilters()`;
//! * `knowledge_evaluations`: only rows whose promotion is not deleted.

mod connection_string;

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

pub use connection_string::parse_connection_string;

/// Name of the unique index that allows one open promotion per employee (C# `LeoHrDbContext.OpenPromotionIndex`).
pub const OPEN_PROMOTION_INDEX: &str = "ix_promotions_employee_id_open";
/// Unique index on `onboarding_types.name`.
pub const ONBOARDING_TYPE_NAME_INDEX: &str = "ix_onboarding_types_name";
/// Unique index on `onboarding_milestones.name`.
pub const ONBOARDING_MILESTONE_NAME_INDEX: &str = "ix_onboarding_milestones_name";
/// Unique index on active `(phase, title)` of `onboarding_task_templates`.
pub const ONBOARDING_TEMPLATE_TITLE_INDEX: &str = "ix_onboarding_task_templates_phase_title";
/// Unique index on active `(technology, seniority, sub_level)` of `promotion_criteria`.
pub const PROMOTION_CRITERIA_LEVEL_INDEX: &str = "ix_promotion_criteria_technology_seniority_sub_level";
/// Unique index on `email_whitelist.email`.
pub const EMAIL_WHITELIST_EMAIL_INDEX: &str = "ix_email_whitelist_email";

/// The embedded migrations of `server/migrations/` (`0001_ef_baseline.sql` is a no-op on an existing database).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Opens the pool lazily: no connection is made until the first query.
pub fn connect_lazy(options: PgConnectOptions, max_connections: u32) -> PgPool {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(15))
        .connect_lazy_with(options)
}

/// Applies pending migrations (C# `db.Database.MigrateAsync()` at startup).
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

/// `GET /api/health/db`: whether the database answers (C# `CanConnectAsync`).
pub async fn can_connect(pool: &PgPool) -> bool {
    sqlx::query_scalar!(r#"SELECT 1 AS "one!""#)
        .fetch_one(pool)
        .await
        .is_ok()
}

/// C# `DbUpdateException.IsUniqueViolation(index)`: a 23505 error raised by the named unique index.
/// Map it to `AppError::duplicate…` (409) where the C# code caught it.
pub fn is_unique_violation(error: &sqlx::Error, index_name: &str) -> bool {
    match error {
        sqlx::Error::Database(db) => db.is_unique_violation() && db.constraint() == Some(index_name),
        _ => false,
    }
}
