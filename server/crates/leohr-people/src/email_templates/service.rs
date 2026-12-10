//! Use cases of the `EmailTemplates` slice (C# `EmailTemplatesService`): HR edits the text and recipients of the
//! emails LeoHR sends; what each template means is fixed in `leohr_core::email::catalog`.

use leohr_core::email::{EmailTemplateCategory, EmailTemplateInfo, RecipientRole, catalog};
use leohr_core::entities::EmailTemplateChecklistItem;
use leohr_core::{AppError, AppResult};
use sqlx::PgPool;
use sqlx::types::Json;

use super::dto::{
    ChecklistItemDto, EmailPlaceholderDto, EmailTemplateResponse, EmailTemplateSettingsResponse,
    UpdateEmailTemplateRequest,
};

/// One template with its checklist; `None` when unknown (C# `GetById`).
pub async fn get_by_id(db: &PgPool, id: &str) -> AppResult<Option<EmailTemplateResponse>> {
    let template = sqlx::query!(
        r#"SELECT id, label, subject, body,
                  checklist AS "checklist: Json<Vec<EmailTemplateChecklistItem>>"
           FROM email_templates WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(template.map(|t| EmailTemplateResponse {
        id: t.id,
        label: t.label,
        subject: t.subject,
        body: t.body,
        checklist: t
            .checklist
            .0
            .into_iter()
            .map(|c| ChecklistItemDto {
                id: c.id,
                label: c.label,
            })
            .collect(),
    }))
}

/// The catalog's templates of a category that exist in the database, in catalog order (C# `GetByCategory`).
pub async fn get_by_category(
    db: &PgPool,
    category: EmailTemplateCategory,
) -> AppResult<Vec<EmailTemplateSettingsResponse>> {
    let infos: Vec<&EmailTemplateInfo> = catalog::ALL.iter().filter(|t| t.category == category).collect();
    let ids: Vec<String> = infos.iter().map(|t| t.id.to_owned()).collect();
    let templates = sqlx::query!(
        r#"SELECT id, label, subject, body,
                  to_recipients AS "to_recipients: Vec<RecipientRole>",
                  cc_recipients AS "cc_recipients: Vec<RecipientRole>"
           FROM email_templates WHERE id = ANY($1)"#,
        &ids
    )
    .fetch_all(db)
    .await?;
    Ok(infos
        .into_iter()
        .filter_map(|info| {
            let t = templates.iter().find(|t| t.id == info.id)?;
            Some(EmailTemplateSettingsResponse {
                id: t.id.clone(),
                label: t.label.clone(),
                subject: t.subject.clone(),
                body: t.body.clone(),
                is_html: info.is_html,
                to_recipients: t.to_recipients.clone(),
                cc_recipients: t.cc_recipients.clone(),
                placeholders: info
                    .placeholders
                    .iter()
                    .map(|p| EmailPlaceholderDto {
                        token: p.token,
                        meaning: p.meaning,
                    })
                    .collect(),
                allowed_recipients: info.allowed_recipients.to_vec(),
            })
        })
        .collect())
}

/// Saves subject and body, and the recipients when either list is sent (C# `Update`).
pub async fn update(db: &PgPool, id: &str, request: &UpdateEmailTemplateRequest) -> AppResult<()> {
    let Some(template) = sqlx::query!(
        r#"SELECT to_recipients AS "to_recipients: Vec<RecipientRole>",
                  cc_recipients AS "cc_recipients: Vec<RecipientRole>"
           FROM email_templates WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?
    else {
        return Err(AppError::not_found("Email template", id));
    };

    let recipients = if request.to_recipients.is_some() || request.cc_recipients.is_some() {
        let to = request.to_recipients.as_ref().unwrap_or(&template.to_recipients);
        let cc = request.cc_recipients.as_ref().unwrap_or(&template.cc_recipients);
        validate_recipients(catalog::find(id), to, cc)?;
        Some((names(&distinct(to)), names(&distinct(cc))))
    } else {
        None
    };
    let (to, cc) = recipients.unzip();
    sqlx::query!(
        "UPDATE email_templates
         SET subject = $2, body = $3,
             to_recipients = COALESCE($4, to_recipients), cc_recipients = COALESCE($5, cc_recipients)
         WHERE id = $1",
        id,
        request.subject.as_deref().unwrap_or_default(),
        request.body.as_deref().unwrap_or_default(),
        to.as_deref(),
        cc.as_deref()
    )
    .execute(db)
    .await?;
    Ok(())
}

fn validate_recipients(info: Option<&EmailTemplateInfo>, to: &[RecipientRole], cc: &[RecipientRole]) -> AppResult<()> {
    let Some(info) = info else {
        return Err(AppError::business_rule("This email has no configurable recipients."));
    };
    if to.is_empty() {
        return Err(AppError::business_rule_for(
            "Choose at least one To recipient.",
            "ToRecipients",
        ));
    }
    if to.iter().chain(cc).any(|role| !info.allowed_recipients.contains(role)) {
        return Err(AppError::business_rule_for(
            "A recipient isn't allowed for this email.",
            "ToRecipients",
        ));
    }
    if to.iter().any(|role| cc.contains(role)) {
        return Err(AppError::business_rule_for(
            "A recipient can't be in both To and CC.",
            "CcRecipients",
        ));
    }
    Ok(())
}

fn distinct(roles: &[RecipientRole]) -> Vec<RecipientRole> {
    let mut out: Vec<RecipientRole> = Vec::new();
    for role in roles {
        if !out.contains(role) {
            out.push(*role);
        }
    }
    out
}

fn names(roles: &[RecipientRole]) -> Vec<String> {
    roles.iter().map(|r| r.as_str().to_owned()).collect()
}
