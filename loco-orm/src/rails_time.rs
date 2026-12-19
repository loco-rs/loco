//! Opt-in serde helpers writing a time the way Rails' `to_json` does: RFC 3339 with millisecond
//! precision and a `Z` (`2006-08-01T00:00:00.000Z`).
//!
//! The record dump of a time column is unchanged (`NaiveDateTime` as `2006-08-01T00:00:00`, a
//! `Timestamp` as RFC 3339 with its full precision). A field that wants Rails' shape says so:
//!
//! ```
//! # use loco_orm::prelude::*; fn main() {}
//! #[derive(serde::Serialize)]
//! #[model]
//! pub struct Contact {
//!     pub id: Id<Contact>,
//!     #[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]
//!     pub seen_at: Option<NaiveDateTime>,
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

// ---- Time zones (Rails `Time.zone`, `time_zone_aware_attributes`; D1838 over D1424) -----------

/// A time zone name or time that Rails' `Time.zone` would refuse (`ArgumentError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneError(pub String);

impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ZoneError {}

/// A time zone for time-zone-aware attributes: Rails' `Time.zone` as a value, since a
/// loco-orm call reads no ambient state (D61).
///
/// The database keeps the instant in UTC (Rails `default_timezone = :utc`); a zone converts at
/// the edges, as `time_zone_aware_attributes` does:
///
/// * **assign**: [`Zone::parse`] reads a string, [`Zone::at`] a wall-clock time, in the zone
///   (`Time.zone.parse("2016-01-01 10:00")`), giving the `Timestamp` to store;
/// * **read**: [`Zone::local`] shows a stored `Timestamp` in the zone (`record.created_at` as a
///   `TimeWithZone`), same instant, the zone's offset.
///
/// ```rust
/// use loco_orm::rails_time::Zone;
/// let pacific = Zone::named("America/Los_Angeles")?;
/// let stored = pacific.parse("2016-01-01 10:00:00")?;           // 18:00 UTC
/// assert_eq!(stored.to_rfc3339(), "2016-01-01T18:00:00+00:00");
/// assert_eq!(pacific.local(stored).to_rfc3339(), "2016-01-01T10:00:00-08:00");
/// # Ok::<(), loco_orm::rails_time::ZoneError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone(chrono_tz::Tz);

impl Zone {
    /// UTC (Rails' default `Time.zone`).
    #[must_use]
    pub const fn utc() -> Self {
        Self(chrono_tz::UTC)
    }

    /// A zone by IANA name (`"America/Los_Angeles"`, which `Time.zone = ..` also accepts).
    ///
    /// # Errors
    /// `ZoneError` for a name the time zone database does not have (Rails raises
    /// `ArgumentError: Invalid Timezone`).
    pub fn named(name: &str) -> Result<Self, ZoneError> {
        name.parse::<chrono_tz::Tz>()
            .map(Self)
            .map_err(|_| ZoneError(format!("Invalid Timezone: {name}")))
    }

    /// The zone's name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.0.name()
    }

    /// `Time.zone.local(..)` / `Time.zone.parse` of a wall-clock time: the instant that reads
    /// `wall` in this zone. A time that happens twice (the clocks go back) is the earlier one; a
    /// time that never happens (the clocks go forward) moves on by the gap, as Rails does.
    #[must_use]
    pub fn at(&self, wall: NaiveDateTime) -> DateTime<Utc> {
        use chrono::TimeZone;
        match self.0.from_local_datetime(&wall) {
            chrono::LocalResult::Single(t) => t.with_timezone(&Utc),
            chrono::LocalResult::Ambiguous(first, _) => first.with_timezone(&Utc),
            chrono::LocalResult::None => {
                // In the gap: read the wall time with the offset in force before it.
                let before = self
                    .0
                    .offset_from_utc_datetime(&(wall - chrono::Duration::hours(24)));
                let offset = chrono::Offset::fix(&before);
                let t = wall - chrono::Duration::seconds(i64::from(offset.local_minus_utc()));
                t.and_utc()
            }
        }
    }

    /// `Time.zone.parse(string)`: `YYYY-MM-DD HH:MM[:SS[.f]]` (or with a `T`) is read in the zone;
    /// a string with its own offset or `Z` keeps that offset, so the instant is the one written.
    ///
    /// # Errors
    /// `ZoneError` for text that is not a date and time.
    pub fn parse(&self, text: &str) -> Result<DateTime<Utc>, ZoneError> {
        let text = text.trim();
        if let Ok(t) = DateTime::parse_from_rfc3339(text) {
            return Ok(t.with_timezone(&Utc));
        }
        if let Ok(t) = DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f %z") {
            return Ok(t.with_timezone(&Utc));
        }
        for format in [
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M",
            "%Y-%m-%dT%H:%M",
        ] {
            if let Ok(wall) = NaiveDateTime::parse_from_str(text, format) {
                return Ok(self.at(wall));
            }
        }
        Err(ZoneError(format!(
            "invalid time {text:?} for Time.zone.parse"
        )))
    }

    /// A stored instant as the zone shows it (`TimeWithZone`): same instant, this zone's offset.
    #[must_use]
    pub fn local(&self, stored: DateTime<Utc>) -> DateTime<chrono_tz::Tz> {
        stored.with_timezone(&self.0)
    }

    /// `Time.zone.now`, from the system clock; use `db.now()` and [`Zone::local`] to follow a
    /// test clock.
    #[must_use]
    pub fn now(&self) -> DateTime<chrono_tz::Tz> {
        self.local(Utc::now())
    }
}
