//! [`RecordingEmailTransport`] — C# `RecordingSmtpClient`: keeps every email in memory, never reaches a mail server.

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use leohr_core::AppResult;
use leohr_core::email::{EmailTransport, OutgoingEmail};

/// One recorded email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEmail {
    /// To addresses.
    pub recipients: Vec<String>,
    /// Subject.
    pub subject: String,
    /// CC addresses.
    pub cc: Vec<String>,
    /// Body.
    pub body: String,
}

/// Records instead of sending. The whitelist is not applied (like the C# fake, which replaced the SMTP client).
#[derive(Debug, Default)]
pub struct RecordingEmailTransport {
    sent: Mutex<Vec<SentEmail>>,
    delay: Mutex<Duration>,
}

impl RecordingEmailTransport {
    /// Every email sent so far, oldest first.
    pub fn sent(&self) -> Vec<SentEmail> {
        self.sent.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Emails whose subject contains `text`.
    pub fn sent_with_subject(&self, text: &str) -> Vec<SentEmail> {
        self.sent().into_iter().filter(|e| e.subject.contains(text)).collect()
    }

    /// Widens the window between a send's start and its record, so overlapping requests really overlap.
    pub fn set_delay(&self, delay: Duration) {
        if let Ok(mut d) = self.delay.lock() {
            *d = delay;
        }
    }
}

#[async_trait]
impl EmailTransport for RecordingEmailTransport {
    async fn send(&self, email: OutgoingEmail) -> AppResult<()> {
        let delay = self.delay.lock().map(|d| *d).unwrap_or_default();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if let Ok(mut sent) = self.sent.lock() {
            sent.push(SentEmail {
                recipients: email.to,
                subject: email.subject,
                cc: email.cc,
                body: email.body,
            });
        }
        Ok(())
    }
}
