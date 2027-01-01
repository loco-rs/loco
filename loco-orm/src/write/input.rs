//! Attributes given untyped values: `assign` (Rails' cast on assignment), `assign_parts` (Rails'
//! multiparameter attributes, `"written_on(1i)" => "2004"`), and what a record still knows of them
//! (`before_type_cast`, `came_from_user`).

use std::any::Any;
use std::sync::Arc;

use crate::error::{AssignmentError, Error, MultiparameterErrors, Result};
use crate::exec::DefaultTimezone;
use crate::model::{Column, Model};
use crate::multiparameter::{assign_composed, assign_date, assign_datetime, assign_time, Zone};
use crate::query::{Composed, ComposedWrite, Part};
use crate::types::cast::{BooleanAttr, DateAttr, ExactDecimalAttr, RangeError, TimeAttr};
use crate::types::{
    Attr, AttributeInput, AttributeType, Bind, Date, DateTimeAttr, Decimal, EnumLabels, FloatAttr,
    Id, IntegerAttr, NaiveDateTime, SqlType, StringAttr, Time, Timestamp, Uuid, UuidAttr,
};
use crate::zone::{ZonedAttr, ZonedTimeAttr, ZonedTimeOfDayAttr};

/// A column type an untyped value can be assigned to: `Post::new().assign(Post::views, "12")?`.
#[diagnostic::on_unimplemented(
    message = "an untyped value cannot be assigned to a column of type `{Self}`",
    note = "set a value of the column's type with `.set(column, value)`, or implement `CastInput` for it"
)]
pub trait CastInput: SqlType {
    /// The value an assignment of `input` makes, as the Rails type's `cast` does; `None` is nil.
    ///
    /// # Errors
    /// For a value the type refuses: a number out of the column's range, a label no enum variant has.
    fn cast_input(input: AttributeInput) -> Result<Option<Self>>;
}

/// The largest precision of a date and time column: microseconds.
const MICROS: u32 = 6;

macro_rules! cast_as {
    ($($t:ty => $attr:ty),* $(,)?) => {$(
        impl CastInput for $t {
            fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
                <$attr>::cast(input.ruby_value())
            }
        }
    )*};
}
cast_as!(
    String => StringAttr<0>,
    bool => BooleanAttr,
    f64 => FloatAttr,
    i64 => IntegerAttr<i64>,
    Decimal => ExactDecimalAttr,
    Date => DateAttr,
    Time => TimeAttr<MICROS>,
    NaiveDateTime => DateTimeAttr<MICROS>,
);

macro_rules! cast_small_integer {
    ($($t:ty),*) => {$(
        impl CastInput for $t {
            fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
                let Some(value) = IntegerAttr::<Self>::cast(input.ruby_value())? else {
                    return Ok(None);
                };
                IntegerAttr::<Self>::try_serialize(&value)
                    .map(Some)
                    .map_err(|message| RangeError(message).into_error())
            }
        }
    )*};
}
cast_small_integer!(i16, i32);

impl CastInput for Timestamp {
    fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
        Ok(NaiveDateTime::cast_input(input)?.map(|t| t.and_utc()))
    }
}

impl CastInput for Uuid {
    fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
        UuidAttr::cast(input.ruby_value())
    }
}

impl<M: 'static, K: CastInput> CastInput for Id<M, K> {
    fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
        Ok(K::cast_input(input)?.map(Self::new))
    }
}

impl<T: AttributeType> CastInput for Attr<T> {
    fn cast_input(input: AttributeInput) -> Result<Option<Self>> {
        Self::cast(input)
    }
}

/// The variant of an enum an untyped value names: its label or its stored value. Nil, `false` and blank
/// text are nil, unless a variant is stored as them.
///
/// # Errors
/// [`Error::UnstorableValue`] for anything else (Rails' `ArgumentError`).
#[doc(hidden)]
pub fn cast_enum<E: EnumLabels + SqlType>(input: AttributeInput) -> Result<Option<E>> {
    let input = input.ruby_value();
    if let AttributeInput::Text(label) = &input
        && let Some(found) = E::from_label(label)
    {
        return Ok(Some(found));
    }
    let stored = E::LABELS
        .iter()
        .filter_map(|label| E::from_label(label))
        .find(|variant| stored_as(&variant.to_bind(), &input));
    let blank = match &input {
        AttributeInput::Nil | AttributeInput::Bool(false) => true,
        AttributeInput::Text(text) => text.trim().is_empty(),
        _ => false,
    };
    if stored.is_some() || blank {
        return Ok(stored);
    }
    let value = <StringAttr<0> as AttributeType>::cast(input)?.unwrap_or_default();
    Err(Error::UnstorableValue {
        column: None,
        message: format!("'{value}' is not one of {}", E::LABELS.join(", ")),
    })
}

/// Whether a variant stored as `bind` is stored as `input`.
#[allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    reason = "a variant is stored as exactly this number"
)]
fn stored_as(bind: &Bind, input: &AttributeInput) -> bool {
    match (bind, input) {
        (Bind::I16(stored), AttributeInput::Int(n)) => i64::from(*stored) == *n,
        (Bind::I32(stored), AttributeInput::Int(n)) => i64::from(*stored) == *n,
        (Bind::I64(stored), AttributeInput::Int(n)) => stored == n,
        (Bind::F64(stored), AttributeInput::Float(n)) => stored == n,
        (Bind::F64(stored), AttributeInput::Int(n)) => *stored == *n as f64,
        (Bind::Bool(stored), AttributeInput::Bool(b)) => stored == b,
        (Bind::Text(stored) | Bind::Enum(_, stored), AttributeInput::Text(text)) => stored == text,
        _ => false,
    }
}

/// A column type assembled from several parameters: a date, a date and time or a time of day.
#[diagnostic::on_unimplemented(
    message = "a column of type `{Self}` is not assembled from `name(1i)` parameters",
    note = "dates, times and dates with a time are; a value object takes `assign_composed_parts`"
)]
pub trait AssembledInput: SqlType {
    /// The value of the parameters `pairs`, which are all of the attribute `name`; `None` when they are blank.
    ///
    /// # Errors
    /// For parameters that make no value.
    fn assemble(
        name: &str,
        pairs: &[(String, String)],
    ) -> std::result::Result<Option<Self>, MultiparameterErrors>;
}

const UTC: Zone = Zone::Default(DefaultTimezone::Utc);

/// `pairs` as [`assign_date`] and its like take them.
fn borrowed(pairs: &[(String, String)]) -> impl Iterator<Item = (&str, &str)> {
    pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
}

macro_rules! assembled {
    ($($t:ty => |$name:ident, $pairs:ident| $make:expr),* $(,)?) => {$(
        impl AssembledInput for $t {
            fn assemble(
                $name: &str,
                $pairs: &[(String, String)],
            ) -> std::result::Result<Option<Self>, MultiparameterErrors> {
                $make
            }
        }
    )*};
}
assembled!(
    Date => |name, pairs| assign_date(name, borrowed(pairs)),
    NaiveDateTime => |name, pairs| {
        Ok(assign_datetime(name, borrowed(pairs), UTC)?.map(|t| t.wall()))
    },
    Timestamp => |name, pairs| {
        Ok(assign_datetime(name, borrowed(pairs), UTC)?.map(|t| t.instant()))
    },
    Time => |name, pairs| {
        Ok(assign_time(name, borrowed(pairs), UTC)?.map(|t| t.wall().time()))
    },
    // The parts are a wall time in the current zone (`TimeZoneConverter#cast` of a hash).
    Attr<ZonedAttr> => |name, pairs| {
        let wall = assign_datetime(name, borrowed(pairs), UTC)?.map(|t| t.wall());
        Ok(wall.map(|wall| Self(crate::zone::current().at(wall))))
    },
    Attr<ZonedTimeAttr> => |name, pairs| {
        let wall = assign_time(name, borrowed(pairs), UTC)?.map(|t| t.wall());
        Ok(wall.map(|wall| Self(crate::zone::current().at(wall))))
    },
    Attr<ZonedTimeOfDayAttr> => |name, pairs| {
        let wall = assign_time(name, borrowed(pairs), UTC)?.map(|t| t.wall());
        Ok(wall.map(|wall| Self(crate::zone::current().at(wall))))
    },
);

/// A value object that is assembled from several parameters (Rails `"address(1)" => "The Street"` of a
/// `composed_of :address`).
pub trait ComposedParts<M: Model>: ComposedWrite<M> {
    /// How many parts it takes.
    const PARTS: usize;
    /// The value object of the parts in their order; a blank one is `None`.
    fn from_parts(parts: Vec<Option<String>>) -> Self;
}

/// The name an attribute is assigned by: a `#[transient]` one is marked with `~`.
fn attribute(name: &'static str) -> &'static str {
    name.strip_prefix('~').unwrap_or(name)
}

/// The pairs of `pairs` that are parts of the attribute `name`.
fn parts_of<K: AsRef<str>, V: AsRef<str>>(
    name: &str,
    pairs: impl IntoIterator<Item = (K, V)>,
) -> Vec<(String, String)> {
    let is_part = |key: &str| {
        key.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with('('))
    };
    pairs
        .into_iter()
        .filter(|(key, _)| is_part(key.as_ref()))
        .map(|(key, value)| (key.as_ref().to_owned(), value.as_ref().to_owned()))
        .collect()
}

/// The value of the parts of `C` in `pairs`; `None` when it has none.
pub(super) fn assembled<C: Column<Type: AssembledInput>, K: AsRef<str>, V: AsRef<str>>(
    pairs: impl IntoIterator<Item = (K, V)>,
) -> Result<Option<Cast<C::Type>>> {
    let name = attribute(C::NAME);
    let parts = parts_of(name, pairs);
    if parts.is_empty() {
        return Ok(None);
    }
    let value = C::Type::assemble(name, &parts).map_err(MultiparameterErrors::into_error)?;
    Ok(Some(Cast(value)))
}

/// The columns of the value object `V` made of its parts in `pairs`; `None` when it has none.
pub(super) fn composed_parts<M, V, K, T>(
    pairs: impl IntoIterator<Item = (K, T)>,
) -> Result<Option<Vec<Part<M>>>>
where
    M: Model,
    V: ComposedParts<M>,
    K: AsRef<str>,
    T: AsRef<str>,
{
    let name = <V as Composed<M>>::aggregate().name;
    let parts = parts_of(name, pairs);
    if parts.is_empty() {
        return Ok(None);
    }
    match assign_composed(name, borrowed(&parts), V::PARTS)
        .map_err(MultiparameterErrors::into_error)?
    {
        Some(values) => Ok(Some(V::from_parts(values).decompose())),
        None => Err(MultiparameterErrors(vec![AssignmentError {
            attribute: name.to_owned(),
            message: "every part is blank".to_owned(),
        }])
        .into_error()),
    }
}

/// The value an assignment made; `None` is nil.
pub(super) struct Cast<T>(Option<T>);

impl<T: SqlType> Cast<T> {
    pub(super) const NIL: Self = Self(None);

    pub(super) fn bind(&self) -> Bind {
        (self.0.as_ref()).map_or(Bind::Null(T::LOGICAL), SqlType::to_bind)
    }
}

/// `input` cast for the column `C`.
pub(super) fn cast<C: Column<Type: CastInput>>(input: AttributeInput) -> Result<Cast<C::Type>> {
    C::Type::cast_input(input).map(Cast).map_err(|error| {
        let column = Some(attribute(C::NAME).to_owned());
        match error {
            Error::UnstorableValue { message, .. } => Error::UnstorableValue { column, message },
            Error::ValueOutOfRange { message, .. } => Error::ValueOutOfRange { column, message },
            other => other,
        }
    })
}

/// What was assigned to the columns of a record that is being built or changed.
#[derive(Clone, Default)]
pub(super) struct Inputs(Option<Box<Assigned>>);

#[derive(Clone)]
struct Assigned {
    column: &'static str,
    /// The value as given; `None` for one assembled from parts.
    given: Option<AttributeInput>,
    /// What it became: while the column holds this, `given` is what it was assigned.
    bind: Bind,
    /// The value itself, which can say more than the column stores (a time of day in a zone knows its day).
    value: Option<Arc<dyn Any + Send + Sync>>,
    earlier: Inputs,
}

impl Inputs {
    pub(super) fn note<T: SqlType>(
        &mut self,
        column: &'static str,
        given: Option<AttributeInput>,
        bind: Bind,
        cast: Cast<T>,
    ) {
        let earlier = std::mem::take(self);
        self.0 = Some(Box::new(Assigned {
            column,
            given,
            bind,
            value: cast
                .0
                .map(|value| Arc::new(value) as Arc<dyn Any + Send + Sync>),
            earlier,
        }));
    }

    fn of(&self, column: &str, now: &Bind) -> Option<&Assigned> {
        let mut next = self.0.as_deref();
        while let Some(assigned) = next {
            if assigned.column == column {
                return (assigned.bind == *now).then_some(assigned);
            }
            next = assigned.earlier.0.as_deref();
        }
        None
    }

    /// `<attr>_before_type_cast` of a column that holds `now`.
    pub(super) fn before_type_cast(&self, column: &str, now: &Bind) -> AttributeInput {
        self.of(column, now)
            .and_then(|assigned| assigned.given.clone())
            .unwrap_or_else(|| stored_input(now))
    }

    /// The value that was assigned to a column that holds `now`.
    pub(super) fn value<T: SqlType>(&self, column: &str, now: &Bind) -> Option<T> {
        let value = self.of(column, now)?.value.as_deref()?;
        value.downcast_ref::<T>().cloned()
    }

    /// Whether `now`, which something set, was assembled from parts.
    pub(super) fn assembled(&self, column: &str, now: &Bind) -> bool {
        self.of(column, now)
            .is_some_and(|assigned| assigned.given.is_none())
    }
}

/// A stored value as an untyped one.
fn stored_input(bind: &Bind) -> AttributeInput {
    match bind {
        Bind::Null(_) => AttributeInput::Nil,
        Bind::Bool(v) => (*v).into(),
        Bind::I16(v) => i64::from(*v).into(),
        Bind::I32(v) => (*v).into(),
        Bind::I64(v) => (*v).into(),
        Bind::F32(v) => f64::from(*v).into(),
        Bind::F64(v) => (*v).into(),
        Bind::Text(v) | Bind::Numeric(v) | Bind::Enum(_, v) => v.as_str().into(),
        Bind::Decimal(v) => (*v).into(),
        Bind::Date(v) => (*v).into(),
        Bind::NaiveDateTime(v) => (*v).into(),
        Bind::Timestamp(v) => v.naive_utc().into(),
        Bind::Bytes(v) => v.clone().into(),
        other => super::tracked::json(other.clone()).into(),
    }
}
