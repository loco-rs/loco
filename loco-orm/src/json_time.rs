//! Rails' JSON time format for a `NaiveDateTime` column (`#[serde(serialize_with = ..)]`).
//!
//! `to_json` in Rails writes a time as `2006-08-01T00:00:00.000Z`: RFC 3339, millisecond
//! precision, a `Z`. A `NaiveDateTime` has no zone and serde's own text for it is
//! `2006-08-01T00:00:00`, so a model that wants Rails' text names these helpers:
//!
//! ```ignore
//! #[serde(serialize_with = "loco_orm::json_time::serialize_opt")]
//! pub created_at: Option<NaiveDateTime>,
//! ```
//!
//! The value is read as UTC (the instant a `NaiveDateTime` column stores).
use serde::Serializer;

use crate::types::NaiveDateTime;

const FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.3fZ";

/// `2006-08-01T00:00:00.000Z`.
///
/// # Errors
/// The serializer's own.
pub fn serialize<S: Serializer>(value: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&value.format(FORMAT))
}

/// [`serialize`] of an optional column; `null` for `None`.
///
/// # Errors
/// The serializer's own.
pub fn serialize_opt<S: Serializer>(
    value: &Option<NaiveDateTime>,
    s: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(v) => serialize(v, s),
        None => s.serialize_none(),
    }
}
