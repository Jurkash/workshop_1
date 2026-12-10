//! C# `PromotionMapper`: entity and query rows → response DTOs.

use chrono::{DateTime, Utc};
use leohr_core::employees::EmployeeRef;
use leohr_core::entities::{
    ActivityEntity, EmployeeActivityEntity, EmployeeActivityStatus, KnowledgeEvaluationStatus, PromotionEntity,
    PromotionStatus,
};
use leohr_core::promotions::PromotionCriteriaDto;

use super::rules::{self, LoadedActivity};
use crate::promotions::dto::{
    CriterionOverrideDto, PromotionActivityDto, PromotionDetailDto, PromotionDto, PromotionHistoryItem,
};

/// C# `ToSummaryDto`.
pub fn summary(p: &PromotionEntity, emp: Option<&EmployeeRef>) -> PromotionDto {
    PromotionDto {
        id: p.id,
        employee_id: p.employee_id.clone(),
        first_name: emp.map(|e| e.first_name.clone()).unwrap_or_default(),
        last_name: emp.map(|e| e.last_name.clone()).unwrap_or_default(),
        from_role: p.from_role.clone(),
        to_role: p.to_role.clone(),
        status: p.status,
        has_pending_activities: false,
        sent_at: None,
    }
}

/// C# `MapActivity`.
pub fn activity(record: &EmployeeActivityEntity, activity: &ActivityEntity) -> PromotionActivityDto {
    PromotionActivityDto {
        employee_activity_id: record.id,
        activity_id: record.activity_id,
        category: activity.category.as_str().to_owned(),
        name: activity.name.clone(),
        within_period: activity.within_period.as_str().to_owned(),
        points_snapshot: record.points_snapshot.unwrap_or(activity.points),
        note: record.note.clone(),
        accomplished_on: record.accomplished_on,
        added_at: record.created_at,
        status: record.status,
        created_by_id: record.created_by_id.clone(),
        is_carried_over: record.carried_from_promotion_id.is_some(),
    }
}

/// C# `ActivityBuckets`: approved (valid in the window), planned and self-reported (in the window) activities.
pub struct ActivityBuckets {
    pub approved: Vec<PromotionActivityDto>,
    pub planned: Vec<PromotionActivityDto>,
    pub self_reported: Vec<PromotionActivityDto>,
}

/// C# `BuildActivityBuckets`.
pub fn buckets(
    activities: &[LoadedActivity],
    ref_date: DateTime<Utc>,
    level_start: Option<DateTime<Utc>>,
) -> ActivityBuckets {
    let map = |a: &LoadedActivity| activity(&a.record, &a.activity);
    ActivityBuckets {
        approved: rules::valid_approved(activities, ref_date, level_start)
            .into_iter()
            .map(map)
            .collect(),
        planned: activities
            .iter()
            .filter(|a| a.record.status == EmployeeActivityStatus::Planned)
            .map(map)
            .collect(),
        self_reported: activities
            .iter()
            .filter(|a| {
                a.record.status == EmployeeActivityStatus::SelfReported
                    && rules::passes_window(
                        a.activity.within_period,
                        a.record.accomplished_on,
                        ref_date,
                        level_start,
                    )
            })
            .map(map)
            .collect(),
    }
}

/// Everything [`detail`] shows besides the promotion itself.
pub struct DetailParts {
    pub emp: Option<EmployeeRef>,
    pub criteria: Option<PromotionCriteriaDto>,
    pub buckets: ActivityBuckets,
    pub history: Vec<PromotionHistoryItem>,
    pub holder: Option<EmployeeRef>,
    pub target_levels: Vec<String>,
    pub ke_status: Option<KnowledgeEvaluationStatus>,
}

/// C# `BuildDetailDto`.
pub fn detail(promotion: &PromotionEntity, parts: DetailParts) -> PromotionDetailDto {
    let DetailParts {
        emp,
        criteria,
        buckets,
        history,
        holder,
        target_levels,
        ke_status,
    } = parts;
    let emp = emp.as_ref();
    PromotionDetailDto {
        id: promotion.id,
        employee_id: promotion.employee_id.clone(),
        first_name: emp.map(|e| e.first_name.clone()).unwrap_or_default(),
        last_name: emp.map(|e| e.last_name.clone()).unwrap_or_default(),
        from_role: promotion.from_role.clone(),
        to_role: promotion.to_role.clone(),
        status: promotion.status,
        technology: promotion.technology.as_str().to_owned(),
        created_at: promotion.created_at,
        points_achieved: buckets.approved.iter().map(|a| a.points_snapshot).sum(),
        points_planned: buckets.planned.iter().map(|a| a.points_snapshot).sum(),
        points_required: criteria.as_ref().and_then(|c| c.activities_score),
        activities: buckets.approved,
        planned_activities: buckets.planned,
        self_reported_activities: buckets.self_reported,
        promotion_holder_id: promotion.promotion_holder_id.clone(),
        promotion_history: history,
        approved_criteria_labels: promotion.approved_criteria_labels.0.clone(),
        employee_english_level: rules::resolve_english_level(emp.and_then(|e| e.english_level.as_deref()))
            .map(|l| l.as_str().to_owned()),
        promotion_holder_name: holder.as_ref().map(EmployeeRef::display_name),
        needs_criteria_verification: criteria.is_some() && rules::needs_criteria_verification(promotion),
        hr_manager: emp.and_then(|e| e.hr_manager.clone()),
        target_levels,
        sent_at: (promotion.status == PromotionStatus::Sent)
            .then(|| promotion.reference_date.unwrap_or(promotion.created_at)),
        exception_note: promotion.exception_note.clone(),
        criteria_overrides: promotion
            .criteria_overrides
            .0
            .iter()
            .map(|o| CriterionOverrideDto {
                label: o.label.clone(),
                text: o.text.clone(),
            })
            .collect(),
        required_criteria_labels: criteria
            .as_ref()
            .map(rules::required_criteria_labels)
            .unwrap_or_default(),
        hr_manager_id: emp.and_then(|e| e.hr_manager_id.clone()),
        ke_status,
        criteria,
    }
}
