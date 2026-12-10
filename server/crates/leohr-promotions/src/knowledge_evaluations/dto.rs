//! Request and response types of the `KnowledgeEvaluations` slice
//! (C# `Features/KnowledgeEvaluations/KnowledgeEvaluationDto.cs`).

use chrono::NaiveDate;
use leohr_core::entities::{KnowledgeEvaluationOption, KnowledgeEvaluationStatus};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// C# `KnowledgeEvaluationEntity.CommentMaxLength`.
pub const COMMENT_MAX_LENGTH: usize = 1000;
/// C# `KnowledgeEvaluationEntity.LinkMaxLength`.
pub const LINK_MAX_LENGTH: usize = 500;

/// A knowledge evaluation with the names of the employee and the examiner.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeEvaluationDto {
    pub id: i32,
    pub promotion_id: i32,
    pub employee_id: String,
    pub employee_name: String,
    pub requested_date: NaiveDate,
    pub requested_option: KnowledgeEvaluationOption,
    pub comment: Option<String>,
    pub conducted_by_id: Option<String>,
    pub conducted_by_name: Option<String>,
    pub evaluation_date: Option<NaiveDate>,
    pub status: KnowledgeEvaluationStatus,
    pub link: Option<String>,
}

/// The employee's request (`POST …/promotion/{promotionId}`, `PUT …/{id}/request`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RequestKnowledgeEvaluationRequest {
    pub requested_date: NaiveDate,
    pub requested_option: KnowledgeEvaluationOption,
    pub comment: Option<String>,
}

impl Validate for RequestKnowledgeEvaluationRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_length("Comment", self.comment.as_deref(), COMMENT_MAX_LENGTH);
    }
}

/// HR's result (`PATCH /api/knowledge-evaluations/{id}`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateKnowledgeEvaluationRequest {
    pub status: KnowledgeEvaluationStatus,
    pub conducted_by_id: Option<String>,
    pub evaluation_date: Option<NaiveDate>,
    pub link: Option<String>,
}

impl Validate for UpdateKnowledgeEvaluationRequest {
    fn validate(&self, v: &mut Validator) {
        v.max_length("ConductedById", self.conducted_by_id.as_deref(), 100);
        v.max_length("Link", self.link.as_deref(), LINK_MAX_LENGTH);
    }
}
