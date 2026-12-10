//! Request types of the `Notifications` slice (C# `Notifications/Dto/`).

use std::fmt;

use leohr_core::validation::{Validate, Validator};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

leohr_core::string_enum! {
    clr = "LeoHR.Server.Features.Notifications.Dto.EmployeeEventType";
    /// What happened to the employee; each type has its own email (keys per type: server README).
    pub enum EmployeeEventType { EnglishLevelChanged, EnglishGroupAssigned }
}

/// C# `EmployeeEventRequest`: an event another internal app reports about an employee.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EmployeeEventRequest {
    pub event_type: Option<EmployeeEventType>,
    /// Employee API id of the employee the event is about.
    pub employee_id: Option<String>,
    /// Free text from the caller, e.g. "English level changed from B1 to B2".
    pub event_description: Option<String>,
    /// Template values for the event type's email.
    pub parameters: Option<EventParameters>,
}

impl Validate for EmployeeEventRequest {
    fn validate(&self, v: &mut Validator) {
        v.required("EventType", &self.event_type);
        v.required_str("EmployeeId", self.employee_id.as_deref());
        if v.required_str("EventDescription", self.event_description.as_deref()) {
            v.max_length("EventDescription", self.event_description.as_deref(), 1000);
        }
        v.max_items("Parameters", self.parameters.as_ref().map(|p| p.0.as_slice()), 20);
    }
}

/// C# `Dictionary<string, string>`: entries in the order sent; a JSON `null` value is kept (C# did not reject it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventParameters(pub Vec<(String, Option<String>)>);

impl EventParameters {
    /// `GetValueOrDefault(key)` (case-sensitive).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_deref())
    }
}

impl<'de> Deserialize<'de> for EventParameters {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = EventParameters;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("System.Collections.Generic.Dictionary")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<EventParameters, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Option<String>>()? {
                    entries.push(entry);
                }
                Ok(EventParameters(entries))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}
