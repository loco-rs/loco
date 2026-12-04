//! The rules `#[validate(..)]` generates calls to (SPEC §6.9).
//!
//! A rule is a function from the typed value (`Option<&T>`: the column is NULL or not set
//! when `None`) to the [`ErrorKind`] it breaks, or `None`. Rails' `errors` is a
//! [`ValidationErrors`]; a failed write answers `Error::Validation(errors)`.

use crate::error::ErrorKind;

/// What Rails calls `blank?`.
pub trait Blank {
    /// Nil-like or whitespace only.
    fn is_blank(&self) -> bool;
}

impl Blank for String {
    fn is_blank(&self) -> bool {
        self.trim().is_empty()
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

/// What `length` counts.
pub trait Measure {
    /// Characters of a string, items of a list.
    fn measure(&self) -> usize;
}
impl Measure for String {
    fn measure(&self) -> usize {
        self.chars().count()
    }
}
impl<T> Measure for Vec<T> {
    fn measure(&self) -> usize {
        self.len()
    }
}

/// `presence`: not NULL, not blank.
#[must_use]
pub fn presence<T: Blank>(value: Option<&T>) -> Option<ErrorKind> {
    value.is_none_or(Blank::is_blank).then_some(ErrorKind::Blank)
}

/// `absence`: NULL or blank.
#[must_use]
pub fn absence<T: Blank>(value: Option<&T>) -> Option<ErrorKind> {
    value
        .is_some_and(|v| !v.is_blank())
        .then_some(ErrorKind::Present)
}

/// `length(min, max, is)`; a NULL value passes (Rails `allow_nil`).
#[must_use]
pub fn length<T: Measure>(
    value: Option<&T>,
    min: Option<usize>,
    max: Option<usize>,
    is: Option<usize>,
) -> Option<ErrorKind> {
    let n = value?.measure();
    if let Some(count) = is.filter(|c| n != *c) {
        return Some(ErrorKind::WrongLength { count });
    }
    if let Some(count) = min.filter(|c| n < *c) {
        return Some(ErrorKind::TooShort { count });
    }
    max.filter(|c| n > *c)
        .map(|count| ErrorKind::TooLong { count })
}

/// `range(min, max)` on any ordered value; a NULL value passes.
#[must_use]
pub fn range<T: PartialOrd + ToString>(
    value: Option<&T>,
    min: Option<&T>,
    max: Option<&T>,
) -> Option<ErrorKind> {
    let v = value?;
    if let Some(bound) = min.filter(|b| v < *b) {
        return Some(ErrorKind::GreaterThanOrEqualTo {
            count: bound.to_string(),
        });
    }
    max.filter(|b| v > *b).map(|bound| ErrorKind::LessThanOrEqualTo {
        count: bound.to_string(),
    })
}

/// `inclusion(list)`; a NULL value passes.
#[must_use]
pub fn inclusion<T: PartialEq>(value: Option<&T>, list: &[T]) -> Option<ErrorKind> {
    value
        .is_some_and(|v| !list.contains(v))
        .then_some(ErrorKind::Inclusion)
}

/// `exclusion(list)`; a NULL value passes.
#[must_use]
pub fn exclusion<T: PartialEq>(value: Option<&T>, list: &[T]) -> Option<ErrorKind> {
    value
        .is_some_and(|v| list.contains(v))
        .then_some(ErrorKind::Exclusion)
}

/// `format(predicate)`: the typed predicate says whether the value is well formed.
#[must_use]
pub fn format<T>(value: Option<&T>, ok: fn(&T) -> bool) -> Option<ErrorKind> {
    value.is_some_and(|v| !ok(v)).then_some(ErrorKind::Invalid)
}
