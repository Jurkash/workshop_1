//! The `AppSettings` slice — port of C# `LeoHR.Server/Features/AppSettings/` (`AppSettingsController`,
//! `AppSettingsService`).
//!
//! Per-user settings of HR staff (`app_settings`, keyed by the token's `sub`): which optional changes employee
//! timelines show, and the default holder of new promotions. Every route needs `Manage`.

mod dto;
mod handlers;
mod service;

use axum::Router;
use axum::routing::get;
use leohr_core::AppState;

pub use service::DEFAULT_PROMOTION_HOLDER;

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/settings/employee-history",
            get(handlers::get_employee_history_settings).put(handlers::save_employee_history_settings),
        )
        .route(
            "/api/settings/promotion-default-holder",
            get(handlers::get_promotion_default_holder).put(handlers::save_promotion_default_holder),
        )
}
