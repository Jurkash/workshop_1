//! The `EmailTemplates` slice — port of C# `LeoHR.Server/Features/EmailTemplates/` (`EmailTemplatesController`,
//! `EmailTemplatesService`).
//!
//! HR edits the subject, body and recipient roles of the emails LeoHR sends (`email_templates`, seeded by
//! migrations); the catalog in `leohr_core::email::catalog` fixes each template's category, format, placeholders
//! and allowed roles. Every route needs `Manage`.

mod dto;
mod handlers;
mod service;

use axum::Router;
use axum::routing::get;
use leohr_core::AppState;

pub use dto::{EmailTemplateResponse, EmailTemplateSettingsResponse};

/// The slice's routes; the crate's `router()` puts them behind sign-in.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/email-templates", get(handlers::get_by_category))
        .route(
            "/api/email-templates/{id}",
            get(handlers::get_by_id).put(handlers::update),
        )
}
