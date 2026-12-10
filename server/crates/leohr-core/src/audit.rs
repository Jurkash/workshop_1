//! Audit stamping — the explicit replacement for the C# `LeoHrDbContext.SaveChangesAsync` override.
//!
//! Tables of entities that inherit `BaseAuditableEntity` (`promotions`, `employee_activities`,
//! `knowledge_evaluations`, `onboarding_flows`, `onboarding_flow_task_activities`, `onboarding_settings`,
//! `onboarding_task_templates`, `onboarding_types`) have `created_at`, `created_by_id`, `updated_at`,
//! `updated_by`. C# filled them on every save; in Rust every `INSERT`/`UPDATE` of those tables sets them from an
//! [`AuditStamp`]:
//!
//! * insert: `created_at = updated_at = stamp.at`, `created_by_id = updated_by = stamp.user_id`;
//! * update: `updated_at = stamp.at`, `updated_by = stamp.user_id` — **only when a column really changes**
//!   (EF marked an entity `Modified` only then, and a change to child rows alone never touched the parent);
//! * deliberate exception: where C# used `ExecuteUpdateAsync` (archive/restore, `IOnboardingTypeArchive`), the
//!   stamp is skipped on purpose — keep that and its one-line *why* comment.
//!
//! ```ignore
//! let stamp = AuditStamp::for_user(&user);
//! sqlx::query!(
//!     "INSERT INTO onboarding_types (name, description, is_archived, created_at, created_by_id, updated_at, updated_by)
//!      VALUES ($1, $2, $3, $4, $5, $4, $5) RETURNING id",
//!     name, description, false, stamp.at, stamp.user_id.as_deref(),
//! ).fetch_one(&mut *tx).await?;
//! ```

use chrono::{DateTime, Utc};

use crate::auth::CurrentUser;

/// Who changes a row and when. One stamp per unit of work, like one `SaveChangesAsync` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditStamp {
    /// The signed-in user's id (`sub`), `None` for background jobs (C# had no `HttpContext` there).
    pub user_id: Option<String>,
    /// The moment of the change (UTC, microsecond precision).
    pub at: DateTime<Utc>,
}

impl AuditStamp {
    /// A stamp for the signed-in user, now.
    pub fn for_user(user: &CurrentUser) -> Self {
        Self {
            user_id: user.user_id().map(str::to_owned),
            at: crate::time::utc_now(),
        }
    }

    /// A stamp without a user (background jobs, startup), now.
    pub fn system() -> Self {
        Self {
            user_id: None,
            at: crate::time::utc_now(),
        }
    }
}
