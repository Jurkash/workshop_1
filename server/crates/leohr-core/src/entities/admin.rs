//! Admin tables: per-user app settings, email templates, the email whitelist.

use super::*;

/// A row of `app_settings` (C# `AppSettingsEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct AppSettingsEntity {
    pub user_id: String,
    pub show_employment: bool,
    pub show_manager: bool,
    pub show_mentor: bool,
    pub promotion_default_holder: String,
}

/// A row of `email_templates` (C# `EmailTemplateEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct EmailTemplateEntity {
    pub id: String,
    pub label: String,
    pub subject: String,
    pub body: String,
    pub checklist: sqlx::types::Json<Vec<EmailTemplateChecklistItem>>,
    pub cc_recipients: Vec<RecipientRole>,
    pub to_recipients: Vec<RecipientRole>,
}

/// A row of `email_whitelist` (C# `EmailWhitelistEntity`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct EmailWhitelistEntity {
    pub id: i32,
    pub email: String,
}
