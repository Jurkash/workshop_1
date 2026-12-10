//! Creating and reading flows: task generation (anchors, weekend shift, AllHires vs Optional, copied values),
//! the flow DTO, validation and business rules, access.

mod common;

use chrono::{Datelike, Months, NaiveDate, Weekday};
use common::*;
use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

fn day(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn next_monday(from: NaiveDate) -> NaiveDate {
    let mut date = from;
    while date.weekday() != Weekday::Mon {
        date = plus_days(date, 1);
    }
    date
}

fn weekday_shift(date: NaiveDate) -> NaiveDate {
    match date.weekday() {
        Weekday::Sat => plus_days(date, -1),
        Weekday::Sun => plus_days(date, 1),
        _ => date,
    }
}

fn task_titled<'a>(flow: &'a Value, title: &str) -> &'a Value {
    tasks(flow)
        .iter()
        .find(|t| t["title"] == title)
        .unwrap_or_else(|| panic!("task {title} in {flow}"))
}

async fn probation_months(app: &TestApp) -> u32 {
    let months = sqlx::query_scalar!("SELECT probation_months FROM onboarding_settings ORDER BY id LIMIT 1")
        .fetch_one(app.db())
        .await
        .unwrap();
    u32::try_from(months).unwrap()
}

fn spec(offset: i32, direction: &'static str, anchor: &'static str) -> TemplateSpec {
    TemplateSpec {
        offset,
        direction,
        anchor,
        ..TemplateSpec::for_role(Some("hr_assistant"))
    }
}

#[tokio::test]
async fn due_dates_follow_the_anchor_and_move_off_weekends() {
    let _serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let before_saturday = create_template(app.db(), &spec(2, "Before", "StartDate")).await;
    let after_saturday = create_template(app.db(), &spec(5, "After", "StartDate")).await;
    let after_sunday = create_template(app.db(), &spec(6, "After", "StartDate")).await;
    let end_of_probation = create_template(app.db(), &spec(0, "After", "EndOfProbation")).await;
    let before_probation = create_template(app.db(), &spec(7, "Before", "EndOfProbation")).await;
    let ids: Vec<i32> = [
        &before_saturday,
        &after_saturday,
        &after_sunday,
        &end_of_probation,
        &before_probation,
    ]
    .iter()
    .map(|t| t.id)
    .collect();
    let type_id = create_type_of(app.db(), &ids).await;
    let start_date = next_monday(plus_days(today(), 14));

    let flow = create_flow(&app, &admin, type_id, &responsible.id, start_date).await;

    let probation_end = start_date + Months::new(probation_months(&app).await);
    let due = |t: &SeededTemplate| task_titled(&flow, &t.title)["dueDate"].clone();
    assert_eq!(due(&before_saturday), day(plus_days(start_date, -3)));
    assert_eq!(due(&after_saturday), day(plus_days(start_date, 4)));
    assert_eq!(due(&after_sunday), day(plus_days(start_date, 7)));
    assert_eq!(due(&end_of_probation), day(weekday_shift(probation_end)));
    assert_eq!(due(&before_probation), day(weekday_shift(plus_days(probation_end, -7))));
    assert_eq!(flow["probationReviewDate"], day(probation_end));
    let order: Vec<String> = tasks(&flow)
        .iter()
        .map(|t| t["dueDate"].as_str().unwrap().to_owned())
        .collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted, "tasks of one phase are ordered by due date");
    let probation_task = task_titled(&flow, &end_of_probation.title);
    assert_eq!(probation_task["dueAnchor"], "EndOfProbation");
    assert_eq!(probation_task["dueDirection"], "After");
    assert_eq!(probation_task["dueOffsetDays"], 0);
}

#[tokio::test]
async fn only_enabled_active_templates_apply_and_optional_ones_only_when_picked() {
    let _serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let all_hires = create_template(app.db(), &TemplateSpec::for_role(None)).await;
    let optional = |_| TemplateSpec {
        applies_to: "Optional",
        ..TemplateSpec::for_role(None)
    };
    let picked = create_template(app.db(), &optional(1)).await;
    let not_picked = create_template(app.db(), &optional(2)).await;
    let disabled = create_template(app.db(), &TemplateSpec::for_role(None)).await;
    let inactive = create_template(
        app.db(),
        &TemplateSpec {
            active: false,
            ..TemplateSpec::for_role(None)
        },
    )
    .await;
    let type_id = create_type(
        app.db(),
        &[
            (all_hires.id, true),
            (picked.id, true),
            (not_picked.id, true),
            (disabled.id, false),
            (inactive.id, true),
        ],
    )
    .await;
    let mut body = flow_request(type_id, &responsible.id, plus_days(today(), 10));

    body["optionalTemplateIds"] = json!([picked.id]);
    let created = post_flow(&app, &admin, &body).await;
    body["optionalTemplateIds"] = json!([disabled.id]);
    let disabled_pick = post_flow(&app, &admin, &body).await;
    body["optionalTemplateIds"] = json!([all_hires.id]);
    let all_hires_pick = post_flow(&app, &admin, &body).await;

    assert_eq!(created.status(), 200, "{}", created.text());
    let flow = created.json_value();
    let mut titles: Vec<&str> = tasks(&flow).iter().map(|t| t["title"].as_str().unwrap()).collect();
    titles.sort_unstable();
    let mut expected = [all_hires.title.as_str(), picked.title.as_str()];
    expected.sort_unstable();
    assert_eq!(titles, expected);
    for response in [disabled_pick, all_hires_pick] {
        assert_eq!(response.status(), 400);
        let body = response.json_value();
        assert_eq!(
            body["errors"][0]["errorMessage"],
            "Optional tasks must be optional templates of the selected type."
        );
        assert_eq!(body["errors"][0]["propertyName"], "optionalTemplateIds");
    }
}

#[tokio::test]
async fn a_flow_copies_template_values_and_derives_its_status() {
    let _serial = serial().await;
    let app = start().await;
    let admin_person = app.employees.add();
    let admin = TestUser::onboarding_admin(admin_person.id.clone());
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    clear_role_defaults(app.db()).await;
    let with_fields = create_template(
        app.db(),
        &TemplateSpec {
            phase: "BeforeFirstDay",
            description: Some("Prepare the laptop"),
            fields: vec![
                FieldSpec::Note("Serial number"),
                FieldSpec::Checklist("Steps", vec!["Unbox", "Install"]),
            ],
            ..TemplateSpec::for_role(Some("hr_assistant"))
        },
    )
    .await;
    let unassigned = create_template(
        app.db(),
        &TemplateSpec {
            phase: "FirstWeek",
            ..TemplateSpec::for_role(Some("office_manager"))
        },
    )
    .await;
    let type_id = create_type_of(app.db(), &[unassigned.id, with_fields.id]).await;
    let start_date = plus_days(today(), 20);
    let mut body = flow_request(type_id, &responsible.id, start_date);
    body["fullName"] = json!("  Jane Newcomer  ");
    body["position"] = json!("  Developer  ");
    body["level"] = json!("Junior");
    body["employmentType"] = json!("PartTime");

    let response = post_flow(&app, &admin, &body).await;

    assert_eq!(response.status(), 200, "{}", response.text());
    let flow = response.json_value();
    assert_eq!(flow["fullName"], "Jane Newcomer");
    assert_eq!(flow["position"], "Developer");
    assert_eq!(flow["level"], "Junior");
    assert_eq!(flow["employmentType"], "PartTime");
    assert_eq!(flow["startDate"], day(start_date));
    assert_eq!(flow["onboardingTypeId"], type_id);
    assert!(flow["onboardingTypeName"].as_str().unwrap().starts_with("Test type"));
    assert_eq!(flow["onboardingTypeIsArchived"], false);
    assert_eq!(flow["responsiblePersonId"], responsible.id.as_str());
    assert_eq!(flow["responsiblePersonName"], responsible.full_name.as_str());
    assert_eq!(flow["responsiblePersonRoleName"], RESPONSIBLE_POSITION);
    assert_eq!(flow["createdById"], admin_person.id.as_str());
    assert_eq!(flow["createdByName"], admin_person.full_name.as_str());
    assert_eq!(flow["status"], "CreatedUnresolved");
    assert_eq!(flow["unassignedTaskCount"], 1);
    assert!(flow["completedAt"].is_null());
    assert_eq!(flow["warnings"], json!([]));

    let first = &tasks(&flow)[0];
    assert_eq!(first["title"], with_fields.title.as_str(), "BeforeFirstDay comes first");
    assert_eq!(first["description"], "Prepare the laptop");
    assert_eq!(first["phase"], "BeforeFirstDay");
    assert_eq!(first["milestoneName"], "Preboarding");
    assert_eq!(first["responsibleRoleName"], "HR Assistant");
    assert_eq!(first["assigneeName"], responsible.full_name.as_str());
    assert_eq!(first["hasFields"], true);
    let second = &tasks(&flow)[1];
    assert_eq!(second["phase"], "FirstWeek");
    assert_eq!(second["hasFields"], false);
    assert!(second["assigneeId"].is_null() && second["assigneeName"].is_null());

    let read = get_flow(&app, &admin, id_of(&flow)).await;
    assert_eq!(read, flow, "the created flow reads back the same");
}

#[tokio::test]
async fn an_invalid_body_is_a_validation_problem() {
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);

    let response = post_flow(&app, &admin, &json!({ "position": "x".repeat(201) })).await;

    assert_eq!(response.status(), 400);
    let errors = &response.json_value()["errors"];
    assert_eq!(errors["FullName"][0], "The FullName field is required.");
    assert_eq!(
        errors["Position"][0],
        "The field Position must be a string or array type with a maximum length of '200'."
    );
    assert_eq!(
        errors["ResponsiblePersonId"][0],
        "The ResponsiblePersonId field is required."
    );
    assert_eq!(
        errors["OnboardingTypeId"][0],
        "The field OnboardingTypeId must be between 1 and 2147483647."
    );
}

#[tokio::test]
async fn business_rules_reject_a_flow() {
    let _serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let office_manager = add_with_position(&app, OFFICE_MANAGER);
    let template = create_template(app.db(), &TemplateSpec::for_role(None)).await;
    let type_id = create_type_of(app.db(), &[template.id]).await;
    let archived_type = create_type_of(app.db(), &[template.id]).await;
    archive_type(app.db(), archived_type).await;
    let only_optional = create_template(
        app.db(),
        &TemplateSpec {
            applies_to: "Optional",
            ..TemplateSpec::for_role(None)
        },
    )
    .await;
    let empty_type = create_type_of(app.db(), &[only_optional.id]).await;
    let start_date = plus_days(today(), 10);
    let request = |type_id: i32, responsible_id: &str| flow_request(type_id, responsible_id, start_date);
    let mut too_late = request(type_id, &responsible.id);
    too_late["startDate"] = json!(day(plus_days(today(), 400)));
    let mut new_hire_is_responsible = request(type_id, &responsible.id);
    new_hire_is_responsible["fullName"] = json!(format!(" {} ", responsible.full_name.to_uppercase()));

    let cases = [
        (too_late, "Start date must be within one year of today.", "startDate"),
        (
            request(type_id, "unknown-person"),
            "Responsible person was not found.",
            "responsiblePersonId",
        ),
        (
            request(type_id, &office_manager.id),
            "Responsible person must hold one of the allowed positions and cannot be the new hire.",
            "responsiblePersonId",
        ),
        (
            new_hire_is_responsible,
            "Responsible person must hold one of the allowed positions and cannot be the new hire.",
            "responsiblePersonId",
        ),
        (
            request(i32::MAX, &responsible.id),
            "Onboarding type was not found.",
            "onboardingTypeId",
        ),
        (
            request(archived_type, &responsible.id),
            "An archived onboarding type can't be used for a new flow.",
            "onboardingTypeId",
        ),
        (
            request(empty_type, &responsible.id),
            "A flow needs at least one task.",
            "optionalTemplateIds",
        ),
    ];
    for (body, message, property) in cases {
        let response = post_flow(&app, &admin, &body).await;
        assert_eq!(response.status(), 400, "{message}: {}", response.text());
        let errors = &response.json_value()["errors"];
        assert_eq!(errors[0]["errorMessage"], message);
        assert_eq!(errors[0]["propertyName"], property);
    }
}

#[tokio::test]
async fn the_flow_list_is_newest_start_first_and_ties_keep_creation_order() {
    let _serial = serial().await;
    let app = start().await;
    let admin = TestUser::onboarding_admin(app.employees.add().id);
    let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
    let template = create_template(app.db(), &TemplateSpec::for_role(None)).await;
    let type_id = create_type_of(app.db(), &[template.id]).await;
    let start_date = plus_days(today(), 30);
    let first = id_of(&create_flow(&app, &admin, type_id, &responsible.id, start_date).await);
    let second = id_of(&create_flow(&app, &admin, type_id, &responsible.id, start_date).await);
    let later = id_of(&create_flow(&app, &admin, type_id, &responsible.id, plus_days(start_date, 1)).await);

    let response = app.get("/api/onboarding/flows").user(&admin).send().await;

    assert_eq!(response.status(), 200);
    let ours: Vec<i64> = response
        .json_value()
        .as_array()
        .unwrap()
        .iter()
        .map(id_of)
        .filter(|id| [first, second, later].contains(id))
        .collect();
    assert_eq!(ours, [later, first, second]);
}

#[tokio::test]
async fn flows_are_for_onboarding_writers_and_an_unknown_flow_is_not_found() {
    let app = start().await;
    let writer = TestUser::onboarding_writer(app.employees.add().id);
    let employee = TestUser::employee(app.employees.add().id);

    let anonymous = app.get("/api/onboarding/flows").send().await;
    let as_employee = app.get("/api/onboarding/flows").user(&employee).send().await;
    let create_as_employee = post_flow(&app, &employee, &json!({})).await;
    let unknown = app
        .get(&format!("/api/onboarding/flows/{}", i32::MAX))
        .user(&writer)
        .send()
        .await;
    let not_a_number = app.get("/api/onboarding/flows/abc").user(&writer).send().await;

    assert_eq!(anonymous.status(), 401);
    assert_eq!(as_employee.status(), 403);
    assert_eq!(create_as_employee.status(), 403);
    assert_eq!(unknown.status(), 404);
    assert_eq!(
        error_message(&unknown),
        format!("Onboarding flow with id {} not found.", i32::MAX)
    );
    assert_eq!(not_a_number.status(), 404);
}
