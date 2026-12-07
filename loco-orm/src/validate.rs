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

/// A key is never blank (`validates_presence_of :human` on the key of a `belongs_to`: only a
/// missing key fails).
impl<M, K> Blank for crate::types::Id<M, K> {
    fn is_blank(&self) -> bool {
        false
    }
}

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
    value
        .is_none_or(Blank::is_blank)
        .then_some(ErrorKind::Blank)
}

/// `acceptance` (Rails `validates_acceptance_of`, D219): `NULL` or `true`; `false` is refused.
#[must_use]
pub fn acceptance(value: Option<&bool>) -> Option<ErrorKind> {
    (value == Some(&false)).then_some(ErrorKind::Accepted)
}

/// A column type `numericality` accepts: a number. A text column is refused at compile time
/// (it would pass any text).
pub trait Numeric {}
macro_rules! numeric {
    ($($t:ty),*) => {$(impl Numeric for $t {})*};
}
numeric!(i16, i32, i64, f32, f64);

/// `numericality`: the column holds a number. A typed number column cannot hold anything
/// else, so only NULL fails (Rails' `not_a_number` with a `nil` value).
#[must_use]
pub fn numericality<T: Numeric>(value: Option<&T>) -> Option<ErrorKind> {
    value.is_none().then_some(ErrorKind::NotANumber { value: None })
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
    max.filter(|b| v > *b)
        .map(|bound| ErrorKind::LessThanOrEqualTo {
            count: bound.to_string(),
        })
}

/// `inclusion(list)`; a NULL value passes.
#[must_use]
pub fn inclusion<T, L: Members<T> + ?Sized>(value: Option<&T>, list: &L) -> Option<ErrorKind> {
    value
        .is_some_and(|v| !list.has(v))
        .then_some(ErrorKind::Inclusion)
}

/// `exclusion(list)`; a NULL value passes.
#[must_use]
pub fn exclusion<T, L: Members<T> + ?Sized>(value: Option<&T>, list: &L) -> Option<ErrorKind> {
    value
        .is_some_and(|v| list.has(v))
        .then_some(ErrorKind::Exclusion)
}

/// `format(predicate)`: the typed predicate says whether the value is well formed.
#[must_use]
pub fn format<T>(value: Option<&T>, ok: fn(&T) -> bool) -> Option<ErrorKind> {
    value.is_some_and(|v| !ok(v)).then_some(ErrorKind::Invalid)
}

/// `format(predicate)` on text: the predicate takes `&str` (no `&String`).
#[must_use]
pub fn format_str(value: Option<&str>, ok: fn(&str) -> bool) -> Option<ErrorKind> {
    value.is_some_and(|v| !ok(v)).then_some(ErrorKind::Invalid)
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
impl<T: PartialOrd> Members<T> for std::ops::RangeInclusive<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
}
impl<T: PartialOrd> Members<T> for std::ops::Range<T> {
    fn has(&self, value: &T) -> bool {
        self.contains(value)
    }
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
}

/// The two contexts every model has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// An insert (`on: :create`).
    Create,
    /// An update of a stored row (`on: :update`).
    Update,
}

impl ValidationContext for Context {
    fn mask(self) -> u64 {
        1 << (self as u32)
    }
}

/// The marker a write shape's `context(..)` leaves among its values (never a column).
#[doc(hidden)]
pub const CONTEXT: &str = "\0context";

/// Where a `unique` rule looks: the column, the scope columns and the options.
#[doc(hidden)]
pub struct UniqueSpec<'a> {
    /// The checked column.
    pub column: &'static str,
    /// `scope = (a, b)`: rows count only when these columns are equal too.
    pub scope: &'a [&'static str],
    /// `case_insensitive`: compare `LOWER(column)`.
    pub case_insensitive: bool,
    /// `allow_null`: a NULL value is not checked.
    pub allow_null: bool,
}

/// The column's database name, for `unique(scope = ..)`.
#[doc(hidden)]
pub fn column_name<C: crate::model::Column>(_column: C) -> &'static str {
    C::NAME
}
