//! C# `PromotionRules`, `CarryOverCalculator` and the English-level resolution of `PromotionMapper`: pure rules,
//! no I/O.

use std::collections::HashSet;

use chrono::{DateTime, Months, NaiveDate, Utc};
use leohr_core::entities::{
    ActivityEntity, ActivityPeriod, EmployeeActivityEntity, EmployeeActivityStatus, EnglishLevel, KeRequirement,
    PromotionEntity, PromotionStatus,
};
use leohr_core::promotions::PromotionCriteriaDto;

use super::messages::labels;

/// An employee activity with the catalogue activity it records (C# `EmployeeActivityEntity` + `.Activity`).
#[derive(Debug, Clone)]
pub struct LoadedActivity {
    pub record: EmployeeActivityEntity,
    pub activity: ActivityEntity,
}

/// C# `NeedsCriteriaVerification`: sent promotions are history, so the one automatic check never touches them.
pub fn needs_criteria_verification(promotion: &PromotionEntity) -> bool {
    promotion.criteria_verified_at.is_none() && promotion.status != PromotionStatus::Sent
}

/// C# `GetValidApprovedActivities`.
pub fn valid_approved(
    activities: &[LoadedActivity],
    ref_date: DateTime<Utc>,
    level_start: Option<DateTime<Utc>>,
) -> Vec<&LoadedActivity> {
    activities
        .iter()
        .filter(|a| {
            a.record.status == EmployeeActivityStatus::Approved
                && passes_window(
                    a.activity.within_period,
                    a.record.accomplished_on,
                    ref_date,
                    level_start,
                )
        })
        .collect()
}

/// C# `PassesWindow`: whether an activity done on `accomplished_on` still counts at `ref_date`.
pub fn passes_window(
    period: ActivityPeriod,
    accomplished_on: Option<NaiveDate>,
    ref_date: DateTime<Utc>,
    level_start: Option<DateTime<Utc>>,
) -> bool {
    let Some(date) = accomplished_on else {
        return period == ActivityPeriod::OverallActive;
    };
    let months_back = |n: u32| ref_date.date_naive().checked_sub_months(Months::new(n));
    match period {
        ActivityPeriod::SixMonths => months_back(6).is_none_or(|from| date >= from),
        ActivityPeriod::TwelveMonths => months_back(12).is_none_or(|from| date >= from),
        ActivityPeriod::OverallActive => true,
        ActivityPeriod::OverallInLevel => level_start.is_none_or(|start| date >= start.date_naive()),
    }
}

/// C# `LifetimeRank`: longer-lived points are carried over first.
pub fn lifetime_rank(period: ActivityPeriod) -> i32 {
    match period {
        ActivityPeriod::OverallActive => 3,
        ActivityPeriod::TwelveMonths => 2,
        ActivityPeriod::SixMonths => 1,
        ActivityPeriod::OverallInLevel => 0,
    }
}

/// C# `MergeCriteria`: promoting across several levels takes every level's requirements — points add up, and a
/// requirement repeated across levels counts once at its highest value. `levels` run lowest to highest.
pub fn merge_criteria(levels: Vec<PromotionCriteriaDto>) -> Option<PromotionCriteriaDto> {
    let mut merged = levels.last()?.clone();
    merged.work_experience_from_months = levels.iter().filter_map(|l| l.work_experience_from_months).max();
    merged.work_experience_to_months = levels.iter().filter_map(|l| l.work_experience_to_months).max();
    merged.required_experience = levels
        .iter()
        .filter_map(|l| l.required_experience.clone())
        .rfind(|s| !s.trim().is_empty());
    merged.english_level = levels
        .iter()
        .map(|l| EnglishLevel::from_name(&l.english_level).unwrap_or_default())
        .max()
        .unwrap_or_default()
        .as_str()
        .to_owned();
    merged.ke_required = levels
        .iter()
        .map(|l| KeRequirement::from_name(&l.ke_required).unwrap_or_default())
        .max()
        .unwrap_or_default()
        .as_str()
        .to_owned();
    merged.activities_score = levels
        .iter()
        .any(|l| l.activities_score.is_some())
        .then(|| levels.iter().map(|l| l.activities_score.unwrap_or(0)).sum());
    let mut seen = HashSet::new();
    merged.required_activities = levels
        .iter()
        .flat_map(|l| l.required_activities.iter())
        .filter(|a| seen.insert(a.id))
        .cloned()
        .collect();
    Some(merged)
}

/// C# `RequiredCriteriaLabels`: the labels that must be resolved before the promotion is ready.
pub fn required_criteria_labels(criteria: &PromotionCriteriaDto) -> Vec<String> {
    let mut required = Vec::new();
    if criteria.work_experience_from_months.is_some() || criteria.work_experience_to_months.is_some() {
        required.push(labels::WORK_EXPERIENCE.to_owned());
    }
    if has_value(criteria.required_experience.as_deref()) {
        required.push(labels::REQUIRED_EXPERIENCE.to_owned());
    }
    required.push(labels::ENGLISH_LEVEL.to_owned());
    if has_value(Some(&criteria.ke_required)) {
        required.push(labels::KE_REQUIRED.to_owned());
    }
    let several = criteria.required_activities.len() > 1;
    required.extend(
        criteria
            .required_activities
            .iter()
            .filter(|a| has_value(Some(&a.name)))
            .map(|a| {
                if several {
                    format!("{}: {}", labels::REQUIRED_ACHIEVEMENT, a.name)
                } else {
                    labels::REQUIRED_ACHIEVEMENT.to_owned()
                }
            }),
    );
    if criteria.activities_score.is_some() {
        required.push(labels::ACTIVITY_SCORE.to_owned());
    }
    required
}

/// C# `AllCriteriaMet`: every required label is ticked or marked by hand.
pub fn all_criteria_met(criteria: &PromotionCriteriaDto, promotion: &PromotionEntity) -> bool {
    let resolved: HashSet<&str> = promotion
        .approved_criteria_labels
        .0
        .iter()
        .map(String::as_str)
        .chain(promotion.criteria_overrides.0.iter().map(|o| o.label.as_str()))
        .collect();
    required_criteria_labels(criteria)
        .iter()
        .all(|l| resolved.contains(l.as_str()))
}

/// C# `SyncStatus`: `Ready` exactly when every criterion is met; `Sent` is final.
pub fn sync_status(promotion: &mut PromotionEntity, criteria: &PromotionCriteriaDto) {
    if promotion.status == PromotionStatus::Sent {
        return;
    }
    promotion.status = if all_criteria_met(criteria, promotion) {
        PromotionStatus::Ready
    } else {
        PromotionStatus::InProgress
    };
}

/// C# `EvaluateCriteria`, keeping the order a .NET `HashSet` built from `existing` would enumerate in.
pub fn evaluate_criteria(
    existing: &[String],
    criteria: &PromotionCriteriaDto,
    approved_points: i32,
    english_level: Option<EnglishLevel>,
) -> Vec<String> {
    let mut result: Vec<String> = Vec::with_capacity(existing.len() + 2);
    for label in existing {
        if !result.contains(label) {
            result.push(label.clone());
        }
    }
    let add = |result: &mut Vec<String>, label: &str| {
        if !result.iter().any(|l| l == label) {
            result.push(label.to_owned());
        }
    };
    // A tick HR set by hand must survive an automatic evaluation.
    if meets_english(criteria, english_level) {
        add(&mut result, labels::ENGLISH_LEVEL);
    }
    if criteria.activities_score.is_none_or(|score| approved_points >= score) {
        add(&mut result, labels::ACTIVITY_SCORE);
    } else {
        result.retain(|l| l != labels::ACTIVITY_SCORE);
    }
    result
}

/// C# `CarryOverCalculator.SelectCarryOver`: the surplus, taken from the longest-lived, biggest activities first.
pub fn select_carry_over(
    surplus: i32,
    valid_approved: &[&LoadedActivity],
    required_activity_ids: &[i32],
) -> Vec<(EmployeeActivityEntity, i32)> {
    let mut candidates: Vec<&LoadedActivity> = valid_approved
        .iter()
        .copied()
        .filter(|a| {
            a.activity.is_active
                && a.record.points_snapshot.unwrap_or(0) > 0
                && !required_activity_ids.contains(&a.record.activity_id)
        })
        .collect();
    candidates.sort_by(|a, b| {
        lifetime_rank(b.activity.within_period)
            .cmp(&lifetime_rank(a.activity.within_period))
            .then(
                b.record
                    .points_snapshot
                    .unwrap_or(0)
                    .cmp(&a.record.points_snapshot.unwrap_or(0)),
            )
    });
    let mut carried = Vec::new();
    let mut accumulated = 0;
    for source in candidates {
        let remaining = surplus - accumulated;
        if remaining <= 0 {
            break;
        }
        let points = source.record.points_snapshot.unwrap_or(0).min(remaining);
        carried.push((source.record.clone(), points));
        accumulated += points;
    }
    carried
}

/// C# `PromotionMapper.ResolveEnglishLevelEnum`: the Employee API's free-text English level as a level.
pub fn resolve_english_level(raw: Option<&str>) -> Option<EnglishLevel> {
    let raw = raw.filter(|r| !r.trim().is_empty())?;
    if let Some(exact) = exact_english_level(raw.trim()) {
        return Some(exact);
    }
    let normalized: String = raw
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic() || *c == ' ')
        .collect();
    let compact = normalized.replace(' ', "");
    if compact.contains("proficien") || compact.contains("advanced") {
        return Some(EnglishLevel::Advanced);
    }
    if compact.contains("upperintermediate") {
        return Some(EnglishLevel::UpperIntermediate);
    }
    if compact.contains("preintermediate") || compact.contains("beginner") || compact.contains("elementary") {
        return None;
    }
    if compact.contains("intermediate") {
        return Some(if normalized.contains("strong") {
            EnglishLevel::IntermediateStrong
        } else if normalized.contains("low") {
            EnglishLevel::IntermediateLow
        } else {
            EnglishLevel::Intermediate
        });
    }
    None
}

fn exact_english_level(value: &str) -> Option<EnglishLevel> {
    const MAP: &[(&str, EnglishLevel)] = &[
        ("IntermediateLow", EnglishLevel::IntermediateLow),
        ("Intermediate Low", EnglishLevel::IntermediateLow),
        ("IntLow", EnglishLevel::IntermediateLow),
        ("Intermediate", EnglishLevel::Intermediate),
        ("Int", EnglishLevel::Intermediate),
        ("IntermediateStrong", EnglishLevel::IntermediateStrong),
        ("Intermediate Strong", EnglishLevel::IntermediateStrong),
        ("IntStrong", EnglishLevel::IntermediateStrong),
        ("UpperIntermediate", EnglishLevel::UpperIntermediate),
        ("Upper Intermediate", EnglishLevel::UpperIntermediate),
        ("UpperInt", EnglishLevel::UpperIntermediate),
        ("Advanced", EnglishLevel::Advanced),
    ];
    MAP.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(value))
        .map(|(_, level)| *level)
}

fn has_value(value: Option<&str>) -> bool {
    let trimmed = value.unwrap_or_default().trim().to_lowercase();
    !matches!(trimmed.as_str(), "" | "—" | "none" | "-")
}

fn meets_english(criteria: &PromotionCriteriaDto, english_level: Option<EnglishLevel>) -> bool {
    match (english_level, EnglishLevel::from_name(&criteria.english_level)) {
        (Some(actual), Some(required)) => actual.ordinal() >= required.ordinal(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_levels_resolve_from_free_text() {
        assert_eq!(resolve_english_level(Some("advanced")), Some(EnglishLevel::Advanced));
        assert_eq!(
            resolve_english_level(Some("B2 Upper-Intermediate")),
            Some(EnglishLevel::UpperIntermediate)
        );
        assert_eq!(
            resolve_english_level(Some("Intermediate (strong)")),
            Some(EnglishLevel::IntermediateStrong)
        );
        assert_eq!(resolve_english_level(Some("Pre-Intermediate")), None);
        assert_eq!(resolve_english_level(Some(" ")), None);
    }

    #[test]
    fn windows_count_back_whole_months() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let day = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        let reference = at("2026-08-31T10:00:00Z");
        assert!(passes_window(
            ActivityPeriod::SixMonths,
            day("2026-02-28"),
            reference,
            None
        ));
        assert!(!passes_window(
            ActivityPeriod::SixMonths,
            day("2026-02-27"),
            reference,
            None
        ));
        assert!(passes_window(ActivityPeriod::OverallActive, None, reference, None));
        assert!(!passes_window(ActivityPeriod::TwelveMonths, None, reference, None));
        let start = Some(at("2026-05-01T23:00:00Z"));
        assert!(!passes_window(
            ActivityPeriod::OverallInLevel,
            day("2026-04-30"),
            reference,
            start
        ));
    }
}
