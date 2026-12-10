//! Sending a promotion (C# `PromotionsService.SendPromotionEmail` and its helpers) — the one irreversible step,
//! built to survive double clicks and partial failures.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::email::{EmailRecipient, EmployeeEmail, catalog};
use leohr_core::employees::{EmployeeLookup, EmployeeRef};
use leohr_core::entities::{KnowledgeEvaluationStatus, PromotionStatus};
use leohr_core::promotions::promotion_holder_role;
use leohr_core::{AppError, AppResult, AppState, NoContent};
use sqlx::{Connection, PgConnection};

use super::read::ke_status;
use crate::promotions::dto::{EmailRecipientDto, EmailRecipientsDto, SendPromotionRequest};
use crate::promotions::internal::store::{self, Tracked};
use crate::promotions::internal::{creation, data, messages, ticks};

/// `GET /api/promotions/{id}/email-recipients`: who the promotion email would go to.
pub async fn get_email_recipients(state: &AppState, lookup: &EmployeeLookup, id: i32) -> AppResult<EmailRecipientsDto> {
    let promotion = store::find(&mut *state.db.acquire().await?, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?;
    let holder = promotion_holder_role(lookup, &promotion.promotion_holder_id).await;
    let recipients = state
        .email_service(lookup)
        .resolve_recipients(catalog::PROMOTION, &promotion.employee_id, &holder)
        .await?;
    let map = |list: Vec<EmailRecipient>| {
        list.into_iter()
            .map(|r| EmailRecipientDto {
                name: r.name,
                email: r.email,
                roles: r.roles,
            })
            .collect()
    };
    Ok(EmailRecipientsDto {
        to: map(recipients.to),
        cc: map(recipients.cc),
        unresolved: recipients.unresolved,
    })
}

/// `POST /api/promotions/{id}/send`.
pub async fn send_promotion_email(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: SendPromotionRequest,
) -> AppResult<NoContent> {
    let stamp = AuditStamp::for_user(user);
    let mut conn = state.db.acquire().await?;
    // Locked until the send is recorded: a second click waits, then finds the promotion already Sent.
    let mut tx = Connection::begin(&mut *conn).await?;
    sqlx::query!("SELECT 1 AS one FROM promotions WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?;

    let mut promotion = Tracked::new(
        store::find(&mut tx, id)
            .await?
            .ok_or_else(|| AppError::not_found(messages::PROMOTION, id))?,
    );
    if promotion.status != PromotionStatus::Ready {
        return Err(AppError::business_rule(messages::PROMOTION_NOT_READY_TO_SEND));
    }

    // The stored status isn't enough: an older row can be Ready with an open criterion or short points.
    // Once the email went out, a retry only finishes the send.
    if promotion.email_sent_at.is_none()
        && (!ticks::sync_score(&mut tx, &mut promotion).await? || promotion.status != PromotionStatus::Ready)
    {
        promotion.save(&mut tx, &stamp).await?;
        tx.commit().await?;
        return Err(AppError::business_rule(messages::CRITERIA_NOT_MET));
    }

    if ke_status(state, &mut tx, id).await? == Some(KnowledgeEvaluationStatus::Planned) {
        return Err(AppError::business_rule(messages::KE_PLANNED_BLOCKS_SEND));
    }

    let emp = lookup
        .get_by_id(&promotion.employee_id)
        .await
        .ok_or_else(|| AppError::not_found(messages::EMPLOYEE, &promotion.employee_id))?;

    if promotion.email_sent_at.is_none() {
        send_email(state, lookup, &promotion, &emp, &request).await?;
        promotion.email_sent_at = Some(leohr_core::time::utc_now());
        promotion.save(&mut tx, &stamp).await?;
    }

    // If recording the send fails, EmailSentAt is still committed.
    let mut savepoint = Connection::begin(&mut *tx).await?;
    match mark_sent(state, &mut savepoint, &stamp, &mut promotion, &emp).await {
        Ok(()) => savepoint.commit().await?,
        Err(e) => {
            savepoint.rollback().await?;
            tx.commit().await?;
            return Err(e);
        }
    }
    tx.commit().await?;

    creation::create_next(state, &mut conn, lookup, user, &promotion, Some(&emp)).await;
    Ok(NoContent)
}

// Runs in the send's transaction, so Sent and the new level start land together: the next promotion snapshots it.
async fn mark_sent(
    state: &AppState,
    db: &mut PgConnection,
    stamp: &AuditStamp,
    promotion: &mut Tracked,
    emp: &EmployeeRef,
) -> AppResult<()> {
    let now = leohr_core::time::utc_now();
    promotion.status = PromotionStatus::Sent;
    promotion.reference_date = Some(now);
    promotion.hr_manager = emp
        .hr_manager
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_owned);
    promotion.save(db, stamp).await?;
    state
        .ports
        .employee_level_start
        .set_level_start_date(db, &promotion.employee_id, now)
        .await
}

async fn send_email(
    state: &AppState,
    lookup: &EmployeeLookup,
    promotion: &Tracked,
    emp: &EmployeeRef,
    request: &SendPromotionRequest,
) -> AppResult<()> {
    let extra_cc = data::extra_cc(lookup, request.extra_cc_employee_ids.as_deref()).await?;
    let extra_roles = promotion_holder_role(lookup, &promotion.promotion_holder_id).await;
    state
        .email_service(lookup)
        .send_for_employee(EmployeeEmail {
            template_id: catalog::PROMOTION,
            employee_id: &emp.id,
            parameters: vec![
                ("firstName", emp.first_name.clone()),
                ("lastName", emp.last_name.clone()),
                ("fromRole", promotion.from_role.clone()),
                ("toRole", promotion.to_role.clone()),
            ],
            extra_roles,
            extra_cc,
            from: None,
        })
        .await
}
