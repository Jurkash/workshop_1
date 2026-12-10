//! C# `EmployeeHistoryAnalyzer`: Employee API snapshots (oldest first) plus the completed LeoHR promotions → the
//! employee's timeline, newest first.
//!
//! Event dates keep the C# `DateTimeKind` of their source, because System.Text.Json writes them differently: a
//! snapshot timestamp as the API sent it, calendar days and promotion dates without a zone.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use leohr_core::employees::{ApiDateTime, DateTimeKind, EmployeeHistorySnapshot};

use super::text::{contains_ignore_case, eq_ignore_case, starts_with_ignore_case};
use crate::employees::dto::EmployeeHistoryEventDto;

/// A completed LeoHR promotion as the timeline consumes it (C# `CompletedPromotion`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedPromotion {
    /// `reference_date`, or `created_at` for legacy rows without one (UTC).
    pub completed_on: NaiveDateTime,
    pub from_role: String,
    pub to_role: String,
    /// The employee's HR manager when it was sent; `None` if that wasn't stored.
    pub hr_manager: Option<String>,
}

/// C# `HistoryOptions`: the optional changes the viewer chose to see.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryOptions {
    pub show_manager: bool,
    pub show_mentor: bool,
    pub show_employment: bool,
}

// Tuned heuristic, not a documented SLA.
const WINDOW_DAYS: f64 = 30.0;
const TICKS_PER_DAY: f64 = 864_000_000_000.0;
const SENIORITY_LADDER: [&str; 7] = [
    "junior",
    "associate",
    "intermediate",
    "middle",
    "senior",
    "lead",
    "principal",
];

/// A calendar day as C# `DateOnly.ToDateTime(TimeOnly.MinValue)`: midnight, no zone.
pub fn day(date: NaiveDate) -> ApiDateTime {
    ApiDateTime {
        value: date.and_time(NaiveTime::MIN),
        kind: DateTimeKind::Unspecified,
    }
}

/// The timeline of one employee (C# `Analyze`).
pub fn analyze(
    records: &[EmployeeHistorySnapshot],
    promotions: &[CompletedPromotion],
    options: HistoryOptions,
) -> Vec<EmployeeHistoryEventDto> {
    let mut sorted: Vec<&EmployeeHistorySnapshot> = records.iter().collect();
    sorted.sort_by_key(|r| r.timestamp);
    let Some(first) = sorted.first() else {
        let mut events: Vec<EmployeeHistoryEventDto> = promotions.iter().map(promotion_event).collect();
        events.sort_by_key(|e| std::cmp::Reverse(e.date));
        return events;
    };
    let mut timeline = Timeline {
        events: Vec::new(),
        // Suppresses an inferred "Promoted" event when a LeoHR promotion record covers the same move.
        matcher: PromotionMatcher::new(promotions),
    };
    timeline.joined(first);

    let mut left_at: Option<ApiDateTime> = None;
    for pair in sorted.windows(2) {
        let [prev, curr] = pair else { continue };
        let ts = curr.timestamp;
        if prev.active && !curr.active {
            let left = curr.termination_date.map_or(ts, day);
            timeline.push(EmployeeHistoryEventDto::new("Left the company", "left", left));
            left_at = Some(left);
            continue;
        }
        if let Some(left) = left_at
            && !prev.active
            && curr.active
        {
            let rejoined = if ts > left {
                Some(ts)
            } else {
                match (curr.start_date.map(day), curr.full_time_start_date.map(day)) {
                    (Some(start), _) if start > left => Some(start),
                    (_, Some(full_time)) if full_time > left => Some(full_time),
                    _ => None,
                }
            };
            if let Some(at) = rejoined {
                timeline.push(EmployeeHistoryEventDto::new("Rejoined the company", "rejoined", at));
            }
        }
        timeline.grade_change(prev, curr);
        let changes = [
            ("Position", &prev.position, &curr.position, "position", true),
            ("Profile", &prev.profile, &curr.profile, "profile", true),
            (
                "English level",
                &prev.english_level,
                &curr.english_level,
                "english",
                true,
            ),
            ("Location", &prev.location, &curr.location, "location", true),
            (
                "Employment",
                &prev.employment,
                &curr.employment,
                "employment",
                options.show_employment,
            ),
            ("Manager", &prev.manager, &curr.manager, "manager", options.show_manager),
            ("Mentor", &prev.mentor, &curr.mentor, "mentor", options.show_mentor),
        ];
        for (label, before, after, category, shown) in changes {
            if shown {
                timeline.changed(label, before.as_deref(), after.as_deref(), category, ts);
            }
        }
    }

    let mut events = timeline.events;
    events.extend(promotions.iter().map(promotion_event));
    // C# compares with "grade", a category no event has, so only joined/rejoined sort after same-moment events.
    let rank = |e: &EmployeeHistoryEventDto| match e.category.as_str() {
        "joined" | "rejoined" => 2,
        "grade" => 1,
        _ => 0,
    };
    events.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| rank(a).cmp(&rank(b))));
    events
}

/// The history event of one completed LeoHR promotion (C# `PromotionEvent`).
pub fn promotion_event(promotion: &CompletedPromotion) -> EmployeeHistoryEventDto {
    // Same DateTimeKind as the snapshot-derived calendar days, so the client groups them by the same day.
    let date = ApiDateTime {
        value: promotion.completed_on,
        kind: DateTimeKind::Unspecified,
    };
    EmployeeHistoryEventDto {
        hr_manager: promotion.hr_manager.clone(),
        ..EmployeeHistoryEventDto::new(
            format!("Promoted: {} → {}", promotion.from_role, promotion.to_role),
            "promotion",
            date,
        )
    }
}

struct Timeline<'a> {
    events: Vec<EmployeeHistoryEventDto>,
    matcher: PromotionMatcher<'a>,
}

impl Timeline<'_> {
    fn push(&mut self, event: EmployeeHistoryEventDto) {
        self.events.push(event);
    }

    fn joined(&mut self, first: &EmployeeHistorySnapshot) {
        let date = first
            .start_date
            .or(first.full_time_start_date)
            .map_or(first.timestamp, day);
        let mut parts: Vec<String> = Vec::new();
        if first.seniority.is_some() {
            parts.push(seniority_label(
                first.seniority.as_deref(),
                first.seniority_sub_level.as_deref(),
            ));
        }
        for value in [&first.position, &first.profile, &first.location, &first.english_level] {
            if let Some(v) = non_blank(value.as_deref()) {
                parts.push(v.to_owned());
            }
        }
        self.push(EmployeeHistoryEventDto {
            detail: (!parts.is_empty()).then(|| parts.join(" · ")),
            ..EmployeeHistoryEventDto::new("Joined the company", "joined", date)
        });
    }

    fn grade_change(&mut self, prev: &EmployeeHistorySnapshot, curr: &EmployeeHistorySnapshot) {
        let (prev_seniority, curr_seniority) = (prev.seniority.as_deref(), curr.seniority.as_deref());
        let (prev_sub, curr_sub) = (prev.seniority_sub_level.as_deref(), curr.seniority_sub_level.as_deref());
        let (from, to, target) = if curr_seniority != prev_seniority && curr_seniority.is_some() {
            (
                seniority_label(prev_seniority, prev_sub),
                seniority_label(curr_seniority, curr_sub),
                curr_seniority,
            )
        } else if curr_sub != prev_sub
            && curr_sub.is_some()
            && curr_seniority == prev_seniority
            && curr_seniority.is_some()
        {
            (
                seniority_label(curr_seniority, prev_sub),
                seniority_label(curr_seniority, curr_sub),
                curr_sub,
            )
        } else {
            return;
        };
        let (verb, category) = grade_verb(prev.level, curr.level, prev_seniority, curr_seniority);
        if category == "promotion" && self.matcher.try_consume(&curr.timestamp, target) {
            return;
        }
        // The snapshot holds the HR of that moment, if the Employee API returns one; otherwise it stays empty.
        let hr_manager = if category == "promotion" {
            non_blank(curr.hr_manager.as_deref()).map(str::to_owned)
        } else {
            None
        };
        self.push(EmployeeHistoryEventDto {
            hr_manager,
            ..EmployeeHistoryEventDto::new(format!("{verb}: {from} → {to}"), category, curr.timestamp)
        });
    }

    fn changed(&mut self, label: &str, prev: Option<&str>, curr: Option<&str>, category: &str, ts: ApiDateTime) {
        let Some(curr) = non_blank(curr) else { return };
        let description = match non_blank(prev) {
            Some(prev) if eq_ignore_case(prev, curr) => return,
            Some(prev) => format!("{label} changed: {prev} → {curr}"),
            None => format!("{label} set to {curr}"),
        };
        self.push(EmployeeHistoryEventDto::new(description, category, ts));
    }
}

/// `string.IsNullOrWhiteSpace(v) ? null : v.Trim()`.
fn non_blank(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// Index of the seniority keyword found in `text` (C# `LadderRank`, `None` for -1).
fn ladder_rank(text: Option<&str>) -> Option<usize> {
    let text = text?;
    SENIORITY_LADDER.iter().position(|s| contains_ignore_case(text, s))
}

fn grade_verb(
    prev_level: Option<i32>,
    curr_level: Option<i32>,
    prev_seniority: Option<&str>,
    curr_seniority: Option<&str>,
) -> (&'static str, &'static str) {
    if let (Some(prev), Some(curr)) = (prev_level, curr_level) {
        if curr > prev {
            return ("Promoted", "promotion");
        }
        if curr < prev {
            return ("Grade changed", "grade-change");
        }
    }
    match (ladder_rank(prev_seniority), ladder_rank(curr_seniority)) {
        (Some(prev), Some(curr)) if curr < prev => ("Grade changed", "grade-change"),
        _ => ("Promoted", "promotion"),
    }
}

fn seniority_label(seniority: Option<&str>, sub_level: Option<&str>) -> String {
    let Some(sub_level) = sub_level else {
        return seniority.unwrap_or("—").to_owned();
    };
    match seniority {
        Some(s) if starts_with_ignore_case(sub_level, &format!("{s} {s}")) => {
            sub_level.chars().skip(s.chars().count() + 1).collect()
        }
        _ => sub_level.to_owned(),
    }
}

/// `TimeSpan.TotalDays` of a difference, from 100 ns ticks like .NET.
fn total_days(delta: TimeDelta) -> f64 {
    match delta.num_nanoseconds() {
        Some(nanos) => (nanos / 100) as f64 / TICKS_PER_DAY,
        None => delta.num_seconds() as f64 / 86_400.0,
    }
}

/// Matches a snapshot-inferred promotion to a same-seniority LeoHR record within a date window, each record
/// consumed at most once.
struct PromotionMatcher<'a> {
    promotions: &'a [CompletedPromotion],
    consumed: Vec<bool>,
}

impl<'a> PromotionMatcher<'a> {
    fn new(promotions: &'a [CompletedPromotion]) -> Self {
        Self {
            promotions,
            consumed: vec![false; promotions.len()],
        }
    }

    fn try_consume(&mut self, inferred_at: &ApiDateTime, target_seniority: Option<&str>) -> bool {
        let target_rank = ladder_rank(target_seniority);
        let mut best: Option<(usize, f64)> = None;
        for (i, (promotion, consumed)) in self.promotions.iter().zip(&self.consumed).enumerate() {
            if *consumed {
                continue;
            }
            let gap = total_days(inferred_at.value - promotion.completed_on).abs();
            if gap > WINDOW_DAYS {
                continue;
            }
            // When both name a known seniority, require the same one so a Junior→Middle record can't swallow a
            // Middle→Senior snapshot diff (and hide a real promotion).
            let record_rank = ladder_rank(Some(&promotion.to_role));
            if matches!((target_rank, record_rank), (Some(t), Some(r)) if t != r) {
                continue;
            }
            if best.is_none_or(|(_, best_gap)| gap < best_gap) {
                best = Some((i, gap));
            }
        }
        match best.and_then(|(i, _)| self.consumed.get_mut(i)) {
            Some(consumed) => {
                *consumed = true;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
