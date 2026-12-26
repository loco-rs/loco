//! `comparison`: a value against bounds, and `acceptance`: a value among accepted ones.

use std::cmp::Ordering;

use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use rust_decimal::Decimal;

use super::{Compare, Number, Probe};
use crate::error::ErrorKind;

/// A value `comparison` can hold against a bound of type `B`. Every ordered type compares with
/// itself; a number compares with any number, a text with `&str`, a time with a date.
#[diagnostic::on_unimplemented(message = "comparison of `{Self}` with `{B}` failed")]
pub trait Comparable<B> {
    /// The order of the two, or `None` when they have none.
    fn compare(&self, bound: &B) -> Option<Ordering>;
}
impl<T: PartialOrd> Comparable<T> for T {
    fn compare(&self, bound: &T) -> Option<Ordering> {
        self.partial_cmp(bound)
    }
}
impl Comparable<&str> for String {
    fn compare(&self, bound: &&str) -> Option<Ordering> {
        self.as_str().partial_cmp(*bound)
    }
}
macro_rules! numbers {
    ($($a:ty: $($b:ty),*;)*) => {$($(impl Comparable<$b> for $a {
        fn compare(&self, bound: &$b) -> Option<Ordering> {
            Number::from(*self).partial_cmp(&Number::from(*bound))
        }
    })*)*};
}
numbers! {
    i16: i32, i64, f32, f64, Decimal;
    i32: i16, i64, f32, f64, Decimal;
    i64: i16, i32, f32, f64, Decimal;
    f32: i16, i32, i64, f64, Decimal;
    f64: i16, i32, i64, f32, Decimal;
    Decimal: i16, i32, i64, f32, f64;
}
/// A date is its first moment, in UTC (Ruby's `Date` and `DateTime`).
const fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_time(chrono::NaiveTime::MIN)
}
impl Comparable<NaiveDate> for NaiveDateTime {
    fn compare(&self, bound: &NaiveDate) -> Option<Ordering> {
        self.partial_cmp(&midnight(*bound))
    }
}
impl Comparable<NaiveDateTime> for NaiveDate {
    fn compare(&self, bound: &NaiveDateTime) -> Option<Ordering> {
        midnight(*self).partial_cmp(bound)
    }
}
impl<Tz: TimeZone> Comparable<NaiveDate> for DateTime<Tz> {
    fn compare(&self, bound: &NaiveDate) -> Option<Ordering> {
        self.naive_utc().partial_cmp(&midnight(*bound))
    }
}
impl<Tz: TimeZone> Comparable<DateTime<Tz>> for NaiveDate {
    fn compare(&self, bound: &DateTime<Tz>) -> Option<Ordering> {
        midnight(*self).partial_cmp(&bound.naive_utc())
    }
}
macro_rules! zones {
    ($($a:ty: $b:ty;)*) => {$(impl Comparable<DateTime<$b>> for DateTime<$a> {
        fn compare(&self, bound: &DateTime<$b>) -> Option<Ordering> {
            self.partial_cmp(bound)
        }
    })*};
}
zones! {
    Utc: FixedOffset;
    Utc: Local;
    FixedOffset: Utc;
    FixedOffset: Local;
}

/// A bound as the message shows it, for a type Rust and Ruby write differently.
#[doc(hidden)]
pub trait BoundText {
    fn bound_text(&self) -> String;
}
/// Every other type: its `Display`.
#[doc(hidden)]
pub trait BoundDisplay {
    fn bound_text(&self) -> String;
}
#[doc(hidden)]
pub trait RubyText {
    fn ruby_text(&self) -> String;
}
impl RubyText for f32 {
    fn ruby_text(&self) -> String {
        crate::types::ruby_float_text(self.to_string().parse().unwrap_or(f64::NAN))
    }
}
impl RubyText for f64 {
    fn ruby_text(&self) -> String {
        crate::types::ruby_float_text(*self)
    }
}
impl RubyText for Decimal {
    fn ruby_text(&self) -> String {
        Number::from(*self).to_string()
    }
}
impl RubyText for NaiveDateTime {
    fn ruby_text(&self) -> String {
        self.format("%Y-%m-%d %H:%M:%S").to_string()
    }
}
impl RubyText for DateTime<Utc> {
    fn ruby_text(&self) -> String {
        self.format("%Y-%m-%d %H:%M:%S UTC").to_string()
    }
}
impl RubyText for DateTime<FixedOffset> {
    fn ruby_text(&self) -> String {
        self.format("%Y-%m-%d %H:%M:%S %z").to_string()
    }
}
impl RubyText for DateTime<Local> {
    fn ruby_text(&self) -> String {
        self.format("%Y-%m-%d %H:%M:%S %z").to_string()
    }
}
impl<T: RubyText> BoundText for Probe<'_, T> {
    fn bound_text(&self) -> String {
        self.0.map(RubyText::ruby_text).unwrap_or_default()
    }
}
impl<T: std::fmt::Display> BoundDisplay for &Probe<'_, T> {
    fn bound_text(&self) -> String {
        self.0.map(ToString::to_string).unwrap_or_default()
    }
}

/// One option of `comparison(..)` on a value that is not blank.
#[doc(hidden)]
#[must_use]
pub fn comparison<T: Comparable<B>, B>(
    value: &T,
    check: Compare,
    bound: &B,
    text: impl FnOnce() -> String,
) -> Option<ErrorKind> {
    check.broken(value.compare(bound), text)
}

/// A value `acceptance` knows without an `accept` option: `true`, and the text `"1"` a checked
/// box sends.
#[doc(hidden)]
pub trait Acceptable {
    fn accepted(&self) -> bool;
}
impl Acceptable for bool {
    fn accepted(&self) -> bool {
        *self
    }
}
impl Acceptable for String {
    fn accepted(&self) -> bool {
        self == "1"
    }
}

/// `acceptance` (Rails `validates_acceptance_of`): NULL, `true` or `"1"`.
#[must_use]
pub fn acceptance<T: Acceptable>(value: Option<&T>) -> Option<ErrorKind> {
    value
        .is_some_and(|v| !v.accepted())
        .then_some(ErrorKind::Accepted)
}

/// Whether `value` is one the `accept` option lists.
#[doc(hidden)]
#[must_use]
pub fn accepts<T: PartialEq<B>, B>(value: &T, one: &B) -> bool {
    *value == *one
}
