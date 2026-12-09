//! Opt-in serde helpers writing a time the way Rails' `to_json` does: RFC 3339 with millisecond
//! precision and a `Z` (`2006-08-01T00:00:00.000Z`).
//!
//! The record dump of a time column is unchanged (`NaiveDateTime` as `2006-08-01T00:00:00`, a
//! `Timestamp` as RFC 3339 with its full precision). A field that wants Rails' shape says so:
//!
//! ```rust,ignore
//! #[derive(serde::Serialize)]
//! #[model]
//! pub struct Contact {
//!     pub id: Id<Contact>,
//!     #[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]
//!     pub created_at: Option<NaiveDateTime>,
//! }
//! ```
//!
//! A naive time is written as UTC, which is what Rails does with a `datetime` column.

use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use serde::Serializer;

/// A time a helper can write: `NaiveDateTime` (taken as UTC) or `DateTime<Utc>`.
pub trait RailsTime {
    /// The value as UTC.
    fn to_utc(&self) -> DateTime<Utc>;
}

impl RailsTime for NaiveDateTime {
    fn to_utc(&self) -> DateTime<Utc> {
        self.and_utc()
    }
}

impl RailsTime for DateTime<Utc> {
    fn to_utc(&self) -> DateTime<Utc> {
        *self
    }
}

/// `serialize_with` for a `NaiveDateTime` or `Timestamp` field.
pub fn serialize<T: RailsTime, S: Serializer>(t: &T, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&t.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// `serialize_with` for an `Option` of either: `None` is `null`.
pub fn serialize_opt<T: RailsTime, S: Serializer>(t: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
    match t {
        Some(t) => serialize(t, s),
        None => s.serialize_none(),
    }
}
