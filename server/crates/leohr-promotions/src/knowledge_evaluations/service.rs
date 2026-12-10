//! Use cases of the `KnowledgeEvaluations` slice (C# `KnowledgeEvaluationsService`). The promotion side is reached
//! only through the `PromotionKnowledgeEvaluation` port.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::KnowledgeEvaluationStatus;
use leohr_core::promotions::PromotionKeInfo;
use leohr_core::{AppError, AppResult, AppState};
use sqlx::{Connection, PgConnection};

use super::dto::{KnowledgeEvaluationDto, RequestKnowledgeEvaluationRequest, UpdateKnowledgeEvaluationRequest};
use super::messages;
use super::rows::{self, EvaluationRow};

/// `GET /api/knowledge-evaluations`.
pub async fn get_all(state: &AppState, lookup: &EmployeeLookup) -> AppResult<Vec<KnowledgeEvaluationDto>> {
    let rows = rows::all(&mut *state.db.acquire().await?).await?;
    rows::to_dtos(lookup, rows).await
}

/// `GET /api/knowledge-evaluations/promotion/{promotionId}`: `None` (204) when none was requested.
pub async fn get_latest_for_promotion(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    promotion_id: i32,
) -> AppResult<Option<KnowledgeEvaluationDto>> {
    let mut conn = state.db.acquire().await?;
    let info = promotion_info(state, &mut conn, promotion_id).await?;
    if !user.can_read_manage() && !lookup.is_in_management_line(&info.employee_id, user).await {
        return Err(AppError::forbidden(messages::NOT_YOUR_PROMOTION));
    }
    match rows::latest_for_promotion(&mut conn, promotion_id).await? {
        None => Ok(None),
        Some(row) => Ok(Some(rows::to_dto(lookup, row).await?)),
    }
}

/// `POST /api/knowledge-evaluations/promotion/{promotionId}`: the employee requests an evaluation.
pub async fn create(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    promotion_id: i32,
    request: RequestKnowledgeEvaluationRequest,
) -> AppResult<KnowledgeEvaluationDto> {
    let mut conn = state.db.acquire().await?;
    let info = promotion_info(state, &mut conn, promotion_id).await?;
    if user.user_id() != Some(info.employee_id.as_str()) {
        return Err(AppError::forbidden(messages::NOT_YOUR_PROMOTION));
    }
    if info.is_sent {
        return Err(AppError::business_rule(messages::PROMOTION_SENT));
    }
    if !info.requires_ke {
        return Err(AppError::business_rule(messages::NOT_REQUIRED_FOR_LEVEL));
    }
    if request.requested_date < today() {
        return Err(AppError::business_rule(messages::DATE_IN_PAST));
    }
    let existing = rows::statuses(&mut conn, promotion_id).await?;
    if existing.contains(&KnowledgeEvaluationStatus::Successful) {
        return Err(AppError::business_rule(messages::ALREADY_SUCCESSFUL));
    }
    if existing.contains(&KnowledgeEvaluationStatus::Planned) {
        return Err(AppError::duplicate(messages::ALREADY_PLANNED));
    }
    if info.ke_ticked {
        return Err(AppError::business_rule(messages::ALREADY_MET));
    }

    let stamp = AuditStamp::for_user(user);
    let comment = clean(request.comment.as_deref());
    let id = sqlx::query_scalar!(
        "INSERT INTO knowledge_evaluations (promotion_id, requested_date, requested_option, comment, status,
                                            created_by_id, created_at, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, 'Planned', $5, $6, $6, $5)
         RETURNING id",
        promotion_id,
        request.requested_date,
        request.requested_option.as_str(),
        comment,
        stamp.user_id.as_deref(),
        stamp.at
    )
    .fetch_one(&mut *conn)
    .await?;
    let row = EvaluationRow {
        id,
        promotion_id,
        employee_id: info.employee_id.clone(),
        requested_date: request.requested_date,
        requested_option: request.requested_option,
        comment,
        conducted_by_id: None,
        evaluation_date: None,
        status: KnowledgeEvaluationStatus::Planned,
        link: None,
    };
    rows::email_request(state, lookup, &row, &info).await;
    rows::to_dto(lookup, row).await
}

/// `PUT /api/knowledge-evaluations/{id}/request`: the employee changes a planned, undated request.
pub async fn update_request(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: RequestKnowledgeEvaluationRequest,
) -> AppResult<KnowledgeEvaluationDto> {
    let mut conn = state.db.acquire().await?;
    let mut row = load(&mut conn, id).await?;
    if user.user_id() != Some(row.employee_id.as_str()) {
        return Err(AppError::forbidden(messages::NOT_YOUR_PROMOTION));
    }
    if row.status != KnowledgeEvaluationStatus::Planned || row.evaluation_date.is_some() {
        return Err(AppError::business_rule(messages::REQUEST_LOCKED));
    }
    // Keeping a requested date that has since passed is fine, so a comment-only edit isn't blocked.
    if request.requested_date < today() && request.requested_date != row.requested_date {
        return Err(AppError::business_rule(messages::DATE_IN_PAST));
    }
    let comment = clean(request.comment.as_deref());
    let changed = row.requested_date != request.requested_date
        || row.requested_option != request.requested_option
        || row.comment != comment;
    row.requested_date = request.requested_date;
    row.requested_option = request.requested_option;
    row.comment = comment;
    if changed {
        let stamp = AuditStamp::for_user(user);
        sqlx::query!(
            "UPDATE knowledge_evaluations
                SET requested_date = $2, requested_option = $3, comment = $4, updated_at = $5, updated_by = $6
              WHERE id = $1",
            id,
            row.requested_date,
            row.requested_option.as_str(),
            row.comment,
            stamp.at,
            stamp.user_id.as_deref()
        )
        .execute(&mut *conn)
        .await?;
    }
    rows::to_dto(lookup, row).await
}

/// `PATCH /api/knowledge-evaluations/{id}`: HR records the date, examiner, link or result.
pub async fn update(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: UpdateKnowledgeEvaluationRequest,
) -> AppResult<KnowledgeEvaluationDto> {
    let mut conn = state.db.acquire().await?;
    let mut row = load(&mut conn, id).await?;
    // A recorded result is final: "KE required" was ticked from it and a new request is only allowed after
    // Unsuccessful.
    if row.status != KnowledgeEvaluationStatus::Planned {
        return Err(AppError::business_rule(messages::RESULT_RECORDED));
    }
    // Keeping a date that has already passed is fine, so a status or link edit isn't blocked; picking a new one isn't.
    if request.status == KnowledgeEvaluationStatus::Planned
        && let Some(date) = request.evaluation_date
        && date < today()
        && Some(date) != row.evaluation_date
    {
        return Err(AppError::business_rule(messages::EVALUATION_DATE_IN_PAST));
    }
    let link = clean(request.link.as_deref());
    if link.as_deref().is_some_and(|l| !rows::is_web_link(l)) {
        return Err(AppError::business_rule(messages::INVALID_LINK));
    }
    let conducted_by_id = request.conducted_by_id.filter(|c| !c.trim().is_empty());
    if let Some(conducted_by_id) = &conducted_by_id
        && lookup.get_by_id(conducted_by_id).await.is_none()
    {
        return Err(AppError::not_found(messages::EMPLOYEE, conducted_by_id));
    }

    let became_successful = request.status == KnowledgeEvaluationStatus::Successful;
    let changed = row.status != request.status
        || row.conducted_by_id != conducted_by_id
        || row.evaluation_date != request.evaluation_date
        || row.link != link;
    row.status = request.status;
    row.conducted_by_id = conducted_by_id;
    row.evaluation_date = request.evaluation_date;
    row.link = link;

    // The criteria tick is saved by the promotions side; both saves land together.
    let stamp = AuditStamp::for_user(user);
    let mut tx = Connection::begin(&mut *conn).await?;
    if changed {
        sqlx::query!(
            "UPDATE knowledge_evaluations
                SET status = $2, conducted_by_id = $3, evaluation_date = $4, link = $5, updated_at = $6,
                    updated_by = $7
              WHERE id = $1",
            id,
            row.status.as_str(),
            row.conducted_by_id,
            row.evaluation_date,
            row.link,
            stamp.at,
            stamp.user_id.as_deref()
        )
        .execute(&mut *tx)
        .await?;
    }
    if became_successful {
        state
            .ports
            .promotion_knowledge_evaluation
            .tick_knowledge_evaluation(&mut tx, &stamp, row.promotion_id)
            .await?;
    }
    tx.commit().await?;
    rows::to_dto(lookup, row).await
}

async fn promotion_info(state: &AppState, db: &mut PgConnection, promotion_id: i32) -> AppResult<PromotionKeInfo> {
    state
        .ports
        .promotion_knowledge_evaluation
        .get_info(db, promotion_id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::PROMOTION, promotion_id))
}

async fn load(db: &mut PgConnection, id: i32) -> AppResult<EvaluationRow> {
    rows::by_id(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(messages::KNOWLEDGE_EVALUATION, id))
}

/// C# `DateOnly.FromDateTime(DateTime.UtcNow)`.
fn today() -> chrono::NaiveDate {
    leohr_core::time::utc_now().date_naive()
}

/// Trimmed, or `None` when blank.
fn clean(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned)
}
