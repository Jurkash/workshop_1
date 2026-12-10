//! [`SmtpEmailTransport`] — C# `SmtpHttpClient` over lettre: whitelist outside Production, sender-domain rule,
//! STARTTLS relay, and the "retry later" vs "failed" classification of errors.

use std::collections::HashSet;

use async_trait::async_trait;
use lettre::message::header::ContentType;
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use sqlx::PgPool;

use super::{EmailSender, EmailTransport, OutgoingEmail};
use crate::config::EmailSettings;
use crate::error::{AppError, AppResult};

const UNAVAILABLE: &str = "The email server is unavailable. Try again later.";
const FAILED: &str = "Failed to send email.";
/// Relay replies a later retry can fix (closing, unavailable, mailbox busy, local error, insufficient storage).
const TRANSIENT_CODES: &[u16] = &[221, 421, 450, 451, 452];

/// Sends through the configured SMTP relay.
pub struct SmtpEmailTransport {
    settings: EmailSettings,
    db: PgPool,
    mailer: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpEmailTransport {
    /// Builds the transport (no connection is made until the first send).
    pub fn new(settings: EmailSettings, db: PgPool) -> Result<Self, lettre::transport::smtp::Error> {
        let smtp = &settings.smtp;
        let mut builder = if smtp.enable_ssl {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)?
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&smtp.host)
        };
        builder = builder.port(smtp.port);
        if let Some(credentials) = &settings.credentials {
            builder = builder.credentials(Credentials::new(
                credentials.username.clone(),
                credentials.password.clone(),
            ));
        }
        Ok(Self {
            mailer: builder.build(),
            settings,
            db,
        })
    }

    async fn whitelist(&self) -> AppResult<HashSet<String>> {
        let emails = sqlx::query_scalar!("SELECT email FROM email_whitelist")
            .fetch_all(&self.db)
            .await?;
        Ok(emails.into_iter().map(|e| e.to_lowercase()).collect())
    }

    // The relay delivers another domain's sender as spoofed or rejects it, so those fall back to From.
    fn sender(&self, from: Option<&EmailSender>) -> Result<Mailbox, AppError> {
        if let Some(from) = from {
            if let Ok(address) = from.address.parse::<lettre::Address>()
                && self
                    .settings
                    .sender_domains
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(address.domain()))
            {
                let name = (!from.display_name.is_empty()).then(|| from.display_name.clone());
                return Ok(Mailbox::new(name, address));
            }
            tracing::warn!("Sender address is not on an allowed domain; sending from the default address");
        }
        self.settings.from.parse::<Mailbox>().map_err(|e| {
            tracing::error!(error = %e, "Email:From is not a valid address");
            AppError::generic(FAILED)
        })
    }

    fn build(&self, email: &OutgoingEmail, to: &[String], cc: &[String]) -> Result<Message, AppError> {
        let invalid = |e: &dyn std::fmt::Display| {
            tracing::error!(error = %e, "Failed to build email");
            AppError::generic(FAILED)
        };
        let mut builder = Message::builder()
            .from(self.sender(email.from.as_ref())?)
            .subject(email.subject.clone());
        for address in to {
            builder = builder.to(address.parse().map_err(|e| invalid(&e))?);
        }
        for address in cc {
            builder = builder.cc(address.parse().map_err(|e| invalid(&e))?);
        }
        let content_type = if email.is_html {
            ContentType::TEXT_HTML
        } else {
            ContentType::TEXT_PLAIN
        };
        builder
            .header(content_type)
            .body(email.body.clone())
            .map_err(|e| invalid(&e))
    }
}

fn is_transient(error: &lettre::transport::smtp::Error) -> bool {
    match error.status() {
        Some(code) => TRANSIENT_CODES.contains(&u16::from(code)),
        // No reply at all: unreachable relay, timeout, TLS or socket failure.
        None => !error.is_client(),
    }
}

#[async_trait]
impl EmailTransport for SmtpEmailTransport {
    async fn send(&self, email: OutgoingEmail) -> AppResult<()> {
        let mut to: Vec<String> = email.to.iter().filter(|r| !r.trim().is_empty()).cloned().collect();
        if to.is_empty() {
            return Err(AppError::business_rule_for(
                "At least one recipient is required.",
                "recipients",
            ));
        }
        let mut cc: Vec<String> = Vec::new();
        for address in email.cc.iter().filter(|r| !r.trim().is_empty()) {
            let seen = |list: &[String]| list.iter().any(|a| a.eq_ignore_ascii_case(address));
            if !seen(&to) && !seen(&cc) {
                cc.push(address.clone());
            }
        }
        if self.settings.whitelist_enabled {
            let allowed = self.whitelist().await?;
            let (kept_to, dropped_to): (Vec<_>, Vec<_>) =
                to.into_iter().partition(|a| allowed.contains(&a.to_lowercase()));
            let (kept_cc, dropped_cc): (Vec<_>, Vec<_>) =
                cc.into_iter().partition(|a| allowed.contains(&a.to_lowercase()));
            let dropped: Vec<String> = dropped_to.into_iter().chain(dropped_cc).collect();
            if !dropped.is_empty() {
                // Counts only: addresses and subjects identify people (logs carry ids, never personal data).
                tracing::info!(
                    dropped = dropped.len(),
                    "Email whitelist active — dropping non-whitelisted recipients"
                );
            }
            // CC alone is never sent: the body is written for the To recipient.
            if kept_to.is_empty() {
                tracing::info!("Email whitelist active — no whitelisted To recipients; skipping send.");
                return Ok(());
            }
            (to, cc) = (kept_to, kept_cc);
        }
        let message = self.build(&email, &to, &cc)?;
        match self.mailer.send(message).await {
            Ok(_) => Ok(()),
            Err(e) => {
                // Reply code only: the relay's reply text can quote the rejected address.
                let code = e.status().map(|c| c.to_string());
                tracing::error!(
                    code,
                    timeout = e.is_timeout(),
                    tls = e.is_tls(),
                    to_count = to.len(),
                    cc_count = cc.len(),
                    "Failed to send email"
                );
                Err(if is_transient(&e) {
                    AppError::service_unavailable(UNAVAILABLE)
                } else {
                    AppError::generic(FAILED)
                })
            }
        }
    }
}
