//! Unit tests of the history analyzer (the fake Employee API has no history, so the snapshot path is tested here).

use chrono::NaiveDate;

use super::*;

fn at(text: &str) -> ApiDateTime {
    ApiDateTime::parse(text).unwrap()
}

fn snapshot(ts: &str, change: impl FnOnce(&mut EmployeeHistorySnapshot)) -> EmployeeHistorySnapshot {
    let mut s = EmployeeHistorySnapshot {
        timestamp: at(ts),
        active: true,
        ..EmployeeHistorySnapshot::default()
    };
    change(&mut s);
    s
}

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn promotion(completed_on: &str, to_role: &str) -> CompletedPromotion {
    CompletedPromotion {
        completed_on: at(completed_on).value,
        from_role: "Junior".to_owned(),
        to_role: to_role.to_owned(),
        hr_manager: Some("Hr Person".to_owned()),
    }
}

fn descriptions(events: &[EmployeeHistoryEventDto]) -> Vec<&str> {
    events.iter().map(|e| e.description.as_str()).collect()
}

fn json_date(event: &EmployeeHistoryEventDto) -> serde_json::Value {
    serde_json::to_value(event.date).unwrap()
}

#[test]
fn joined_left_and_rejoined_newest_first() {
    let records = [
        snapshot("2020-01-10T08:00:00Z", |s| {
            s.start_date = Some(date("2020-01-06"));
            s.seniority = Some("Junior".into());
            s.position = Some(" Developer ".into());
            s.location = Some("Lviv".into());
        }),
        snapshot("2021-05-01T08:00:00Z", |s| {
            s.active = false;
            s.termination_date = Some(date("2021-04-30"));
        }),
        snapshot("2022-02-01T08:00:00Z", |_| {}),
    ];

    let events = analyze(&records, &[], HistoryOptions::default());

    assert_eq!(
        descriptions(&events),
        ["Rejoined the company", "Left the company", "Joined the company"]
    );
    assert_eq!(events[2].detail.as_deref(), Some("Junior · Developer · Lviv"));
    assert_eq!(json_date(&events[2]), "2020-01-06T00:00:00");
    assert_eq!(json_date(&events[1]), "2021-04-30T00:00:00");
    assert_eq!(json_date(&events[0]), "2022-02-01T08:00:00Z");
}

#[test]
fn a_rejoin_before_the_leave_date_falls_back_to_the_start_date() {
    let records = [
        snapshot("2020-01-01T00:00:00Z", |_| {}),
        snapshot("2021-01-01T00:00:00Z", |s| {
            s.active = false;
            s.termination_date = Some(date("2021-06-30"));
        }),
        snapshot("2021-03-01T00:00:00Z", |s| s.start_date = Some(date("2021-07-05"))),
    ];

    let events = analyze(&records, &[], HistoryOptions::default());

    assert_eq!(events[0].description, "Rejoined the company");
    assert_eq!(json_date(&events[0]), "2021-07-05T00:00:00");
}

#[test]
fn a_level_increase_is_a_promotion_unless_a_leohr_record_covers_it() {
    let records = [
        snapshot("2023-01-01T00:00:00Z", |s| {
            s.seniority = Some("Junior".into());
            s.level = Some(1);
        }),
        snapshot("2023-06-10T00:00:00Z", |s| {
            s.seniority = Some("Middle".into());
            s.level = Some(2);
        }),
        snapshot("2024-06-10T00:00:00Z", |s| {
            s.seniority = Some("Senior".into());
            s.level = Some(3);
            s.hr_manager = Some(" Snapshot Hr ".into());
        }),
    ];
    // Covers the Junior → Middle move (12 days apart); a Middle record can't swallow the Middle → Senior diff.
    let promotions = [promotion("2023-05-29T10:00:00Z", "Middle")];

    let events = analyze(&records, &promotions, HistoryOptions::default());

    assert_eq!(
        descriptions(&events),
        [
            "Promoted: Middle → Senior",
            "Promoted: Junior → Middle",
            "Joined the company"
        ]
    );
    assert_eq!(events[0].category, "promotion");
    assert_eq!(events[0].hr_manager.as_deref(), Some("Snapshot Hr"));
    // The LeoHR record: no zone, its own HR manager.
    assert_eq!(json_date(&events[1]), "2023-05-29T10:00:00");
    assert_eq!(events[1].hr_manager.as_deref(), Some("Hr Person"));
}

#[test]
fn a_promotion_record_outside_the_window_does_not_hide_the_snapshot_promotion() {
    let records = [
        snapshot("2023-01-01T00:00:00Z", |s| s.seniority = Some("Junior".into())),
        snapshot("2023-06-10T00:00:00Z", |s| s.seniority = Some("Middle".into())),
    ];
    let promotions = [promotion("2023-05-10T23:59:59Z", "Middle")];

    let events = analyze(&records, &promotions, HistoryOptions::default());

    assert_eq!(
        descriptions(&events),
        [
            "Promoted: Junior → Middle",
            "Promoted: Junior → Middle",
            "Joined the company"
        ]
    );
}

#[test]
fn a_lower_rank_is_a_grade_change_and_a_sub_level_label_drops_the_repeated_seniority() {
    let records = [
        snapshot("2023-01-01T00:00:00Z", |s| {
            s.seniority = Some("Senior".into());
            s.hr_manager = Some("Hr".into());
        }),
        snapshot("2023-03-01T00:00:00Z", |s| {
            s.seniority = Some("Middle".into());
            s.hr_manager = Some("Hr".into());
        }),
        snapshot("2023-05-01T00:00:00Z", |s| {
            s.seniority = Some("Middle".into());
            s.seniority_sub_level = Some("Middle Middle Strong".into());
        }),
    ];

    let events = analyze(&records, &[], HistoryOptions::default());

    assert_eq!(
        descriptions(&events),
        [
            "Promoted: Middle → Middle Strong",
            "Grade changed: Senior → Middle",
            "Joined the company"
        ]
    );
    assert_eq!(events[1].category, "grade-change");
    assert_eq!(events[1].hr_manager, None);
}

#[test]
fn optional_changes_follow_the_viewer_settings() {
    let records = [
        snapshot("2023-01-01T00:00:00Z", |s| {
            s.manager = Some("Old Manager".into());
            s.english_level = Some("B1".into());
        }),
        snapshot("2023-02-01T00:00:00Z", |s| {
            s.manager = Some("New Manager".into());
            s.mentor = Some("Mentor".into());
            s.english_level = Some("b1 ".into());
            s.profile = Some("Backend".into());
        }),
    ];

    let hidden = analyze(&records, &[], HistoryOptions::default());
    let shown = analyze(
        &records,
        &[],
        HistoryOptions {
            show_manager: true,
            show_mentor: true,
            show_employment: true,
        },
    );

    assert_eq!(descriptions(&hidden), ["Profile set to Backend", "Joined the company"]);
    assert_eq!(
        descriptions(&shown),
        [
            "Profile set to Backend",
            "Manager changed: Old Manager → New Manager",
            "Mentor set to Mentor",
            "Joined the company"
        ]
    );
}

#[test]
fn without_snapshots_only_the_promotions_are_listed_newest_first() {
    let promotions = [
        promotion("2022-01-01T00:00:00Z", "Middle"),
        promotion("2024-01-01T00:00:00Z", "Senior"),
    ];

    let events = analyze(&[], &promotions, HistoryOptions::default());

    assert_eq!(
        descriptions(&events),
        ["Promoted: Junior → Senior", "Promoted: Junior → Middle"]
    );
}
