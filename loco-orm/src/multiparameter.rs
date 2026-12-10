//! Multiparameter attribute assignment (Rails `AttributeAssignment#assign_multiparameter_attributes`): the form
//! fields `written_on(1i)`, `written_on(2i)`, `written_on(3i)` become one `Date`, `DateTime` or `Time` value.
//!
//! [`extract`] groups the pairs by attribute and reads each part (`i` an integer, `f` a float, no letter the text;
//! a blank value is a missing part); [`date`], [`datetime`] and [`time_of_day`] build the value the way the column's
//! type does, and an attribute whose parts are all blank is `None`. A part that cannot build a value is an
//! [`AssignmentError`] naming the attribute, and [`Errors`] collects them (Rails `MultiparameterAssignmentErrors`).

use std::collections::BTreeMap;

pub use chrono_tz::Tz;
use std::fmt;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Timelike};

use crate::exec::DefaultTimezone;

/// The highest parameter position Rails accepts (`Multiparameter attribute index too large`).
const MAX_POSITION: u32 = 1000;

/// One part of a multiparameter attribute.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// `(Ni)`.
    Int(i64),
    /// `(Nf)`.
    Float(f64),
    /// `(N)`: the text as given.
    Text(String),
}

impl Part {
    fn int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            Self::Float(f) => Some(*f as i64),
            Self::Text(_) => None,
        }
    }
}

/// The parts of one attribute by position (1-based); a blank value is `None`.
pub type Parts = BTreeMap<u32, Option<Part>>;

/// An error assigning one multiparameter attribute (Rails `AttributeAssignmentError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignmentError {
    /// The attribute the parts were for.
    pub attribute: String,
    /// What went wrong.
    pub message: String,
}

/// The errors of one assignment (Rails `MultiparameterAssignmentErrors`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Errors(pub Vec<AssignmentError>);

impl fmt::Display for Errors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let described: Vec<String> = self
            .0
            .iter()
            .map(|e| format!("error on assignment to {} ({})", e.attribute, e.message))
            .collect();
        write!(
            f,
            "{} error(s) on assignment of multiparameter attributes [{}]",
            self.0.len(),
            described.join(",")
        )
    }
}

impl std::error::Error for Errors {}

/// Group the `name(Ni)` pairs by attribute. An attribute with no part set is `None` (Rails assigns `nil`).
///
/// # Errors
/// A position above 1000, or a part that is not a number where its type letter says it is.
pub fn extract<'a>(
    pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<BTreeMap<String, Option<Parts>>, Errors> {
    let mut attributes: BTreeMap<String, Parts> = BTreeMap::new();
    let mut errors = Vec::new();
    for (key, value) in pairs {
        let name = key.split('(').next().unwrap_or(key).to_owned();
        let inside = key
            .split_once('(')
            .and_then(|(_, rest)| rest.strip_suffix(')'))
            .unwrap_or("");
        let digits: String = inside.chars().take_while(char::is_ascii_digit).collect();
        let letter = inside.chars().find(char::is_ascii_alphabetic);
        let position: u32 = digits.parse().unwrap_or(0);
        if position > MAX_POSITION {
            errors.push(AssignmentError {
                attribute: name.clone(),
                message: "Multiparameter attribute index too large".to_owned(),
            });
            continue;
        }
        let part = if value.is_empty() {
            None
        } else {
            match letter {
                Some('i') => Some(Part::Int(leading_int(value))),
                Some('f') => Some(Part::Float(value.trim().parse().unwrap_or(0.0))),
                _ => Some(Part::Text(value.to_owned())),
            }
        };
        let parts = attributes.entry(name).or_default();
        parts.entry(position).or_insert(part);
    }
    if !errors.is_empty() {
        return Err(Errors(errors));
    }
    Ok(attributes
        .into_iter()
        .map(|(name, parts)| {
            let all_blank = parts.values().all(Option::is_none);
            (name, (!all_blank).then_some(parts))
        })
        .collect())
}

/// Ruby's `String#to_i`: the leading digits (with a sign), 0 when there are none.
fn leading_int(text: &str) -> i64 {
    let t = text.trim_start();
    let (sign, rest) = match t.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    sign * digits.parse::<i64>().unwrap_or(0)
}

fn error(attribute: &str, message: impl Into<String>) -> Errors {
    Errors(vec![AssignmentError {
        attribute: attribute.to_owned(),
        message: message.into(),
    }])
}

/// Rails' `Time.utc(*values)` / `Time.local(*values)` over the positions 1..=6: a day past the month rolls into the next,
/// a month, hour, minute or second out of range is an `ArgumentError`.
fn build(
    attribute: &str,
    values: [i64; 6],
    zone: DefaultTimezone,
) -> Result<NaiveDateTime, Errors> {
    let [y, mo, d, h, mi, s] = values;
    let out_of_range = || error(attribute, "argument out of range");
    if !(1..=12).contains(&mo)
        || !(1..=31).contains(&d)
        || !(0..=24).contains(&h)
        || !(0..=59).contains(&mi)
        || !(0..=60).contains(&s)
    {
        return Err(out_of_range());
    }
    let year = i32::try_from(y).map_err(|_| out_of_range())?;
    let first = NaiveDate::from_ymd_opt(year, u32::try_from(mo).unwrap_or(1), 1)
        .ok_or_else(out_of_range)?;
    let date = first
        .checked_add_signed(chrono::Duration::days(d - 1))
        .ok_or_else(out_of_range)?;
    if h == 24 && (mi != 0 || s != 0) {
        return Err(out_of_range());
    }
    let time = NaiveTime::from_hms_opt(0, 0, 0).ok_or_else(out_of_range)?;
    let stamp = date.and_time(time)
        + chrono::Duration::hours(h)
        + chrono::Duration::minutes(mi)
        + chrono::Duration::seconds(s);
    // `Time.local` and `Time.utc` agree on the wall clock; the zone only says which instant it is.
    let _ = zone;
    Ok(stamp)
}

fn position(parts: &Parts, at: u32, defaults: &[(u32, i64)]) -> Option<i64> {
    parts
        .get(&at)
        .and_then(|p| p.as_ref().and_then(Part::int))
        .or_else(|| defaults.iter().find(|(k, _)| *k == at).map(|(_, v)| *v))
}

fn value(
    attribute: &str,
    parts: &Parts,
    defaults: &[(u32, i64)],
    zone: DefaultTimezone,
) -> Result<Option<NaiveDateTime>, Errors> {
    let (Some(y), Some(mo), Some(d)) = (
        position(parts, 1, defaults),
        position(parts, 2, defaults),
        position(parts, 3, defaults),
    ) else {
        return Ok(None);
    };
    let at = |n: u32| position(parts, n, defaults).unwrap_or(0);
    build(attribute, [y, mo, d, at(4), at(5), at(6)], zone).map(Some)
}

/// A `date` column (Rails `Type::Date`): `None` when the year, month or day is blank.
///
/// # Errors
/// A part out of range.
pub fn date(
    attribute: &str,
    parts: &Parts,
    zone: DefaultTimezone,
) -> Result<Option<NaiveDate>, Errors> {
    Ok(value(attribute, parts, &[], zone)?.map(|t| t.date()))
}

/// A `datetime` column (Rails `Type::DateTime`): the hour and minute default to 0, a blank year, month or day is
/// `None`, and an attribute that never names the year, month and day is an error.
///
/// # Errors
/// A date part missing from the parts altogether, or a part out of range.
pub fn datetime(
    attribute: &str,
    parts: &Parts,
    zone: DefaultTimezone,
) -> Result<Option<NaiveDateTime>, Errors> {
    let missing: Vec<u32> = (1..=3).filter(|k| !parts.contains_key(k)).collect();
    if !missing.is_empty() {
        return Err(error(
            attribute,
            format!("Provided hash doesn't contain necessary keys: {missing:?}"),
        ));
    }
    value(attribute, parts, &[(4, 0), (5, 0)], zone)
}

/// A `time` column (Rails `Type::Time`): the date is 2000-01-01, the hour and minute default to 0.
///
/// # Errors
/// A part out of range.
pub fn time_of_day(
    attribute: &str,
    parts: &Parts,
    zone: DefaultTimezone,
) -> Result<Option<NaiveTime>, Errors> {
    let defaults = [(1, 2000), (2, 1), (3, 1), (4, 0), (5, 0)];
    Ok(value(attribute, parts, &defaults, zone)?
        .map(|t| NaiveTime::from_hms_opt(t.hour(), t.minute(), t.second()).unwrap_or_default()))
}

/// The instant of a wall-clock reading in `zone` (`Time.local` when [`DefaultTimezone::Local`]).
#[must_use]
pub fn instant(stamp: NaiveDateTime, zone: DefaultTimezone) -> chrono::DateTime<chrono::Utc> {
    match zone {
        DefaultTimezone::Utc => stamp.and_utc(),
        DefaultTimezone::Local => chrono::Local
            .from_local_datetime(&stamp)
            .earliest()
            .map_or_else(|| stamp.and_utc(), |t| t.with_timezone(&chrono::Utc)),
    }
}

/// The wall-clock reading in a time zone-aware attribute's zone (Rails `time_zone_aware_attributes`, `Time.zone`):
/// the assigned parts are the wall time there, and the instant is that reading minus the zone's offset.
#[must_use]
pub fn zoned(stamp: NaiveDateTime, zone: Tz) -> chrono::DateTime<Tz> {
    zone.from_local_datetime(&stamp)
        .earliest()
        .unwrap_or_else(|| zone.from_utc_datetime(&stamp))
}

/// The positional values of a `composed_of` attribute (`address(1)`, `address(2)` ..): the parts in position
/// order, a blank one `None`. Rails calls `Address.new(*values)`, so a count other than `arity` is an
/// `ArgumentError`; the position check of [`extract`] has already run.
///
/// # Errors
/// The number of parts is not the constructor's arity.
pub fn positional(
    attribute: &str,
    parts: &Parts,
    arity: usize,
) -> Result<Vec<Option<String>>, Errors> {
    if parts.len() != arity {
        return Err(error(
            attribute,
            format!(
                "wrong number of arguments (given {}, expected {arity})",
                parts.len()
            ),
        ));
    }
    Ok(parts
        .values()
        .map(|p| match p {
            Some(Part::Text(t)) => Some(t.clone()),
            Some(Part::Int(i)) => Some(i.to_string()),
            Some(Part::Float(f)) => Some(f.to_string()),
            None => None,
        })
        .collect())
}

impl From<Errors> for crate::Error {
    fn from(errors: Errors) -> Self {
        Self::MultiparameterAssignment(errors)
    }
}

/// The zone the assembled wall time is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// `ActiveRecord.default_timezone`, with `time_zone_aware_attributes` off (or the attribute listed in
    /// `skip_time_zone_conversion_for_attributes`): a plain `Time`.
    Default(DefaultTimezone),
    /// `time_zone_aware_attributes` on: an `ActiveSupport::TimeWithZone` in `Time.zone` (a named zone, with its daylight saving).
    Aware(Tz),
}

/// An assembled date and time: a plain wall reading, or one in a time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// A `Time` with no zone of its own.
    Plain(NaiveDateTime, DefaultTimezone),
    /// A `TimeWithZone`.
    Zoned(chrono::DateTime<Tz>),
}

impl Stamp {
    /// The wall-clock reading (Rails `Time#time` for a zoned value).
    #[must_use]
    pub fn wall(&self) -> NaiveDateTime {
        match self {
            Self::Plain(t, _) => *t,
            Self::Zoned(t) => t.naive_local(),
        }
    }

    /// The instant (Rails `Time#utc`).
    #[must_use]
    pub fn instant(&self) -> chrono::DateTime<chrono::Utc> {
        match self {
            Self::Plain(t, zone) => instant(*t, *zone),
            Self::Zoned(t) => t.with_timezone(&chrono::Utc),
        }
    }

    /// Rails `utc?`.
    #[must_use]
    pub fn is_utc(&self) -> bool {
        match self {
            Self::Plain(_, zone) => *zone == DefaultTimezone::Utc,
            Self::Zoned(t) => t.offset().fix().local_minus_utc() == 0,
        }
    }

    /// Rails `time_zone` (only a `TimeWithZone` answers to it).
    #[must_use]
    pub fn time_zone(&self) -> Option<Tz> {
        match self {
            Self::Plain(..) => None,
            Self::Zoned(t) => Some(t.timezone()),
        }
    }
}

fn stamp(wall: NaiveDateTime, zone: Zone) -> Stamp {
    match zone {
        Zone::Default(z) => Stamp::Plain(wall, z),
        Zone::Aware(offset) => Stamp::Zoned(zoned(wall, offset)),
    }
}

fn grouped(
    attribute: &str,
    pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
) -> Result<Option<Parts>, Errors> {
    let owned: Vec<(String, String)> = pairs
        .into_iter()
        .map(|(k, v)| (k.as_ref().to_owned(), v.as_ref().to_owned()))
        .collect();
    let mut grouped = extract(owned.iter().map(|(k, v)| (k.as_str(), v.as_str())))?;
    Ok(grouped.remove(attribute).flatten())
}

/// Assign a `date` attribute from its `name(Ni)` pairs (Rails `topic.attributes = {"last_read(1i)" => "2004", ..}`).
///
/// # Errors
/// [`Errors`] when a part is out of range or a position is above 1000.
pub fn assign_date(
    attribute: &str,
    pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
) -> Result<Option<NaiveDate>, Errors> {
    match grouped(attribute, pairs)? {
        Some(parts) => date(attribute, &parts, DefaultTimezone::Utc),
        None => Ok(None),
    }
}

/// Assign a `datetime` attribute from its `name(Ni)` pairs, read in `zone`.
///
/// # Errors
/// [`Errors`] naming the attribute when the date parts are missing, a part is out of range, or a position is above 1000.
pub fn assign_datetime(
    attribute: &str,
    pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
    zone: Zone,
) -> Result<Option<Stamp>, Errors> {
    let default = match zone {
        Zone::Default(z) => z,
        Zone::Aware(_) => DefaultTimezone::Utc,
    };
    match grouped(attribute, pairs)? {
        Some(parts) => Ok(datetime(attribute, &parts, default)?.map(|w| stamp(w, zone))),
        None => Ok(None),
    }
}

/// Assign a `time` attribute from its `name(Ni)` pairs: the date is 2000-01-01, read in `zone`.
///
/// # Errors
/// [`Errors`] when a part is out of range or a position is above 1000.
pub fn assign_time(
    attribute: &str,
    pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
    zone: Zone,
) -> Result<Option<Stamp>, Errors> {
    let default = match zone {
        Zone::Default(z) => z,
        Zone::Aware(_) => DefaultTimezone::Utc,
    };
    match grouped(attribute, pairs)? {
        Some(parts) => {
            let defaults = [(1, 2000), (2, 1), (3, 1), (4, 0), (5, 0)];
            Ok(value(attribute, &parts, &defaults, default)?.map(|w| stamp(w, zone)))
        }
        None => Ok(None),
    }
}

/// Assign a `composed_of` attribute from its `name(N)` pairs: the values in position order, for the
/// value object's constructor of `arity` arguments (a blank one is `None`).
///
/// # Errors
/// [`Errors`] when a position is above 1000 or the count is not `arity`.
pub fn assign_composed(
    attribute: &str,
    pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
    arity: usize,
) -> Result<Option<Vec<Option<String>>>, Errors> {
    match grouped(attribute, pairs)? {
        Some(parts) => positional(attribute, &parts, arity).map(Some),
        None => Ok(None),
    }
}
