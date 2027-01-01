//! Value types: what a column can hold and how it is bound and decoded.

pub mod cast;
mod date_parse;
pub mod registry;
pub(crate) mod stored_text;
pub mod type_map;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

use loco_orm_macros::SharedClone;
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
    /// A PostgreSQL-only value type: a range, `hstore`, geometric, `money`, network or
    /// infinite-capable date.
    Pg(crate::pg_value::PgKind),
    /// A native PostgreSQL enum type, by name (`#[db_enum(native = "mood")]`).
    Enum(&'static str),
}

impl LogicalType {
    /// The type's name as a migration writes it (`bigint`, `text`, `timestamp`); an array is its
    /// element's name and `[]`.
    #[must_use]
    pub fn name(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Bool => "boolean".into(),
            Self::SmallInt => "smallint".into(),
            Self::Integer => "integer".into(),
            Self::BigInt => "bigint".into(),
            Self::Real => "real".into(),
            Self::Double => "double".into(),
            Self::Decimal => "decimal".into(),
            Self::Text => "text".into(),
            Self::Bytes => "binary".into(),
            Self::Timestamp => "timestamptz".into(),
            Self::NaiveDateTime => "timestamp".into(),
            Self::Date => "date".into(),
            Self::Time => "time".into(),
            Self::Uuid => "uuid".into(),
            Self::Json => "json".into(),
            Self::Array(element) => match element {
                Element::Bool => "boolean[]",
                Element::SmallInt => "smallint[]",
                Element::Integer => "integer[]",
                Element::BigInt => "bigint[]",
                Element::Real => "real[]",
                Element::Double => "double[]",
                Element::Date => "date[]",
                Element::Time => "time[]",
                Element::Bytes => "binary[]",
                Element::Text => "text[]",
                Element::Uuid => "uuid[]",
                Element::NaiveDateTime => "timestamp[]",
                Element::Timestamp => "timestamptz[]",
                Element::Decimal => "decimal[]",
                Element::Json => "json[]",
                Element::Enum(_, array) => array,
            }
            .into(),
            Self::Pg(kind) => format!("{kind:?}").to_ascii_lowercase().into(),
            Self::Enum(name) => name.into(),
        }
    }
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
    Real,
    Double,
    Date,
    Time,
    Bytes,
    Text,
    Uuid,
    /// `timestamp[]`.
    NaiveDateTime,
    /// `timestamptz[]`.
    Timestamp,
    /// `numeric[]`.
    Decimal,
    /// `jsonb[]` (a `json[]` column reads and takes the same values).
    Json,
    /// A native enum type's array: the type name and its array type name (`mood`, `mood[]`).
    Enum(&'static str, &'static str),
}

#[cfg(feature = "console")]
impl LogicalType {
    /// Whether [`read`](Self::read) knows how to read this type.
    pub(crate) const fn is_readable(self) -> bool {
        !matches!(self, Self::Pg(_) | Self::Array(Element::Enum(..)))
    }

    /// The value of a column of this type, whatever type its field has.
    pub(crate) fn read(self, row: &Row, at: usize) -> Result<Bind> {
        fn one<T: SqlType>(row: &Row, at: usize) -> Result<Option<Bind>> {
            Ok(T::decode(row, at)?.map(SqlType::into_bind))
        }
        let value = match self {
            Self::Bool => one::<bool>(row, at),
            Self::SmallInt => one::<i16>(row, at),
            Self::Integer => one::<i32>(row, at),
            Self::BigInt => one::<i64>(row, at),
            Self::Real => one::<f32>(row, at),
            Self::Double => one::<f64>(row, at),
            Self::Decimal => one::<Decimal>(row, at),
            Self::Text | Self::Enum(_) => one::<String>(row, at),
            Self::Bytes => one::<Vec<u8>>(row, at),
            Self::Timestamp => one::<Timestamp>(row, at),
            Self::NaiveDateTime => one::<NaiveDateTime>(row, at),
            Self::Date => one::<Date>(row, at),
            Self::Time => one::<Time>(row, at),
            Self::Uuid => one::<Uuid>(row, at),
            Self::Json => one::<serde_json::Value>(row, at),
            Self::Array(element) => match element {
                Element::Bool => one::<Vec<Option<bool>>>(row, at),
                Element::SmallInt => one::<Vec<Option<i16>>>(row, at),
                Element::Integer => one::<Vec<Option<i32>>>(row, at),
                Element::BigInt => one::<Vec<Option<i64>>>(row, at),
                Element::Real => one::<Vec<Option<f32>>>(row, at),
                Element::Double => one::<Vec<Option<f64>>>(row, at),
                Element::Date => one::<Vec<Option<Date>>>(row, at),
                Element::Time => one::<Vec<Option<Time>>>(row, at),
                Element::Bytes => one::<Vec<Option<Vec<u8>>>>(row, at),
                Element::Text => one::<Vec<Option<String>>>(row, at),
                Element::Uuid => one::<Vec<Option<Uuid>>>(row, at),
                Element::NaiveDateTime => one::<Vec<Option<NaiveDateTime>>>(row, at),
                Element::Timestamp => one::<Vec<Option<Timestamp>>>(row, at),
                Element::Decimal => one::<Vec<Option<Decimal>>>(row, at),
                Element::Json => one::<Vec<Option<serde_json::Value>>>(row, at),
                Element::Enum(..) => Err(unreadable(self, at)),
            },
            Self::Pg(_) => Err(unreadable(self, at)),
        };
        Ok(value?.unwrap_or(Bind::Null(self)))
    }
}

#[cfg(feature = "console")]
fn unreadable(ty: LogicalType, at: usize) -> Error {
    Error::decode(at, format!("a `{}` is read through its model", ty.name()))
}

/// A value sent to the database with a statement.
#[derive(SharedClone, Debug, PartialEq)]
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
    /// A `numeric` as its decimal text, for a value past the 96 bits of [`Decimal`]: an
    /// `i128` or a [`Numeric`].
    Numeric(String),
    Json(serde_json::Value),
    /// An array of non-null elements, each a bind of the element type (PostgreSQL).
    Array(Element, Vec<Self>),
    /// A PostgreSQL-only value: its text literal travels in the [`Held`] message, the
    /// typed Rust value in the [`Held`] payload; it is sent as text under the kind's cast.
    Pg(crate::pg_value::PgKind, Held),
    /// A label of a native PostgreSQL enum type: sent as text under a cast to the type, and as
    /// plain text on SQLite.
    Enum(&'static str, String),
    /// A value that could not be encoded; executing a statement that carries it fails
    /// with `Error::Configuration` before anything is sent.
    Unencodable(String),
    /// A value the column's type refuses, kept as the model's value so it can be read back and
    /// reassigned; writing it fails like [`Unencodable`](Self::Unencodable) (Rails serialises at
    /// save, not at assignment).
    Held(Held),
    /// A row value `(a, b)`: the value of a composite key. The renderer writes one
    /// placeholder per component inside parentheses, so a driver never sees it.
    Row(Vec<Self>),
}

/// The typed value behind a [`Bind::Held`], and why it cannot be written.
#[derive(Clone)]
#[doc(hidden)]
pub struct Held {
    message: String,
    /// Equal when the text is: a PostgreSQL value's text is its canonical form.
    by_text: bool,
    value: std::sync::Arc<dyn HeldValue>,
}

/// What a [`Held`] keeps: a thread-safe value, read back by its type.
trait HeldValue: Send + Sync {
    fn as_any(&self) -> &dyn std::any::Any;
    /// The value as its `Serialize` writes it, when it is known to have one.
    #[cfg(feature = "fixtures")]
    fn json(&self) -> Option<serde_json::Value> {
        None
    }
}

struct Plain<T>(T);
impl<T: Send + Sync + 'static> HeldValue for Plain<T> {
    fn as_any(&self) -> &dyn std::any::Any {
        &self.0
    }
}

struct WithJson<T>(T);
impl<T: serde::Serialize + Send + Sync + 'static> HeldValue for WithJson<T> {
    fn as_any(&self) -> &dyn std::any::Any {
        &self.0
    }
    #[cfg(feature = "fixtures")]
    fn json(&self) -> Option<serde_json::Value> {
        serde_json::to_value(&self.0).ok()
    }
}

impl Held {
    pub(crate) fn new<V: Send + Sync + 'static>(message: String, value: V) -> Self {
        Self {
            message,
            by_text: false,
            value: std::sync::Arc::new(Plain(value)),
        }
    }

    /// A value two binds share when their text does (a PostgreSQL value type).
    pub(crate) fn by_text<V: Send + Sync + 'static>(message: String, value: V) -> Self {
        Self {
            by_text: true,
            ..Self::new(message, value)
        }
    }

    /// As [`by_text`](Self::by_text), of a value that JSON can hold.
    pub(crate) fn by_text_with_json<V: serde::Serialize + Send + Sync + 'static>(
        message: String,
        value: V,
    ) -> Self {
        Self {
            message,
            by_text: true,
            value: std::sync::Arc::new(WithJson(value)),
        }
    }

    /// The value as its `Serialize` writes it, when it is known to have one.
    #[cfg(feature = "fixtures")]
    pub(crate) fn json(&self) -> Option<serde_json::Value> {
        self.value.json()
    }

    /// Why the value cannot be written.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Whether the value is past its column's range, rather than of the wrong kind.
    pub(crate) fn out_of_range(&self) -> bool {
        self.get::<TooBig>().is_some()
    }

    pub(crate) fn get<V: 'static>(&self) -> Option<&V> {
        (*self.value).as_any().downcast_ref::<V>()
    }
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Held").field(&self.message).finish()
    }
}
impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        self.message == other.message
            && (self.by_text && other.by_text || std::sync::Arc::ptr_eq(&self.value, &other.value))
    }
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
    /// A `numeric` past the 96 bits of [`Decimal`], as its decimal text.
    Numeric(String),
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
        self.clone().into_value()
    }

    /// Whether [`to_value`](Self::to_value) has one.
    pub(crate) fn has_value(&self) -> bool {
        match self {
            Self::Unencodable(_) | Self::Held(_) | Self::Row(_) => false,
            Self::Array(_, items) => items.iter().all(Self::has_value),
            _ => true,
        }
    }

    /// [`to_value`](Self::to_value) of a bind that is not needed after it.
    pub(crate) fn into_value(self) -> Option<Value> {
        Some(match self {
            Self::Null(_) => Value::Null,
            Self::Bool(v) => Value::Bool(v),
            Self::I16(v) => Value::I16(v),
            Self::I32(v) => Value::I32(v),
            Self::I64(v) => Value::I64(v),
            Self::F32(v) => Value::F32(v),
            Self::F64(v) => Value::F64(v),
            Self::Text(v) | Self::Enum(_, v) => Value::Text(v),
            Self::Bytes(v) => Value::Bytes(v),
            Self::Timestamp(v) => Value::Timestamp(v),
            Self::NaiveDateTime(v) => Value::NaiveDateTime(v),
            Self::Date(v) => Value::Date(v),
            Self::Time(v) => Value::Time(v),
            Self::Uuid(v) => Value::Uuid(v),
            Self::Decimal(v) => Value::Decimal(v),
            Self::Numeric(v) => Value::Numeric(v),
            Self::Json(v) => Value::Json(v),
            Self::Array(_, items) => Value::Array(
                items
                    .into_iter()
                    .map(Self::into_value)
                    .collect::<Option<_>>()?,
            ),
            Self::Pg(_, held) => Value::Text(held.message),
            Self::Unencodable(_) | Self::Held(_) | Self::Row(_) => return None,
        })
    }
}

/// Rails' `quoted_date`: `YYYY-MM-DD HH:MM:SS`, with `.ffffff` only when the microseconds are not
/// zero; as chrono's `%F %T%.6f` without its per-call format-string parse (~4.3 M instructions per
/// 1000-row insert). Anything outside the plain shape (year outside 0..=9999, leap-second nanos)
/// goes through chrono.
pub(crate) fn quoted_date(v: &NaiveDateTime) -> String {
    quoted_date_buf(v).map_or_else(
        |s| s,
        |(b, n)| String::from_utf8_lossy(&b[..usize::from(n)]).into_owned(),
    )
}

/// [`quoted_date`] without the allocation: the bytes and their length, or chrono's string.
#[allow(clippy::cast_sign_loss, reason = "bit pattern or known non-negative")]
pub(crate) fn quoted_date_buf(v: &NaiveDateTime) -> Result<([u8; 26], u8), String> {
    use chrono::{Datelike, Timelike};
    let (year, nanos) = (v.year(), v.nanosecond());
    if !(0..=9999).contains(&year) || nanos >= 1_000_000_000 {
        return Err(v
            .format(if nanos < 1000 { "%F %T" } else { "%F %T%.6f" })
            .to_string());
    }
    let mut out = [b'0'; 26];
    let mut put = |at: usize, width: usize, mut n: u32| {
        for i in (0..width).rev() {
            out[at + i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    };
    put(0, 4, year as u32);
    put(5, 2, v.month());
    put(8, 2, v.day());
    put(11, 2, v.hour());
    put(14, 2, v.minute());
    put(17, 2, v.second());
    put(20, 6, nanos / 1000);
    out[4] = b'-';
    out[7] = b'-';
    out[10] = b' ';
    out[13] = b':';
    out[16] = b':';
    out[19] = b'.';
    Ok((out, if nanos < 1000 { 19 } else { 26 }))
}

/// Rails' `quoted_time`: the time of day on 2000-01-01, as [`quoted_date`] writes it.
pub(crate) fn quoted_time(t: Time) -> String {
    quoted_date(
        &chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
            .unwrap_or_default()
            .and_time(t),
    )
}

/// `t` without what is finer than a microsecond, which neither database stores.
pub(crate) fn whole_micros<T: chrono::Timelike>(t: T) -> T {
    let nanos = t.nanosecond();
    if nanos.is_multiple_of(1_000) {
        return t;
    }
    t.with_nanosecond(nanos / 1_000 * 1_000).unwrap_or(t)
}

/// Truncate a timestamp to microseconds, the precision both dialects store.
#[must_use]
#[doc(hidden)]
pub fn truncate_micros(t: Timestamp) -> Timestamp {
    use chrono::Timelike;
    let nanos = t.nanosecond();
    // Already whole microseconds (a clock value truncated once, stamped on every row): as is.
    if nanos.is_multiple_of(1_000) {
        return t;
    }
    // Leap-second representation (nanos >= 1e9) is kept inside the same second.
    let truncated = (nanos / 1_000) * 1_000;
    t.with_nanosecond(truncated).unwrap_or(t)
}

/// How an `Encrypted<S>` column is encrypted, read off its scheme.
#[derive(Clone, Copy, Debug)]
pub struct EncryptedColumn {
    /// `deterministic: true`: equal plaintexts store equal ciphertexts, so the column is queryable.
    pub deterministic: bool,
    /// `downcase: true`: the plaintext is lower-cased before it is sealed.
    pub downcase: bool,
    /// Reads the plaintext of a stored value (the current scheme, then each previous one).
    #[doc(hidden)]
    pub open: fn(&str) -> Option<String>,
    /// Every text the plaintext may be stored as (current and previous schemes, clear text when
    /// supported): what a uniqueness check compares against.
    #[doc(hidden)]
    pub stored_forms: fn(&str) -> Vec<String>,
    /// The same forms one per key and not folded together: the current scheme, each previous one, then clear
    /// text. Rails' uniqueness validator runs one query per entry and files one `taken` per query that
    /// finds a row (`extended_deterministic_uniqueness_validator.rb`), so a previous key that serializes to
    /// the current ciphertext reports the same row twice.
    #[doc(hidden)]
    pub unique_forms: fn(&str) -> Vec<String>,
    /// Whether a query of a value matches all of `stored_forms` (`extend_queries`).
    #[doc(hidden)]
    pub extends_queries: fn() -> bool,
    /// Whether a stored text is an encrypted message.
    #[doc(hidden)]
    pub sealed: fn(&str) -> bool,
}

impl EncryptedColumn {
    /// The forms a query for the ciphertext `bind` looks for, itself first; `None` when it looks for that one only.
    pub(crate) fn query_forms(&self, bind: &Bind) -> Option<Vec<Bind>> {
        let Bind::Text(sealed) = bind else {
            return None;
        };
        if !self.deterministic || !(self.extends_queries)() {
            return None;
        }
        let mut forms = vec![sealed.clone()];
        for form in (self.stored_forms)(&(self.open)(sealed)?) {
            if !forms.contains(&form) {
                forms.push(form);
            }
        }
        (forms.len() > 1).then(|| forms.into_iter().map(Bind::Text).collect())
    }
}

impl PartialEq for EncryptedColumn {
    fn eq(&self, other: &Self) -> bool {
        self.deterministic == other.deterministic && self.downcase == other.downcase
    }
}

impl Eq for EncryptedColumn {}

/// A Rust type that maps to one SQL type.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column type",
    note = "column types are the integers, `f32`/`f64`, `bool`, `String`, `Vec<u8>`, `Uuid`, `Decimal`, the date and time types, `Json`, enums from `db_enum!`, and `Option<T>` of those",
    note = "a `&str` is accepted only where a bind is expected"
)]
pub trait SqlType: Clone + Send + Sync + 'static {
    /// The SQL type.
    #[doc(hidden)]
    const LOGICAL: LogicalType;
    /// Set by `Encrypted<S>`: how the column is encrypted (Rails `encrypts`).
    #[doc(hidden)]
    const ENCRYPTION: Option<EncryptedColumn> = None;
    /// Set by `Attr<T>`: whether two binds of the column hold a different value, as the attribute
    /// type's `changed?` decides (Rails `Type::Value#changed?`).
    #[doc(hidden)]
    const CHANGED: Option<ChangedFn> = None;
    /// Set by a coded column (`Coded<C>`): the stored bind as the value Rails' `inspect` shows (the
    /// decoded value, not the column text).
    #[doc(hidden)]
    const INSPECT: Option<InspectFn> = None;
    /// The four above, for a column of this type.
    #[doc(hidden)]
    const FACTS: TypeFacts = TypeFacts {
        logical: Self::LOGICAL,
        encryption: Self::ENCRYPTION,
        changed: Self::CHANGED,
        inspect: Self::INSPECT,
        read: ReadColumn(read_column::<Self>),
    };
    /// The bind for this value.
    #[doc(hidden)]
    fn to_bind(&self) -> Bind;
    /// The bind for this value, consuming it: a `String`, `Vec<u8>` or JSON value moves into the
    /// bind instead of being cloned (one allocation fewer per text or binary parameter).
    #[doc(hidden)]
    fn into_bind(self) -> Bind
    where
        Self: Sized,
    {
        self.to_bind()
    }
    /// Read a value at a column position; `None` for SQL NULL.
    #[doc(hidden)]
    fn decode(row: &Row, index: usize) -> Result<Option<Self>>;
    /// [`decode`](Self::decode) for an `Option<Self>` field. A `#[db_enum]` reads a stored value
    /// that names no variant as `None` here, as Rails reads `nil`; a required field keeps the
    /// `Error::Decode`, since Rust has no nil to give it.
    #[doc(hidden)]
    fn decode_optional(row: &Row, index: usize) -> Result<Option<Self>> {
        Self::decode(row, index)
    }
    /// The bind of the value at a column position, for a row that keeps binds. A coded column's is what
    /// is stored: its value is loaded from it once, when it is read.
    #[doc(hidden)]
    fn read_bind(row: &Row, index: usize, nullable: bool) -> Result<Option<Bind>> {
        let value = if nullable {
            Self::decode_optional(row, index)?
        } else {
            Self::decode(row, index)?
        };
        Ok(value.map(|value| value.to_bind()))
    }
    /// The value a bind of this type carries; `None` for NULL or another type.
    #[doc(hidden)]
    fn from_bind(bind: &Bind) -> Option<Self>;
    /// Write `bind` into the field `slot`, when it holds a value of this type.
    #[doc(hidden)]
    #[inline(always)]
    fn set_field(slot: &mut Self, bind: &Bind) {
        if let Some(value) = Self::from_bind(bind) {
            *slot = value;
        }
    }
}

/// What a column takes from its type; see [`SqlType`].
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct TypeFacts {
    pub(crate) logical: LogicalType,
    pub(crate) encryption: Option<EncryptedColumn>,
    pub(crate) changed: Option<ChangedFn>,
    pub(crate) inspect: Option<InspectFn>,
    pub(crate) read: ReadColumn,
}

/// Reads the column at an index of a row as the value it binds; the flag is whether the column accepts NULL. It
/// follows from the column's type, so two compare equal.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ReadColumn(pub(crate) fn(&Row, usize, bool) -> Result<Option<Bind>>);

impl ReadColumn {
    /// The reader of a polymorphic reference's column: its type name, or a key of the type `logical` stands for.
    #[doc(hidden)]
    #[must_use]
    pub const fn __of(logical: LogicalType) -> Self {
        match logical {
            LogicalType::BigInt => i64::FACTS.read,
            LogicalType::Integer => i32::FACTS.read,
            LogicalType::Uuid => uuid::Uuid::FACTS.read,
            _ => String::FACTS.read,
        }
    }
}

impl PartialEq for ReadColumn {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ReadColumn {}

fn read_column<T: SqlType>(row: &Row, index: usize, nullable: bool) -> Result<Option<Bind>> {
    let value = if nullable {
        T::decode_optional(row, index)?
    } else {
        T::decode(row, index)?
    };
    Ok(value.map(SqlType::into_bind))
}

/// A value `raw::query(..).bind(..)` accepts: any [`SqlType`], and `&str` as text.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be bound as a parameter",
    note = "bind a column type (`i64`, `String`, `bool`, `Uuid`, ..) or a `&str`; for a `String` field of a record pass `&record.name` or `record.name.clone()`"
)]
pub trait IntoBind {
    /// The bind for this value.
    #[doc(hidden)]
    fn into_bind(self) -> Bind;
}

impl<T: SqlType> IntoBind for T {
    fn into_bind(self) -> Bind {
        SqlType::into_bind(self)
    }
}

impl IntoBind for &str {
    fn into_bind(self) -> Bind {
        Bind::Text(self.to_owned())
    }
}

macro_rules! simple_sql_type {
    ($t:ty, $logical:ident, $variant:ident, $getter:ident) => {
        impl SqlType for $t {
            const LOGICAL: LogicalType = LogicalType::$logical;
            fn to_bind(&self) -> Bind {
                Bind::$variant(self.clone())
            }
            fn into_bind(self) -> Bind {
                Bind::$variant(self)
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
simple_sql_type!(Date, Date, Date, get_date);

simple_sql_type!(
    NaiveDateTime,
    NaiveDateTime,
    NaiveDateTime,
    get_naive_datetime
);
simple_sql_type!(Time, Time, Time, get_time);
simple_sql_type!(Uuid, Uuid, Uuid, get_uuid);

impl SqlType for Decimal {
    const LOGICAL: LogicalType = LogicalType::Decimal;
    fn to_bind(&self) -> Bind {
        Bind::Decimal(*self)
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        row.get_decimal(index)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Decimal(value) => Some(*value),
            Bind::Held(held) => held.get::<TooBig>().map(|value| value.0),
            _ => None,
        }
    }
}

/// A decimal with more digits before the point than its column declares.
struct TooBig(Decimal);

/// What a `#[column(decimal(P, S))]` write sends: the value, unless it has more than `P - S` digits
/// before the point. PostgreSQL refuses that value; `SQLite` would keep it and a read would cut it.
#[doc(hidden)]
#[must_use]
pub fn fit_decimal<const P: u32, const S: u32>(bind: Bind) -> Bind {
    match bind {
        Bind::Decimal(value)
            if value.trunc().mantissa().unsigned_abs().checked_ilog10()
                >= Some(P.saturating_sub(S)) =>
        {
            Bind::Held(Held::by_text(
                format!("numeric field overflow: {value} does not fit decimal({P}, {S})"),
                TooBig(value),
            ))
        }
        other => other,
    }
}
simple_sql_type!(serde_json::Value, Json, Json, get_json);

/// A `numeric` of any width, held as its decimal text: what `BigDecimal` is in Rails.
/// [`Decimal`] stops at 96 bits; this binds as `numeric` and renders as a bare literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numeric(String);

impl Numeric {
    /// A numeric from its decimal text: an optional sign, digits and an optional fraction.
    ///
    /// # Errors
    /// `Error::Configuration` when the text is not a plain decimal number.
    pub fn parse(text: &str) -> Result<Self> {
        let body = text.strip_prefix(['-', '+']).unwrap_or(text);
        let (int, frac) = body.split_once('.').map_or((body, ""), |(i, f)| (i, f));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if int.is_empty()
            || !digits(int)
            || !digits(frac)
            || (body.contains('.') && frac.is_empty())
        {
            return Err(Error::Configuration(format!(
                "`{text}` is not a decimal number"
            )));
        }
        Ok(Self(text.to_owned()))
    }

    /// The decimal text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl SqlType for Numeric {
    const LOGICAL: LogicalType = LogicalType::Decimal;
    fn to_bind(&self) -> Bind {
        Bind::Numeric(self.0.clone())
    }
    fn into_bind(self) -> Bind {
        Bind::Numeric(self.0)
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        Ok(row.get_numeric(index)?.map(Self))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Numeric(v) => Some(Self(v.clone())),
            Bind::Decimal(v) => Some(Self(v.to_string())),
            _ => None,
        }
    }
}

fn decimal_to_i128(d: &Decimal) -> Option<i128> {
    use rust_decimal::prelude::ToPrimitive as _;
    (d.trunc() == *d).then(|| d.to_i128()).flatten()
}

impl SqlType for i128 {
    const LOGICAL: LogicalType = LogicalType::Decimal;
    fn to_bind(&self) -> Bind {
        Bind::Numeric(self.to_string())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let Some(text) = row.get_numeric(index)? else {
            return Ok(None);
        };
        let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
        whole
            .parse()
            .ok()
            .filter(|_| fraction.bytes().all(|b| b == b'0'))
            .map(Some)
            .ok_or_else(|| Error::decode(index, format!("`{text}` is not a 128-bit integer")))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Numeric(v) => v.parse().ok(),
            Bind::Decimal(v) => decimal_to_i128(v),
            _ => None,
        }
    }
}

/// Write `value` as Rails does: a float in Ruby's form (`1.0e+20`, `1.0e-05`). `jsonb` keeps the
/// digits it is given, and a JSON column of SQLite the text.
pub(crate) fn write_json(
    out: impl std::io::Write,
    value: &serde_json::Value,
) -> serde_json::Result<()> {
    struct RubyFloats;
    impl serde_json::ser::Formatter for RubyFloats {
        fn write_f64<W: ?Sized + std::io::Write>(
            &mut self,
            out: &mut W,
            v: f64,
        ) -> std::io::Result<()> {
            if v == 0.0 || (1e-4..1e16).contains(&v.abs()) {
                serde_json::ser::CompactFormatter.write_f64(out, v)
            } else {
                out.write_all(ruby_float_text(v).as_bytes())
            }
        }
    }
    value.serialize(&mut serde_json::Serializer::with_formatter(out, RubyFloats))
}

/// [`write_json`] into a string.
pub(crate) fn json_text(value: &serde_json::Value) -> String {
    let mut out = Vec::new();
    // Writing to a `Vec` cannot fail, and JSON text is UTF-8.
    let _ = write_json(&mut out, value);
    String::from_utf8(out).unwrap_or_default()
}

/// A type that can be the element of an array column: `bool`, `i16`, `i32`, `i64`, `f32`,
/// `f64`, `String`, `Vec<u8>`, `Uuid`, `Date`, `Time`, `NaiveDateTime`, `Timestamp`, `Decimal`
/// and `Json<T>` (`jsonb[]`).
#[diagnostic::on_unimplemented(
    message = "`Vec<{Self}>` is not a column type",
    note = "array columns hold `bool`, `i16`, `i32`, `i64`, `f32`, `f64`, `String`, `Vec<u8>`, `Uuid`, `Date`, `Time`, `NaiveDateTime`, `Timestamp`, `Decimal` or `Json<T>`; bytes are `Vec<u8>`"
)]
#[doc(hidden)]
pub trait ArrayItem: SqlType {
    /// The element type.
    #[doc(hidden)]
    const ELEMENT: Element;
    /// Read a whole array at a column position.
    #[doc(hidden)]
    fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>>;
    /// Read a whole array whose elements may be NULL (`Vec<Option<Self>>`).
    #[doc(hidden)]
    fn decode_array_nullable(row: &Row, index: usize) -> Result<Option<Vec<Option<Self>>>> {
        nullable_array(row, index)
    }
}

/// A whole array whose elements may be NULL, read as binds and converted one by one.
fn nullable_array<T: ArrayItem>(row: &Row, index: usize) -> Result<Option<Vec<Option<T>>>> {
    let Some(items) = row.get_array_nullable(index, T::ELEMENT)? else {
        return Ok(None);
    };
    items
        .into_iter()
        .map(|item| match item {
            None => Ok(None),
            Some(bind) => T::from_bind(&bind).map(Some).ok_or_else(|| {
                Error::decode(
                    index,
                    "array element is not of the column's type".to_owned(),
                )
            }),
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

macro_rules! array_item {
    ($($t:ty, $element:ident, $getter:ident, $nullable:ident;)+) => {
        $(
            impl ArrayItem for $t {
                const ELEMENT: Element = Element::$element;
                fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>> {
                    row.$getter(index)
                }
                fn decode_array_nullable(
                    row: &Row,
                    index: usize,
                ) -> Result<Option<Vec<Option<Self>>>> {
                    row.$nullable(index)
                }
            }
        )+
    };
}

/// `jsonb[]` of untyped documents.
impl ArrayItem for serde_json::Value {
    const ELEMENT: Element = Element::Json;
    fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>> {
        Ok(Json::<Self>::decode_array(row, index)?.map(|v| v.into_iter().map(|d| d.0).collect()))
    }
    fn decode_array_nullable(row: &Row, index: usize) -> Result<Option<Vec<Option<Self>>>> {
        Ok(Json::<Self>::decode_array_nullable(row, index)?
            .map(|v| v.into_iter().map(|d| d.map(|d| d.0)).collect()))
    }
}

impl<T> ArrayItem for Json<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    const ELEMENT: Element = Element::Json;
    fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>> {
        match row.get_array_json(index)? {
            None => Ok(None),
            Some(values) => values
                .into_iter()
                .map(|v| serde_json::from_value(v).map(Self))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map(Some)
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn decode_array_nullable(row: &Row, index: usize) -> Result<Option<Vec<Option<Self>>>> {
        match row.get_array_opt_json(index)? {
            None => Ok(None),
            Some(values) => values
                .into_iter()
                .map(|v| v.map(|v| serde_json::from_value(v).map(Self)).transpose())
                .collect::<std::result::Result<Vec<_>, _>>()
                .map(Some)
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
}

array_item! {
    bool, Bool, get_array_bool, get_array_opt_bool;
    i16, SmallInt, get_array_i16, get_array_opt_i16;
    i32, Integer, get_array_i32, get_array_opt_i32;
    i64, BigInt, get_array_i64, get_array_opt_i64;
    f32, Real, get_array_f32, get_array_opt_f32;
    f64, Double, get_array_f64, get_array_opt_f64;
    Vec<u8>, Bytes, get_array_bytes, get_array_opt_bytes;
    Date, Date, get_array_date, get_array_opt_date;
    Time, Time, get_array_time, get_array_opt_time;
    String, Text, get_array_string, get_array_opt_string;
    Uuid, Uuid, get_array_uuid, get_array_opt_uuid;
    NaiveDateTime, NaiveDateTime, get_array_naive_datetime, get_array_opt_naive_datetime;
    Timestamp, Timestamp, get_array_timestamp, get_array_opt_timestamp;
    Decimal, Decimal, get_array_decimal, get_array_opt_decimal;
}

/// An element of a multi-dimensional array, read from PostgreSQL's binary element encoding.
#[doc(hidden)]
pub trait BinaryElement: ArrayItem {
    /// The value in `bytes`, of the type `oid`; `None` when they are not of this type.
    fn from_pg_binary(oid: u32, bytes: &[u8]) -> Option<Self>;
}

/// PostgreSQL's type numbers of the elements that are converted.
const OID_INT2: u32 = 21;
const OID_INT4: u32 = 23;
const OID_FLOAT8: u32 = 701;

macro_rules! binary_be {
    ($($t:ty $(, $oid:ident as $from:ty => $convert:expr)*;)+) => {$(
        impl BinaryElement for $t {
            fn from_pg_binary(oid: u32, bytes: &[u8]) -> Option<Self> {
                match oid {
                    $($oid => Some($convert(<$from>::from_be_bytes(bytes.try_into().ok()?))),)*
                    _ => Some(Self::from_be_bytes(bytes.try_into().ok()?)),
                }
            }
        }
    )+};
}
#[allow(clippy::cast_possible_truncation, reason = "as a single `f32` is read")]
const fn narrowed(wide: f64) -> f32 {
    wide as f32
}
binary_be! {
    i16;
    i32, OID_INT2 as i16 => Self::from;
    i64, OID_INT2 as i16 => Self::from, OID_INT4 as i32 => Self::from;
    f32, OID_FLOAT8 as f64 => narrowed;
    f64;
}

impl BinaryElement for bool {
    fn from_pg_binary(_: u32, bytes: &[u8]) -> Option<Self> {
        <[u8; 1]>::try_from(bytes).ok().map(|[b]| b != 0)
    }
}
impl BinaryElement for String {
    fn from_pg_binary(_: u32, bytes: &[u8]) -> Option<Self> {
        Self::from_utf8(bytes.to_vec()).ok()
    }
}
impl BinaryElement for Uuid {
    fn from_pg_binary(_: u32, bytes: &[u8]) -> Option<Self> {
        Self::from_slice(bytes).ok()
    }
}

/// PostgreSQL's binary array: the dimension sizes, and the elements row-major (`None` is NULL).
#[doc(hidden)]
#[must_use]
pub fn parse_pg_binary_array(bytes: &[u8]) -> Option<(Vec<usize>, Vec<Option<&[u8]>>)> {
    fn int(bytes: &[u8], at: &mut usize) -> Option<i32> {
        let v = i32::from_be_bytes(bytes.get(*at..*at + 4)?.try_into().ok()?);
        *at += 4;
        Some(v)
    }
    let mut at = 0;
    let ndim = usize::try_from(int(bytes, &mut at)?).ok()?;
    int(bytes, &mut at)?; // has-null flag
    int(bytes, &mut at)?; // element oid
    let mut dims = Vec::with_capacity(ndim);
    for _ in 0..ndim {
        dims.push(usize::try_from(int(bytes, &mut at)?).ok()?);
        int(bytes, &mut at)?; // lower bound
    }
    let count: usize = dims.iter().product();
    let mut items = Vec::new();
    if ndim > 0 {
        for _ in 0..count {
            let len = int(bytes, &mut at)?;
            if len < 0 {
                items.push(None);
            } else {
                let len = usize::try_from(len).ok()?;
                items.push(Some(bytes.get(at..at + len)?));
                at += len;
            }
        }
    }
    Some((dims, items))
}

/// The type number of a binary array's elements; 0 when it is cut short.
fn element_oid(bytes: &[u8]) -> u32 {
    let oid = bytes.get(8..12).and_then(|b| b.try_into().ok());
    oid.map_or(0, u32::from_be_bytes)
}

/// The elements of a binary array cut into rows of `width` (a 2-D array, or one plane of a 3-D
/// one); a NULL or unreadable element is `bad`.
fn grid<T: BinaryElement>(
    oid: u32,
    items: &[Option<&[u8]>],
    width: usize,
    bad: impl Fn() -> Error + Copy,
) -> Result<Vec<Vec<T>>> {
    items
        .chunks(width.max(1))
        .map(|line| {
            line.iter()
                .map(|item| T::from_pg_binary(oid, (*item).ok_or_else(bad)?).ok_or_else(bad))
                .collect()
        })
        .collect()
}

/// A two-dimensional PostgreSQL array: `Vec<Vec<T>>` is `integer[][]` and the like.
/// Every row has the same length, as PostgreSQL requires; an empty array is `[]`.
impl<T: BinaryElement> SqlType for Vec<Vec<T>> {
    const LOGICAL: LogicalType = LogicalType::Array(T::ELEMENT);
    fn to_bind(&self) -> Bind {
        Bind::Array(T::ELEMENT, self.iter().map(SqlType::to_bind).collect())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let Some(bytes) = row.get_raw(index)? else {
            return Ok(None);
        };
        let bad = || Error::decode(index, "malformed multi-dimensional array".to_owned());
        let (dims, items) = parse_pg_binary_array(&bytes).ok_or_else(bad)?;
        let width = match dims.as_slice() {
            [] => return Ok(Some(Self::new())),
            [_, width] => *width,
            _ => return Err(bad()),
        };
        grid(element_oid(&bytes), &items, width, bad).map(Some)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Array(_, rows) => rows.iter().map(Vec::<T>::from_bind).collect(),
            _ => None,
        }
    }
}

/// A three-dimensional PostgreSQL array: `Vec<Vec<Vec<T>>>` is `integer[][][]` and the like
/// (`array_test.rb`'s `[[["1"], ["2"]], [["2"], ["3"]]]`). Every plane and row has the same
/// length, as PostgreSQL requires; an empty array is `[]`.
impl<T: BinaryElement> SqlType for Vec<Vec<Vec<T>>> {
    const LOGICAL: LogicalType = LogicalType::Array(T::ELEMENT);
    fn to_bind(&self) -> Bind {
        Bind::Array(T::ELEMENT, self.iter().map(SqlType::to_bind).collect())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let Some(bytes) = row.get_raw(index)? else {
            return Ok(None);
        };
        let bad = || Error::decode(index, "malformed multi-dimensional array".to_owned());
        let (dims, items) = parse_pg_binary_array(&bytes).ok_or_else(bad)?;
        let (rows, width) = match dims.as_slice() {
            [] => return Ok(Some(Self::new())),
            [_, rows, width] => (*rows, *width),
            _ => return Err(bad()),
        };
        items
            .chunks((rows * width).max(1))
            .map(|plane| grid(element_oid(&bytes), plane, width, bad))
            .collect::<Result<_>>()
            .map(Some)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Array(_, planes) => planes.iter().map(Vec::<Vec<T>>::from_bind).collect(),
            _ => None,
        }
    }
}

/// A PostgreSQL array whose elements may be NULL: `Vec<Option<T>>`.
impl<T: ArrayItem> SqlType for Vec<Option<T>> {
    const LOGICAL: LogicalType = LogicalType::Array(T::ELEMENT);
    fn to_bind(&self) -> Bind {
        Bind::Array(
            T::ELEMENT,
            self.iter()
                .map(|item| {
                    item.as_ref()
                        .map_or_else(|| Bind::Null(T::LOGICAL), SqlType::to_bind)
                })
                .collect(),
        )
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        T::decode_array_nullable(row, index)
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Array(_, items) => items
                .iter()
                .map(|item| match item {
                    Bind::Null(_) => Some(None),
                    other => T::from_bind(other).map(Some),
                })
                .collect(),
            _ => None,
        }
    }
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
    #[inline(always)]
    pub const fn new(key: K) -> Self {
        Self {
            key,
            _model: PhantomData,
        }
    }

    /// The raw key.
    #[inline(always)]
    pub fn into_inner(self) -> K {
        self.key
    }

    /// The raw key, by reference.
    #[inline(always)]
    pub const fn get(&self) -> &K {
        &self.key
    }
}

impl<M, K: Clone> Clone for Id<M, K> {
    #[inline(always)]
    fn clone(&self) -> Self {
        Self::new(self.key.clone())
    }
}
impl<M, K: Copy> Copy for Id<M, K> {}
impl<M, K: PartialEq> PartialEq for Id<M, K> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl<M, K: Eq> Eq for Id<M, K> {}
impl<M, K: PartialOrd> PartialOrd for Id<M, K> {
    #[inline(always)]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.key.partial_cmp(&other.key)
    }
}
impl<M, K: Ord> Ord for Id<M, K> {
    #[inline(always)]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
    }
}
impl<M, K: Hash> Hash for Id<M, K> {
    #[inline(always)]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
impl<M, K: fmt::Debug> fmt::Debug for Id<M, K> {
    #[inline(always)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({:?})", self.key)
    }
}
impl<M, K: fmt::Display> fmt::Display for Id<M, K> {
    #[inline(always)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.key.fmt(f)
    }
}
impl<M, K: FromStr> FromStr for Id<M, K> {
    type Err = K::Err;
    #[inline(always)]
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        K::from_str(s).map(Self::new)
    }
}
impl<M, K> From<K> for Id<M, K> {
    #[inline(always)]
    fn from(key: K) -> Self {
        Self::new(key)
    }
}
impl<M, K: Serialize> Serialize for Id<M, K> {
    #[inline(always)]
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.key.serialize(serializer)
    }
}
impl<'de, M, K: Deserialize<'de>> Deserialize<'de> for Id<M, K> {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        K::deserialize(deserializer).map(Self::new)
    }
}

/// The key of a composite-key model (`#[model(primary_key = (a, b))]`): the tuple of the key
/// fields' types. It is a `SqlType` only for 2–4 components and only as a key (bound as the row
/// value `(?, ?)`, read from that many consecutive columns), so a bare tuple is still not a
/// column type or a `scalar`. Anything that takes a key takes the plain tuple: `Book::find((1, 2)).on(&db)`.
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
/// `[nil, 5]`). Every `SqlType` is a `KeyPart`, and so is `Option` of one, though `Option<T>`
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

/// A composite key read from columns that are not side by side: part `k` from `at[k]`. A
/// `#[polymorphic(.., id = (blog_id, parent_id))]` whose `blog_id` is an ordinary field of the model
/// reads its key from the field's own position. The value is read, not the field's type,
/// so an `i32` column serves the `i64` part.
#[doc(hidden)]
pub trait KeyAt: Sized {
    /// `None` when a required part is NULL.
    fn decode_at(row: &Row, at: &[usize]) -> Result<Option<Self>>;
}

/// [`KeyAt::decode_at`] naming the model and column on failure; the key is optional.
#[doc(hidden)]
pub fn decode_key_at<K: KeyAt>(
    row: &Row,
    at: &[usize],
    model: &'static str,
    column: &'static str,
) -> Result<Option<K>> {
    K::decode_at(row, at).map_err(|e| e.in_column(model, column))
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
                    Some(v) => v, None => return Ok(None),
                }),+))))
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                let Bind::Row(items) = bind else { return None };
                let mut it = items.iter();
                Some(Self((A::part_from_bind(it.next()?)?, $($t::part_from_bind(it.next()?)?),+)))
            }
        }
        impl<A: KeyPart, $($t: KeyPart),+> KeyAt for CompositeKey<(A, $($t,)+)> {
            fn decode_at(row: &Row, at: &[usize]) -> Result<Option<Self>> {
                let Some(first) = A::part_decode(row, at[0])? else { return Ok(None) };
                Ok(Some(Self((first, $(match $t::part_decode(row, at[$i])? {
                    Some(v) => v, None => return Ok(None),
                }),+))))
            }
        }
    )+};
}
composite_key_sql_type!((B 1), (B 1, C 2), (B 1, C 2, D 3));

impl<M: 'static, K: SqlType> SqlType for Id<M, K> {
    const LOGICAL: LogicalType = K::LOGICAL;
    #[inline(always)]
    fn to_bind(&self) -> Bind {
        self.key.to_bind()
    }
    #[inline(always)]
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match K::decode(row, index) {
            Ok(Some(key)) => Ok(Some(Self::new(key))),
            Ok(None) => Ok(None),
            Err(failed) => Err(failed),
        }
    }
    #[inline(always)]
    fn from_bind(bind: &Bind) -> Option<Self> {
        #[allow(
            clippy::manual_map,
            reason = "`map` on a type that names the model is one more function per model"
        )]
        match K::from_bind(bind) {
            Some(key) => Some(Self::new(key)),
            None => None,
        }
    }
}

/// A JSON column holding a typed document.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Json<T>(pub T);

/// A `Json<T>` serializes as the document itself, so a model that derives `serde::Serialize`
/// embeds a JSON column's value (Rails `as_json` of a json attribute), not a wrapper.
impl<T: serde::Serialize> serde::Serialize for Json<T> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for Json<T> {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        T::deserialize(deserializer).map(Json)
    }
}

impl<T> SqlType for Json<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Json;
    fn to_bind(&self) -> Bind {
        match crate::json_document::of(&self.0) {
            Ok(value) => Bind::Json(value),
            Err(message) => Bind::Unencodable(message),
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
            Bind::Json(value) => T::deserialize(value).ok().map(Self),
            _ => None,
        }
    }
}

/// A JSON column read the way Rails reads one: stored text that is not valid JSON (or not the
/// shape `T`) is `value: None`, and the text stays in `raw` (`payload` is `nil`,
/// `payload_before_type_cast` is the text), where [`Json`] fails the load; the failure goes to
/// [`error_reporter`](crate::error_reporter). Writing it back replaces the text (`update(payload: ..)`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LenientJson<T> {
    /// The document, or `None` when the stored text did not decode.
    pub value: Option<T>,
    /// The stored text, as read.
    pub raw: String,
}

impl<T: Serialize> LenientJson<T> {
    /// A document to store.
    pub fn new(value: T) -> Self {
        let raw = serde_json::to_string(&value).unwrap_or_default();
        Self {
            value: Some(value),
            raw,
        }
    }
}

impl<T> SqlType for LenientJson<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Json;
    fn to_bind(&self) -> Bind {
        match &self.value {
            Some(v) => match crate::json_document::of(v) {
                Ok(value) => Bind::Json(value),
                Err(message) => Bind::Unencodable(message),
            },
            None => Bind::Null(LogicalType::Json),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        // The text first (SQLite stores JSON as text, so invalid text can be there); a typed
        // `json` / `jsonb` column cannot hold invalid JSON and reads through the JSON decoder.
        let raw = match row.get_string(index) {
            Ok(None) => return Ok(None),
            Ok(Some(text)) => text,
            Err(_) => match row.get_json(index)? {
                None => return Ok(None),
                Some(doc) => doc.to_string(),
            },
        };
        let value = match serde_json::from_str(&raw) {
            Ok(value) => Some(value),
            Err(e) => {
                // The message of a value of the wrong shape quotes the value.
                let message = if e.is_data() {
                    let of = std::any::type_name::<T>();
                    format!("not a `{of}` at line {} column {}", e.line(), e.column())
                } else {
                    e.to_string()
                };
                let message = format!("invalid JSON read as `None`: {message}");
                crate::error_reporter::report(&Error::decode(index, message));
                None
            }
        };
        Ok(Some(Self { value, raw }))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Json(value) => T::deserialize(value).ok().map(Self::new),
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

/// Rails `compute_type(name)` from a model named `scope`: the class a stored type name
/// stands for, typed as the `DbEnum` of the names the family knows. A name no variant stores is
/// Rails' `NameError` (`uninitialized constant Company::NonexistentModel`).
///
/// # Errors
/// `Error::Configuration` when no variant of `K` stores `name`.
pub fn compute_type<K: DbEnum>(scope: &str, name: &str) -> crate::error::Result<K> {
    K::from_db(name).ok_or_else(|| {
        crate::error::Error::Configuration(format!("uninitialized constant {scope}::{name}"))
    })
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

/// Whether a column field holds an enum value, for a column that is nullable (`Option<E>`) or not (`E`): the predicate
/// `#[db_enum(.., on(Model::column))]` generates (Rails `book.published?`).
#[doc(hidden)]
pub trait EnumHolds<E> {
    /// The field holds `value`.
    fn holds(&self, value: &E) -> bool;
}

impl<E: PartialEq> EnumHolds<E> for E {
    fn holds(&self, value: &E) -> bool {
        self == value
    }
}

impl<E: PartialEq> EnumHolds<E> for Option<E> {
    fn holds(&self, value: &E) -> bool {
        self.as_ref() == Some(value)
    }
}

/// The Rails keys of an enum (`Post.states.keys`): every `#[db_enum]` names its variants by
/// label, whatever the column stores. A text or native enum's label is its stored text; an
/// integer, float or boolean enum's is the variant's `snake_case` name (`Archived` is `"archived"`).
pub trait EnumLabels: Sized + 'static {
    /// Every label, in declaration order.
    const LABELS: &'static [&'static str];
    /// This variant's label.
    fn label(&self) -> &'static str;
    /// The variant a label names: what Rails does with `state = "archived"`. `None` for a label
    /// that names no variant, which is Rails' `ArgumentError` on assignment (or an `inclusion`
    /// validation error under `validate: true`, see [`crate::validate::enum_label`]).
    fn from_label(label: &str) -> Option<Self>;
}

/// An enum stored as a float (`#[db_enum(float)]`): each variant names its stored value with
/// `#[stored(0.5)]`, as in Rails' `enum :rating, { low: 0.0, medium: 0.5, high: 1.0 }`.
pub trait DbFloatEnum: Sized + Clone + Send + Sync + 'static {
    /// The stored float of every variant, in declaration order.
    const VALUES: &'static [f64];
    /// The stored float of this variant.
    fn as_float(&self) -> f64;
    /// The variant for a stored float; `None` when no variant has exactly it.
    fn from_float(value: f64) -> Option<Self>;
}

/// An enum stored as a boolean (`#[db_enum(bool)]`): each variant names its stored value with
/// `#[stored(true)]`, as in Rails' `enum :status, { enabled: true, disabled: false }`.
pub trait DbBoolEnum: Sized + Clone + Send + Sync + 'static {
    /// The stored boolean of every variant, in declaration order.
    const VALUES: &'static [bool];
    /// The stored boolean of this variant.
    fn as_bool(&self) -> bool;
    /// The variant for a stored boolean; `None` when no variant has it.
    fn from_bool(value: bool) -> Option<Self>;
}

impl DbBoolEnum for bool {
    const VALUES: &'static [Self] = &[true, false];
    fn as_bool(&self) -> bool {
        *self
    }
    fn from_bool(value: bool) -> Option<Self> {
        Some(value)
    }
}

/// Whether an expression can be NULL.
#[doc(hidden)]
pub trait Nullability: Send + Sync + 'static {
    /// True for `Nullable`.
    const NULLABLE: bool;
    /// Nullable when either side is.
    type Or<O: Nullability>: Nullability;
    /// `T` or `Option<T>`.
    type Wrap<T: Send + 'static>: Send + 'static;
    /// Turn a decoded value into the wrapped form; `None` when NULL is not allowed.
    #[doc(hidden)]
    fn wrap<T: Send + 'static>(value: Option<T>) -> Option<Self::Wrap<T>>;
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
    type Wrap<T: Send + 'static> = T;
    fn wrap<T: Send + 'static>(value: Option<T>) -> Option<T> {
        value
    }
}

impl Nullability for Nullable {
    const NULLABLE: bool = true;
    type Or<O: Nullability> = Self;
    type Wrap<T: Send + 'static> = Option<T>;
    fn wrap<T: Send + 'static>(value: Option<T>) -> Option<Option<T>> {
        Some(value)
    }
}

/// Decode a NOT NULL column, naming the model and column on failure.
#[doc(hidden)]
#[inline(always)]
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
        Err(e) => Err(unread(row, index, e, model, column)),
    }
}

/// Why the column at `index` could not be read: the statement did not return it, or `error`.
#[cold]
fn unread(
    row: &Row,
    index: usize,
    error: Error,
    model: &'static str,
    column: &'static str,
) -> Error {
    if row.lacks(index) {
        return Error::Decode {
            model,
            column: column.to_owned(),
            message: "the statement returned no column of that name".to_owned(),
        };
    }
    error.in_column(model, column)
}

/// Decode a nullable column, naming the model and column on failure.
#[doc(hidden)]
#[inline(always)]
pub fn decode_nullable<T: SqlType>(
    row: &Row,
    index: usize,
    model: &'static str,
    column: &'static str,
) -> Result<Option<T>> {
    T::decode_optional(row, index).map_err(|e| unread(row, index, e, model, column))
}

/// [`decode_nullable`] for a `select_star` model: a column the result no longer has (it was removed after
/// the model was declared) reads as NULL, as Rails' cached column does.
#[doc(hidden)]
pub fn decode_nullable_lenient<T: SqlType>(
    row: &Row,
    index: usize,
    model: &'static str,
    column: &'static str,
) -> Result<Option<T>> {
    if row.lacks(index) {
        return Ok(None);
    }
    decode_nullable::<T>(row, index, model, column)
}

/// [`decode_nullable`] without the enum leniency: an STI discriminator that names no variant is an
/// error (Rails `SubclassNotFound`), not NULL. A blank one names no class: the row is the base's, as with NULL.
#[doc(hidden)]
pub fn decode_nullable_strict<T: SqlType>(
    row: &Row,
    index: usize,
    model: &'static str,
    column: &'static str,
) -> Result<Option<T>> {
    T::decode(row, index).or_else(|e| match String::decode(row, index) {
        Ok(Some(text)) if text.trim().is_empty() => Ok(None),
        _ => Err(unread(row, index, e, model, column)),
    })
}

/// An unknown stored value of a `#[db_enum]` is NULL for an `Option` field, as Rails reads it as
/// nil; the log says so, because saving the record back would store the NULL.
#[doc(hidden)]
pub fn unknown_enum_is_null<T>(
    row: &Row,
    index: usize,
    read: Result<Option<T>>,
) -> Result<Option<T>> {
    match read {
        Err(Error::Decode { message, .. }) if message.contains(" is not a value of ") => {
            let names = row.column_names();
            let column = names.get(index).map_or("", |name| name.as_ref());
            tracing::warn!(target: "loco_orm", column, "{message}: read as NULL");
            Ok(None)
        }
        other => other,
    }
}

/// Read a NOT NULL field from named values (`becomes`).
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

/// Read a nullable field from named values (`becomes`).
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

/// A time value that can keep fewer fractional digits (`#[column(precision = n)]`).
pub trait Precision: Sized {
    /// The value with only `digits` fractional digits (0 to 6), the rest cut off as Rails'
    /// `apply_seconds_precision` does.
    #[must_use]
    fn truncated(self, digits: u32) -> Self;
}

fn keep_digits(nanos: u32, digits: u32) -> u32 {
    let unit = 10u32.pow(9 - digits.min(9));
    // A leap-second representation (nanos >= 1e9) stays inside the same second.
    (nanos / unit) * unit
}

macro_rules! precision_by_nanos {
    ($($t:ty),*) => {$(impl Precision for $t {
        fn truncated(self, digits: u32) -> Self {
            use chrono::Timelike;
            self.with_nanosecond(keep_digits(self.nanosecond(), digits)).unwrap_or(self)
        }
    })*};
}
precision_by_nanos!(NaiveDateTime, Timestamp, Time);

/// What `#[column(precision = N)]` runs on a NOT NULL column.
#[doc(hidden)]
#[must_use]
pub fn truncate_to<const N: u32, T: Precision>(value: T) -> T {
    value.truncated(N)
}

/// What `#[column(precision = N)]` runs on a nullable column (NULL is left alone).
#[doc(hidden)]
#[must_use]
pub fn truncate_to_opt<const N: u32, T: Precision>(value: T) -> Option<T> {
    Some(value.truncated(N))
}

/// What `#[column(decimal(p, s))]` runs on a NOT NULL column: Rails' decimal cast rounds an assigned value to the
/// column's scale, half away from zero (`BigDecimal#round`).
#[doc(hidden)]
#[must_use]
pub fn round_decimal<const S: u32>(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(S, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
}

/// [`round_decimal`] on a nullable column (NULL is left alone).
#[doc(hidden)]
#[must_use]
pub fn round_decimal_opt<const S: u32>(value: Decimal) -> Option<Decimal> {
    Some(round_decimal::<S>(value))
}

/// What `#[column(char = N)]` runs on a NOT NULL column: right-pad with spaces to `N` characters.
#[doc(hidden)]
#[must_use]
pub fn pad_char<const N: u32>(mut value: String) -> String {
    let have = value.chars().count();
    value.extend(std::iter::repeat_n(' ', (N as usize).saturating_sub(have)));
    value
}

/// What `#[column(char = N)]` runs on a nullable column (NULL is left alone).
#[doc(hidden)]
#[must_use]
pub fn pad_char_opt<const N: u32>(value: String) -> Option<String> {
    Some(pad_char::<N>(value))
}

/// What a `#[column(char = N)]` read does: drop the padding (Rails returns it as stored).
#[doc(hidden)]
#[must_use]
pub fn trim_char(value: impl AsRef<str>) -> String {
    value.as_ref().trim_end_matches(' ').to_owned()
}

/// A decimal read from a `#[column(decimal(P, S))]` column, cast as Rails' decimal type casts it (activemodel
/// `type/decimal.rb` `cast_value`): a value the column holds as declared is kept (PostgreSQL's `numeric(P, S)` always
/// is); an Integer or an exact numeric is rounded half up to `S`; a float (what SQLite keeps) goes through
/// `convert_float_to_big_decimal`: `Float#round(S)`, `BigDecimal(_, min(P, 16))`, then `round(S)` again.
#[doc(hidden)]
#[must_use]
pub fn cast_decimal<const P: u32, const S: u32>(value: Decimal) -> Decimal {
    use rust_decimal::RoundingStrategy::MidpointAwayFromZero as HalfUp;
    let exact = value.normalize();
    let m = exact.mantissa().unsigned_abs();
    let digits = m.checked_ilog10().map_or(1, |n| n + 1);
    if exact.scale() <= S && digits <= P {
        return value;
    }
    // `BigDecimal(float, n)` is dtoa mode 2: up to 14 digits it works in doubles and takes a near tie (the shortest
    // text ending in 5) to even; past that it rounds the exact binary value.
    let float =
        (S > 0 && exact.scale() > 0 && digits <= 16).then(|| exact.to_string().parse::<f64>().ok());
    let cut = float.flatten().map(|f| ruby_round(f, S)).and_then(|r| {
        let n = P.min(16);
        let d = if n <= 14 {
            r.to_string().parse().ok()
        } else {
            Decimal::from_f64_retain(r)
        };
        d?.round_sf(n)
    });
    cut.unwrap_or(value).round_dp_with_strategy(S, HalfUp)
}

/// Ruby's `Float#round(digits)` (`numeric.c` `rb_float_round` / `round_half_up`), which works in doubles.
fn ruby_round(x: f64, digits: u32) -> f64 {
    use rust_decimal::RoundingStrategy::MidpointAwayFromZero as HalfUp;
    let binexp = i32::try_from((x.to_bits() >> 52) & 0x7ff).unwrap_or(0) - 1022;
    let limit = 17
        - if binexp > 0 {
            binexp / 4
        } else {
            binexp / 3 - 1
        };
    if x == 0.0 || i64::from(digits) >= i64::from(limit) {
        return x;
    }
    if digits > 14 {
        let d = Decimal::from_f64_retain(x).map(|d| d.round_dp_with_strategy(digits, HalfUp));
        return d.and_then(|d| d.to_string().parse().ok()).unwrap_or(x);
    }
    let s = 10f64.powi(i32::try_from(digits).unwrap_or(0));
    let f = (x * s).round();
    let (up, down) = (x > 0.0 && (f + 0.5) / s <= x, x < 0.0 && (f - 0.5) / s >= x);
    (f + f64::from(u8::from(up)) - f64::from(u8::from(down))) / s
}

// ---- the attribute API: a typed cast between what is assigned, what the model holds and what the
// column stores (Rails `attribute :name, Type, default:`) ----

/// What an assignment hands to an attribute's type before it is cast (Rails passes any object).
#[derive(Clone, Debug, PartialEq)]
pub enum AttributeInput {
    /// `nil`.
    Nil,
    /// `true` / `false`.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// An integer past 64 bits.
    BigInt(i128),
    /// A float.
    Float(f64),
    /// A string.
    Text(String),
    /// A decimal.
    Decimal(Decimal),
    /// A fraction, numerator and denominator (Ruby's `Rational`).
    Ratio(i64, i64),
    /// A date and time.
    Time(NaiveDateTime),
    /// A date.
    Date(Date),
    /// A JSON document.
    Json(serde_json::Value),
    /// Bytes.
    Bytes(Vec<u8>),
}

macro_rules! attribute_input_from {
    ($($t:ty => $variant:ident ($conv:expr)),* $(,)?) => {$(
        impl From<$t> for AttributeInput {
            fn from(v: $t) -> Self {
                Self::$variant($conv(v))
            }
        }
    )*};
}
attribute_input_from!(
    bool => Bool(|v| v),
    i64 => Int(|v| v),
    i32 => Int(i64::from),
    f64 => Float(|v| v),
    &str => Text(str::to_owned),
    String => Text(|v| v),
    Decimal => Decimal(|v| v),
    NaiveDateTime => Time(|v| v),
    Date => Date(|v| v),
    // A time of day has no form of its own: it is the text a clock shows.
    Time => Text(|v: Time| v.to_string()),
    serde_json::Value => Json(|v| v),
    Vec<u8> => Bytes(|v| v),
    // Rails' uuid type holds a string.
    uuid::Uuid => Text(|v: uuid::Uuid| v.hyphenated().to_string()),
    i128 => BigInt(|v| v),
    // `30.minutes.to_i`.
    chrono::Duration => Int(|v: chrono::Duration| v.num_seconds()),
);
impl AttributeInput {
    /// What Ruby has for it: a JSON null, boolean, number or string is the plain value.
    pub(crate) fn ruby_value(self) -> Self {
        use serde_json::Value;
        match self {
            Self::Json(Value::Null) => Self::Nil,
            Self::Json(Value::Bool(b)) => Self::Bool(b),
            Self::Json(Value::Number(n)) => n
                .as_i64()
                .map_or_else(|| Self::Float(n.as_f64().unwrap_or(0.0)), Self::Int),
            Self::Json(Value::String(s)) => Self::Text(s),
            other => other,
        }
    }
}

impl<T: Into<Self>> From<Option<T>> for AttributeInput {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Nil, Into::into)
    }
}

impl AttributeInput {
    /// Whether this is something other than a number that does not start like one (Rails
    /// `non_numeric_string?`): `"wibble"`, `true`, but not `"5wibble"` or `5`.
    #[must_use]
    pub fn is_non_numeric(&self) -> bool {
        match self {
            Self::Int(_)
            | Self::BigInt(_)
            | Self::Float(_)
            | Self::Decimal(_)
            | Self::Ratio(..)
            | Self::Time(_)
            | Self::Date(_) => false,
            Self::Text(text) => cast::non_numeric(text),
            Self::Nil | Self::Bool(_) | Self::Json(_) | Self::Bytes(_) => true,
        }
    }
}

/// Rails' `changed?` of a numeric type: text that is not a number changes an attribute that has a
/// value, though it casts to the same number (`"wibble"` over `0`).
fn numeric_changed<T: AttributeType>(
    old: Option<&T::Value>,
    new: Option<&T::Value>,
    input: &AttributeInput,
) -> bool {
    match (old, new) {
        (None, new) => new.is_some(),
        (Some(_), None) => true,
        (Some(old), Some(new)) => T::changed(old, new) || input.is_non_numeric(),
    }
}

/// The type of an attribute: how an assigned value is cast, how the column's value becomes the
/// model's and back (`ActiveModel::Type::Value#cast`, `deserialize`, `serialize`).
pub trait AttributeType: 'static {
    /// What the model holds.
    type Value: Clone + std::fmt::Debug + PartialEq + Send + Sync + 'static;
    /// What the column stores.
    type Db: SqlType;
    /// `limit`.
    const LIMIT: Option<usize> = None;
    /// `precision`.
    const PRECISION: Option<u32> = None;
    /// `scale`.
    const SCALE: Option<u32> = None;
    /// The value an assignment makes (`None` is nil); an error for what the type refuses
    /// (Rails raises, e.g. `FloatDomainError` for an integer cast of `NaN`).
    fn cast(input: AttributeInput) -> Result<Option<Self::Value>>;
    /// The model's value for what the column holds.
    fn deserialize(db: Self::Db) -> Self::Value;
    /// What the column stores for the model's value.
    fn serialize(value: &Self::Value) -> Self::Db;
    /// Whether assigning `new` over `old` is a change (Rails `Type::Value#changed?(old, new, _)`,
    /// which a type overrides to say, for instance, that two spellings are the same value). The default
    /// is `old != new`.
    fn changed(old: &Self::Value, new: &Self::Value) -> bool {
        old != new
    }
    /// Whether an assignment changes the attribute, told by what was assigned too (Rails
    /// `Type::Value#changed?(old, new, value_before_type_cast)`): over a number that is `0`, `"0"` is no
    /// change and `"wibble"` is one, though both cast to `0`.
    #[must_use]
    fn changed_by(
        old: Option<&Self::Value>,
        new: Option<&Self::Value>,
        input: &AttributeInput,
    ) -> bool {
        let _ = input;
        match (old, new) {
            (Some(old), Some(new)) => Self::changed(old, new),
            (old, new) => old.is_some() || new.is_some(),
        }
    }
    /// [`serialize`](Self::serialize) for a type whose value may not fit the column. An `Err`
    /// does not fail the assignment: the model holds the value and the write fails (Rails'
    /// `serialize` raising at save).
    fn try_serialize(value: &Self::Value) -> std::result::Result<Self::Db, String> {
        Ok(Self::serialize(value))
    }
}

/// An attribute type's `changed?` over two binds of its column. Two of these compare equal: a column's
/// metadata is compared for what it declares, not for where a function lives.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct ChangedFn(pub fn(&Bind, &Bind) -> bool);

impl PartialEq for ChangedFn {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for ChangedFn {}
impl std::fmt::Debug for ChangedFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChangedFn")
    }
}

/// A coded column's stored bind read back as the value `inspect` shows (`None`: show the bind).
/// Two of these compare equal, as [`ChangedFn`]s do.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct InspectFn(pub fn(&Bind) -> Option<Bind>);

impl PartialEq for InspectFn {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for InspectFn {}
impl std::fmt::Debug for InspectFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InspectFn")
    }
}

/// A column read and written through an [`AttributeType`]: `overloaded_float: Attr<IntegerAttr<f64>>`
/// is Rails' `attribute :overloaded_float, :integer` over a float column.
pub struct Attr<T: AttributeType>(pub T::Value);

impl<T: AttributeType> Attr<T> {
    /// The value an assignment of `input` makes (Rails `cast`); `None` for nil.
    pub fn cast(input: impl Into<AttributeInput>) -> Result<Option<Self>> {
        Ok(T::cast(input.into())?.map(Self))
    }

    /// The type's `limit`, `precision` and `scale`.
    #[must_use]
    pub const fn limit() -> Option<usize> {
        T::LIMIT
    }

    /// The type's `precision`.
    #[must_use]
    pub const fn precision() -> Option<u32> {
        T::PRECISION
    }

    /// The type's `scale`.
    #[must_use]
    pub const fn scale() -> Option<u32> {
        T::SCALE
    }
}

impl<T: AttributeType> Clone for Attr<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T: AttributeType> std::fmt::Debug for Attr<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: AttributeType> PartialEq for Attr<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: AttributeType> PartialOrd for Attr<T>
where
    T::Value: PartialOrd,
{
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(&other.0)
    }
}
impl<T: AttributeType> std::fmt::Display for Attr<T>
where
    T::Value: std::fmt::Display,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: AttributeType> SqlType for Attr<T> {
    const LOGICAL: LogicalType = <T::Db as SqlType>::LOGICAL;
    const CHANGED: Option<ChangedFn> = Some(ChangedFn(|old, new| {
        match (Self::from_bind(old), Self::from_bind(new)) {
            (Some(old), Some(new)) => T::changed(&old.0, &new.0),
            _ => old != new,
        }
    }));
    fn to_bind(&self) -> Bind {
        match T::try_serialize(&self.0) {
            Ok(db) => db.to_bind(),
            Err(message) => Bind::Held(Held::new(message, self.clone())),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        Ok(<T::Db as SqlType>::decode(row, index)?.map(|db| Self(T::deserialize(db))))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        if let Bind::Held(held) = bind {
            return held.get::<Self>().cloned();
        }
        <T::Db as SqlType>::from_bind(bind).map(|db| Self(T::deserialize(db)))
    }
}

/// An attribute type whose stored type is an array element is one too: `Vec<Attr<ZonedAttr>>` is a time-zone-aware `timestamp[]`
/// (Rails casts every element of an array column with the element's type).
impl<T: AttributeType> ArrayItem for Attr<T>
where
    T::Db: ArrayItem,
{
    const ELEMENT: Element = <T::Db as ArrayItem>::ELEMENT;
    fn decode_array(row: &Row, index: usize) -> Result<Option<Vec<Self>>> {
        Ok(
            <T::Db as ArrayItem>::decode_array(row, index)?.map(|items| {
                items
                    .into_iter()
                    .map(|db| Self(T::deserialize(db)))
                    .collect()
            }),
        )
    }
    fn decode_array_nullable(row: &Row, index: usize) -> Result<Option<Vec<Option<Self>>>> {
        Ok(
            <T::Db as ArrayItem>::decode_array_nullable(row, index)?.map(|items| {
                items
                    .into_iter()
                    .map(|db| db.map(|db| Self(T::deserialize(db))))
                    .collect()
            }),
        )
    }
}

/// Ruby's `Float#to_s`: `1.0`, `1.5`, `1.0e+16`, `1.0e-05`, `NaN`, `Infinity`.
pub(crate) fn ruby_float_text(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_owned();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let abs = f.abs();
    if abs != 0.0 && !(1e-4..1e16).contains(&abs) {
        let text = format!("{f:e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = if mantissa.contains('.') {
            mantissa.to_owned()
        } else {
            format!("{mantissa}.0")
        };
        let exponent: i32 = exponent.parse().unwrap_or(0);
        return format!(
            "{mantissa}e{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    }
    let text = f.to_string();
    if text.contains('.') {
        text
    } else {
        format!("{text}.0")
    }
}

/// `attribute :x, :integer`: an `Integer`, over a column of type `Db` (`f64`, `i64`, `i32`, `i16`). A number the
/// column cannot hold is kept and fails the write, as Rails' `ActiveModel::RangeError` does.
pub struct IntegerAttr<Db>(std::marker::PhantomData<Db>);

macro_rules! integer_attr {
    ($($db:ty => ($from:expr, $to:expr)),* $(,)?) => {$(
        impl AttributeType for IntegerAttr<$db> {
            type Value = i64;
            type Db = $db;
            #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
            fn cast(input: AttributeInput) -> Result<Option<i64>> {
                Ok(match input {
                    AttributeInput::Bool(b) => Some(i64::from(b)),
                    AttributeInput::Int(n) => Some(n),
                    AttributeInput::BigInt(n) => i64::try_from(n).ok(),
                    // `NaN` and the infinities have no `to_i`: nil.
                    AttributeInput::Float(f) => f.is_finite().then(|| f.trunc() as i64),
                    AttributeInput::Ratio(n, d) => n.checked_div(d),
                    AttributeInput::Text(t) => cast::integer(&t),
                    AttributeInput::Decimal(d) => d.trunc().to_string().parse().ok(),
                    AttributeInput::Nil
                    | AttributeInput::Time(_)
                    | AttributeInput::Date(_)
                    | AttributeInput::Json(_)
                    | AttributeInput::Bytes(_) => None,
                })
            }
            #[allow(
                clippy::cast_possible_truncation, clippy::cast_precision_loss,
                reason = "`$from` is caller-written; f64 truncates as Rails `to_i`"
            )]
            fn deserialize(db: $db) -> i64 {
                ($from)(db)
            }
            #[allow(
                clippy::cast_possible_truncation, clippy::cast_precision_loss,
                reason = "`$to` is caller-written; f64 rounds beyond 2^53 as Rails"
            )]
            fn serialize(value: &i64) -> $db {
                ($to)(*value)
            }
            fn changed_by(old: Option<&i64>, new: Option<&i64>, input: &AttributeInput) -> bool {
                numeric_changed::<Self>(old, new, input)
            }
            fn try_serialize(value: &i64) -> std::result::Result<$db, String> {
                let bytes = u32::try_from(size_of::<$db>()).unwrap_or(8);
                cast::integer_in_range(i128::from(*value), bytes)
                    .map(|n| Self::serialize(&n))
                    .map_err(|e| e.0)
            }
        }
    )*};
}
integer_attr!(
    f64 => (|f: f64| f.trunc() as i64, |n: i64| n as f64),
    i64 => (|n| n, |n| n),
    i32 => (i64::from, |n: i64| i32::try_from(n).unwrap_or_default()),
    i16 => (i64::from, |n: i64| i16::try_from(n).unwrap_or_default()),
);

/// `attribute :x, :float` over a `double` column.
pub struct FloatAttr;

impl AttributeType for FloatAttr {
    type Value = f64;
    type Db = f64;
    #[allow(clippy::cast_precision_loss, reason = "f64 rounding is the semantics")]
    fn cast(input: AttributeInput) -> Result<Option<f64>> {
        Ok(match input {
            AttributeInput::Nil
            | AttributeInput::Time(_)
            | AttributeInput::Date(_)
            | AttributeInput::Json(_)
            | AttributeInput::Bytes(_) => None,
            AttributeInput::Bool(b) => Some(f64::from(u8::from(b))),
            AttributeInput::Int(n) => Some(n as f64),
            AttributeInput::BigInt(n) => Some(n as f64),
            AttributeInput::Float(f) => Some(f),
            AttributeInput::Text(t) => cast::float(&t),
            AttributeInput::Decimal(d) => d.to_string().parse().ok(),
            AttributeInput::Ratio(n, d) => Some(n as f64 / d as f64),
        })
    }
    /// `NaN` over `NaN` is no change (Rails `equal_nan?`).
    #[allow(clippy::float_cmp, reason = "a change is any other value")]
    fn changed(old: &f64, new: &f64) -> bool {
        old != new && !(old.is_nan() && new.is_nan())
    }
    fn changed_by(old: Option<&f64>, new: Option<&f64>, input: &AttributeInput) -> bool {
        numeric_changed::<Self>(old, new, input)
    }
    fn deserialize(db: f64) -> f64 {
        db
    }
    fn serialize(value: &f64) -> f64 {
        *value
    }
}

/// Parse a uuid the way PostgreSQL does: 32 hex digits, a hyphen allowed after any group of four,
/// optionally wrapped in one pair of braces, any case. Anything else is `None`
/// (Rails `OID::Uuid::ACCEPTABLE_UUID`, which treats a blank or invalid string as nil).
#[must_use]
pub fn parse_uuid_lenient(text: &str) -> Option<Uuid> {
    let t = text.trim();
    let inner = match (t.strip_prefix('{'), t.ends_with('}')) {
        (Some(rest), true) => rest.strip_suffix('}')?,
        (None, false) => t,
        _ => return None,
    };
    let mut hex = String::with_capacity(32);
    let mut after_hyphen = false;
    for c in inner.chars() {
        if c == '-' {
            // A hyphen follows a complete group of four digits, and never another hyphen.
            if hex.is_empty() || !hex.len().is_multiple_of(4) || after_hyphen {
                return None;
            }
            after_hyphen = true;
        } else if c.is_ascii_hexdigit() {
            hex.push(c.to_ascii_lowercase());
            after_hyphen = false;
        } else {
            return None;
        }
    }
    if after_hyphen || hex.len() != 32 {
        return None;
    }
    Uuid::parse_str(&hex).ok()
}

/// `attribute :x, :uuid` over a `uuid` column: a blank or invalid string casts to nil, and the
/// formats PostgreSQL accepts (`{..}`, hyphens anywhere between groups of four, upper case, none)
/// all cast to the same value (`ActiveRecord::ConnectionAdapters::PostgreSQL::OID::Uuid`).
pub struct UuidAttr;

impl AttributeType for UuidAttr {
    type Value = Uuid;
    type Db = Uuid;
    fn cast(input: AttributeInput) -> Result<Option<Uuid>> {
        Ok(match input {
            AttributeInput::Text(t) => parse_uuid_lenient(&t),
            AttributeInput::Bytes(b) => Uuid::from_slice(&b).ok(),
            _ => None,
        })
    }
    fn deserialize(db: Uuid) -> Uuid {
        db
    }
    fn serialize(value: &Uuid) -> Uuid {
        *value
    }
}

/// Split a PostgreSQL array literal (`{1,2,"a b",NULL}`) into its leaf elements, in order; a
/// `NULL` leaf is `None`. Nested braces (a multi-dimensional literal) are flattened.
/// Not an array literal (no braces, unbalanced, trailing text) is `None`.
#[must_use]
pub fn parse_pg_array_literal(text: &str) -> Option<Vec<Option<String>>> {
    let t = text.trim();
    // An explicit-bounds prefix (`[1:2]={..}`) is dropped.
    let t = if t.starts_with('[') {
        t.split_once('=')?.1
    } else {
        t
    };
    if !t.starts_with('{') || !t.ends_with('}') {
        return None;
    }
    let mut out = Vec::new();
    let mut depth = 0_usize;
    let mut chars = t.chars().peekable();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has_item = false;
    while let Some(c) = chars.next() {
        match c {
            '{' if depth == 0 || !has_item => depth += 1,
            '}' => {
                if has_item || quoted {
                    out.push(finish_item(&mut cur, &mut quoted));
                    has_item = false;
                }
                depth = depth.checked_sub(1)?;
                if depth == 0 && chars.peek().is_some() {
                    return None;
                }
            }
            ',' => {
                if has_item || quoted {
                    out.push(finish_item(&mut cur, &mut quoted));
                    has_item = false;
                }
            }
            '"' => {
                quoted = true;
                has_item = true;
                loop {
                    match chars.next()? {
                        '\\' => cur.push(chars.next()?),
                        '"' => break,
                        c => cur.push(c),
                    }
                }
            }
            c if c.is_whitespace() && !has_item => {}
            c => {
                has_item = true;
                cur.push(c);
            }
        }
    }
    (depth == 0).then_some(out)
}

fn finish_item(cur: &mut String, quoted: &mut bool) -> Option<String> {
    let text = std::mem::take(cur);
    if std::mem::take(quoted) {
        return Some(text);
    }
    let t = text.trim();
    (!t.eq_ignore_ascii_case("null")).then(|| t.to_owned())
}

/// `attribute :x, :array of T`: a PostgreSQL array column whose elements are cast by `T`. A string
/// is read as an array literal (`"{1,2,3}"`; blank, or not a literal, is `[]`); a JSON array
/// takes its elements; every element goes through `T::cast`, and one that casts to nil
/// (or is `NULL`) is left out, since the model's arrays hold no nulls.
pub struct ArrayAttr<T>(std::marker::PhantomData<T>);

impl<T> AttributeType for ArrayAttr<T>
where
    T: AttributeType,
    T::Db: ArrayItem,
{
    type Value = Vec<T::Value>;
    type Db = Vec<T::Db>;
    fn cast(input: AttributeInput) -> Result<Option<Self::Value>> {
        let items: Vec<AttributeInput> = match input {
            AttributeInput::Nil => return Ok(None),
            AttributeInput::Text(t) => parse_pg_array_literal(&t)
                .unwrap_or_default()
                .into_iter()
                .map(|e| e.map_or(AttributeInput::Nil, AttributeInput::Text))
                .collect(),
            AttributeInput::Json(serde_json::Value::Array(a)) => a
                .into_iter()
                .map(|v| AttributeInput::Json(v).ruby_value())
                .collect(),
            _ => Vec::new(),
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            if let Some(v) = T::cast(item)? {
                out.push(v);
            }
        }
        Ok(Some(out))
    }
    fn deserialize(db: Self::Db) -> Self::Value {
        db.into_iter().map(T::deserialize).collect()
    }
    fn serialize(value: &Self::Value) -> Self::Db {
        value.iter().map(T::serialize).collect()
    }
}

/// `attribute :x, :string, limit: LIMIT`.
pub struct StringAttr<const LIMIT: usize>;

impl<const LIMIT: usize> AttributeType for StringAttr<LIMIT> {
    type Value = String;
    type Db = String;
    const LIMIT: Option<usize> = Some(LIMIT);
    fn cast(input: AttributeInput) -> Result<Option<String>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Bool(b) => Some(if b { "t" } else { "f" }.to_owned()),
            AttributeInput::Int(n) => Some(n.to_string()),
            AttributeInput::BigInt(n) => Some(n.to_string()),
            AttributeInput::Float(f) => Some(ruby_float_text(f)),
            AttributeInput::Text(t) => Some(t),
            AttributeInput::Decimal(d) => Some(d.to_string()),
            AttributeInput::Ratio(n, d) => Some(format!("{n}/{d}")),
            AttributeInput::Time(t) => Some(t.to_string()),
            AttributeInput::Date(d) => Some(d.to_string()),
            AttributeInput::Json(j) => Some(j.to_string()),
            AttributeInput::Bytes(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        })
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
}

/// `attribute :x, :datetime, precision: P, limit: L, scale: S`.
pub struct DateTimeAttr<const P: u32, const L: usize = 0, const S: u32 = 0>;

impl<const P: u32, const L: usize, const S: u32> AttributeType for DateTimeAttr<P, L, S> {
    type Value = NaiveDateTime;
    type Db = NaiveDateTime;
    const LIMIT: Option<usize> = if L == 0 { None } else { Some(L) };
    const PRECISION: Option<u32> = Some(P);
    const SCALE: Option<u32> = if S == 0 { None } else { Some(S) };
    fn cast(input: AttributeInput) -> Result<Option<NaiveDateTime>> {
        cast::refuse_infinity(&input, "pg::Infinitable<NaiveDateTime>")?;
        Ok(match input {
            AttributeInput::Time(t) => Some(t.truncated(P)),
            AttributeInput::Date(d) => d.and_hms_opt(0, 0, 0),
            AttributeInput::Text(t) => cast::datetime(&t).map(|t| t.naive_utc().truncated(P)),
            _ => None,
        })
    }
    fn deserialize(db: NaiveDateTime) -> NaiveDateTime {
        db
    }
    fn serialize(value: &NaiveDateTime) -> NaiveDateTime {
        *value
    }
}
