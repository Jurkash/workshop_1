//! `DateTime` moments in the System.Text.Json format: `2026-12-10T08:30:00Z`, `2026-12-10T08:30:00.12Z` —
//! ISO 8601, UTC `Z`, fractional seconds (100 ns precision) with trailing zeros trimmed.
//!
//! ```
//! #[derive(serde::Serialize)]
//! #[serde(rename_all = "camelCase")]
//! struct Dto {
//!     #[serde(with = "leohr_core::json::datetime")]
//!     created_at: chrono::DateTime<chrono::Utc>,
//!     #[serde(with = "leohr_core::json::datetime::option")]
//!     completed_at: Option<chrono::DateTime<chrono::Utc>>,
//! }
//! ```
//!
//! Reading accepts ISO 8601 with `Z`, with an offset (converted to UTC) or without one (taken as UTC — the C#
//! server would fail later writing such a value to `timestamptz`).

use chrono::{DateTime, NaiveDate, NaiveDateTime, Timelike, Utc};
use serde::{Deserialize, Deserializer, Serializer};

/// Formats a UTC moment exactly like System.Text.Json.
pub fn format(value: &DateTime<Utc>) -> String {
    format!("{}Z", format_naive(&value.naive_utc()))
}

/// Formats a `DateTime` of `Kind=Unspecified` (no zone suffix), as STJ writes it.
pub fn format_naive(value: &NaiveDateTime) -> String {
    let base = value.format("%Y-%m-%dT%H:%M:%S").to_string();
    let ticks = value.nanosecond() % 1_000_000_000 / 100;
    if ticks == 0 {
        base
    } else {
        let fraction = format!("{ticks:07}");
        format!("{base}.{}", fraction.trim_end_matches('0'))
    }
}

/// Parses the ISO 8601 forms .NET accepts; without an offset the value is taken as UTC.
pub fn parse(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Some(dt.with_timezone(&Utc));
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M%:z"] {
        if let Ok(dt) = DateTime::parse_from_str(text, format) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    parse_naive(text).map(|naive| naive.and_utc())
}

/// Parses a date-time without zone information (`2026-12-10T08:30:00`, `2026-12-10`).
pub fn parse_naive(text: &str) -> Option<NaiveDateTime> {
    let text = text.trim();
    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(text, f).ok())
        .or_else(|| {
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
        })
}

/// `serialize_with` for `DateTime<Utc>`.
pub fn serialize<S: Serializer>(value: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format(value))
}

/// `deserialize_with` for `DateTime<Utc>`.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<DateTime<Utc>, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse(&text).ok_or_else(|| serde::de::Error::custom("The JSON value could not be converted to System.DateTime."))
}

/// The same for `Option<DateTime<Utc>>` (`null` ↔ `None`).
pub mod option {
    use super::*;

    /// `serialize_with` for `Option<DateTime<Utc>>`.
    pub fn serialize<S: Serializer>(value: &Option<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(v) => serializer.serialize_str(&format(v)),
            None => serializer.serialize_none(),
        }
    }

    /// `deserialize_with` for `Option<DateTime<Utc>>`.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|text| {
                parse(&text).ok_or_else(|| {
                    serde::de::Error::custom("The JSON value could not be converted to System.DateTime.")
                })
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_fraction_like_system_text_json() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        assert_eq!(format(&at("2026-12-10T08:30:00Z")), "2026-12-10T08:30:00Z");
        assert_eq!(format(&at("2026-12-10T08:30:00.120Z")), "2026-12-10T08:30:00.12Z");
        assert_eq!(
            format(&at("2026-12-10T17:59:32.449385Z")),
            "2026-12-10T17:59:32.449385Z"
        );
        assert_eq!(
            format(&at("2026-12-10T17:59:32.123456789Z")),
            "2026-12-10T17:59:32.1234567Z"
        );
        assert_eq!(parse("2026-12-10T10:30:00+02:00"), Some(at("2026-12-10T08:30:00Z")));
        assert_eq!(parse("2026-12-10T08:30:00"), Some(at("2026-12-10T08:30:00Z")));
    }
}
