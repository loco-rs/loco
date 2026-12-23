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
//! `D Mon YYYY` and `Mon D YYYY`. Any other text is `nil` where Ruby may find a date in it.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;

#[allow(unused_imports)]
use crate::types::Date;

/// A number out of range for the column's size (Rails `ActiveModel::RangeError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeError(pub String);

impl std::fmt::Display for RangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RangeError {}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Ruby `String#to_i` on the first 16 bytes (Rails slices a longer string, `limit * 4`).
fn ruby_to_i(text: &str) -> i128 {
    let mut end = text.len().min(16);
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
            value = value * 10 + i128::from(b - b'0');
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
    i64::try_from(ruby_to_i(text)).ok()
}

/// The value an assignment writes: the cast value (`"abc"` is 0, as `Post.new(views: "abc")` holds 0) checked
/// against the column's size (Rails `serialize_cast_value`).
///
/// # Errors
/// [`RangeError`] when the number does not fit `bytes` bytes.
pub fn integer_for_write(text: &str, bytes: u32) -> Result<Option<i64>, RangeError> {
    let Some(value) = integer(text) else {
        return Ok(None);
    };
    // `i128`: an 8-byte column (every SQLite `integer`, a `bigint`) has the limit 2^63, which an `i64` cannot hold.
    let limit = 1_i128 << (bytes * 8 - 1);
    if i128::from(value) >= limit || i128::from(value) < -limit {
        return Err(RangeError(format!(
            "{value} is out of range for ActiveModel::Type::Integer with limit {bytes} bytes"
        )));
    }
    Ok(Some(value))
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
fn non_numeric(text: &str) -> bool {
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
    let value = ruby_to_i(text);
    if value == 0 && text != "0" && non_numeric(text) {
        return Ok(None);
    }
    let limit = 1_i128 << (bytes * 8 - 1);
    if value >= limit || value < -limit {
        return Err(RangeError(format!(
            "{value} is out of range for ActiveModel::Type::Integer with limit {bytes} bytes"
        )));
    }
    Ok(Some(i64::try_from(value).unwrap_or(0)))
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
    None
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
    if text.is_empty() {
        return None;
    }
    let (day, rest) = match text.find(['T', ' ']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let p: Vec<&str> = day.split('-').collect();
    let iso_day = p.len() == 3 && all_digits(p[0], 4) && all_digits(p[1], 2) && all_digits(p[2], 2);
    if let (true, Some(rest)) = (iso_day, rest) {
        let (clock, zone) = match rest.find(['Z', '+', '-']) {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        };
        let (whole, frac) = clock.split_once('.').map_or((clock, ""), |(a, b)| (a, b));
        let t: Vec<&str> = whole.split(':').collect();
        let frac_ok = frac.is_empty() || frac.bytes().all(|b| b.is_ascii_digit());
        if t.len() == 3 && t.iter().all(|x| all_digits(x, 2)) && frac_ok {
            let micro: u32 = format!("{:0<6}", &frac[..frac.len().min(6)])
                .parse()
                .unwrap_or(0);
            let mut out = ruby_time_utc(
                p[0].parse().ok()?,
                p[1].parse().ok()?,
                p[2].parse().ok()?,
                t[0].parse().ok()?,
                t[1].parse().ok()?,
                t[2].parse().ok()?,
                micro,
            )?;
            if !zone.is_empty() && zone != "Z" {
                let sign = if zone.starts_with('-') { -1 } else { 1 };
                let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
                if (digits.len() != 2 && digits.len() != 4)
                    || zone[1..].chars().any(|c| !c.is_ascii_digit() && c != ':')
                {
                    return None;
                }
                let hh: i64 = digits[..2].parse().ok()?;
                let mm: i64 = if digits.len() == 4 {
                    digits[2..].parse().ok()?
                } else {
                    0
                };
                out -= chrono::Duration::minutes(sign * (hh * 60 + mm));
            }
            return Some(out);
        }
        return None;
    }
    // A date in one of the free forms, then a clock: `04/07/2017 2:19pm`, `2017/07/04 14:19:00`.
    if let Some((day_text, clock_text)) = text.trim().split_once(' ')
        && let (Some(d), Some((h, mi, s))) = (date(day_text), clock(clock_text))
    {
        let naive = d.and_hms_opt(h, mi, s)?;
        return Some(Utc.from_utc_datetime(&naive));
    }
    let d = date(text)?;
    Some(Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?))
}

/// `ActiveRecord::Type::Time#cast` of text: the time of day, on `2000-01-01` in Rails. A clock
/// (`5:42:00AM`, `14:19`) or a date and time (its time of day); anything else is `nil`.
#[must_use]
pub fn time(text: &str) -> Option<chrono::NaiveTime> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((h, mi, s)) = clock(t) {
        return chrono::NaiveTime::from_hms_opt(h, mi, s);
    }
    datetime(t).map(|d| d.time())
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

/// `attribute :x, :decimal, precision: P, scale: S` over a decimal column: an integer or a string is exact, a float is first
/// rounded to `P` significant digits (at most `Float::DIG + 1`, Rails' `convert_float_to_big_decimal`), then every value is
/// rounded half up to the scale and, as the column's `numeric(P, S)` would, to `P` digits.
pub struct DecimalAttr<const P: u32, const S: u32>;

impl<const P: u32, const S: u32> crate::types::AttributeType for DecimalAttr<P, S> {
    type Value = Decimal;
    type Db = Decimal;
    const PRECISION: Option<u32> = Some(P);
    const SCALE: Option<u32> = Some(S);
    fn cast(input: crate::types::AttributeInput) -> crate::error::Result<Option<Decimal>> {
        let exact = match input {
            crate::types::AttributeInput::Nil
            | crate::types::AttributeInput::Time(_)
            | crate::types::AttributeInput::Date(_)
            | crate::types::AttributeInput::Json(_)
            | crate::types::AttributeInput::Bytes(_) => None,
            // `true.to_s.to_d`: Rails reads the word, which is not a number.
            crate::types::AttributeInput::Bool(_) => Some(Decimal::ZERO),
            crate::types::AttributeInput::Int(n) => Some(Decimal::from(n)),
            crate::types::AttributeInput::Float(f) => {
                let digits = P.min(16);
                let text = if digits == 0 {
                    f.to_string()
                } else {
                    format!("{:.*e}", (digits - 1) as usize, f)
                };
                text.parse::<Decimal>()
                    .or_else(|_| Decimal::from_scientific(&text))
                    .ok()
            }
            crate::types::AttributeInput::Text(t) => decimal(&t),
            crate::types::AttributeInput::Decimal(d) => Some(d),
        };
        Ok(exact.map(|d| {
            d.round_dp_with_strategy(S, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        }))
    }
    fn deserialize(db: Decimal) -> Decimal {
        crate::types::cast_decimal::<P, S>(db)
    }
    fn serialize(value: &Decimal) -> Decimal {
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

impl crate::types::AttributeType for BooleanAttr {
    type Value = bool;
    type Db = bool;
    fn cast(input: crate::types::AttributeInput) -> crate::error::Result<Option<bool>> {
        Ok(match input {
            crate::types::AttributeInput::Nil => None,
            crate::types::AttributeInput::Bool(b) => Some(b),
            crate::types::AttributeInput::Int(n) => Some(n != 0),
            // Rails tests `FALSE_VALUES.include?(value)` on a Set: only the integer 0 is in it, not `0.0` or `BigDecimal("0")`.
            crate::types::AttributeInput::Float(_) | crate::types::AttributeInput::Decimal(_) => {
                Some(true)
            }
            crate::types::AttributeInput::Text(t) => boolean(&t),
            crate::types::AttributeInput::Time(_)
            | crate::types::AttributeInput::Date(_)
            | crate::types::AttributeInput::Json(_)
            | crate::types::AttributeInput::Bytes(_) => Some(true),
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
/// (`date`), a time keeps its day, anything else is nil.
pub struct DateAttr;

impl crate::types::AttributeType for DateAttr {
    type Value = Date;
    type Db = Date;
    fn cast(input: crate::types::AttributeInput) -> crate::error::Result<Option<Date>> {
        Ok(match input {
            crate::types::AttributeInput::Date(d) => Some(d),
            crate::types::AttributeInput::Time(t) => Some(t.date()),
            crate::types::AttributeInput::Text(t) => date(&t),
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

impl crate::types::AttributeType for JsonAttr {
    type Value = serde_json::Value;
    type Db = String;
    fn cast(
        input: crate::types::AttributeInput,
    ) -> crate::error::Result<Option<serde_json::Value>> {
        Ok(match input {
            crate::types::AttributeInput::Nil => None,
            crate::types::AttributeInput::Bool(b) => Some(serde_json::Value::Bool(b)),
            crate::types::AttributeInput::Int(n) => Some(n.into()),
            crate::types::AttributeInput::Float(f) => {
                serde_json::Number::from_f64(f).map(serde_json::Value::Number)
            }
            crate::types::AttributeInput::Text(t) => Some(serde_json::Value::String(t)),
            crate::types::AttributeInput::Decimal(d) => {
                Some(serde_json::Value::String(d.to_string()))
            }
            crate::types::AttributeInput::Time(t) => Some(serde_json::Value::String(t.to_string())),
            crate::types::AttributeInput::Date(d) => Some(serde_json::Value::String(d.to_string())),
            crate::types::AttributeInput::Json(j) => Some(j),
            crate::types::AttributeInput::Bytes(b) => Some(serde_json::Value::String(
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
