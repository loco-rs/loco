//! Assignment casting from text (Rails `ActiveModel::Type` `cast` and `serialize`): what a model
//! attribute holds after `Post.new(views: "12abc")`, for text that arrives as request parameters.
//!
//! A typed setter takes a typed value, so the cast is a step before it: `cast::integer("12abc")`
//! is `Some(12)` and `Post::new().set(Post::views, cast::integer(s))` is the typed assignment. [`Casted`] keeps
//! the text with the value (Rails `views_before_type_cast`, `views_came_from_user?`).
//!
//! The rules are Rails': a blank string is `nil` for the numeric types; an integer is Ruby's
//! `String#to_i` (`"12abc"` is 12, `" 12 "` is 12, `"1e3"` is 1, `"abc"` is 0); a boolean is false for
//! `0 f F false FALSE off OFF` only (`"no"` is true); a date or time that does not exist is `nil`.
//!
//! Ruby's `Date._parse` accepts many free forms; here the forms are ISO 8601, `YYYY/MM/DD`,
//! `DD/MM/YYYY` (Ruby reads the first number of `a/b/yyyy` as the day), `YYYYMMDD`,
//! `D Mon YYYY` and `Mon D YYYY`, with a day name, a clock and a zone (`Wed, 04 Sep 2013 03:00:00 EAT`).
//! Any other text is `nil` where Ruby may find a date in it.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;

use super::date_parse;
use crate::pg_value::Infinitable;

use crate::types::{AttributeInput, AttributeType, Date, IntegerAttr, Precision};

/// A number out of range for the column's size (Rails `ActiveModel::RangeError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeError(pub String);

impl std::fmt::Display for RangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RangeError {}

// Not a `From` impl: a second source of `Error` would leave the error type of
// `db.transaction(async |tx| ..).await?` open.
impl RangeError {
    /// The [`Error::ValueOutOfRange`](crate::Error::ValueOutOfRange) a write reports for it.
    #[must_use]
    pub fn into_error(self) -> crate::error::Error {
        crate::error::Error::ValueOutOfRange {
            column: None,
            message: self.0,
        }
    }
}

/// What a PostgreSQL date or time column takes for its infinities: the words as PostgreSQL writes them and the
/// infinite floats (Rails `OID::Timestamp#cast_value`, `OID::Date#cast_value`).
pub(crate) fn infinity<T>(input: &AttributeInput) -> Option<Infinitable<T>> {
    let above = match input {
        AttributeInput::Text(t) if t == "infinity" => true,
        AttributeInput::Text(t) if t == "-infinity" => false,
        AttributeInput::Float(f) if f.is_infinite() => *f > 0.0,
        _ => return None,
    };
    Some(if above {
        Infinitable::Infinity
    } else {
        Infinitable::NegInfinity
    })
}

/// An error for an infinity assigned to a type that has none, which would be NULL in the column; `holds` is the
/// type to use.
pub(crate) fn refuse_infinity(
    input: &AttributeInput,
    holds: &'static str,
) -> crate::error::Result<()> {
    if infinity::<()>(input).is_none() {
        return Ok(());
    }
    let message = format!("this attribute cannot hold an infinite time; `{holds}` can");
    Err(RangeError(message).into_error())
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// How much of a text a cast to an integer without a `limit` reads (Rails: `limit * 4`, the limit being 4).
const CAST_BYTES: usize = 16;

/// Ruby `String#to_i` on the first `bytes` bytes. A number past 128 bits is the nearest one that fits.
fn ruby_to_i(text: &str, bytes: usize) -> i128 {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &text.as_bytes()[..end];
    let mut i = 0;
    while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == 0x0b) {
        i += 1;
    }
    let negative = match bytes.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut value: i128 = 0;
    let mut last_digit = false;
    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_digit() {
            value = value
                .saturating_mul(10)
                .saturating_add(i128::from(b - b'0'));
            last_digit = true;
        } else if b == b'_' && last_digit && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            last_digit = false;
        } else {
            break;
        }
        i += 1;
    }
    if negative {
        -value
    } else {
        value
    }
}

/// `ActiveModel::Type::Integer#cast`: `nil` for a blank string, else `to_i`.
#[must_use]
pub fn integer(text: &str) -> Option<i64> {
    if blank(text) {
        return None;
    }
    i64::try_from(ruby_to_i(text, CAST_BYTES)).ok()
}

/// The value an assignment writes: the cast value (`"abc"` is 0, as `Post.new(views: "abc")` holds 0) checked
/// against the column's size (Rails `serialize_cast_value`).
///
/// # Errors
/// [`RangeError`] when the number does not fit `bytes` bytes.
pub fn integer_for_write(text: &str, bytes: u32) -> Result<Option<i64>, RangeError> {
    if blank(text) {
        return Ok(None);
    }
    integer_in_range(ruby_to_i(text, bytes as usize * 4), bytes).map(Some)
}

/// `ActiveModel::Type::Integer#serialize` of a number, for a column of `bytes` bytes (4 for `integer`, 8 for
/// `bigint`): the number itself, or a [`RangeError`]
/// (`2147483648 is out of range for ActiveModel::Type::Integer with limit 4 bytes`).
///
/// # Errors
/// [`RangeError`] when the number does not fit.
pub fn integer_in_range(value: i128, bytes: u32) -> Result<i64, RangeError> {
    let limit = 1_i128 << (bytes * 8 - 1);
    i64::try_from(value)
        .ok()
        .filter(|_| (-limit..limit).contains(&value))
        .ok_or_else(|| {
            RangeError(format!(
                "{value} is out of range for ActiveModel::Type::Integer with limit {bytes} bytes"
            ))
        })
}

/// `ActiveRecord::Type::UnsignedInteger#serialize` of a number for a column of `bytes` bytes (4 for `int unsigned`):
/// the value written to the database. The range is `0..2^(8 * bytes)`; a value outside it is a [`RangeError`]
/// (`-1 is out of range for ActiveRecord::Type::UnsignedInteger with limit 4 bytes`).
///
/// # Errors
/// [`RangeError`] when the number does not fit.
pub fn unsigned_integer_serialize(value: i128, bytes: u32) -> Result<u64, RangeError> {
    let limit = 1_i128 << (bytes * 8);
    if value < 0 || value >= limit {
        return Err(RangeError(format!(
            "{value} is out of range for ActiveRecord::Type::UnsignedInteger with limit {bytes} bytes"
        )));
    }
    Ok(u64::try_from(value).unwrap_or(0))
}

/// A number that has no leading digit (`"abc"`, `"-"`): Rails stores `NULL` for it (`serialize`).
pub(super) fn non_numeric(text: &str) -> bool {
    let t = text.trim_start();
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    !t.starts_with(|c: char| c.is_ascii_digit())
}

/// `ActiveModel::Type::Integer#serialize` of text itself (a value in a `where`, not an assignment: `"abc"` is NULL) for a column of `bytes` bytes (4 for `integer`): the value
/// written to the database. Text with no leading digit is `None` (NULL), and a value outside the
/// size is a [`RangeError`].
///
/// # Errors
/// [`RangeError`] when the number does not fit.
pub fn integer_serialize(text: &str, bytes: u32) -> Result<Option<i64>, RangeError> {
    if blank(text) {
        return Ok(None);
    }
    let value = ruby_to_i(text, text.len());
    if value == 0 && text != "0" && non_numeric(text) {
        return Ok(None);
    }
    integer_in_range(value, bytes).map(Some)
}

/// The leading float of Ruby's `String#to_f` (`"1e3"` is 1000, `"1.5x"` is 1.5, `"x"` is 0).
#[allow(
    clippy::many_single_char_names,
    reason = "follow the algorithm's names"
)]
fn ruby_to_f(text: &str) -> f64 {
    let t = text.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    let mut s = String::new();
    if let Some(&c) = b.first()
        && (c == b'+' || c == b'-')
    {
        s.push(c as char);
        i += 1;
    }
    let digits = |i: &mut usize, s: &mut String| {
        let mut any = false;
        while let Some(&c) = b.get(*i) {
            if c.is_ascii_digit() {
                s.push(c as char);
                any = true;
            } else if c == b'_' && any && b.get(*i + 1).is_some_and(u8::is_ascii_digit) {
            } else {
                break;
            }
            *i += 1;
        }
        any
    };
    let int = digits(&mut i, &mut s);
    let frac = if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        s.push('.');
        i += 1;
        digits(&mut i, &mut s)
    } else {
        false
    };
    if !int && !frac {
        return 0.0;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        let mut exp = String::from("e");
        if let Some(&c) = b.get(j)
            && (c == b'+' || c == b'-')
        {
            exp.push(c as char);
            j += 1;
        }
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            let mut k = j;
            while b.get(k).is_some_and(u8::is_ascii_digit) {
                exp.push(b[k] as char);
                k += 1;
            }
            s.push_str(&exp);
        }
    }
    s.parse().unwrap_or(0.0)
}

/// `ActiveModel::Type::Float#cast`.
#[must_use]
pub fn float(text: &str) -> Option<f64> {
    if blank(text) {
        return None;
    }
    Some(match text {
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "NaN" => f64::NAN,
        _ => ruby_to_f(text),
    })
}

/// `ActiveModel::Type::Decimal#cast`: Ruby's `String#to_d` (`"12.50"` is 12.5, `"1,5"` is 1,
/// `"abc"` is 0), `nil` for a blank string.
#[must_use]
pub fn decimal(text: &str) -> Option<Decimal> {
    if blank(text) {
        return None;
    }
    let f = ruby_to_decimal_text(text);
    Some(
        f.parse::<Decimal>()
            .or_else(|_| Decimal::from_scientific(&f))
            .unwrap_or(Decimal::ZERO),
    )
}

#[allow(
    clippy::many_single_char_names,
    reason = "follow the algorithm's names"
)]
fn ruby_to_decimal_text(text: &str) -> String {
    let t = text.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    let mut s = String::new();
    if matches!(b.first(), Some(b'+' | b'-')) {
        s.push(b[0] as char);
        i += 1;
    }
    let mut any = false;
    while let Some(&c) = b.get(i) {
        if c.is_ascii_digit() {
            s.push(c as char);
            any = true;
        } else if c == b'_' && any && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        } else {
            break;
        }
        i += 1;
    }
    if !any {
        return "0".into();
    }
    if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        s.push('.');
        i += 1;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            s.push(b[i] as char);
            i += 1;
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        let mut exp = String::from("e");
        if matches!(b.get(j), Some(b'+' | b'-')) {
            exp.push(b[j] as char);
            j += 1;
        }
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                exp.push(b[j] as char);
                j += 1;
            }
            s.push_str(&exp);
        }
    }
    s
}

/// `ActiveModel::Type::Boolean#cast`: `nil` for the empty string, false for
/// `0 f F false FALSE off OFF`, true for anything else (`"no"` and `" "` included).
#[must_use]
pub fn boolean(text: &str) -> Option<bool> {
    if text.is_empty() {
        return None;
    }
    Some(!matches!(
        text,
        "0" | "f" | "F" | "false" | "FALSE" | "off" | "OFF"
    ))
}

const fn ymd(year: i32, mon: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, mon, day)
}

fn all_digits(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_digit())
}

/// `ActiveModel::Type::Date#cast`: `nil` for the empty string, an ISO `YYYY-MM-DD`, then the free forms
/// listed in the module docs; a date that does not exist is `nil`.
#[must_use]
pub fn date(text: &str) -> Option<NaiveDate> {
    if text.is_empty() {
        return None;
    }
    let p: Vec<&str> = text.split('-').collect();
    if p.len() == 3 && all_digits(p[0], 4) && all_digits(p[1], 2) && all_digits(p[2], 2) {
        return ymd(p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
    }
    let t = text.trim();
    // `Date._parse` takes the date out of a longer text and accepts one-digit parts: `2020-1-2`,
    // `2020-01-02 10:00`.
    let head = t.split([' ', 'T']).next().unwrap_or(t);
    if head.matches('-').count() == 2
        && head.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && let Ok(d) = NaiveDate::parse_from_str(head, "%Y-%m-%d")
    {
        return ymd(d.year(), d.month(), d.day());
    }
    if all_digits(t, 8) {
        return ymd(
            t[..4].parse().ok()?,
            t[4..6].parse().ok()?,
            t[6..].parse().ok()?,
        );
    }
    for format in [
        "%Y/%m/%d",
        "%d/%m/%Y",
        "%Y.%m.%d",
        "%d %b %Y",
        "%b %d %Y",
        "%b %d, %Y",
        "%B %d %Y",
        "%B %d, %Y",
        "%d %B %Y",
    ] {
        if let Ok(d) = NaiveDate::parse_from_str(t, format) {
            return ymd(d.year(), d.month(), d.day());
        }
    }
    let parts = date_parse::parse(t)?;
    ymd(parts.year?, parts.month?, parts.day?)
}

/// `Time.utc(y, m, d, h, mi, s, usec)`: Ruby accepts a day up to 31 whatever the month (Feb 30 is
/// Mar 1 or 2), an hour 24 only at `24:00:00`, a second 60.
fn ruby_time_utc(
    y: i32,
    mon: u32,
    day: u32,
    h: u32,
    mi: u32,
    s: u32,
    micro: u32,
) -> Option<DateTime<Utc>> {
    if !(1..=12).contains(&mon) || !(1..=31).contains(&day) || h > 24 || mi > 59 || s > 60 {
        return None;
    }
    if h == 24 && (mi != 0 || s != 0) {
        return None;
    }
    let first = NaiveDate::from_ymd_opt(y, mon, 1)?;
    let date = first.checked_add_days(chrono::Days::new(u64::from(day - 1)))?;
    let base = date.and_hms_micro_opt(0, 0, 0, 0)?;
    let secs = i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(s);
    let naive =
        base + chrono::Duration::seconds(secs) + chrono::Duration::microseconds(i64::from(micro));
    Some(Utc.from_utc_datetime(&naive))
}

/// `ActiveRecord::Type::DateTime#cast` of text, in UTC (`default_timezone :utc`): an ISO
/// `YYYY-MM-DD[T ]HH:MM:SS[.ffffff][Z|+HH[:MM]]` (an offset is applied), then the date-only free forms
/// (midnight); a time that does not exist is `nil`.
#[must_use]
pub fn datetime(text: &str) -> Option<DateTime<Utc>> {
    datetime_and_offset(text).map(|(moment, _)| moment)
}

/// [`datetime`], and whether the text names its offset. A moment without one is a wall time in the default time zone.
pub(crate) fn datetime_and_offset(text: &str) -> Option<(DateTime<Utc>, bool)> {
    if text.is_empty() {
        return None;
    }
    if let Some(iso) = iso_datetime(text) {
        return Some(iso);
    }
    // A date in one of the free forms, then a clock: `04/07/2017 2:19pm`, `2017/07/04 14:19:00`.
    if let Some((day_text, clock_text)) = text.trim().split_once(' ')
        && let (Some(d), Some((h, mi, s))) = (date(day_text), clock(clock_text))
    {
        let naive = d.and_hms_opt(h, mi, s)?;
        return Some((Utc.from_utc_datetime(&naive), false));
    }
    if let Some(parts) = date_parse::parse(text)
        && let (Some(clock), Some(year), Some(month), Some(day)) =
            (parts.clock, parts.year, parts.month, parts.day)
    {
        let moment = instant((year, month, day), clock, parts.offset)?;
        return Some((moment, parts.offset.is_some()));
    }
    // A clock that does not exist (`2020-01-01 99:00`) makes no time.
    if text.contains(':') {
        return None;
    }
    let d = date(text)?;
    Some((Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?), false))
}

/// A day, a clock (with microseconds) and an offset in minutes as the moment they name.
fn instant(
    (year, month, day): (i32, u32, u32),
    (hour, minute, second, micro): (u32, u32, u32, u32),
    offset: Option<i64>,
) -> Option<DateTime<Utc>> {
    let local = ruby_time_utc(year, month, day, hour, minute, second, micro)?;
    local.checked_sub_signed(chrono::Duration::try_minutes(offset.unwrap_or(0))?)
}

/// `YYYY-MM-DD[T ]HH:MM:SS[.ffffff][Z|+HH[:MM]]`, the form Rails reads without `Date._parse`.
fn iso_datetime(text: &str) -> Option<(DateTime<Utc>, bool)> {
    let (day, rest) = text.split_once(['T', ' '])?;
    let day: Vec<&str> = day.split('-').collect();
    if day.len() != 3 || !day.iter().zip([4, 2, 2]).all(|(p, n)| all_digits(p, n)) {
        return None;
    }
    let (clock, zone) = rest.split_at(rest.find(['Z', '+', '-']).unwrap_or(rest.len()));
    let (whole, frac) = clock.split_once('.').unwrap_or((clock, ""));
    let time: Vec<&str> = whole.split(':').collect();
    if time.len() != 3
        || !time.iter().all(|p| all_digits(p, 2))
        || !frac.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let micro = format!("{:0<6}", &frac[..frac.len().min(6)]).parse().ok()?;
    let offset = match zone {
        "" | "Z" => None,
        zone => Some(date_parse::numeric_offset(zone)?),
    };
    let moment = instant(
        (
            day[0].parse().ok()?,
            day[1].parse().ok()?,
            day[2].parse().ok()?,
        ),
        (
            time[0].parse().ok()?,
            time[1].parse().ok()?,
            time[2].parse().ok()?,
            micro,
        ),
        offset,
    )?;
    Some((moment, !zone.is_empty()))
}

/// `ActiveRecord::Type::Time#cast` of text: the time of day, on `2000-01-01` in Rails. A clock
/// (`5:42:00AM`, `14:19`) or a date and time (its time of day); anything else is `nil`.
#[must_use]
pub fn time(text: &str) -> Option<chrono::NaiveTime> {
    time_on_day_one(text).map(|t| t.time())
}

/// [`time`] as the moment Rails holds: the clock on `2000-01-01`, in UTC. An offset is applied to that day, so
/// `06:07:08+09:00` is `1999-12-31 21:07:08`.
#[must_use]
pub fn time_on_day_one(text: &str) -> Option<chrono::NaiveDateTime> {
    let t = text.trim();
    // Rails puts `2000-01-01` in the place of the day the text has.
    let rest = match t.split_once(['T', ' ']) {
        Some((day, rest)) if date(day).is_some() => rest,
        _ => t,
    };
    if let Some((iso, _)) = iso_datetime(&format!("2000-01-01 {rest}")) {
        return Some(iso.naive_utc());
    }
    let parts = date_parse::parse(rest)?;
    instant((2000, 1, 1), parts.clock?, parts.offset).map(|t| t.naive_utc())
}

/// `H:MM[:SS]` with an optional `am` / `pm` (`2:19pm`, `12:00 AM`, `14:19:00`).
fn clock(text: &str) -> Option<(u32, u32, u32)> {
    let lower = text.trim().to_ascii_lowercase();
    let (body, pm) = match lower.strip_suffix("pm") {
        Some(b) => (b.trim_end(), Some(true)),
        None => match lower.strip_suffix("am") {
            Some(b) => (b.trim_end(), Some(false)),
            None => (lower.as_str(), None),
        },
    };
    let parts: Vec<&str> = body.split(':').collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|p| p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let mut h: u32 = parts[0].parse().ok()?;
    let mi: u32 = parts[1].parse().ok()?;
    let s: u32 = parts.get(2).map_or(Some(0), |x| x.parse().ok())?;
    if let Some(pm) = pm {
        if !(1..=12).contains(&h) {
            return None;
        }
        h %= 12;
        if pm {
            h += 12;
        }
    }
    (h < 24 && mi < 60 && s < 60).then_some((h, mi, s))
}

/// A value together with the text it came from (Rails `<attr>_before_type_cast` and
/// `<attr>_came_from_user?`): the text a user typed, the typed value it casts to, and whether the
/// text is the user's or the database's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Casted<T> {
    raw: String,
    value: Option<T>,
    from_user: bool,
}

impl<T> Casted<T> {
    /// Text from a user (a request parameter) cast by `cast`.
    #[must_use]
    pub fn from_user(raw: &str, cast: impl FnOnce(&str) -> Option<T>) -> Self {
        Self {
            raw: raw.to_owned(),
            value: cast(raw),
            from_user: true,
        }
    }

    /// A value assembled from several parameters (Rails `written_on(1i)` ..): the text is the value's own,
    /// and the user typed no single piece of it, so `came_from_user?` is false.
    #[must_use]
    pub fn assembled(raw: impl Into<String>, value: Option<T>) -> Self {
        Self {
            raw: raw.into(),
            value,
            from_user: false,
        }
    }

    /// A value read from the database: its text, and no user.
    #[must_use]
    pub fn from_database(raw: impl Into<String>, value: Option<T>) -> Self {
        Self {
            raw: raw.into(),
            value,
            from_user: false,
        }
    }

    /// Rails `<attr>_before_type_cast`.
    #[must_use]
    pub fn before_type_cast(&self) -> &str {
        &self.raw
    }

    /// Rails `<attr>_came_from_user?`.
    #[must_use]
    pub const fn came_from_user(&self) -> bool {
        self.from_user
    }

    /// The cast value (Rails `<attr>`).
    #[must_use]
    pub const fn value(&self) -> &Option<T> {
        &self.value
    }
}

/// `ActiveModel::Type::Decimal#cast` for a type with a `precision` and a `scale`, either of which may be absent. A
/// float is rounded to the scale and then, when there is a precision, to that many significant digits (at most
/// `Float::DIG + 1`); a fraction has `precision` significant digits, 18 without one; an integer, a decimal and text
/// are exact. The result is rounded half up to the scale.
#[must_use]
pub fn decimal_value(
    input: AttributeInput,
    precision: Option<u32>,
    scale: Option<u32>,
) -> Option<Decimal> {
    use rust_decimal::RoundingStrategy::MidpointAwayFromZero as HalfUp;
    let value = match input {
        // `true.to_s.to_d`: Rails reads the word, which is not a number.
        AttributeInput::Bool(_) => Decimal::ZERO,
        AttributeInput::Int(n) => Decimal::from(n),
        AttributeInput::BigInt(n) => Decimal::try_from_i128_with_scale(n, 0).ok()?,
        AttributeInput::Float(f) => float_to_decimal(f, precision, scale)?,
        AttributeInput::Ratio(n, d) => Decimal::from(n)
            .checked_div(Decimal::from(d))?
            .round_sf_with_strategy(precision.unwrap_or(18), HalfUp)?,
        AttributeInput::Text(t) => decimal(&t)?,
        AttributeInput::Decimal(d) => d,
        AttributeInput::Nil
        | AttributeInput::Time(_)
        | AttributeInput::Date(_)
        | AttributeInput::Json(_)
        | AttributeInput::Bytes(_) => return None,
    };
    Some(scale.map_or(value, |scale| value.round_dp_with_strategy(scale, HalfUp)))
}

fn float_to_decimal(value: f64, precision: Option<u32>, scale: Option<u32>) -> Option<Decimal> {
    let value = scale.map_or(value, |scale| super::ruby_round(value, scale));
    let text = match precision.map(|precision| precision.min(16)) {
        None | Some(0) => value.to_string(),
        Some(digits) => format!("{:.*e}", (digits - 1) as usize, value),
    };
    text.parse()
        .or_else(|_| Decimal::from_scientific(&text))
        .ok()
}

/// `attribute :x, :decimal, precision: P, scale: S` over a decimal column: the value [`decimal_value`] makes, rounded as
/// the column's `numeric(P, S)` would when it is read.
pub struct DecimalAttr<const P: u32, const S: u32>;

impl<const P: u32, const S: u32> AttributeType for DecimalAttr<P, S> {
    type Value = Decimal;
    type Db = Decimal;
    const PRECISION: Option<u32> = Some(P);
    const SCALE: Option<u32> = Some(S);
    fn cast(input: AttributeInput) -> crate::error::Result<Option<Decimal>> {
        Ok(decimal_value(input, Some(P), Some(S)))
    }
    fn deserialize(db: Decimal) -> Decimal {
        crate::types::cast_decimal::<P, S>(db)
    }
    fn serialize(value: &Decimal) -> Decimal {
        *value
    }
    fn changed_by(old: Option<&Decimal>, new: Option<&Decimal>, input: &AttributeInput) -> bool {
        super::numeric_changed::<Self>(old, new, input)
    }
}

/// `attribute :x, :big_integer` over a `numeric` column: a whole number past 64 bits. The column has no size to
/// check.
pub struct BigIntegerAttr;

impl AttributeType for BigIntegerAttr {
    type Value = i128;
    type Db = i128;
    fn cast(input: AttributeInput) -> crate::error::Result<Option<i128>> {
        use rust_decimal::prelude::ToPrimitive as _;
        Ok(match input {
            AttributeInput::BigInt(n) => Some(n),
            AttributeInput::Text(t) => (!blank(&t)).then(|| ruby_to_i(&t, CAST_BYTES)),
            AttributeInput::Decimal(d) => d.to_i128(),
            other => IntegerAttr::<i64>::cast(other)?.map(i128::from),
        })
    }
    fn deserialize(db: i128) -> i128 {
        db
    }
    fn serialize(value: &i128) -> i128 {
        *value
    }
    fn changed_by(old: Option<&i128>, new: Option<&i128>, input: &AttributeInput) -> bool {
        super::numeric_changed::<Self>(old, new, input)
    }
}

/// `attribute :x, :binary`: bytes. Text is its UTF-8 bytes, and any other value the bytes of its text.
pub struct BinaryAttr;

impl AttributeType for BinaryAttr {
    type Value = Vec<u8>;
    type Db = Vec<u8>;
    fn cast(input: AttributeInput) -> crate::error::Result<Option<Vec<u8>>> {
        Ok(match input {
            AttributeInput::Bytes(b) => Some(b),
            other => super::StringAttr::<0>::cast(other)?.map(String::into_bytes),
        })
    }
    fn deserialize(db: Vec<u8>) -> Vec<u8> {
        db
    }
    fn serialize(value: &Vec<u8>) -> Vec<u8> {
        value.clone()
    }
}

/// `attribute :x, :time, precision: P` over a `time` column: a clock, with its offset applied. The day in the
/// text is dropped. A time zone aware one is [`ZonedTimeOfDayAttr`](crate::zone::ZonedTimeOfDayAttr).
pub struct TimeAttr<const P: u32>;

impl<const P: u32> AttributeType for TimeAttr<P> {
    type Value = chrono::NaiveTime;
    type Db = chrono::NaiveTime;
    const PRECISION: Option<u32> = Some(P);
    fn cast(input: AttributeInput) -> crate::error::Result<Option<chrono::NaiveTime>> {
        Ok(match input {
            AttributeInput::Text(t) => time(&t).map(|t| t.truncated(P)),
            AttributeInput::Time(t) => Some(t.time().truncated(P)),
            _ => None,
        })
    }
    fn deserialize(db: chrono::NaiveTime) -> chrono::NaiveTime {
        db
    }
    fn serialize(value: &chrono::NaiveTime) -> chrono::NaiveTime {
        *value
    }
}

/// `attribute :x, :decimal` with no precision and no scale: an integer or a string is exact, a float is the shortest
/// decimal that reads back as it, and nothing is rounded.
#[derive(Debug, Clone, Copy)]
pub struct ExactDecimalAttr;

impl crate::types::AttributeType for ExactDecimalAttr {
    type Value = Decimal;
    type Db = Decimal;
    fn cast(input: crate::types::AttributeInput) -> crate::error::Result<Option<Decimal>> {
        let input = match input {
            crate::types::AttributeInput::Float(f) => {
                crate::types::AttributeInput::Text(f.to_string())
            }
            other => other,
        };
        // `DecimalAttr` rounds nothing at the largest scale a `Decimal` holds.
        DecimalAttr::<28, 28>::cast(input)
    }
    fn deserialize(db: Decimal) -> Decimal {
        db
    }
    fn serialize(value: &Decimal) -> Decimal {
        *value
    }
}

/// `attribute :x, :boolean` over a boolean column: `nil` and `""` are nil, `0 f F false FALSE off OFF` and a zero number are false,
/// everything else true.
pub struct BooleanAttr;

impl AttributeType for BooleanAttr {
    type Value = bool;
    type Db = bool;
    fn cast(input: AttributeInput) -> crate::error::Result<Option<bool>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Bool(b) => Some(b),
            AttributeInput::Int(n) => Some(n != 0),
            AttributeInput::BigInt(n) => Some(n != 0),
            // Rails tests `FALSE_VALUES.include?(value)` on a Set: only the integer 0 is in it, not `0.0` or `BigDecimal("0")`.
            AttributeInput::Float(_) | AttributeInput::Decimal(_) | AttributeInput::Ratio(..) => {
                Some(true)
            }
            AttributeInput::Text(t) => boolean(&t),
            AttributeInput::Time(_)
            | AttributeInput::Date(_)
            | AttributeInput::Json(_)
            | AttributeInput::Bytes(_) => Some(true),
        })
    }
    fn deserialize(db: bool) -> bool {
        db
    }
    fn serialize(value: &bool) -> bool {
        *value
    }
}

/// `attribute :x, :date` over a date column: a string reads as Rails' `fast_string_to_date` / `fallback_string_to_date` do
/// (`date`), a time keeps its day, anything else is nil. PostgreSQL's `infinity` is an error: `Infinitable<Date>` holds it.
pub struct DateAttr;

impl AttributeType for DateAttr {
    type Value = Date;
    type Db = Date;
    fn cast(input: AttributeInput) -> crate::error::Result<Option<Date>> {
        refuse_infinity(&input, "pg::Infinitable<Date>")?;
        Ok(match input {
            AttributeInput::Date(d) => Some(d),
            AttributeInput::Time(t) => Some(t.date()),
            AttributeInput::Text(t) => date(&t),
            _ => None,
        })
    }
    fn deserialize(db: Date) -> Date {
        db
    }
    fn serialize(value: &Date) -> Date {
        *value
    }
}

/// `attribute :x, :json` over a text column: an assigned value is the document it encodes (a string stays a string, as in
/// Rails, which encodes and decodes it), the column holds its JSON text, and text that is not JSON reads as `null`.
pub struct JsonAttr;

impl AttributeType for JsonAttr {
    type Value = serde_json::Value;
    type Db = String;
    fn cast(input: AttributeInput) -> crate::error::Result<Option<serde_json::Value>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Bool(b) => Some(serde_json::Value::Bool(b)),
            AttributeInput::Int(n) => Some(n.into()),
            AttributeInput::BigInt(n) => Some(serde_json::Value::String(n.to_string())),
            AttributeInput::Float(f) => {
                serde_json::Number::from_f64(f).map(serde_json::Value::Number)
            }
            AttributeInput::Text(t) => Some(serde_json::Value::String(t)),
            AttributeInput::Decimal(d) => Some(serde_json::Value::String(d.to_string())),
            AttributeInput::Ratio(n, d) => Some(serde_json::Value::String(format!("{n}/{d}"))),
            AttributeInput::Time(t) => Some(serde_json::Value::String(t.to_string())),
            AttributeInput::Date(d) => Some(serde_json::Value::String(d.to_string())),
            AttributeInput::Json(j) => Some(j),
            AttributeInput::Bytes(b) => Some(serde_json::Value::String(
                String::from_utf8_lossy(&b).into_owned(),
            )),
        })
    }
    fn deserialize(db: String) -> serde_json::Value {
        serde_json::from_str(&db).unwrap_or(serde_json::Value::Null)
    }
    fn serialize(value: &serde_json::Value) -> String {
        value.to_string()
    }
}
