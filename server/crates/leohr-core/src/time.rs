//! Clock helpers.

use chrono::{DateTime, DurationRound, TimeDelta, Utc};

/// The current UTC moment, truncated to the microsecond precision PostgreSQL stores, so a value returned
/// straight after a write equals the one read back later.
pub fn utc_now() -> DateTime<Utc> {
    let now = Utc::now();
    now.duration_trunc(TimeDelta::microseconds(1)).unwrap_or(now)
}
