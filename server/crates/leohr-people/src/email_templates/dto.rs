//! Request and response types of the `EmailTemplates` slice (C# `EmailTemplateResponse.cs`,
//! `UpdateEmailTemplateRequest.cs`).

use leohr_core::email::RecipientRole;
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// C# `ChecklistItemDto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItemDto {
    pub id: String,
    pub label: String,
}

/// C# `EmailTemplateResponse` — one template with its review checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailTemplateResponse {
    pub id: String,
    pub label: String,
    pub subject: String,
    pub body: String,
    pub checklist: Vec<ChecklistItemDto>,
}

/// C# `EmailPlaceholder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailPlaceholderDto {
    pub token: &'static str,
    pub meaning: &'static str,
}

/// C# `EmailTemplateSettingsResponse` — the editable text and recipients plus the catalog's fixed facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailTemplateSettingsResponse {
    pub id: String,
    pub label: String,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub to_recipients: Vec<RecipientRole>,
    pub cc_recipients: Vec<RecipientRole>,
    pub placeholders: Vec<EmailPlaceholderDto>,
    pub allowed_recipients: Vec<RecipientRole>,
}

/// C# `UpdateEmailTemplateRequest`; recipients are changed only when either list is sent.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateEmailTemplateRequest {
    pub subject: Option<String>,
    pub body: Option<String>,
    pub to_recipients: Option<Vec<RecipientRole>>,
    pub cc_recipients: Option<Vec<RecipientRole>>,
}

/// `email_templates.subject` length (C# `[MaxLength(300)]`).
pub const SUBJECT_MAX_LENGTH: usize = 300;

impl Validate for UpdateEmailTemplateRequest {
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Subject", self.subject.as_deref()) {
            v.max_length("Subject", self.subject.as_deref(), SUBJECT_MAX_LENGTH);
        }
        v.required_str("Body", self.body.as_deref());
    }
}
