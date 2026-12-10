//! Reads of `knowledge_evaluations` (only rows whose promotion isn't soft-deleted are visible), their mapping to
//! DTOs, and the request email.

use chrono::NaiveDate;
use leohr_core::email::{EmployeeEmail, catalog};
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{KnowledgeEvaluationOption, KnowledgeEvaluationStatus};
use leohr_core::promotions::{PromotionKeInfo, promotion_holder_role};
use leohr_core::{AppResult, AppState};
use sqlx::PgConnection;

use super::dto::KnowledgeEvaluationDto;

/// C# `AppSettingsEntity.DefaultPromotionHolder`.
const DEFAULT_PROMOTION_HOLDER: &str = "sh";

/// A knowledge evaluation with its promotion's employee (C# `.Include(e => e.Promotion)`).
#[derive(Debug, Clone)]
pub struct EvaluationRow {
    pub id: i32,
    pub promotion_id: i32,
    pub employee_id: String,
    pub requested_date: NaiveDate,
    pub requested_option: KnowledgeEvaluationOption,
    pub comment: Option<String>,
    pub conducted_by_id: Option<String>,
    pub evaluation_date: Option<NaiveDate>,
    pub status: KnowledgeEvaluationStatus,
    pub link: Option<String>,
}

/// Every evaluation: planned first, then by requested date.
pub async fn all(db: &mut PgConnection) -> AppResult<Vec<EvaluationRow>> {
    Ok(sqlx::query_as!(
        EvaluationRow,
        r#"SELECT ke.id, ke.promotion_id, p.employee_id, ke.requested_date,
                  ke.requested_option AS "requested_option: KnowledgeEvaluationOption", ke.comment,
                  ke.conducted_by_id, ke.evaluation_date, ke.status AS "status: KnowledgeEvaluationStatus", ke.link
             FROM knowledge_evaluations ke
             JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
            ORDER BY CASE WHEN ke.status = 'Planned' THEN 0 ELSE 1 END, ke.requested_date, ke.id"#
    )
    .fetch_all(db)
    .await?)
}

/// The promotion's latest evaluation.
pub async fn latest_for_promotion(db: &mut PgConnection, promotion_id: i32) -> AppResult<Option<EvaluationRow>> {
    Ok(sqlx::query_as!(
        EvaluationRow,
        r#"SELECT ke.id, ke.promotion_id, p.employee_id, ke.requested_date,
                  ke.requested_option AS "requested_option: KnowledgeEvaluationOption", ke.comment,
                  ke.conducted_by_id, ke.evaluation_date, ke.status AS "status: KnowledgeEvaluationStatus", ke.link
             FROM knowledge_evaluations ke
             JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
            WHERE ke.promotion_id = $1
            ORDER BY ke.id DESC
            LIMIT 1"#,
        promotion_id
    )
    .fetch_optional(db)
    .await?)
}

/// One evaluation by id.
pub async fn by_id(db: &mut PgConnection, id: i32) -> AppResult<Option<EvaluationRow>> {
    Ok(sqlx::query_as!(
        EvaluationRow,
        r#"SELECT ke.id, ke.promotion_id, p.employee_id, ke.requested_date,
                  ke.requested_option AS "requested_option: KnowledgeEvaluationOption", ke.comment,
                  ke.conducted_by_id, ke.evaluation_date, ke.status AS "status: KnowledgeEvaluationStatus", ke.link
             FROM knowledge_evaluations ke
             JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
            WHERE ke.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// The statuses of the promotion's evaluations.
pub async fn statuses(db: &mut PgConnection, promotion_id: i32) -> AppResult<Vec<KnowledgeEvaluationStatus>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT ke.status AS "status: KnowledgeEvaluationStatus"
             FROM knowledge_evaluations ke
             JOIN promotions p ON p.id = ke.promotion_id AND NOT p.is_deleted
            WHERE ke.promotion_id = $1"#,
        promotion_id
    )
    .fetch_all(db)
    .await?)
}

/// C# `ToDtos`: names from the Employee API, former employees included; a missing name is empty (employee) or
/// null (examiner).
pub async fn to_dtos(lookup: &EmployeeLookup, rows: Vec<EvaluationRow>) -> AppResult<Vec<KnowledgeEvaluationDto>> {
    let mut ids: Vec<String> = Vec::new();
    for id in rows
        .iter()
        .map(|r| &r.employee_id)
        .chain(rows.iter().filter_map(|r| r.conducted_by_id.as_ref()))
    {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let names = lookup.get_names_by_ids(&ids).await?;
    Ok(rows
        .into_iter()
        .map(|r| KnowledgeEvaluationDto {
            id: r.id,
            promotion_id: r.promotion_id,
            employee_name: names.get(&r.employee_id).cloned().unwrap_or_default(),
            employee_id: r.employee_id,
            requested_date: r.requested_date,
            requested_option: r.requested_option,
            comment: r.comment,
            conducted_by_name: r.conducted_by_id.as_ref().and_then(|id| names.get(id).cloned()),
            conducted_by_id: r.conducted_by_id,
            evaluation_date: r.evaluation_date,
            status: r.status,
            link: r.link,
        })
        .collect())
}

/// C# `ToDto`.
pub async fn to_dto(lookup: &EmployeeLookup, row: EvaluationRow) -> AppResult<KnowledgeEvaluationDto> {
    let id = row.id;
    to_dtos(lookup, vec![row])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| leohr_core::AppError::internal(format!("knowledge evaluation {id} was not mapped")))
}

/// C# `EmailRequest`: tells HR and the promotion holder; a failure is logged, never returned.
pub async fn email_request(state: &AppState, lookup: &EmployeeLookup, row: &EvaluationRow, info: &PromotionKeInfo) {
    let Some(employee) = lookup.get_by_id(&info.employee_id).await else {
        return;
    };
    let date = row.requested_date.format("%-d %b %Y");
    let requested_date = match row.requested_option {
        KnowledgeEvaluationOption::AnyTimeAfter => format!("any time after {date}"),
        KnowledgeEvaluationOption::OnDate => format!("on {date}"),
    };
    let holder_id = if info.promotion_holder_id.is_empty() {
        DEFAULT_PROMOTION_HOLDER
    } else {
        info.promotion_holder_id.as_str()
    };
    let sent = state
        .email_service(lookup)
        .send_for_employee(EmployeeEmail {
            template_id: catalog::KNOWLEDGE_EVALUATION_REQUESTED,
            employee_id: &employee.id,
            parameters: vec![
                ("firstName", employee.first_name.clone()),
                ("lastName", employee.last_name.clone()),
                ("requestedDate", requested_date),
                ("comment", row.comment.clone().unwrap_or_else(|| "—".to_owned())),
                ("promotionLink", state.settings.email.promotion_url(row.promotion_id)),
            ],
            extra_roles: promotion_holder_role(lookup, holder_id).await,
            ..Default::default()
        })
        .await;
    if let Err(e) = sent {
        tracing::error!(
            error = %e,
            knowledge_evaluation_id = row.id,
            "The knowledge evaluation request could not be emailed"
        );
    }
}

/// C# `IsWebLink` (`Uri.TryCreate(…, UriKind.Absolute)` with an http/https scheme): a scheme, `://` and a host
/// without whitespace, with a numeric port if any.
pub fn is_web_link(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = if let Some(inner) = host_port.strip_prefix('[') {
        match inner.split_once(']') {
            Some((host, after)) => (host, after.strip_prefix(':')),
            None => return false,
        }
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        }
    };
    !host.is_empty()
        && !host.chars().any(|c| c.is_whitespace() || c == '\\')
        && port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::is_web_link;

    #[test]
    fn web_links_need_an_http_scheme_and_a_host() {
        assert!(is_web_link("https://meet.google.com/abc-defg-hij"));
        assert!(is_web_link("HTTP://example.com:8080/x?y#z"));
        assert!(!is_web_link("ftp://example.com"));
        assert!(!is_web_link("example.com"));
        assert!(!is_web_link("https://"));
        assert!(!is_web_link("https://exa mple.com"));
        assert!(!is_web_link("https://example.com:port"));
    }
}
