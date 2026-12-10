//! The `Promotions` slice — port of C# `LeoHR.Server/Features/Promotions/` (`PromotionsController`).
//!
//! **Not ported yet.** The router below is the complete C# route table with each action's policies, answered by
//! a placeholder (`not_ported`: 401/403 like the real endpoint, then 500). Port action by action, replacing the
//! placeholder with the real handler. Notes per route: `{x:int}` = route constraint (use
//! `leohr_core::extract::IntRoute` / `int_constraint`), `[OwnerOrManager]` = also call
//! `CurrentUser::owner_or_manager`. Layout: `server/ARCHITECTURE.md` (`handlers.rs`, `service.rs`, `dto.rs`,
//! `internal/`).

use axum::Router;
use axum::routing::{delete, get, patch, post, put};
use leohr_core::AppState;
use leohr_core::auth::policy;
use leohr_core::http::not_ported;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        // GET GetAll; POST Create
        .route(
            "/api/promotions",
            get(not_ported::<policy::Default>).post(not_ported::<(policy::Default, policy::Manage)>),
        )
        // GET GetDetail {id:int}; PATCH Update {id:int}
        .route(
            "/api/promotions/{id}",
            get(not_ported::<policy::Default>).patch(not_ported::<(policy::Default, policy::Manage)>),
        )
        // GET GetPromotionByUserId
        .route("/api/promotions/active", get(not_ported::<policy::Default>))
        // GET GetMyLevel
        .route("/api/promotions/my-level", get(not_ported::<policy::Default>))
        // GET GetActivePromotionForEmployee
        .route(
            "/api/promotions/active/{employeeId}",
            get(not_ported::<policy::Default>),
        )
        // GET GetByCompanyId
        .route(
            "/api/promotions/by-company-id/{companyId}",
            get(not_ported::<policy::Default>),
        )
        // GET GetTargetLevels
        .route(
            "/api/promotions/target-levels",
            get(not_ported::<(policy::Default, policy::Manage)>),
        )
        // GET GetPendingApprovals
        .route(
            "/api/promotions/pending-approvals",
            get(not_ported::<(policy::Default, policy::ManageRead)>),
        )
        // GET GetEmailRecipients {id:int}
        .route(
            "/api/promotions/{id}/email-recipients",
            get(not_ported::<(policy::Default, policy::Manage)>),
        )
        // POST SendPromotionEmail {id:int}
        .route(
            "/api/promotions/{id}/send",
            post(not_ported::<(policy::Default, policy::Manage)>),
        )
        // PUT SetCriterion {id:int}
        .route(
            "/api/promotions/{id}/criteria",
            put(not_ported::<(policy::Default, policy::Manage)>),
        )
        // PUT VerifyCriteria {id:int}
        .route(
            "/api/promotions/{id}/criteria-verification",
            put(not_ported::<policy::Default>),
        )
        // POST AddActivity {id:int}
        .route("/api/promotions/{id}/activities", post(not_ported::<policy::Default>))
        // POST AddActivities {id:int}
        .route(
            "/api/promotions/{id}/activities/batch",
            post(not_ported::<policy::Default>),
        )
        // DELETE RemoveActivity {id,employeeActivityId:int}
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}",
            delete(not_ported::<policy::Default>),
        )
        // PATCH ApproveActivity {id,employeeActivityId:int}
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}/approve",
            patch(not_ported::<(policy::Default, policy::Manage)>),
        )
        // PATCH RevertActivityApproval {id,employeeActivityId:int}
        .route(
            "/api/promotions/{id}/activities/{employeeActivityId}/revert-approval",
            patch(not_ported::<(policy::Default, policy::Manage)>),
        )
}
