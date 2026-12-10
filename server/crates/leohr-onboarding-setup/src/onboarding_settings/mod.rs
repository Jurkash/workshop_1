//! The `OnboardingSettings` slice — port of C# `LeoHR.Server/Features/OnboardingSettings/` (`OnboardingSettingsController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::get;
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetResponsibleRoles; PUT SaveResponsibleRoles
        .route(
            "/api/onboarding/settings/responsible-roles",
            get(not_ported::<policy::OnboardingWrite>).put(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetTemplateRoleOptions
        .route(
            "/api/onboarding/settings/responsible-roles/options",
            get(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetResponsiblePositions; PUT SaveResponsiblePositions
        .route(
            "/api/onboarding/settings/responsible-positions",
            get(not_ported::<(policy::OnboardingWrite, policy::OnboardingAdmin)>)
                .put(not_ported::<(policy::OnboardingWrite, policy::OnboardingAdmin)>),
        )
        // GET GetReminders; PUT SaveReminders
        .route(
            "/api/onboarding/settings/reminders",
            get(not_ported::<policy::OnboardingWrite>).put(not_ported::<policy::OnboardingWrite>),
        )
        // GET GetPhases; PUT SavePhases
        .route(
            "/api/onboarding/settings/phases",
            get(not_ported::<policy::OnboardingWrite>).put(not_ported::<policy::OnboardingWrite>),
        )
}
