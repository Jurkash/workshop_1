//! The `OnboardingTemplates` slice — port of C# `LeoHR.Server/Features/OnboardingTemplates/` (`OnboardingTemplatesController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::{get, put};
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route(
            "/api/onboarding/templates",
            get(not_ported::<policy::OnboardingAdmin>).post(not_ported::<policy::OnboardingAdmin>),
        )
        // GET GetById {id:int}; PUT Update {id:int}; DELETE Delete {id:int}
        .route(
            "/api/onboarding/templates/{id}",
            get(not_ported::<policy::OnboardingAdmin>)
                .put(not_ported::<policy::OnboardingAdmin>)
                .delete(not_ported::<policy::OnboardingAdmin>),
        )
        // PUT SetStatus {id:int}
        .route(
            "/api/onboarding/templates/{id}/status",
            put(not_ported::<policy::OnboardingAdmin>),
        )
        // GET GetArchiveImpact {id:int}
        .route(
            "/api/onboarding/templates/{id}/archive-impact",
            get(not_ported::<policy::OnboardingAdmin>),
        )
        // GET GetMilestones
        .route(
            "/api/onboarding/templates/milestones",
            get(not_ported::<policy::OnboardingAdmin>),
        )
        // GET GetPersonRestrictionOptions
        .route(
            "/api/onboarding/templates/person-restrictions",
            get(not_ported::<policy::OnboardingAdmin>),
        )
}
