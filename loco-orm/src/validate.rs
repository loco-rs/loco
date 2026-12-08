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

/// What a decimal transient (`#[transient(decimal(precision = p, scale = s))]`) takes on
/// assignment: a float, text or a decimal, as Rails' `attribute :n, :decimal` does (D249).
#[derive(Clone, Debug, PartialEq)]
pub enum DecimalInput {
    /// A `Float`: cast through its shortest decimal text.
    Float(f64),
    /// A `String`: parsed, `0` when it is not a number.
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

/// The cast of `attribute :n, :decimal, precision: p, scale: s` (`ActiveModel::Type::Decimal`):
/// scale rounds half away from zero; a float is first rounded to `precision` significant
/// digits (at most 16, Rails' `Float::DIG + 1`) through its shortest decimal text.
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
            Some(s) => d.round_dp_with_strategy(s, rust_decimal::RoundingStrategy::MidpointAwayFromZero),
            None => d,
        }
    }

    /// The value an assignment stores.
    #[must_use]
    pub fn cast(self, input: impl Into<DecimalInput>) -> rust_decimal::Decimal {
        use std::str::FromStr;
        let zero = rust_decimal::Decimal::ZERO;
        let value = match input.into() {
            DecimalInput::Float(f) => {
                let d = rust_decimal::Decimal::from_str(&f.to_string()).unwrap_or(zero);
                let d = self.apply_scale(d);
                match self.precision {
                    Some(p) => round_digits(d, p.min(16)),
                    None => d,
                }
            }
            DecimalInput::Text(t) => rust_decimal::Decimal::from_str(t.trim()).unwrap_or(zero),
            DecimalInput::Number(n) => n,
        };
        self.apply_scale(value)
    }
}

/// `value.to_d(digits)`: rounded half away from zero to `digits` significant digits.
#[must_use]
pub fn round_digits(value: rust_decimal::Decimal, digits: u32) -> rust_decimal::Decimal {
    value
        .round_sf_with_strategy(digits, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        .unwrap_or(value)
}

/// `range(min, max, digits = n)` on a decimal: Rails' numericality compares the value and the
/// bounds each rounded to `digits` significant digits (`Float::DIG`, 15, unless the column says
/// less); a NULL value passes.
#[must_use]
pub fn range_digits(
    value: Option<&rust_decimal::Decimal>,
    min: Option<&rust_decimal::Decimal>,
    max: Option<&rust_decimal::Decimal>,
    digits: u32,
) -> Option<ErrorKind> {
    let v = round_digits(*value?, digits);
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
    /// The context's name (`create`, `update`, or the name a rule gave with `on = name`): what
    /// travels from an owner to its associated records, whose own enums number it differently.
    fn context_name(self) -> &'static str;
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
    fn context_name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
        }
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
    /// `case_sensitive` was given (D230): an unchanged record is checked even when a unique
    /// index covers the columns (Rails `options.key?(:case_sensitive)`).
    pub case_option: bool,
    /// `allow_null`: a NULL value is not checked.
    pub allow_null: bool,
    /// `conditions = f` (D221): only rows matching this count.
    pub conditions: Option<crate::ast::Node>,
}

/// A condition as the node a [`UniqueSpec`] carries.
#[doc(hidden)]
#[must_use]
pub fn cond_node<M>(cond: crate::expr::Cond<M>) -> crate::ast::Node {
    cond.node()
}

/// The column's database name, for `unique(scope = ..)`.
#[doc(hidden)]
pub fn column_name<C: crate::model::Column>(_column: C) -> &'static str {
    C::NAME
}

/// What a model-level validator (`#[model(validate = f)]`, SPEC §6.8) sees: the record as the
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
        self.draft
            .__effective(C::NAME)
            .and_then(|bind| <C::Type as crate::types::SqlType>::from_bind(&bind))
    }

    /// Whether this write sets the column (Rails `attribute_changed?` for a create or a changeset).
    #[must_use]
    pub fn changed<C: crate::model::Column<Model = M>>(&self, column: C) -> bool {
        self.draft.is_set(column)
    }

    /// Whether the record is being created.
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.draft.record().is_none()
    }

    /// The stored row an update applies to; `None` while creating.
    #[must_use]
    pub fn record(&self) -> Option<&M> {
        self.draft.record()
    }

    /// `errors.add(:column, "message")`.
    pub fn error<C: crate::model::Column<Model = M>>(
        &self,
        column: C,
        message: impl Into<String>,
    ) {
        self.errors
            .borrow_mut()
            .add_kind_with(column, ErrorKind::Custom, &message.into());
    }

    /// `errors.add(:column, :kind)` with the kind's default message (`ErrorKind::Taken`, ..).
    pub fn error_kind<C: crate::model::Column<Model = M>>(&self, column: C, kind: ErrorKind) {
        self.errors.borrow_mut().add_kind(column, kind);
    }

    /// `errors.add(:base, "message")`: not about one column.
    pub fn base(&self, message: impl Into<String>) {
        self.errors.borrow_mut().add_base("base", message);
    }
}

/// One declared `#[validate(..)]` rule (Rails `Model.validators`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleInfo {
    /// The column's database name.
    pub column: &'static str,
    /// The rule: `presence`, `absence`, `length`, `range`, `unique`, `email`, ..
    pub rule: &'static str,
}

/// A record or create shape that can say whether it is valid: what an association's children are
/// (D221). Generated by `#[model]` for the model and its create shape.
pub trait Valid {
    /// The model it is a row of.
    type Model: crate::model::Model;
    /// Rails `valid?`: the failures of the record's own rules. Any type may implement this
    /// (Rails' duck-typed associated object, D249): it only has to name the model it stands for.
    ///
    /// # Errors
    /// The rules that failed.
    fn check(&self) -> Result<(), crate::error::ValidationErrors>;

    /// [`check`](Self::check) in the custom context `name` (Rails `valid?(:name)`); the default
    /// ignores it, as a duck-typed object does.
    ///
    /// # Errors
    /// The rules that failed.
    fn check_in(&self, context: Option<&'static str>) -> Result<(), crate::error::ValidationErrors> {
        let _ = context;
        self.check()
    }
}

/// The children of an owner, tied to the relation they belong to: `Owner::pets.holding(&pets)`.
pub struct Children<'a, R: crate::load::Relation, T: Valid<Model = R::Target>> {
    relation: R,
    items: &'a [T],
    /// `validates_associated :pets, on: :name` (D249): the contexts the rule runs in.
    on: Vec<&'static str>,
    /// `validates_associated :pets, message: ".."` (D249).
    message: Option<String>,
}

impl<R: crate::load::Relation, T: Valid<Model = R::Target>> Children<'_, R, T> {
    /// `validates_associated .., on: :context`: the check runs only when the owner is validated
    /// in this context (`valid_in_with`), and then validates the children in it too. Naming a
    /// context makes the check explicit: it runs whether or not the relation declares `validate`.
    #[must_use]
    pub fn on(mut self, context: impl ValidationContext) -> Self {
        self.on.push(context.context_name());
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
    fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<&'static str>);
}

impl<R: crate::load::Relation, T: Valid<Model = R::Target>> ChildCheck for Children<'_, R, T> {
    fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<&'static str>) {
        if !self.on.is_empty() && !context.is_some_and(|c| self.on.contains(&c)) {
            return;
        }
        // Only a custom context travels to the children (Rails does not pass `:create` along).
        let custom = context.filter(|c| !matches!(*c, "create" | "update"));
        let explicit = !self.on.is_empty() || self.message.is_some();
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
            fn __check(&self, errors: &mut crate::error::ValidationErrors, context: Option<&'static str>) {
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
            on: Vec::new(),
            message: None,
        }
    }
}
impl<R: crate::load::Relation> Holding for R {}

impl crate::error::ValidationErrors {
    /// Check an owner's children against their relation's `validate` and `size(..)` (D221):
    /// `errors.children(Owner::pets.holding(&pets))`.
    pub fn children(&mut self, children: impl crate::validate::ChildCheck) {
        children.__check(self, None);
    }

    /// [`children`](Self::children) for an owner validated in `context` (D249).
    pub fn children_in(&mut self, children: impl crate::validate::ChildCheck, context: Option<&'static str>) {
        children.__check(self, context);
    }
}
