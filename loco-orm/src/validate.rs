//! The rules `#[validate(..)]` generates calls to.
//!
//! A rule is a function from the typed value (`Option<&T>`: the column is NULL or not set
//! when `None`) to the [`ErrorKind`] it breaks, or `None`. Rails' `errors` is a
//! `ValidationErrors`; a failed write answers `Error::Validation(errors)`.

use crate::error::ErrorKind;

mod args;
mod comparison;
mod number;
mod text_range;
pub use args::{
    with_draft, with_message_data, BlankKnown, BlankNever, Bound, BoundCall, BoundDraft,
    BoundValue, MessageData,
};
pub use comparison::{
    acceptance, accepts, comparison, Acceptable, BoundDisplay, BoundText, Comparable, RubyText,
};
pub use number::{
    numeric_errors, numericality, Compare, GivenNumber, Number, NumberRange, NumberRules, Numeric,
};

/// What Rails calls `blank?`.
pub trait Blank {
    /// Nil-like or whitespace only.
    #[doc(hidden)]
    fn is_blank(&self) -> bool;
}

impl Blank for String {
    fn is_blank(&self) -> bool {
        self.trim().is_empty()
    }
}
/// The rules of an `#[encrypts]` field read its clear text, as in Rails.
#[cfg(feature = "encryption")]
impl<S: crate::encryption::Scheme> Blank for crate::encryption::Encrypted<S> {
    fn is_blank(&self) -> bool {
        self.0.is_blank()
    }
}
impl<T> Blank for Vec<T> {
    fn is_blank(&self) -> bool {
        self.is_empty()
    }
}
impl Blank for bool {
    fn is_blank(&self) -> bool {
        !*self
    }
}
macro_rules! never_blank {
    ($($t:ty),*) => {$(impl Blank for $t { fn is_blank(&self) -> bool { false } })*};
}
never_blank!(i16, i32, i64, f32, f64);

never_blank!(
    rust_decimal::Decimal,
    uuid::Uuid,
    chrono::NaiveDate,
    chrono::NaiveTime,
    chrono::NaiveDateTime
);
impl<Tz: chrono::TimeZone> Blank for chrono::DateTime<Tz> {
    fn is_blank(&self) -> bool {
        false
    }
}

/// A key is never blank (`validates_presence_of :human` on the key of a `belongs_to`: only a
/// missing key fails).
impl<M, K> Blank for crate::types::Id<M, K> {
    fn is_blank(&self) -> bool {
        false
    }
}

/// What `length` counts.
#[doc(hidden)]
pub trait Measure {
    /// Characters of a string, items of a list.
    fn measure(&self) -> usize;
}
impl Measure for String {
    fn measure(&self) -> usize {
        self.chars().count()
    }
}
#[cfg(feature = "encryption")]
impl<S: crate::encryption::Scheme> Measure for crate::encryption::Encrypted<S> {
    fn measure(&self) -> usize {
        self.0.measure()
    }
}

impl<T> Measure for Vec<T> {
    fn measure(&self) -> usize {
        self.len()
    }
}
macro_rules! measure_text {
    ($($t:ty),*) => {$(
        /// The characters it is written with, as Rails measures a number.
        impl Measure for $t { fn measure(&self) -> usize { self.to_string().len() } }
    )*};
}
measure_text!(i16, i32, i64);

/// `presence`: not NULL, not blank.
#[must_use]
pub fn presence<T: Blank>(value: Option<&T>) -> Option<ErrorKind> {
    value
        .is_none_or(Blank::is_blank)
        .then_some(ErrorKind::Blank)
}

/// `absence`: NULL or blank.
#[must_use]
pub fn absence<T: Blank>(value: Option<&T>) -> Option<ErrorKind> {
    value
        .is_some_and(|v| !v.is_blank())
        .then_some(ErrorKind::Present)
}

/// The bounds of a `length(..)` rule, resolved.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LengthBounds {
    pub is: Option<usize>,
    pub minimum: Option<usize>,
    pub maximum: Option<usize>,
    /// Neither `allow_nil` nor `allow_blank` was given, `false` included: Rails lets NULL pass
    /// `maximum` only then.
    pub null_fits_maximum: bool,
}

/// The bounds of `length(within = range)`, as Rails reads a `Range`.
#[doc(hidden)]
pub fn length_range(range: &impl std::ops::RangeBounds<usize>) -> (Option<usize>, Option<usize>) {
    use std::ops::Bound::{Excluded, Included, Unbounded};
    let minimum = match range.start_bound() {
        Included(n) => Some(*n),
        Excluded(n) => Some(n + 1),
        Unbounded => None,
    };
    let maximum = match range.end_bound() {
        Included(n) => Some(*n),
        Excluded(n) => Some(n.saturating_sub(1)),
        Unbounded => None,
    };
    (minimum, maximum)
}

/// `length(is, minimum, maximum)`: each bound the value breaks, in that order. NULL breaks `is`
/// and `minimum` whatever they are (Rails).
#[doc(hidden)]
#[must_use]
pub fn length<T: Measure>(value: Option<&T>, bounds: LengthBounds) -> Vec<ErrorKind> {
    let n = value.map(Measure::measure);
    let mut broken = Vec::new();
    if let Some(count) = bounds.is.filter(|c| n != Some(*c)) {
        broken.push(ErrorKind::WrongLength { count });
    }
    if let Some(count) = bounds.minimum.filter(|c| n.is_none_or(|n| n < *c)) {
        broken.push(ErrorKind::TooShort { count });
    }
    if let Some(count) = bounds
        .maximum
        .filter(|c| n.map_or(!bounds.null_fits_maximum, |n| n > *c))
    {
        broken.push(ErrorKind::TooLong { count });
    }
    broken
}

/// `range(min, max)` on any ordered value. NULL is `blank`, as in Rails' comparison.
#[must_use]
pub fn range<T: PartialOrd + ToString>(
    value: Option<&T>,
    min: Option<&T>,
    max: Option<&T>,
) -> Option<ErrorKind> {
    let Some(v) = value else {
        return Some(ErrorKind::Blank);
    };
    if let Some(bound) = min.filter(|b| v < *b) {
        return Some(ErrorKind::GreaterThanOrEqualTo {
            count: bound.to_string(),
        });
    }
    max.filter(|b| v > *b)
        .map(|bound| ErrorKind::LessThanOrEqualTo {
            count: bound.to_string(),
        })
}

/// What a decimal transient (`#[transient(decimal(precision = p, scale = s))]`) takes on
/// assignment: a float, text, a decimal or nothing, as Rails' `attribute :n, :decimal`
/// does.
#[derive(Clone, Debug, PartialEq)]
pub enum DecimalInput {
    /// `nil`: the attribute is nil.
    Nil,
    /// A `Float`.
    Float(f64),
    /// A `String`: blank is nil, otherwise Ruby's `String#to_d` prefix parse.
    Text(String),
    /// A `BigDecimal` or an integer.
    Number(rust_decimal::Decimal),
}
impl From<f64> for DecimalInput {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<&str> for DecimalInput {
    fn from(v: &str) -> Self {
        Self::Text(v.to_owned())
    }
}
impl From<String> for DecimalInput {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}
impl From<rust_decimal::Decimal> for DecimalInput {
    fn from(v: rust_decimal::Decimal) -> Self {
        Self::Number(v)
    }
}
impl From<i64> for DecimalInput {
    fn from(v: i64) -> Self {
        Self::Number(v.into())
    }
}
impl From<i32> for DecimalInput {
    fn from(v: i32) -> Self {
        Self::Number(v.into())
    }
}
impl DecimalInput {
    /// The [`TEXTUAL`] marker for this value of `column`, if it is a text or a float.
    pub(crate) fn textual(
        &self,
        column: &str,
        cast: &crate::types::Bind,
    ) -> Option<crate::types::Bind> {
        match self {
            Self::Text(text) => textual(column, text, cast),
            Self::Float(f) => written(column, &ruby_float(*f), cast),
            Self::Nil | Self::Number(_) => None,
        }
    }

    /// Whether `numericality` reads this value as a float, at 15 significant digits: a float or a text with a
    /// fraction, as in Rails, which checks the value before its cast. Only a value with more digits needs to
    /// know.
    pub(crate) fn floats(&self, cast: &crate::types::Bind) -> bool {
        let crate::types::Bind::Decimal(d) = cast else {
            return false;
        };
        let as_float = match self {
            Self::Float(_) => true,
            Self::Text(text) => !number::integer_text(text),
            Self::Nil | Self::Number(_) => false,
        };
        as_float && round_digits(*d, 15) != *d
    }
}
impl<T: Into<Self>> From<Option<T>> for DecimalInput {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Nil, Into::into)
    }
}

/// The cast of `attribute :n, :decimal, precision: p, scale: s` (`ActiveModel::Type::Decimal`):
/// a float is rounded with `Float#round(scale)` on its binary value, then to `precision`
/// significant digits (at most 16, Rails' `Float::DIG + 1`) through its shortest decimal text;
/// without a precision it is its shortest text, rounded to the scale as a `BigDecimal` is; text
/// is `String#to_d` (a numeric prefix, `0` when there is none; blank is nil); a decimal is only
/// scaled.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecimalCast {
    /// Significant digits.
    pub precision: Option<u32>,
    /// Digits after the point.
    pub scale: Option<u32>,
}

impl DecimalCast {
    /// The cast of a transient declared with these digits.
    #[must_use]
    pub const fn new(precision: Option<u32>, scale: Option<u32>) -> Self {
        Self { precision, scale }
    }

    fn apply_scale(self, d: rust_decimal::Decimal) -> rust_decimal::Decimal {
        match self.scale {
            Some(s) => {
                d.round_dp_with_strategy(s, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
            }
            None => d,
        }
    }

    /// [`cast`](Self::cast) as the bind a write sends: NULL for nil.
    #[doc(hidden)]
    #[must_use]
    pub fn bind(self, input: DecimalInput) -> crate::types::Bind {
        self.cast(input).map_or(
            crate::types::Bind::Null(crate::types::LogicalType::Decimal),
            |d| crate::types::SqlType::to_bind(&d),
        )
    }

    /// The value an assignment stores: `None` for nil and for blank text.
    #[must_use]
    pub fn cast(self, input: impl Into<DecimalInput>) -> Option<rust_decimal::Decimal> {
        use std::str::FromStr;
        let shortest = |f: f64| rust_decimal::Decimal::from_str(&f.to_string()).ok();
        let value = match input.into() {
            DecimalInput::Nil => return None,
            DecimalInput::Float(f) => match (self.precision, self.scale) {
                (Some(p), scale) => {
                    let rounded = scale.map_or(f, |s| ruby_float_round(f, s));
                    round_digits(shortest(rounded)?, p.min(16))
                }
                (None, _) => shortest(f)?,
            },
            DecimalInput::Text(text) => {
                if text.trim().is_empty() {
                    return None;
                }
                string_to_d(&text)
            }
            DecimalInput::Number(n) => n,
        };
        Some(self.apply_scale(value))
    }
}

/// Ruby's `Float#round(ndigits)` (half up on the binary value, with its correction step).
fn ruby_float_round(x: f64, ndigits: u32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let (_, exponent) = frexp(x);
    let digits = i32::try_from(ndigits).unwrap_or(i32::MAX);
    let overflow = digits
        >= 17
            - if exponent > 0 {
                exponent / 4
            } else {
                exponent / 3 - 1
            };
    if overflow || digits > 14 {
        return x;
    }
    let underflow = digits
        < -(if exponent > 0 {
            exponent / 3 + 1
        } else {
            exponent / 4
        });
    if x > 0.0 && underflow {
        return 0.0;
    }
    let s = 10f64.powi(digits);
    let mut f = (x * s).round();
    if x > 0.0 {
        if (f + 0.5) / s <= x {
            f += 1.0;
        }
    } else if (f - 0.5) / s >= x {
        f -= 1.0;
    }
    f / s
}

/// C `frexp`: the binary exponent of `x` (`x = m * 2^e`, `0.5 <= |m| < 1`).
fn frexp(x: f64) -> (f64, i32) {
    let bits = x.to_bits();
    let raw = i32::try_from((bits >> 52) & 0x7ff).unwrap_or(0);
    if raw == 0 {
        // subnormal: scale up first
        let (m, e) = frexp(x * 2f64.powi(54));
        return (m, e - 54);
    }
    let exponent = raw - 1022;
    (
        f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52)),
        exponent,
    )
}

/// Digits of `bytes` from `*i`, one `_` allowed between two digits: they are pushed to `out`
/// and `*i` moves past them. Whether any digit was read.
fn scan_digits(bytes: &[u8], i: &mut usize, out: &mut String) -> bool {
    let start = *i;
    while *i < bytes.len() {
        match bytes[*i] {
            b'0'..=b'9' => out.push(char::from(bytes[*i])),
            b'_' if *i > start
                && bytes[*i - 1].is_ascii_digit()
                && bytes.get(*i + 1).is_some_and(u8::is_ascii_digit) => {}
            _ => break,
        }
        *i += 1;
    }
    *i > start
}

/// The `e<sign><digits>` tail of a number at `bytes[i]`, appended to `out` when it has digits.
fn scan_exponent(bytes: &[u8], i: usize, out: &mut String) {
    if !matches!(bytes.get(i), Some(b'e' | b'E')) {
        return;
    }
    let mut j = i + 1;
    let mut exp = String::from("e");
    if let Some(sign @ (b'+' | b'-')) = bytes.get(j) {
        exp.push(char::from(*sign));
        j += 1;
    }
    if scan_digits(bytes, &mut j, &mut exp) {
        out.push_str(&exp);
    }
}

/// Ruby's `String#to_d`: leading whitespace, a sign, digits with single `_` between digits, an
/// optional fraction and exponent; whatever follows is ignored, and no number at all is `0`. A number
/// past what a `Decimal` holds is its limit.
pub(crate) fn string_to_d(text: &str) -> rust_decimal::Decimal {
    use std::str::FromStr;
    let bytes = text
        .trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
        .as_bytes();
    let mut i = 0;
    let mut out = String::new();
    if let Some(sign @ (b'+' | b'-')) = bytes.first() {
        if *sign == b'-' {
            out.push('-');
        }
        i += 1;
    }
    let mut any = scan_digits(bytes, &mut i, &mut out);
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        if !any {
            out.push('0');
        }
        out.push('.');
        any = scan_digits(bytes, &mut i, &mut out) || any;
    }
    if !any {
        return rust_decimal::Decimal::ZERO;
    }
    scan_exponent(bytes, i, &mut out);
    rust_decimal::Decimal::from_str(&out)
        .or_else(|_| rust_decimal::Decimal::from_scientific(&out))
        .unwrap_or_else(|_| match out.parse::<f64>() {
            Ok(n) if n >= 1.0 => rust_decimal::Decimal::MAX,
            Ok(n) if n <= -1.0 => rust_decimal::Decimal::MIN,
            _ => rust_decimal::Decimal::ZERO,
        })
}

/// `value.to_d(digits)`: rounded half away from zero to `digits` significant digits.
#[doc(hidden)]
#[must_use]
pub fn round_digits(value: rust_decimal::Decimal, digits: u32) -> rust_decimal::Decimal {
    value
        .round_sf_with_strategy(digits, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        .unwrap_or(value)
}

/// `range(min, max, digits = n)` on a decimal: Rails' numericality compares the value and the
/// bounds each rounded to `digits` significant digits (`Float::DIG`, 15, unless the column says
/// less). NULL is `blank`.
#[doc(hidden)]
#[must_use]
pub fn range_digits(
    value: Option<&rust_decimal::Decimal>,
    min: Option<&rust_decimal::Decimal>,
    max: Option<&rust_decimal::Decimal>,
    digits: u32,
) -> Option<ErrorKind> {
    let Some(value) = value else {
        return Some(ErrorKind::Blank);
    };
    let v = round_digits(*value, digits);
    if let Some(bound) = min.filter(|b| v < round_digits(**b, digits)) {
        return Some(ErrorKind::GreaterThanOrEqualTo {
            count: bound.to_string(),
        });
    }
    max.filter(|b| v > round_digits(**b, digits))
        .map(|bound| ErrorKind::LessThanOrEqualTo {
            count: bound.to_string(),
        })
}

/// Rails' `enum :x, .., validate: true`: text naming no variant is an `inclusion` error on the
/// column instead of the `ArgumentError` an assignment raises. A NULL value (`None`) passes.
///
/// # Errors
/// `ErrorKind::Inclusion` when `label` names no variant of `E`.
pub fn enum_label<E: crate::types::EnumLabels>(
    label: Option<&str>,
) -> Result<Option<E>, ErrorKind> {
    match label {
        None => Ok(None),
        Some(text) => E::from_label(text).map(Some).ok_or(ErrorKind::Inclusion),
    }
}

/// `inclusion(list)`: the value is one of the list, or of the range. NULL is in no list, as Rails has it;
/// `allow_nil` beside the rule lets it pass.
#[must_use]
pub fn inclusion<T, L: Members<T> + ?Sized>(value: Option<&T>, list: &L) -> Option<ErrorKind> {
    value
        .is_none_or(|v| !list.has(v))
        .then_some(ErrorKind::Inclusion)
}

/// `exclusion(list)`: the value is not one of the list, or of the range. NULL is in no list, so it passes.
#[must_use]
pub fn exclusion<T, L: Members<T> + ?Sized>(value: Option<&T>, list: &L) -> Option<ErrorKind> {
    value
        .is_some_and(|v| list.has(v))
        .then_some(ErrorKind::Exclusion)
}

/// `format(predicate)`: the typed predicate says whether the value is well formed. NULL is not, as
/// in Rails; `allow_nil` beside the rule lets it pass.
#[must_use]
pub fn format<T>(value: Option<&T>, ok: fn(&T) -> bool) -> Option<ErrorKind> {
    value.is_none_or(|v| !ok(v)).then_some(ErrorKind::Invalid)
}

/// `format(without = predicate)`: the predicate says which values are refused.
#[doc(hidden)]
#[must_use]
pub fn format_without<T>(value: Option<&T>, refused: fn(&T) -> bool) -> Option<ErrorKind> {
    value.is_some_and(refused).then_some(ErrorKind::Invalid)
}

/// `format` on text: the predicate takes `&str` (no `&String`) and must answer `wanted`. NULL reads
/// as the empty text (Rails matches `value.to_s`).
#[doc(hidden)]
#[must_use]
pub fn format_str(
    value: Option<&str>,
    matches: fn(&str) -> bool,
    wanted: bool,
) -> Option<ErrorKind> {
    (matches(value.unwrap_or_default()) != wanted).then_some(ErrorKind::Invalid)
}

/// `format(with = "regex")` and `format(without = "regex")` on text: whether the value matches must be
/// `wanted`. The macro checks a literal pattern when it expands, so a bad regex is a compile error.
/// NULL reads as the empty text (Rails matches `value.to_s`).
#[doc(hidden)]
#[must_use]
pub fn format_regex(value: Option<&str>, re: &regex::Regex, wanted: bool) -> Option<ErrorKind> {
    (re.is_match(value.unwrap_or_default()) != wanted).then_some(ErrorKind::Invalid)
}

/// `confirmation`: the attribute equals `<attribute>_confirmation`. A confirmation that was not
/// given is not checked.
#[doc(hidden)]
#[must_use]
pub fn confirmation<T: PartialEq + 'static>(
    attribute: &str,
    value: Option<&T>,
    given: Option<&T>,
    case_sensitive: bool,
) -> Option<ErrorKind> {
    let given = given?;
    let same = match (value.and_then(as_text), as_text(given)) {
        (Some(a), Some(b)) if !case_sensitive => a.eq_ignore_ascii_case(b),
        _ => value == Some(given),
    };
    (!same).then(|| ErrorKind::Confirmation {
        attribute: crate::error::humanize(attribute),
    })
}

/// The text of a `String`, when `T` is one.
fn as_text<T: 'static>(value: &T) -> Option<&str> {
    (value as &dyn std::any::Any)
        .downcast_ref::<String>()
        .map(String::as_str)
}

/// `email`: one `@`, a non-empty local part without spaces, and a dotted domain whose
/// labels are not empty. A NULL value passes (Rails' `allow_nil`); `presence` is its own rule.
#[must_use]
pub fn email(value: Option<&str>) -> Option<ErrorKind> {
    value.filter(|v| !is_email(v)).map(|_| ErrorKind::Invalid)
}

fn is_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !local.chars().any(|c| c.is_whitespace() || c == '@')
        && domain.contains('.')
        && domain
            .split('.')
            .all(|label| !label.is_empty() && !label.chars().any(|c| c.is_whitespace() || c == '@'))
}

/// `url`: an `http` or `https` URL with a host. A NULL value passes.
#[must_use]
pub fn url(value: Option<&str>) -> Option<ErrorKind> {
    value.filter(|v| !is_url(v)).map(|_| ErrorKind::Invalid)
}

fn is_url(value: &str) -> bool {
    let Some(rest) = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    !host.is_empty() && !value.chars().any(char::is_whitespace)
}

/// `uuid`: the canonical 8-4-4-4-12 hexadecimal text. A NULL value passes.
#[must_use]
pub fn uuid(value: Option<&str>) -> Option<ErrorKind> {
    value
        .filter(|v| ::uuid::Uuid::try_parse(v).is_err() || v.len() != 36)
        .map(|_| ErrorKind::Invalid)
}

/// What `inclusion` and `exclusion` take: a list or a range of the value's type.
#[doc(hidden)]
pub trait Members<T> {
    /// Whether the value is one of them.
    fn has(&self, value: &T) -> bool;
}
impl<T: PartialEq> Members<T> for [T] {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl<T: PartialEq, const N: usize> Members<T> for [T; N] {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl<T: PartialEq> Members<T> for Vec<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
// Rails' `in: %w[draft live]`: a list of string literals checks a `String` column.
impl<const N: usize> Members<String> for [&str; N] {
    fn has(&self, value: &String) -> bool {
        self.iter().any(|m| m == value)
    }
}
impl Members<String> for [&str] {
    fn has(&self, value: &String) -> bool {
        self.iter().any(|m| m == value)
    }
}
// Rails' `in: "text"`: Ruby's `String#include?`, the value is part of the text.
impl Members<String> for &str {
    fn has(&self, value: &String) -> bool {
        self.contains(value.as_str())
    }
}
// A list value is in the list when each of its elements is (Rails `value.all?`).
impl<T: PartialEq, const N: usize> Members<Vec<T>> for [T; N] {
    fn has(&self, value: &Vec<T>) -> bool {
        value.iter().all(|v| self.contains(v))
    }
}
impl<T: PartialEq> Members<Self> for Vec<T> {
    fn has(&self, value: &Self) -> bool {
        value.iter().all(|v| self.contains(v))
    }
}
impl<const N: usize> Members<Vec<String>> for [&str; N] {
    fn has(&self, value: &Vec<String>) -> bool {
        value.iter().all(|v| self.iter().any(|m| m == v))
    }
}
impl<T: PartialOrd + 'static> Members<T> for std::ops::RangeInclusive<T> {
    fn has(&self, value: &T) -> bool {
        text_range(self.start(), self.end(), value, false).unwrap_or_else(|| self.contains(value))
    }
}
impl<T: PartialOrd + 'static> Members<T> for std::ops::Range<T> {
    fn has(&self, value: &T) -> bool {
        text_range(&self.start, &self.end, value, true).unwrap_or_else(|| self.contains(value))
    }
}
impl<T: PartialOrd> Members<T> for std::ops::RangeFrom<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl<T: PartialOrd> Members<T> for std::ops::RangeTo<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl<T: PartialOrd> Members<T> for std::ops::RangeToInclusive<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl Members<String> for std::ops::RangeInclusive<&str> {
    fn has(&self, value: &String) -> bool {
        text_range::includes(self.start(), self.end(), value, false)
    }
}
impl Members<String> for std::ops::Range<&str> {
    fn has(&self, value: &String) -> bool {
        text_range::includes(self.start, self.end, value, true)
    }
}

/// Whether text is in a range of texts, when `T` is `String`.
fn text_range<T: 'static>(start: &T, end: &T, value: &T, exclusive: bool) -> Option<bool> {
    Some(text_range::includes(
        as_text(start)?,
        as_text(end)?,
        as_text(value)?,
        exclusive,
    ))
}

/// A validation context (Rails `on:`): when a rule runs.
///
/// A write checks the rules of its own context: [`Context::Create`] for an insert,
/// [`Context::Update`] for an update. A rule without `on` runs in every context. A model
/// with validation rules also gets an enum `<Model>Context` (`Create`, `Update` and the
/// names its rules give with `on = name`), which `.context(..)` takes (Rails
/// `save(context: :name)`, `valid?(:name)`).
pub trait ValidationContext: Copy {
    /// The context as a bit of a set.
    fn mask(self) -> u64;
    /// The context's name (`create`, `update`, or the name a rule gave with `on = name`): what
    /// travels from an owner to its associated records, whose own enums number it differently.
    fn context_name(self) -> ContextName;
}

/// The name of a validation context, as it travels from an owner to its associated records.
/// Only a context can make one ([`ValidationContext::context_name`]); there is no
/// public constructor from text, so a record is never asked for a context by a raw string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextName(&'static str);

impl ContextName {
    /// Used by the generated context enums.
    #[doc(hidden)]
    #[must_use]
    pub const fn __new(name: &'static str) -> Self {
        Self(name)
    }

    /// The name, for a model to find its own bit.
    #[doc(hidden)]
    #[must_use]
    pub const fn __as_str(self) -> &'static str {
        self.0
    }
}

/// The two contexts every model has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// An insert (`on: :create`).
    Create,
    /// An update of a stored row (`on: :update`).
    Update,
    /// Neither: a rule with `on` does not run. It is Active Model's `valid?`, for a model that checks input and is
    /// not written.
    None,
}

/// The bit of [`Context::None`], which no rule has.
#[doc(hidden)]
pub const NO_CONTEXT: u64 = 1 << 62;

impl ValidationContext for Context {
    fn mask(self) -> u64 {
        match self {
            Self::Create => 1,
            Self::Update => 2,
            Self::None => NO_CONTEXT,
        }
    }
    fn context_name(self) -> ContextName {
        match self {
            Self::Create => ContextName("create"),
            Self::Update => ContextName("update"),
            Self::None => ContextName(""),
        }
    }
}

/// One context, or a list of them (Rails `on: :publish`, `on: [:publish, :archive]`).
pub trait ValidationContexts {
    /// The contexts as a set of bits.
    fn masks(&self) -> u64;
}

impl<C: ValidationContext> ValidationContexts for C {
    fn masks(&self) -> u64 {
        self.mask()
    }
}

impl ValidationContexts for crate::error::Op {
    fn masks(&self) -> u64 {
        match self {
            Self::Create => Context::Create.mask(),
            Self::Update => Context::Update.mask(),
            // Nothing is validated when a row is deleted.
            Self::Delete => 0,
        }
    }
}

impl<C: ValidationContext, const N: usize> ValidationContexts for [C; N] {
    fn masks(&self) -> u64 {
        self.iter().fold(0, |set, context| set | context.mask())
    }
}

/// The marker a write shape's `context(..)` leaves among its values (never a column).
#[doc(hidden)]
pub const CONTEXT: &str = "\0context";

/// The marker beside a decimal that was given as a float ([`DecimalInput::floats`]). It holds the decimal.
/// The write drops it with the `#[transient]` values.
pub(crate) const FLOATED: &str = "~\0float";

/// The marker of an enum column that was assigned a value which names no variant. It holds the column's name, and
/// a later value for the column revokes it. The write drops it as it drops [`FLOATED`].
pub(crate) const UNKNOWN: &str = "~\0unknown";

/// The marker of a number column whose cast loses what `numericality` checks, as Rails checks the value before the
/// cast: the column's name, a NUL and the text it was given, or the name, a `\x01` and a number as Ruby writes it. A
/// later value for the column revokes it. The write drops it as it drops [`FLOATED`].
pub(crate) const TEXTUAL: &str = "~\0text";

/// The [`TEXTUAL`] marker of `column`, given `text` that was cast to `cast`; `None` unless that is a number.
pub(crate) fn textual(
    column: &str,
    text: &str,
    cast: &crate::types::Bind,
) -> Option<crate::types::Bind> {
    is_number(cast).then(|| crate::types::Bind::Text(format!("{column}\0{text}")))
}

/// The [`TEXTUAL`] marker of `column`, given the number `text` writes.
fn written(column: &str, text: &str, cast: &crate::types::Bind) -> Option<crate::types::Bind> {
    is_number(cast).then(|| crate::types::Bind::Text(format!("{column}\u{1}{text}")))
}

/// A float as Ruby writes it, without an exponent: `7.5`, `10.0`.
fn ruby_float(f: f64) -> String {
    let text = f.to_string();
    if text.contains('.') || !f.is_finite() {
        return text;
    }
    text + ".0"
}

/// The [`TEXTUAL`] marker of `column`, assigned `input` that was cast to `cast`: for a text, for `true`, which is no
/// number, and for a number whose fraction the cast drops.
pub(crate) fn assigned(
    column: &str,
    input: &crate::types::AttributeInput,
    cast: &crate::types::Bind,
) -> Option<crate::types::Bind> {
    use crate::types::{AttributeInput, Bind};
    let whole = matches!(cast, Bind::I16(_) | Bind::I32(_) | Bind::I64(_));
    let input = match input {
        AttributeInput::Json(_) => &input.clone().ruby_value(),
        other => other,
    };
    match input {
        AttributeInput::Text(text) => textual(column, text, cast),
        AttributeInput::Bool(true) => textual(column, "true", cast),
        AttributeInput::Float(f) => written(column, &ruby_float(*f), cast),
        AttributeInput::Decimal(d) if whole => written(column, &Number::from(*d).to_string(), cast),
        _ => None,
    }
}

const fn is_number(cast: &crate::types::Bind) -> bool {
    use crate::types::Bind;
    matches!(
        cast,
        Bind::I16(_)
            | Bind::I32(_)
            | Bind::I64(_)
            | Bind::F32(_)
            | Bind::F64(_)
            | Bind::Numeric(_)
            | Bind::Decimal(_)
    )
}

/// Where a `uniqueness` rule looks: the column, the scope columns and the options.
#[doc(hidden)]
pub struct UniqueSpec<'a> {
    /// The checked column.
    pub column: &'static str,
    /// `scope = (a, b)`: rows count only when these columns are equal too.
    pub scope: &'a [&'static str],
    /// `case_insensitive`: compare `LOWER(column)`.
    pub case_insensitive: bool,
    /// `case_sensitive` was given: an unchanged record is checked even when a unique
    /// index covers the columns (Rails `options.key?(:case_sensitive)`).
    pub case_option: bool,
    /// `allow_null`: a NULL value is not checked.
    pub allow_null: bool,
    /// `conditions = f`: only rows matching this count.
    pub conditions: Option<crate::ast::Node>,
    /// `within = Base`: the rows of that model. Without it the rule belongs to the first type above that has it too.
    pub rows: Option<UniqueRows>,
}

/// The rows a `uniqueness` rule looks among.
#[doc(hidden)]
pub type UniqueRows = fn() -> crate::ast::SelectAst;

/// A `uniqueness` rule of a model, for the types below it that repeat it.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct UniqueRule {
    pub column: &'static str,
    pub scope: &'static [&'static str],
    pub case_insensitive: bool,
    pub conditional: bool,
    /// Where the rule looks.
    pub rows: UniqueRows,
}

impl UniqueRule {
    /// Whether `spec` is this rule, written again.
    pub(crate) fn is(&self, spec: &UniqueSpec<'_>) -> bool {
        self.column == spec.column
            && self.scope == spec.scope
            && self.case_insensitive == spec.case_insensitive
            && self.conditional == spec.conditions.is_some()
    }
}

/// A condition as the node a [`UniqueSpec`] carries.
#[doc(hidden)]
#[must_use]
pub fn cond_node<M>(cond: crate::expr::Cond<M>) -> crate::ast::Node {
    cond.node()
}

/// The column's database name, for `unique(scope = ..)`.
#[doc(hidden)]
pub const fn column_name<C: crate::model::Column>(_column: C) -> &'static str {
    C::NAME
}

/// What `#[model(validate = f)]` and `#[model(validate(with = v))]` take (Rails `validates_with`): a
/// `fn(&Validator<M>)`, or a type that implements this trait and keeps its options in its fields, so
/// that several models can share it.
#[diagnostic::on_unimplemented(
    message = "`validate = ..` takes a `fn(&Validator<{M}>)` for model `{M}`, but this is `{Self}`",
    label = "not a `fn(&Validator<{M}>)`"
)]
pub trait ModelValidator<M: crate::model::Model> {
    /// Check the record, filing what is wrong with [`Validator::error`] and its siblings.
    fn validate(&self, validator: &Validator<'_, M>);
}

impl<M: crate::model::Model, F: Fn(&Validator<'_, M>)> ModelValidator<M> for F {
    fn validate(&self, validator: &Validator<'_, M>) {
        self(validator);
    }
}

/// What a model-level validator (`#[model(validate = f)]`) sees: the record as the
/// write leaves it, and where it files what it finds (Rails' `validate :check` with
/// `errors.add`).
///
/// A create sees the values the shape sets (NULL for a column it leaves unset); an update sees the
/// stored row with the changeset applied. Every method takes `&self`.
pub struct Validator<'a, M: crate::model::Model> {
    draft: &'a crate::model::Draft<'a, M>,
    errors: std::cell::RefCell<crate::error::ValidationErrors>,
}

impl<'a, M: crate::model::Model> Validator<'a, M> {
    #[doc(hidden)]
    #[must_use]
    pub fn new(draft: &'a crate::model::Draft<'a, M>) -> Self {
        Self {
            draft,
            errors: std::cell::RefCell::new(crate::error::ValidationErrors::new()),
        }
    }

    /// Move what the validator filed into the write's errors.
    #[doc(hidden)]
    pub fn finish(self, into: &mut crate::error::ValidationErrors) {
        into.append(self.errors.into_inner());
    }

    /// What the record holds in the column after this write: the value the write sets, else the
    /// stored one. `None` for NULL, and for a value the write computes in SQL (`views + 1`).
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        self.draft.__core.current(C::NAME)
    }

    /// Whether this write sets the column (Rails `attribute_changed?` for a create or a changeset).
    #[must_use]
    pub fn changed<C: crate::model::Column<Model = M>>(&self, column: C) -> bool {
        self.draft.is_set(column)
    }

    /// Whether the record is being created.
    #[must_use]
    pub const fn new_record(&self) -> bool {
        self.draft.record().is_none()
    }

    /// Whether the record has a row (Rails `persisted?`): an update, not a create.
    #[must_use]
    pub const fn persisted(&self) -> bool {
        !self.new_record()
    }

    /// The stored row an update applies to; `None` while creating.
    #[must_use]
    pub const fn record(&self) -> Option<&M> {
        self.draft.record()
    }

    /// The record an association makes this one for (Rails' `inverse_of`: `car` in a bulb's validator while
    /// `car.bulbs.create(..)` runs): `O` is its model. `None` for a record made or updated in another way,
    /// among the children of a [`Graph`](crate::Graph) too, whose owner may not be stored yet.
    #[must_use]
    pub fn owner<O: crate::model::Model>(&self) -> Option<&O> {
        self.draft.__core.owner()
    }

    /// `errors.add(:column, "message")`.
    pub fn error<C: crate::model::Column<Model = M>>(&self, column: C, message: impl Into<String>) {
        self.errors
            .borrow_mut()
            .add_kind_with(column, ErrorKind::Custom, &message.into());
    }

    /// `errors.add(:column, :kind)` with the kind's default message (`ErrorKind::Taken`, ..).
    pub fn error_kind<C: crate::model::Column<Model = M>>(&self, column: C, kind: ErrorKind) {
        self.errors.borrow_mut().add_kind(column, kind);
    }

    /// `errors.add(attribute, :kind)` for an attribute given by name, as an [`EachValidator`] gets it.
    pub fn add(&self, attribute: &str, kind: ErrorKind) {
        self.errors.borrow_mut().add_kind_named(attribute, kind);
    }

    /// `errors.add(attribute, "message")` for an attribute given by name.
    pub fn add_message(&self, attribute: &str, message: impl Into<String>) {
        self.errors.borrow_mut().add_base(attribute, message);
    }

    /// `errors.add(attribute, :kind, message: "message")` for an attribute given by name (`"base"` for the
    /// record).
    pub fn add_with(&self, attribute: &str, kind: ErrorKind, message: impl Into<String>) {
        self.errors
            .borrow_mut()
            .add_kind_with_named(attribute, kind, &message.into());
    }

    /// Run a shared validator from within another one (Rails' `validates_with` in a `validate` method).
    pub fn validates_with(&self, validator: &impl ModelValidator<M>) {
        validator.validate(self);
    }

    /// Rails' `validates_presence_of :column` on the record: `blank` when the column is NULL or blank.
    pub fn presence<C: crate::model::Column<Model = M>>(&self, column: C)
    where
        C::Type: Blank,
    {
        if !self.draft.__core.unknown(C::NAME)
            && let Some(kind) = presence(self.get(column).as_ref())
        {
            self.error_kind(column, kind);
        }
    }

    /// Rails' `validates_absence_of :column` on the record.
    pub fn absence<C: crate::model::Column<Model = M>>(&self, column: C)
    where
        C::Type: Blank,
    {
        if let Some(kind) = absence(self.get(column).as_ref()) {
            self.error_kind(column, kind);
        }
    }

    /// Rails' `validates_length_of :column, in: range` on the record: `record.length(Post::title, 2..=40)`,
    /// `10..` for a minimum alone, `..=80` for a maximum. NULL has no length, so it breaks a minimum.
    pub fn length<C: crate::model::Column<Model = M>>(
        &self,
        column: C,
        range: impl std::ops::RangeBounds<usize>,
    ) where
        C::Type: Measure,
    {
        use std::ops::Bound;
        if self.draft.__core.unknown(C::NAME) {
            return;
        }
        let bounds = LengthBounds {
            is: None,
            minimum: match range.start_bound() {
                Bound::Included(n) => Some(*n),
                Bound::Excluded(n) => Some(n.saturating_add(1)),
                Bound::Unbounded => None,
            },
            maximum: match range.end_bound() {
                Bound::Included(n) => Some(*n),
                Bound::Excluded(n) => Some(n.saturating_sub(1)),
                Bound::Unbounded => None,
            },
            null_fits_maximum: true,
        };
        for kind in length(self.get(column).as_ref(), bounds) {
            self.error_kind(column, kind);
        }
    }

    /// Run a validator of one attribute on a column (Rails' `validates_each`), as `#[validate(with = v)]`
    /// does on its field.
    pub fn validates_each<C: crate::model::Column<Model = M>>(
        &self,
        column: C,
        validator: &impl EachValidator<M, C::Type>,
    ) {
        validator.validate_each(self, C::NAME, self.get(column).as_ref());
    }

    /// `errors.add(:base, "message")`: not about one column.
    pub fn base(&self, message: impl Into<String>) {
        self.errors.borrow_mut().add_base("base", message);
    }
}

/// What `#[validate(with = v)]` takes (Rails `ActiveModel::EachValidator`): a validator for one
/// attribute that several models or attributes share.
///
/// A `fn(&Validator<M>, &'static str, Option<&T>)` is one; a struct that implements the trait keeps its
/// options in its fields. It files what it finds with [`Validator::add`] and [`Validator::add_message`]
/// under `attribute`. `value` is `None` for NULL.
pub trait EachValidator<M: crate::model::Model, T> {
    /// Check one attribute of the record.
    fn validate_each(&self, record: &Validator<'_, M>, attribute: &'static str, value: Option<&T>);
}

impl<M: crate::model::Model, T, F: Fn(&Validator<'_, M>, &'static str, Option<&T>)>
    EachValidator<M, T> for F
{
    fn validate_each(&self, record: &Validator<'_, M>, attribute: &'static str, value: Option<&T>) {
        self(record, attribute, value);
    }
}

/// One declared `#[validate(..)]` rule (Rails `Model.validators`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleInfo {
    /// The column's database name.
    pub column: &'static str,
    /// The rule: `presence`, `absence`, `length`, `range`, `unique`, `email`, ..
    pub rule: &'static str,
    /// The options as written, those beside the rule included: `("minimum", "10")`.
    pub options: &'static [(&'static str, &'static str)],
}

impl RuleInfo {
    /// One option as written (Rails `validator.options[:minimum]`): `Some("10")`, `"true"` for
    /// an option without a value.
    #[must_use]
    pub fn option(&self, name: &str) -> Option<&'static str> {
        self.options
            .iter()
            .find(|(option, _)| *option == name)
            .map(|(_, value)| *value)
    }
}

/// A record or create shape that can say whether it is valid: what an association's children are.
/// Generated by `#[model]` for the model and its create shape.
pub trait Valid {
    /// The model it is a row of.
    type Model: crate::model::Model;
    /// Rails `valid?`: the failures of the record's own rules. Any type may implement this
    /// (Rails' duck-typed associated object): it only has to name the model it stands for.
    fn check(&self) -> Result<(), crate::error::ValidationErrors>;

    /// [`check`](Self::check) in the custom context `name` (Rails `valid?(:name)`); the default
    /// ignores it, as a duck-typed object does.
    fn check_in(&self, context: Option<ContextName>) -> Result<(), crate::error::ValidationErrors> {
        let _ = context;
        self.check()
    }
}

/// The children of an owner, tied to the relation they belong to: `Owner::pets.holding(&pets)`.
pub struct Children<'a, R: crate::load::Relation, T: Valid<Model = R::Target>> {
    relation: R,
    items: &'a [T],
    /// `validates_associated :pets, on: :name`: the contexts the rule runs in.
    on: Option<ContextName>,
    /// `validates_associated :pets, message: ".."`.
    message: Option<String>,
}

impl<R: crate::load::Relation, T: Valid<Model = R::Target>> Children<'_, R, T> {
    /// `validates_associated .., on: :context`: the check runs only when the owner is validated
    /// in this context (`valid_in_with`), and then validates the children in it too. A second `.on(..)` replaces the first (Rails takes one `on:` per rule). Naming a
    /// context makes the check explicit: it runs whether or not the relation declares `validate`.
    #[must_use]
    pub fn on(mut self, context: impl ValidationContext) -> Self {
        self.on = Some(context.context_name());
        self
    }

    /// `validates_associated .., message: ".."`: the text filed under the relation.
    #[must_use]
    pub fn message(mut self, text: impl Into<String>) -> Self {
        self.message = Some(text.into());
        self
    }
}

/// Anything that checks an owner's children against the relation's rules.
pub trait ChildCheck {
    /// File what the relation's `validate` / `size(..)` declare under the relation, for an owner
    /// validated in the contexts of `context`.
    #[doc(hidden)]
    fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<ContextName>);
}

impl<R: crate::load::Relation, T: Valid<Model = R::Target>> ChildCheck for Children<'_, R, T> {
    fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<ContextName>) {
        if self.on.is_some() && self.on != context {
            return;
        }
        // Only a custom context travels to the children (Rails does not pass `:create` along).
        let custom = context.filter(|c| {
            *c != Context::Create.context_name() && *c != Context::Update.context_name()
        });
        let explicit = self.on.is_some() || self.message.is_some();
        if explicit || crate::write::validates_children::<R>() {
            let results = self.items.iter().map(|item| item.check_in(custom));
            match &self.message {
                Some(text) => errors.associated_with(self.relation, results, text),
                None => errors.associated(self.relation, results),
            }
        }
        if R::SIZE_MIN.is_some() || R::SIZE_MAX.is_some() {
            errors.size_of(self.relation, self.items.len(), R::SIZE_MIN, R::SIZE_MAX);
        }
    }
}

macro_rules! child_tuples {
    ($($name:ident),+) => {
        impl<$($name: ChildCheck),+> ChildCheck for ($($name,)+) {
            #[allow(non_snake_case)]
            fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<ContextName>) {
                let ($($name,)+) = self;
                $($name.__check(errors, context);)+
            }
        }
    };
}
child_tuples!(A);
child_tuples!(A, B);
child_tuples!(A, B, C);

/// `owner.holding(children)`: the relation's children, to check with
/// [`ValidationErrors::children`](crate::error::ValidationErrors::children) or `valid_with`.
pub trait Holding: crate::load::Relation {
    /// The children this owner holds through the relation.
    fn holding<T: Valid<Model = Self::Target>>(self, items: &[T]) -> Children<'_, Self, T> {
        Children {
            relation: self,
            items,
            on: None,
            message: None,
        }
    }
}
impl<R: crate::load::Relation> Holding for R {}

impl crate::error::ValidationErrors {
    /// Check an owner's children against their relation's `validate` and `size(..)`:
    /// `errors.children(Owner::pets.holding(&pets))`.
    #[allow(clippy::needless_pass_by_value)] // reason: owned argument keeps the call site `errors.children(x.holding(&y))`
    pub fn children(&mut self, children: impl crate::validate::ChildCheck) {
        children.__check(self, None);
    }

    /// [`children`](Self::children) for an owner validated in `context`.
    #[allow(clippy::needless_pass_by_value)] // reason: owned argument, as in `children`
    pub fn children_in(
        &mut self,
        children: impl crate::validate::ChildCheck,
        context: Option<crate::validate::ContextName>,
    ) {
        children.__check(self, context);
    }
}

/// The attempted value as text for `%{value}` (Rails' `generate_message` passes `value:` for every
/// rule): `Display` where the type has it, nothing otherwise. Probed by autoref, so a column type
/// without `Display` costs nothing.
#[doc(hidden)]
pub struct Probe<'a, T>(pub Option<&'a T>);
#[doc(hidden)]
pub trait ShowDisplay {
    fn shown(&self) -> String;
}
impl<T: std::fmt::Display> ShowDisplay for Probe<'_, T> {
    fn shown(&self) -> String {
        self.0.map(ToString::to_string).unwrap_or_default()
    }
}
#[doc(hidden)]
pub trait ShowNothing {
    fn shown(&self) -> String;
}
impl<T> ShowNothing for &Probe<'_, T> {
    fn shown(&self) -> String {
        String::new()
    }
}
