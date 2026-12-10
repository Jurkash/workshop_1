//! Email: the HR-editable templates (`email_templates`), recipient resolution and sending
//! (C# `Shared/Email/`).
//!
//! * [`EmailService`] — resolves a template's recipient roles for an employee, fills `{placeholders}` and sends.
//!   Build one per request/job run with [`crate::AppState::email_service`].
//! * [`EmailTransport`] — the C# `ISmtpHttpClient`: [`SmtpEmailTransport`] in production (whitelist, sender
//!   domains, error classification); `leohr-testkit` records instead.
//! * [`html_encode`] — C# `WebUtility.HtmlEncode`, for values put into HTML templates.

pub mod catalog;
mod service;
mod smtp;

use async_trait::async_trait;

pub use catalog::{EmailTemplateCategory, EmailTemplateInfo};
pub use service::{EmailService, EmployeeEmail, apply_parameters, to_recipient};
pub use smtp::SmtpEmailTransport;

use crate::error::AppResult;

crate::string_enum! {
    clr = "LeoHR.Server.Shared.Email.RecipientRole";
    /// Who a template addresses, resolved per employee (stored as text in `email_templates.to_recipients`).
    pub enum RecipientRole {
        Employee,
        HrManager,
        ProjectManager,
        PromotionHolder,
        EnglishTeacher,
        HrManagersManager,
        ProjectManagersManager,
    }
}

/// A person to email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    /// Display name.
    pub name: String,
    /// Address.
    pub email: String,
}

/// A resolved recipient, listed once even when several of the template's roles resolve to the same address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailRecipient {
    /// Display name (from the first role that resolved to the address).
    pub name: String,
    /// Address.
    pub email: String,
    /// Every role that resolved to this address.
    pub roles: Vec<RecipientRole>,
}

/// What [`EmailService::resolve_recipients`] found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmailRecipients {
    /// To, in template role order.
    pub to: Vec<EmailRecipient>,
    /// CC, without addresses already in To.
    pub cc: Vec<EmailRecipient>,
    /// Roles nobody active could be found for (skipped when sending).
    pub unresolved: Vec<RecipientRole>,
}

/// A sender other than the configured `Email:From` (used only when its domain is in `Email:SenderDomains`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailSender {
    /// Address.
    pub address: String,
    /// Display name.
    pub display_name: String,
}

/// One message handed to the transport.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutgoingEmail {
    /// To addresses.
    pub to: Vec<String>,
    /// Subject.
    pub subject: String,
    /// Body.
    pub body: String,
    /// HTML body (else plain text).
    pub is_html: bool,
    /// CC addresses.
    pub cc: Vec<String>,
    /// Sender override.
    pub from: Option<EmailSender>,
}

/// Sends one message (C# `ISmtpHttpClient`). Failures are result failures: 503 "The email server is unavailable.
/// Try again later." for retryable relay errors, otherwise 400 "Failed to send email.".
#[async_trait]
pub trait EmailTransport: Send + Sync + 'static {
    /// Sends `email`.
    async fn send(&self, email: OutgoingEmail) -> AppResult<()>;
}

/// C# `WebUtility.HtmlEncode`: `< > & " '` as entities, U+00A0–U+00FF and characters outside the BMP as
/// numeric references; everything else unchanged.
pub fn html_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if ('\u{A0}'..='\u{FF}').contains(&c) || u32::from(c) > 0xFFFF => {
                out.push_str(&format!("&#{};", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::html_encode;

    #[test]
    fn encodes_like_webutility() {
        assert_eq!(
            html_encode("<b>'Tom' & \"Jerry\"</b> é Привіт 😀"),
            "&lt;b&gt;&#39;Tom&#39; &amp; &quot;Jerry&quot;&lt;/b&gt; &#233; Привіт &#128512;"
        );
    }
}
