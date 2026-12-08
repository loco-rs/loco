//! Value types: what a column can hold and how it is bound and decoded (SPEC §2.4, §9).

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::driver::Row;
use crate::error::{Error, Result};

/// A UTC instant with microsecond precision.
pub type Timestamp = chrono::DateTime<chrono::Utc>;
/// A calendar date.
pub type Date = chrono::NaiveDate;
/// A time of day.
pub type Time = chrono::NaiveTime;
pub use chrono::NaiveDateTime;
pub use rust_decimal::Decimal;
pub use uuid::Uuid;

/// The logical SQL type of a column or bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[doc(hidden)]
pub enum LogicalType {
    Bool,
    SmallInt,
    Integer,
    BigInt,
    Real,
    Double,
    Decimal,
    Text,
    Bytes,
    Timestamp,
    NaiveDateTime,
    Date,
    Time,
    Uuid,
    Json,
    /// A PostgreSQL array of the element type.
    Array(Element),
}

/// The element type of an array column (`Vec<T>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[doc(hidden)]
pub enum Element {
    Bool,
    SmallInt,
    Integer,
    BigInt,
    Double,
    Text,
    Uuid,
}

/// A value sent to the database with a statement.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[doc(hidden)]
pub enum Bind {
    /// SQL NULL of the given type.
    Null(LogicalType),
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Text(String),
    Bytes(Vec<u8>),
    Timestamp(Timestamp),
    NaiveDateTime(NaiveDateTime),
    Date(Date),
    Time(Time),
    Uuid(Uuid),
    Decimal(Decimal),
    Json(serde_json::Value),
    /// An array of non-null elements, each a bind of the element type (PostgreSQL).
    Array(Element, Vec<Self>),
    /// A value that could not be encoded; executing a statement that carries it fails
    /// with `Error::Configuration` before anything is sent.
    Unencodable(String),
    /// A row value `(a, b)`: the value of a composite key (§2.2). The renderer writes one
    /// placeholder per component inside parentheses, so a driver never sees it.
    Row(Vec<Self>),
}

/// A value bound to a statement, as the database receives it: what
/// [`StatementEvent::binds`](crate::exec::StatementEvent::binds) and
/// `to_sql_with_binds` report, one per placeholder in order.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    /// SQL `NULL`.
    Null,
    /// A boolean.
    Bool(bool),
    /// A 16-bit integer.
    I16(i16),
    /// A 32-bit integer.
    I32(i32),
    /// A 64-bit integer.
    I64(i64),
    /// A 32-bit float.
    F32(f32),
    /// A 64-bit float.
    F64(f64),
    /// Text.
    Text(String),
    /// Bytes.
    Bytes(Vec<u8>),
    /// A UTC instant.
    Timestamp(Timestamp),
    /// A date and time without a zone.
    NaiveDateTime(NaiveDateTime),
    /// A calendar date.
    Date(Date),
    /// A time of day.
    Time(Time),
    /// A UUID.
    Uuid(Uuid),
    /// A decimal.
    Decimal(Decimal),
    /// A JSON document.
    Json(serde_json::Value),
    /// An array, bound as such by a raw statement. The typed API sends an array as
    /// its text form (`{a,b}`) under a cast, which is reported as `Text`.
    Array(Vec<Self>),
}

impl Value {
    /// The integer, widened to `i64`, when this is one.
    #[must_use]
    pub const fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::I16(v) => Some(v as i64),
            Self::I32(v) => Some(v as i64),
            Self::I64(v) => Some(v),
            _ => None,
        }
    }

    /// The text, when this is text.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(v) => Some(v),
            _ => None,
        }
    }
}

impl Bind {
    /// The public form of this bind; `None` for a value that could not be encoded
    /// (the statement carrying it is refused before it is sent).
    #[doc(hidden)]
    #[must_use]
    pub fn to_value(&self) -> Option<Value> {
        Some(match self {
            Self::Null(_) => Value::Null,
            Self::Bool(v) => Value::Bool(*v),
            Self::I16(v) => Value::I16(*v),
            Self::I32(v) => Value::I32(*v),
            Self::I64(v) => Value::I64(*v),
            Self::F32(v) => Value::F32(*v),
            Self::F64(v) => Value::F64(*v),
            Self::Text(v) => Value::Text(v.clone()),
            Self::Bytes(v) => Value::Bytes(v.clone()),
            Self::Timestamp(v) => Value::Timestamp(*v),
            Self::NaiveDateTime(v) => Value::NaiveDateTime(*v),
            Self::Date(v) => Value::Date(*v),
            Self::Time(v) => Value::Time(*v),
            Self::Uuid(v) => Value::Uuid(*v),
            Self::Decimal(v) => Value::Decimal(*v),
            Self::Json(v) => Value::Json(v.clone()),
            Self::Array(_, items) => {
                Value::Array(items.iter().map(Self::to_value).collect::<Option<_>>()?)
            }
            Self::Unencodable(_) | Self::Row(_) => return None,
        })
    }
}

/// Truncate a timestamp to microseconds, the precision both dialects store.
#[must_use]
#[doc(hidden)]
pub fn truncate_micros(t: Timestamp) -> Timestamp {
    use chrono::Timelike;
    let nanos = t.nanosecond();
    // Leap-second representation (nanos >= 1e9) is kept inside the same second.
    let truncated = (nanos / 1_000) * 1_000;
    t.with_nanosecond(truncated).unwrap_or(t)
}

/// A Rust type that maps to one SQL type.
pub trait SqlType: Clone + Send + Sync + 'static {
    /// The SQL type.
    #[doc(hidden)]
    const LOGICAL: LogicalType;
    /// The bind for this value.
    #[doc(hidden)]
    fn to_bind(&self) -> Bind;
    /// Read a value at a column position; `None` for SQL NULL.
    #[doc(hidden)]
    fn decode(row: &Row, index: usize) -> Result<Option<Self>>;
    /// The value a bind of this type carries; `None` for NULL or another type.
    #[doc(hidden)]
    fn from_bind(bind: &Bind) -> Option<Self>;
}

macro_rules! simple_sql_type {
    ($t:ty, $logical:ident, $variant:ident, $getter:ident) => {
        impl SqlType for $t {
            const LOGICAL: LogicalType = LogicalType::$logical;
            fn to_bind(&self) -> Bind {
                Bind::$variant(self.clone())
            }
            fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
                row.$getter(index)
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                match bind {
                    Bind::$variant(value) => Some(value.clone()),
                    _ => None,
                }
            }
        }
    };
}

simple_sql_type!(bool, Bool, Bool, get_bool);
simple_sql_type!(i16, SmallInt, I16, get_i16);
simple_sql_type!(i32, Integer, I32, get_i32);
simple_sql_type!(i64, BigInt, I64, get_i64);
simple_sql_type!(f32, Real, F32, get_f32);
simple_sql_type!(f64, Double, F64, get_f64);
simple_sql_type!(String, Text, Text, get_string);
simple_sql_type!(Vec<u8>, Bytes, Bytes, get_bytes);
simple_sql_type!(
    NaiveDateTime,
    NaiveDateTime,
    NaiveDateTime,
    get_naive_datetime
);
simple_sql_type!(Date, Date, Date, get_date);
simple_sql_type!(Time, Time, Time, get_time);
simple_sql_type!(Uuid, Uuid, Uuid, get_uuid);
simple_sql_type!(Decimal, Decimal, Decimal, get_decimal);
simple_sql_type!(serde_json::Value, Json, Json, get_json);

/// A type that can be the element of an array column: `bool`, `i16`, `i32`, `i64`,
/// `f64`, `String` and `Uuid`.
#[diagnostic::on_unimplemented(
    message = "`Vec<{Self}>` is not a column type",
    note = "array columns hold `bool`, `i16`, `i32`, `i64`, `f64`, `String` or `Uuid`; bytes are `Vec<u8>`"
)]
#[doc(hidden)]
pub trait ArrayItem: SqlType {
    /// The element type.
    #[doc(hidden)]
    const ELEMENT: Element;
    /// Read a whole array at a column position.
    #[doc(hidden)]
    fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>>;
}

macro_rules! array_item {
    ($($t:ty, $element:ident, $getter:ident;)+) => {
        $(
            impl ArrayItem for $t {
                const ELEMENT: Element = Element::$element;
                fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>> {
                    row.$getter(index)
                }
            }
        )+
    };
}

array_item! {
    bool, Bool, get_array_bool;
    i16, SmallInt, get_array_i16;
    i32, Integer, get_array_i32;
    i64, BigInt, get_array_i64;
    f64, Double, get_array_f64;
    String, Text, get_array_string;
    Uuid, Uuid, get_array_uuid;
}

/// A PostgreSQL array column. SQLite has no arrays: a statement that binds one, and
/// reading one back, is `Error::Unsupported` there.
impl<T: ArrayItem> SqlType for Vec<T> {
    const LOGICAL: LogicalType = LogicalType::Array(T::ELEMENT);
    fn to_bind(&self) -> Bind {
        Bind::Array(T::ELEMENT, self.iter().map(SqlType::to_bind).collect())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        T::decode_array(row, index)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Array(_, items) => items.iter().map(T::from_bind).collect(),
            _ => None,
        }
    }
}

impl SqlType for Timestamp {
    const LOGICAL: LogicalType = LogicalType::Timestamp;
    fn to_bind(&self) -> Bind {
        Bind::Timestamp(truncate_micros(*self))
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        row.get_timestamp(index)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Timestamp(value) => Some(*value),
            _ => None,
        }
    }
}

/// A typed primary or foreign key: `Id<User>` cannot be passed where `Id<Post>` is
/// expected.
pub struct Id<M, K = i64> {
    key: K,
    _model: PhantomData<fn() -> M>,
}

impl<M, K> Id<M, K> {
    /// Wrap a raw key.
    pub const fn new(key: K) -> Self {
        Self {
            key,
            _model: PhantomData,
        }
    }

    /// The raw key.
    pub fn into_inner(self) -> K {
        self.key
    }

    /// The raw key, by reference.
    pub const fn get(&self) -> &K {
        &self.key
    }
}

impl<M, K: Clone> Clone for Id<M, K> {
    fn clone(&self) -> Self {
        Self::new(self.key.clone())
    }
}
impl<M, K: Copy> Copy for Id<M, K> {}
impl<M, K: PartialEq> PartialEq for Id<M, K> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl<M, K: Eq> Eq for Id<M, K> {}
impl<M, K: PartialOrd> PartialOrd for Id<M, K> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.key.partial_cmp(&other.key)
    }
}
impl<M, K: Ord> Ord for Id<M, K> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
    }
}
impl<M, K: Hash> Hash for Id<M, K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
impl<M, K: fmt::Debug> fmt::Debug for Id<M, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({:?})", self.key)
    }
}
impl<M, K: fmt::Display> fmt::Display for Id<M, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.key.fmt(f)
    }
}
impl<M, K: FromStr> FromStr for Id<M, K> {
    type Err = K::Err;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        K::from_str(s).map(Self::new)
    }
}
impl<M, K> From<K> for Id<M, K> {
    fn from(key: K) -> Self {
        Self::new(key)
    }
}
impl<M, K: Serialize> Serialize for Id<M, K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.key.serialize(serializer)
    }
}
impl<'de, M, K: Deserialize<'de>> Deserialize<'de> for Id<M, K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        K::deserialize(deserializer).map(Self::new)
    }
}

/// The key of a composite-key model (`#[model(key = (a, b))]`, §2.2): the tuple of the key
/// fields' types. It is a `SqlType` only for 2–4 components and only as a key (bound as the row
/// value `(?, ?)`, read from that many consecutive columns), so a bare tuple is still not a
/// column type or a `scalar`. Anything that takes a key takes the plain tuple: `Book::find((1, 2), db)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CompositeKey<T>(pub T);

impl<T> From<T> for CompositeKey<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

/// One component of a composite key: a column type (`i64`), or a nullable one (`Option<i64>`):
/// a NULL component is a value of the key, written `IS NULL` in a condition (Rails reads and writes
/// `[nil, 5]`, D251). Every `SqlType` is a `KeyPart`, and so is `Option` of one, though `Option<T>`
/// is still not a column type of its own.
#[doc(hidden)]
pub trait KeyPart: Clone + Send + Sync + 'static {
    /// The SQL type of the component.
    const LOGICAL: LogicalType;
    /// The bind of this component (`Bind::Null` for a `None`).
    fn part_bind(&self) -> Bind;
    /// Read the component at a column position: `None` is the row being absent (a required
    /// component that is NULL), `Some(None)` a nullable component holding NULL.
    fn part_decode(row: &Row, index: usize) -> Result<Option<Self>>;
    /// The component a bind carries.
    fn part_from_bind(bind: &Bind) -> Option<Self>;
}

impl<T: SqlType> KeyPart for T {
    const LOGICAL: LogicalType = T::LOGICAL;
    fn part_bind(&self) -> Bind {
        self.to_bind()
    }
    fn part_decode(row: &Row, index: usize) -> Result<Option<Self>> {
        T::decode(row, index)
    }
    fn part_from_bind(bind: &Bind) -> Option<Self> {
        T::from_bind(bind)
    }
}

impl<T: SqlType> KeyPart for Option<T> {
    const LOGICAL: LogicalType = T::LOGICAL;
    fn part_bind(&self) -> Bind {
        match self {
            Some(value) => value.to_bind(),
            None => Bind::Null(T::LOGICAL),
        }
    }
    fn part_decode(row: &Row, index: usize) -> Result<Option<Self>> {
        T::decode(row, index).map(Some)
    }
    fn part_from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Null(_) => Some(None),
            other => T::from_bind(other).map(Some),
        }
    }
}

macro_rules! composite_key_sql_type {
    ($(($($t:ident $i:tt),+)),+) => {$(
        impl<A: KeyPart, $($t: KeyPart),+> SqlType for CompositeKey<(A, $($t,)+)> {
            const LOGICAL: LogicalType = <A as KeyPart>::LOGICAL;
            fn to_bind(&self) -> Bind {
                Bind::Row(vec![self.0.0.part_bind(), $(self.0.$i.part_bind()),+])
            }
            fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
                // A required component that is NULL means the row is absent, not a partial key;
                // a nullable one (`Option<T>`) is a value.
                let Some(first) = A::part_decode(row, index)? else { return Ok(None) };
                Ok(Some(Self((first, $(match $t::part_decode(row, index + $i)? {
                    Some(v) => v,
                    None => return Ok(None),
                }),+))))
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                let Bind::Row(items) = bind else { return None };
                let mut it = items.iter();
                Some(Self((A::part_from_bind(it.next()?)?, $($t::part_from_bind(it.next()?)?),+)))
            }
        }
    )+};
}
composite_key_sql_type!((B 1), (B 1, C 2), (B 1, C 2, D 3));

impl<M: 'static, K: SqlType> SqlType for Id<M, K> {
    const LOGICAL: LogicalType = K::LOGICAL;
    fn to_bind(&self) -> Bind {
        self.key.to_bind()
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        Ok(K::decode(row, index)?.map(Self::new))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        K::from_bind(bind).map(Self::new)
    }
}

/// A JSON column holding a typed document.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Json<T>(pub T);

impl<T> SqlType for Json<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Json;
    fn to_bind(&self) -> Bind {
        match serde_json::to_value(&self.0) {
            Ok(value) => Bind::Json(value),
            Err(e) => Bind::Unencodable(format!("JSON value cannot be serialized: {e}")),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_json(index)? {
            None => Ok(None),
            Some(value) => serde_json::from_value(value)
                .map(|v| Some(Self(v)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Json(value) => serde_json::from_value(value.clone()).ok().map(Self),
            _ => None,
        }
    }
}

/// An enum stored as text (`#[db_enum]`).
pub trait DbEnum: Sized + Clone + Send + Sync + 'static {
    /// The stored text of every variant, in declaration order.
    const VALUES: &'static [&'static str];
    /// The stored text of this variant.
    fn as_db(&self) -> &'static str;
    /// The variant for a stored text.
    fn from_db(value: &str) -> Option<Self>;
}

/// An enum stored as an integer (`#[db_enum(int)]`): each variant's discriminant is the
/// stored value, as in Rails' `enum :status, { active: 0, archived: 2 }`.
pub trait DbIntEnum: Sized + Clone + Send + Sync + 'static {
    /// The stored integer of every variant, in declaration order.
    const VALUES: &'static [i32];
    /// The stored integer of this variant.
    fn as_int(&self) -> i32;
    /// The variant for a stored integer; `None` when no variant has it.
    fn from_int(value: i32) -> Option<Self>;
}

/// Whether an expression can be NULL.
#[doc(hidden)]
pub trait Nullability: Send + Sync + 'static {
    /// True for `Nullable`.
    const NULLABLE: bool;
    /// Nullable when either side is.
    type Or<O: Nullability>: Nullability;
    /// `T` or `Option<T>`.
    type Wrap<T>;
    /// Turn a decoded value into the wrapped form; `None` when NULL is not allowed.
    #[doc(hidden)]
    fn wrap<T>(value: Option<T>) -> Option<Self::Wrap<T>>;
}

/// The expression is never NULL.
#[derive(Clone, Copy, Debug)]
pub struct NotNull;
/// The expression can be NULL.
#[derive(Clone, Copy, Debug)]
pub struct Nullable;

impl Nullability for NotNull {
    const NULLABLE: bool = false;
    type Or<O: Nullability> = O;
    type Wrap<T> = T;
    fn wrap<T>(value: Option<T>) -> Option<T> {
        value
    }
}

impl Nullability for Nullable {
    const NULLABLE: bool = true;
    type Or<O: Nullability> = Self;
    type Wrap<T> = Option<T>;
    fn wrap<T>(value: Option<T>) -> Option<Option<T>> {
        Some(value)
    }
}

/// Decode a NOT NULL column, naming the model and column on failure.
#[doc(hidden)]
pub fn decode_required<T: SqlType>(
    row: &Row,
    index: usize,
    model: &'static str,
    column: &'static str,
) -> Result<T> {
    match T::decode(row, index) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(Error::Decode {
            model,
            column: column.to_string(),
            message: "NULL in a column declared NOT NULL".to_string(),
        }),
        Err(e) => Err(e.in_column(model, column)),
    }
}

/// Decode a nullable column, naming the model and column on failure.
#[doc(hidden)]
pub fn decode_nullable<T: SqlType>(
    row: &Row,
    index: usize,
    model: &'static str,
    column: &'static str,
) -> Result<Option<T>> {
    T::decode(row, index).map_err(|e| e.in_column(model, column))
}

/// Read a NOT NULL field from named values (`becomes`, D116).
#[doc(hidden)]
pub fn named_required<T: SqlType>(
    get: &dyn Fn(&str) -> Option<Bind>,
    model: &'static str,
    column: &'static str,
) -> Result<T> {
    match get(column) {
        None => Err(Error::Decode {
            model,
            column: column.to_string(),
            message: "the source row has no such column".to_string(),
        }),
        Some(bind) => match T::from_bind(&bind) {
            Some(value) => Ok(value),
            None => Err(Error::Decode {
                model,
                column: column.to_string(),
                message: "NULL or a value of another type in the source row".to_string(),
            }),
        },
    }
}

/// Read a nullable field from named values (`becomes`, D116).
#[doc(hidden)]
pub fn named_nullable<T: SqlType>(
    get: &dyn Fn(&str) -> Option<Bind>,
    model: &'static str,
    column: &'static str,
) -> Result<Option<T>> {
    match get(column) {
        None => Err(Error::Decode {
            model,
            column: column.to_string(),
            message: "the source row has no such column".to_string(),
        }),
        Some(Bind::Null(_)) => Ok(None),
        Some(bind) => match T::from_bind(&bind) {
            Some(value) => Ok(Some(value)),
            None => Err(Error::Decode {
                model,
                column: column.to_string(),
                message: "a value of another type in the source row".to_string(),
            }),
        },
    }
}
