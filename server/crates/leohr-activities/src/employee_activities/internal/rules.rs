//! Business rules of employee activities (C# `EmployeeActivityRules`, `IntegrationClients`).

use chrono::{DateTime, NaiveDate, Utc};
use leohr_core::auth::CurrentUser;
use leohr_core::entities::EmployeeActivityStatus;
use leohr_core::{AppError, AppResult};

use super::messages;

// The name is stored in ApprovedByName and shown in the UI; it also marks the owner of a record, so it must stay stable.
const INTEGRATION_CLIENTS: &[(&str, &str)] = &[
    ("leobit.rnd-hub.web", "Leobit Academy"),
    ("leobit.academy.service", "Leobit Academy"),
];

/// C# `IntegrationClients.NameFor`: the display name of a known client, otherwise the client id itself.
pub(crate) fn integration_client_name(client_id: &str) -> String {
    INTEGRATION_CLIENTS
        .iter()
        .find(|(id, _)| *id == client_id)
        .map_or_else(|| client_id.to_owned(), |(_, name)| (*name).to_owned())
}

/// The calling integration's name; `None` when the token carries no `client_id`.
pub(crate) fn integration_name(user: &CurrentUser) -> Option<String> {
    user.client_id().map(integration_client_name)
}

/// The values C# `MarkApproved` writes onto a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Approval {
    pub accomplished_on: Option<NaiveDate>,
    pub points_snapshot: i32,
    pub approved_by_id: Option<String>,
    pub approved_by_name: Option<String>,
    pub approved_at: DateTime<Utc>,
}

// Approved/SelfReported record something already done, so no future date; Planned is exempt (that's the plan).
pub(crate) fn validate_accomplished_on(
    status: EmployeeActivityStatus,
    accomplished_on: Option<NaiveDate>,
) -> AppResult<()> {
    let must_be_past = matches!(
        status,
        EmployeeActivityStatus::Approved | EmployeeActivityStatus::SelfReported
    );
    if must_be_past && accomplished_on.is_some_and(|d| d > today()) {
        return Err(AppError::business_rule(messages::FUTURE_ACCOMPLISHED_DATE));
    }
    Ok(())
}

/// Today's calendar day in UTC (C# `DateOnly.FromDateTime(DateTime.UtcNow)`).
pub(crate) fn today() -> NaiveDate {
    leohr_core::time::utc_now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_clients_get_their_display_name_and_others_keep_their_id() {
        assert_eq!(integration_client_name("leobit.academy.service"), "Leobit Academy");
        assert_eq!(integration_client_name("leobit.rnd-hub.web"), "Leobit Academy");
        assert_eq!(integration_client_name("english.app"), "english.app");
    }

    #[test]
    fn only_done_records_reject_a_future_date() {
        let tomorrow = today().succ_opt();
        assert!(validate_accomplished_on(EmployeeActivityStatus::Planned, tomorrow).is_ok());
        assert!(validate_accomplished_on(EmployeeActivityStatus::SelfReported, tomorrow).is_err());
        assert!(validate_accomplished_on(EmployeeActivityStatus::Approved, tomorrow).is_err());
        assert!(validate_accomplished_on(EmployeeActivityStatus::Approved, Some(today())).is_ok());
    }
}
