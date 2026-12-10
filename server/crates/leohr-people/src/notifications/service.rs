//! Use cases of the `Notifications` slice (C# `NotificationsService`): an employee event becomes an email from an
//! HR-editable template. Logs name people by id only.

use std::collections::HashMap;

use leohr_core::email::{EmailSender, EmployeeEmail, Recipient, RecipientRole, catalog, html_encode};
use leohr_core::employees::{EmployeeLookup, EmployeeRef};
use leohr_core::error::FailureKind;
use leohr_core::{AppError, AppResult, AppState};

use super::dto::{EmployeeEventRequest, EmployeeEventType, EventParameters};

const PARAMETER_MAX_LENGTH: usize = 4000;

/// One reported event, ready to send (the validated request).
struct Event<'a> {
    event_type: EmployeeEventType,
    employee_id: &'a str,
    parameters: &'a EventParameters,
}

/// Emails the employee (and whoever the template addresses) about the event (C# `HandleEmployeeEvent`).
pub async fn handle_employee_event(
    state: &AppState,
    lookup: &EmployeeLookup,
    request: &EmployeeEventRequest,
) -> AppResult<()> {
    let (Some(event_type), Some(employee_id)) = (request.event_type, request.employee_id.as_deref()) else {
        return Err(AppError::internal("employee event reached the service unvalidated"));
    };
    let empty = EventParameters::default();
    let event = Event {
        event_type,
        employee_id,
        parameters: request.parameters.as_ref().unwrap_or(&empty),
    };
    let Some(employee) = lookup.get_by_id(employee_id).await else {
        tracing::warn!(
            event_type = event_type.as_str(),
            employee_id,
            "Employee event rejected: employee not found"
        );
        return Err(AppError::not_found("Employee", employee_id));
    };
    match event_type {
        EmployeeEventType::EnglishGroupAssigned => send_english_group_assigned(state, lookup, &event, &employee).await,
        EmployeeEventType::EnglishLevelChanged => send_english_level_changed(state, lookup, &event, &employee).await,
    }
}

async fn send_english_level_changed(
    state: &AppState,
    lookup: &EmployeeLookup,
    event: &Event<'_>,
    employee: &EmployeeRef,
) -> AppResult<()> {
    validate_parameters(event, &["currentLevel"])?;
    let parameters = vec![
        ("employeeName", html_encode(&full_name(employee))),
        ("currentLevel", level(event.parameters, "currentLevel")),
        ("previousLevel", level(event.parameters, "previousLevel")),
        ("strengths", html_list(event.parameters, "strengths")),
        ("improvementAreas", html_list(event.parameters, "improvementAreas")),
    ];
    let teacher = find_teacher(lookup, event).await;
    send(
        state,
        lookup,
        event,
        employee,
        catalog::ENGLISH_LEVEL_CHANGED,
        parameters,
        teacher.as_ref(),
    )
    .await
}

async fn send_english_group_assigned(
    state: &AppState,
    lookup: &EmployeeLookup,
    event: &Event<'_>,
    employee: &EmployeeRef,
) -> AppResult<()> {
    validate_parameters(event, &["groupName", "schedule", "sessionsPerWeek"])?;
    let teacher = find_teacher(lookup, event).await;
    let value = |key: &str| html_encode(event.parameters.get(key).unwrap_or_default());
    let parameters = vec![
        ("employeeName", html_encode(&full_name(employee))),
        ("groupName", value("groupName")),
        ("schedule", value("schedule")),
        ("sessionsPerWeek", value("sessionsPerWeek")),
        (
            "teacherName",
            teacher
                .as_ref()
                .map_or_else(|| "TBD".to_owned(), |t| html_encode(&full_name(t))),
        ),
    ];
    send(
        state,
        lookup,
        event,
        employee,
        catalog::ENGLISH_GROUP_ASSIGNED,
        parameters,
        teacher.as_ref(),
    )
    .await
}

// The teacher is optional: an unknown one only costs the email its teacher sender and recipient.
async fn find_teacher(lookup: &EmployeeLookup, event: &Event<'_>) -> Option<EmployeeRef> {
    let teacher_id = event.parameters.get("teacherId").filter(|id| !id.trim().is_empty())?;
    let teacher = lookup.get_by_id(teacher_id).await;
    if teacher.is_none() {
        tracing::warn!(
            event_type = event.event_type.as_str(),
            employee_id = event.employee_id,
            teacher_id,
            "Employee event: teacher not found"
        );
    }
    teacher
}

fn validate_parameters(event: &Event<'_>, required: &[&str]) -> AppResult<()> {
    let parameters = event.parameters;
    if let Some(missing) = required
        .iter()
        .find(|key| parameters.get(key).is_none_or(|v| v.trim().is_empty()))
    {
        return Err(AppError::business_rule_for(
            format!("Parameter '{missing}' is required for {}.", event.event_type),
            "Parameters",
        ));
    }
    let too_long = parameters.0.iter().find(|(_, value)| {
        value
            .as_deref()
            .is_some_and(|v| v.encode_utf16().count() > PARAMETER_MAX_LENGTH)
    });
    if let Some((key, _)) = too_long {
        return Err(AppError::business_rule_for(
            format!("Parameter '{key}' must be at most {PARAMETER_MAX_LENGTH} characters."),
            "Parameters",
        ));
    }
    Ok(())
}

async fn send(
    state: &AppState,
    lookup: &EmployeeLookup,
    event: &Event<'_>,
    employee: &EmployeeRef,
    template_id: &str,
    parameters: Vec<(&str, String)>,
    teacher: Option<&EmployeeRef>,
) -> AppResult<()> {
    let extra_roles: HashMap<RecipientRole, Recipient> = teacher
        .map(|t| {
            let recipient = Recipient {
                name: full_name(t),
                email: t.email.clone(),
            };
            HashMap::from([(RecipientRole::EnglishTeacher, recipient)])
        })
        .unwrap_or_default();
    let from = teacher.map(|t| EmailSender {
        address: t.email.clone(),
        display_name: full_name(t),
    });
    let sent = state
        .email_service(lookup)
        .send_for_employee(EmployeeEmail {
            template_id,
            employee_id: &employee.id,
            parameters,
            extra_roles,
            from,
            ..EmployeeEmail::default()
        })
        .await;
    match sent {
        Err(AppError::Failures(failures)) => {
            let reasons: Vec<&str> = failures.iter().map(|f| f.message.as_str()).collect();
            // Keep the reason (e.g. a missing template) out of the response: a 404 here would read as "employee not found".
            tracing::error!(
                event_type = event.event_type.as_str(),
                employee_id = event.employee_id,
                reasons = %reasons.join("; "),
                "Employee event could not be emailed"
            );
            if failures.iter().any(|f| f.kind == FailureKind::ServiceUnavailable) {
                Err(AppError::Failures(failures))
            } else {
                Err(AppError::business_rule("The notification email could not be sent."))
            }
        }
        other => other,
    }
}

fn full_name(employee: &EmployeeRef) -> String {
    format!("{} {}", employee.first_name, employee.last_name)
}

fn level(parameters: &EventParameters, key: &str) -> String {
    match parameters.get(key).filter(|v| !v.trim().is_empty()) {
        Some(level) => html_encode(level),
        None => "-".to_owned(),
    }
}

// One item per line, as the caller sends a list through a string-to-string dictionary.
fn html_list(parameters: &EventParameters, key: &str) -> String {
    let items: String = parameters
        .get(key)
        .unwrap_or_default()
        .split('\n')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| format!("<li>{}</li>", html_encode(item)))
        .collect();
    format!("<ul>{items}</ul>")
}
