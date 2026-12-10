//! The `Activities` slice — port of C# `LeoHR.Server/Features/Activities/` (`ActivitiesController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::{get, patch};
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route(
            "/api/activities",
            get(not_ported::<policy::Default>).post(not_ported::<(policy::Default, policy::ManageAdmin)>),
        )
        // GET GetAllGrouped
        .route("/api/activities/group", get(not_ported::<policy::Default>))
        // GET GetById; PUT Update; DELETE Delete
        .route(
            "/api/activities/{id}",
            get(not_ported::<policy::Default>)
                .put(not_ported::<(policy::Default, policy::ManageAdmin)>)
                .delete(not_ported::<(policy::Default, policy::ManageAdmin)>),
        )
        // PATCH Reactivate
        .route(
            "/api/activities/{id}/reactivate",
            patch(not_ported::<(policy::Default, policy::ManageAdmin)>),
        )
}
