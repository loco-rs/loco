//! `numericality`: what a number is, and the checks on it.

use std::cmp::Ordering;
use std::ops::{Bound, RangeBounds};

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::error::ErrorKind;

/// A number as `numericality` compares it: exact, so `0.1` is one tenth. Every integer type, the
/// floats and `Decimal` convert into it. A float is read at 15 significant digits, as Rails does.
#[derive(Clone, Copy, Debug)]
pub enum Number {
    /// A whole number.
    Integer(i64),
    /// A number with a fraction, or a whole one of a decimal type.
    Decimal(Decimal),
    /// A number `Decimal` cannot hold: an infinity, or a very large or very small float.
    Float(f64),
}

impl Number {
    fn to_decimal(self) -> Option<Decimal> {
        match self {
            Self::Integer(n) => Some(n.into()),
            Self::Decimal(d) => Some(d),
            Self::Float(_) => None,
        }
    }

    #[allow(clippy::cast_precision_loss, reason = "compared with a float")]
    fn to_float(self) -> f64 {
        match self {
            Self::Integer(n) => n as f64,
            Self::Decimal(d) => d.to_f64().unwrap_or(f64::NAN),
            Self::Float(f) => f,
        }
    }

    /// Whether the whole part is odd (Ruby `to_i.odd?`); `None` without a whole part.
    fn odd(self) -> Option<bool> {
        match self {
            Self::Integer(n) => Some(n % 2 != 0),
            Self::Decimal(d) => Some(!(d.trunc() % Decimal::TWO).is_zero()),
            Self::Float(f) => f.is_finite().then(|| f.trunc() % 2.0 != 0.0),
        }
    }

    /// The value as `errors.details` shows it: a decimal is a string, as in Rails' JSON.
    fn json(self) -> serde_json::Value {
        match self {
            Self::Integer(n) => n.into(),
            other => other.to_string().into(),
        }
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.partial_cmp(other) == Some(Ordering::Equal)
    }
}
impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self.to_decimal(), other.to_decimal()) {
            (Some(a), Some(b)) => Some(a.cmp(&b)),
            _ => self.to_float().partial_cmp(&other.to_float()),
        }
    }
}

/// As Ruby writes it: `10`, `10.0`, `97.18`, `Infinity`.
impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Integer(n) => return write!(f, "{n}"),
            Self::Decimal(d) => d.normalize().to_string(),
            Self::Float(n) if n.is_nan() => return f.write_str("NaN"),
            Self::Float(n) if n.is_infinite() => {
                return f.write_str(if *n > 0.0 { "Infinity" } else { "-Infinity" });
            }
            Self::Float(n) => n.to_string(),
        };
        f.write_str(&text)?;
        if text.contains('.') {
            return Ok(());
        }
        f.write_str(".0")
    }
}

macro_rules! from_integer {
    ($($t:ty),*) => {$(impl From<$t> for Number {
        fn from(n: $t) -> Self {
            i64::try_from(n).map_or_else(|_| Self::Decimal(Decimal::from(n)), Self::Integer)
        }
    })*};
}
from_integer!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl From<Decimal> for Number {
    fn from(n: Decimal) -> Self {
        Self::Decimal(n)
    }
}
impl From<f64> for Number {
    fn from(n: f64) -> Self {
        if !n.is_finite() {
            return Self::Float(n);
        }
        // 15 significant digits: `Float::DIG`, which Rails passes to `to_d`.
        match Decimal::from_scientific(&format!("{n:.14e}")) {
            Ok(d) if d.is_zero() == (n == 0.0) => Self::Decimal(d),
            _ => Self::Float(n),
        }
    }
}
impl From<f32> for Number {
    fn from(n: f32) -> Self {
        Self::from(n.to_string().parse::<f64>().unwrap_or(f64::NAN))
    }
}

/// `/\A[+-]?\d+\z/`, what Rails calls an integer.
pub(super) fn integer_text(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// The number a text writes, read as Rails does: Ruby's `Float(text)`, so spaces around it, an
/// exponent and `1_000` are fine, and hexadecimal is not.
fn parse(text: &str) -> Option<Number> {
    if integer_text(text) {
        if let Ok(n) = text.parse::<i64>() {
            return Some(Number::Integer(n));
        }
        return Some(text.parse::<Decimal>().map_or_else(
            |_| Number::Float(text.parse().unwrap_or(f64::NAN)),
            Number::Decimal,
        ));
    }
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        let digit = |i: Option<usize>| i.and_then(|i| bytes.get(i)).is_some_and(u8::is_ascii_digit);
        let (before, after) = (digit(at.checked_sub(1)), digit(Some(at + 1)));
        let fits = match byte {
            b'0'..=b'9' | b'+' | b'-' | b'e' | b'E' => true,
            // `.5` is a number, `5.` is not.
            b'.' => after,
            b'_' => before && after,
            _ => false,
        };
        if !fits {
            return None;
        }
    }
    let plain = text.replace('_', "");
    plain.parse::<f64>().ok().map(Number::from)
}

/// A value `numericality` can read as a number. Implement it for a type of your own to let the
/// rule check a column of that type.
///
/// ```
/// use loco_orm::validate::{Number, Numeric};
///
/// struct Percent(i64);
/// impl Numeric for Percent {
///     fn number(&self) -> Option<Number> {
///         Some(self.0.into())
///     }
/// }
/// ```
pub trait Numeric {
    /// The number, or `None` when the value is not one (`not_a_number`).
    fn number(&self) -> Option<Number>;

    /// Whether it is written as an integer, for `only_integer`. `10.0` is not.
    fn is_integer(&self) -> bool {
        matches!(self.number(), Some(Number::Integer(_)))
    }

    /// The text of a value that holds text, whatever it says; `only_numeric` refuses it.
    fn text(&self) -> Option<&str> {
        None
    }
}
macro_rules! numeric {
    ($($t:ty),*) => {$(impl Numeric for $t {
        fn number(&self) -> Option<Number> {
            Some((*self).into())
        }
    })*};
}
numeric!(i16, i32, i64, f32, f64);
/// The rule reads the value of the attribute's own type.
impl<T: crate::types::AttributeType> Numeric for crate::types::Attr<T>
where
    T::Value: Numeric,
{
    fn number(&self) -> Option<Number> {
        self.0.number()
    }
    fn is_integer(&self) -> bool {
        self.0.is_integer()
    }
    fn text(&self) -> Option<&str> {
        self.0.text()
    }
}
impl Numeric for Decimal {
    fn number(&self) -> Option<Number> {
        Some((*self).into())
    }
    /// A decimal without digits after the point: `Decimal::from(10)`, not `10.0`.
    fn is_integer(&self) -> bool {
        self.scale() == 0
    }
}
impl Numeric for String {
    fn number(&self) -> Option<Number> {
        parse(self)
    }
    fn is_integer(&self) -> bool {
        integer_text(self)
    }
    fn text(&self) -> Option<&str> {
        Some(self)
    }
}

/// The options that compare a value with a bound, in the order Rails checks them.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    GreaterThan,
    GreaterThanOrEqualTo,
    EqualTo,
    LessThan,
    LessThanOrEqualTo,
    OtherThan,
}

impl Compare {
    /// The error when `order`, the value against the bound, breaks the option.
    pub(super) fn broken(
        self,
        order: Option<Ordering>,
        count: impl FnOnce() -> String,
    ) -> Option<ErrorKind> {
        use Ordering::{Equal, Greater, Less};
        let holds = match self {
            Self::GreaterThan => order == Some(Greater),
            Self::GreaterThanOrEqualTo => matches!(order, Some(Greater | Equal)),
            Self::EqualTo => order == Some(Equal),
            Self::LessThan => order == Some(Less),
            Self::LessThanOrEqualTo => matches!(order, Some(Less | Equal)),
            Self::OtherThan => order != Some(Equal),
        };
        (!holds).then(|| {
            let count = count();
            match self {
                Self::GreaterThan => ErrorKind::GreaterThan { count },
                Self::GreaterThanOrEqualTo => ErrorKind::GreaterThanOrEqualTo { count },
                Self::EqualTo => ErrorKind::EqualTo { count },
                Self::LessThan => ErrorKind::LessThan { count },
                Self::LessThanOrEqualTo => ErrorKind::LessThanOrEqualTo { count },
                Self::OtherThan => ErrorKind::OtherThan { count },
            }
        })
    }
}

/// The bounds of `numericality(in_range = a..=b)`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct NumberRange(Bound<Number>, Bound<Number>);

impl NumberRange {
    #[must_use]
    pub fn new<T: Copy + Into<Number>>(range: &impl RangeBounds<T>) -> Self {
        Self(
            range.start_bound().map(|n| (*n).into()),
            range.end_bound().map(|n| (*n).into()),
        )
    }
    fn contains(&self, n: Number) -> bool {
        RangeBounds::<Number>::contains(&(self.0, self.1), &n)
    }
}
/// As Ruby writes a range: `1..3`, `1...3` without its end, `1..`.
impl std::fmt::Display for NumberRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Bound::Included(n) | Bound::Excluded(n) = self.0 {
            write!(f, "{n}")?;
        }
        match self.1 {
            Bound::Included(n) => write!(f, "..{n}"),
            Bound::Excluded(n) => write!(f, "...{n}"),
            Bound::Unbounded => f.write_str(".."),
        }
    }
}

/// The options of a `numericality(..)` rule, resolved.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct NumberRules<'a> {
    pub only_integer: bool,
    pub only_numeric: bool,
    pub bounds: &'a [(Compare, Number)],
    pub odd: bool,
    pub even: bool,
    pub within: Option<NumberRange>,
    /// The value was given as a float: it is read at 15 significant digits, as a float bound is.
    pub floated: bool,
    /// What the value was cast from. It is what has to be a number, or an integer.
    pub given: Option<GivenNumber<'a>>,
}

/// What a number column was given, before its cast.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct GivenNumber<'a> {
    /// The text, or the number as Ruby writes it.
    pub text: &'a str,
    /// It was a number and not a text.
    pub number: bool,
}

/// `numericality`: the value is a number. NULL is not one.
#[must_use]
pub fn numericality<T: Numeric>(value: Option<&T>) -> Option<ErrorKind> {
    match value {
        Some(v) if v.number().is_some() => None,
        _ => Some(ErrorKind::NotANumber {
            value: value.and_then(|v| v.text()).map(ToOwned::to_owned),
        }),
    }
}

/// `numericality(..)`: each option the value breaks, with the value as Rails reports it (`None`:
/// the attribute as it is). A value that is no number, or no integer when one is asked for,
/// breaks that alone.
#[doc(hidden)]
#[must_use]
pub fn numeric_errors<T: Numeric>(
    value: Option<&T>,
    rules: &NumberRules<'_>,
) -> Vec<(ErrorKind, Option<serde_json::Value>)> {
    let texts = rules.given.is_some_and(|given| !given.number)
        || value.is_some_and(|v| v.text().is_some());
    let given = value.and(rules.given).map(|given| given.text);
    let number = value
        .filter(|_| !(rules.only_numeric && texts))
        .and_then(|v| match (given.map(parse), v.number()) {
            (Some(None), _) => None,
            // An integer column cut the fraction off.
            (Some(written), Some(Number::Integer(_))) => written,
            (_, cast) => cast,
        });
    let as_given = || given.map(serde_json::Value::from);
    let (Some(value), Some(n)) = (value, number) else {
        let text = given.or_else(|| value.and_then(Numeric::text));
        let value = text.map(ToOwned::to_owned);
        return vec![(ErrorKind::NotANumber { value }, as_given())];
    };
    if rules.only_integer && !given.map_or_else(|| value.is_integer(), integer_text) {
        return vec![(ErrorKind::NotAnInteger, as_given())];
    }
    let n = match n {
        Number::Decimal(d) if rules.floated => d.to_string().parse::<f64>().map_or(n, Number::from),
        _ => n,
    };
    let compared = rules
        .bounds
        .iter()
        .filter_map(|(check, bound)| check.broken(n.partial_cmp(bound), || bound.to_string()));
    let odd = (rules.odd && n.odd() != Some(true)).then_some(ErrorKind::Odd);
    let even = (rules.even && n.odd() != Some(false)).then_some(ErrorKind::Even);
    let within = rules
        .within
        .filter(|range| !range.contains(n))
        .map(|range| ErrorKind::In {
            count: range.to_string(),
        });
    compared
        .chain(odd)
        .chain(even)
        .chain(within)
        .map(|kind| (kind, Some(n.json())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_as_ruby_reads_it() {
        // Ruby 3.3: `Float(text)`, but for `0x`, which Rails refuses.
        for (text, number) in [
            ("1", "1"),
            ("+0090", "90"),
            ("+0.0", "0.0"),
            ("-090.1", "-90.1"),
            ("90e-5", "0.0009"),
            ("  1.5 \n", "1.5"),
            (" 10", "10.0"),
            ("1_000.5_5", "1000.55"),
            (".5", "0.5"),
            ("-.5", "-0.5"),
            ("1e+5", "100000.0"),
            ("1E-5", "0.00001"),
            ("1e1_0", "10000000000.0"),
            ("1e400", "Infinity"),
            ("10000000000000001", "10000000000000001"),
        ] {
            assert_eq!(
                parse(text).map(|n| n.to_string()).as_deref(),
                Some(number),
                "{text:?}"
            );
        }
        for text in [
            "", "  ", "1__0", "_1", "1_", "1._5", "1_.5", "5.", "1e", "1_e5", "1e_5", "1 2",
            "Infinity", "NaN", "inf", "0b11", "0xdead", "00-1", "--3", "1.2.3", "1.e5", "1\0", ".",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }

    #[test]
    fn numbers_print_as_ruby_prints_them() {
        for (number, text) in [
            (Number::from(97.18), "97.18"),
            (Number::from(1_234_567_890.123_456_7), "1234567890.12346"),
            (Number::from(1e20), "100000000000000000000.0"),
            (Number::from(1e-7), "0.0000001"),
            (Number::from(1e300), &format!("1{}.0", "0".repeat(300))),
            (Number::from(0.1_f32), "0.1"),
            (Number::from(f64::NEG_INFINITY), "-Infinity"),
            (Number::from(Decimal::TEN), "10.0"),
            (Number::from(Decimal::new(150, 2)), "1.5"),
            (Number::from(u64::MAX), "18446744073709551615.0"),
        ] {
            assert_eq!(number.to_string(), text);
        }
        assert_eq!(NumberRange::new(&(1..=3)).to_string(), "1..3");
        assert_eq!(NumberRange::new(&(1..3)).to_string(), "1...3");
        assert_eq!(NumberRange::new(&(1.5..)).to_string(), "1.5..");
        assert_eq!(NumberRange::new(&(..=3)).to_string(), "..3");
    }
}
