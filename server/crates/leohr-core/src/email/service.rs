//! [`EmailService`] — C# `EmailService`: template + employee → recipients → message.

use std::collections::HashMap;
use std::sync::Arc;

use sqlx::PgPool;

use super::{EmailRecipient, EmailRecipients, EmailSender, EmailTransport, OutgoingEmail, Recipient, RecipientRole};
use crate::employees::{EmployeeLookup, EmployeeRef};
use crate::error::{AppError, AppResult};

/// One templated email about an employee (the arguments of C# `SendForEmployeeAsync`).
#[derive(Debug, Clone, Default)]
pub struct EmployeeEmail<'a> {
    /// Template id (see [`super::catalog`]).
    pub template_id: &'a str,
    /// The employee the email is about; roles resolve relative to them.
    pub employee_id: &'a str,
    /// `{key}` → value, applied in order to subject and body (HTML-encode values for HTML templates).
    pub parameters: Vec<(&'a str, String)>,
    /// Roles the caller resolves itself (`PromotionHolder`, `EnglishTeacher`).
    pub extra_roles: HashMap<RecipientRole, Recipient>,
    /// Extra CC recipients.
    pub extra_cc: Vec<Recipient>,
    /// Sender override.
    pub from: Option<EmailSender>,
}

/// Resolves recipients and sends templated emails for one unit of work.
pub struct EmailService {
    db: PgPool,
    transport: Arc<dyn EmailTransport>,
    lookup: EmployeeLookup,
}

struct Template {
    subject: String,
    body: String,
    to_recipients: Vec<RecipientRole>,
    cc_recipients: Vec<RecipientRole>,
}

impl EmailService {
    /// A service over the given pool, transport and employee lookup.
    pub fn new(db: PgPool, transport: Arc<dyn EmailTransport>, lookup: EmployeeLookup) -> Self {
        Self { db, transport, lookup }
    }

    /// The recipients [`EmailService::send_for_employee`] would use, before any extra CC.
    pub async fn resolve_recipients(
        &self,
        template_id: &str,
        employee_id: &str,
        extra_roles: &HashMap<RecipientRole, Recipient>,
    ) -> AppResult<EmailRecipients> {
        let (template, employee, _) = self.load_context(template_id, employee_id).await?;
        Ok(self.resolve(&template, &employee, extra_roles).await)
    }

    /// Sends the template for an employee. Roles that resolve to nobody are skipped (logged); fails only when
    /// To ends up empty ("None of the email's To recipients could be found.").
    pub async fn send_for_employee(&self, email: EmployeeEmail<'_>) -> AppResult<()> {
        let (template, employee, is_html) = self.load_context(email.template_id, email.employee_id).await?;
        let recipients = self.resolve(&template, &employee, &email.extra_roles).await;
        for role in &recipients.unresolved {
            tracing::warn!(
                template_id = email.template_id,
                employee_id = email.employee_id,
                role = role.as_str(),
                "Email is sent without a role: no active person found"
            );
        }
        let to: Vec<String> = recipients.to.iter().map(|r| r.email.clone()).collect();
        let mut cc: Vec<String> = Vec::new();
        for address in recipients
            .cc
            .iter()
            .map(|r| &r.email)
            .chain(email.extra_cc.iter().map(|r| &r.email))
        {
            let seen = |list: &[String]| list.iter().any(|a| a.eq_ignore_ascii_case(address));
            if !seen(&cc) && !seen(&to) {
                cc.push(address.clone());
            }
        }
        if to.is_empty() {
            tracing::warn!(
                template_id = email.template_id,
                employee_id = email.employee_id,
                "Email not sent: no To recipient resolved"
            );
            return Err(AppError::business_rule(
                "None of the email's To recipients could be found.",
            ));
        }
        let message = OutgoingEmail {
            to,
            subject: apply_parameters(&template.subject, &email.parameters),
            body: apply_parameters(&template.body, &email.parameters),
            is_html,
            cc,
            from: email.from,
        };
        self.transport.send(message).await
    }

    async fn load_context(&self, template_id: &str, employee_id: &str) -> AppResult<(Template, EmployeeRef, bool)> {
        let info = super::catalog::find(template_id);
        let template = sqlx::query_as!(
            Template,
            r#"SELECT subject, body, to_recipients AS "to_recipients: Vec<RecipientRole>",
                      cc_recipients AS "cc_recipients: Vec<RecipientRole>"
               FROM email_templates WHERE id = $1"#,
            template_id
        )
        .fetch_optional(&self.db)
        .await?;
        let (Some(info), Some(template)) = (info, template) else {
            return Err(AppError::not_found("Email template", template_id));
        };
        let employee = self
            .lookup
            .get_by_id(employee_id)
            .await
            .ok_or_else(|| AppError::not_found("Employee", employee_id))?;
        Ok((template, employee, info.is_html))
    }

    async fn resolve(
        &self,
        template: &Template,
        employee: &EmployeeRef,
        extra_roles: &HashMap<RecipientRole, Recipient>,
    ) -> EmailRecipients {
        let mut resolved: Vec<(RecipientRole, Option<Recipient>)> = Vec::new();
        for role in template.to_recipients.iter().chain(&template.cc_recipients) {
            if !resolved.iter().any(|(r, _)| r == role) {
                resolved.push((*role, self.resolve_role(*role, employee, extra_roles).await));
            }
        }
        let lookup = |role: &RecipientRole| resolved.iter().find(|(r, _)| r == role).and_then(|(_, x)| x.as_ref());
        let to = by_address(&template.to_recipients, lookup);
        let cc = by_address(&template.cc_recipients, lookup)
            .into_iter()
            .filter(|r| !to.iter().any(|t| t.email.eq_ignore_ascii_case(&r.email)))
            .collect();
        let unresolved = resolved.iter().filter(|(_, x)| x.is_none()).map(|(r, _)| *r).collect();
        EmailRecipients { to, cc, unresolved }
    }

    async fn resolve_role(
        &self,
        role: RecipientRole,
        employee: &EmployeeRef,
        extra_roles: &HashMap<RecipientRole, Recipient>,
    ) -> Option<Recipient> {
        let recipient = match role {
            RecipientRole::Employee => Some(to_recipient(employee)),
            RecipientRole::HrManager => self
                .find_active(employee.hr_manager_id.as_deref())
                .await
                .map(|e| to_recipient(&e)),
            RecipientRole::ProjectManager => self
                .find_active(employee.manager_id.as_deref())
                .await
                .map(|e| to_recipient(&e)),
            RecipientRole::HrManagersManager => self
                .managers_manager(employee.hr_manager_id.as_deref())
                .await
                .map(|e| to_recipient(&e)),
            RecipientRole::ProjectManagersManager => self
                .managers_manager(employee.manager_id.as_deref())
                .await
                .map(|e| to_recipient(&e)),
            RecipientRole::PromotionHolder | RecipientRole::EnglishTeacher => extra_roles.get(&role).cloned(),
        };
        recipient.filter(|r| !r.email.trim().is_empty())
    }

    // The Employee API leaves a manager id empty when the name is ambiguous, so a namesake is never emailed.
    async fn find_active(&self, employee_id: Option<&str>) -> Option<EmployeeRef> {
        match employee_id.filter(|id| !id.trim().is_empty()) {
            Some(id) => self.lookup.get_by_id(id).await,
            None => None,
        }
    }

    async fn managers_manager(&self, manager_id: Option<&str>) -> Option<EmployeeRef> {
        let manager = self.find_active(manager_id).await?;
        self.find_active(manager.manager_id.as_deref()).await
    }
}

/// `"{first} {last}"` trimmed + email — C# `ToRecipient`.
pub fn to_recipient(employee: &EmployeeRef) -> Recipient {
    Recipient {
        name: employee.display_name(),
        email: employee.email.clone(),
    }
}

fn by_address<'a>(
    roles: &[RecipientRole],
    resolved: impl Fn(&RecipientRole) -> Option<&'a Recipient>,
) -> Vec<EmailRecipient> {
    let mut out: Vec<EmailRecipient> = Vec::new();
    for role in roles {
        let Some(recipient) = resolved(role) else { continue };
        match out.iter_mut().find(|r| r.email.eq_ignore_ascii_case(&recipient.email)) {
            Some(existing) => existing.roles.push(*role),
            None => out.push(EmailRecipient {
                name: recipient.name.clone(),
                email: recipient.email.clone(),
                roles: vec![*role],
            }),
        }
    }
    out
}

/// Replaces every `{key}` with its value, parameter by parameter (C# `ApplyParameters`).
pub fn apply_parameters(text: &str, parameters: &[(&str, String)]) -> String {
    parameters.iter().fold(text.to_owned(), |acc, (key, value)| {
        acc.replace(&format!("{{{key}}}"), value)
    })
}
