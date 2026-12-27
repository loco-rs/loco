//! Rust values in the oracle's JSON form.
//!
//! The Ruby recorder serialises every value with `ser` in
//! `oracle/lib/oracle_common.rb`; [`Ser`] produces the same shape so a check can
//! compare the two as JSON. The rules, Ruby on the left:
//!
//! | Ruby | JSON | Rust |
//! |---|---|---|
//! | `nil`, `true`, Integer, String | as is | `Option::None`, `bool`, integers, `String`/`&str` |
//! | Float | number, or `{"__float": "Infinity"}` | `f32`, `f64` |
//! | `BigDecimal` | `{"__decimal": "12.5"}` | [`Decimal`] |
//! | `Time`, `DateTime`, `TimeWithZone` | `"2026-12-02T17:01:00.324225Z"` (UTC, microseconds) | [`Timestamp`], [`NaiveDateTime`] |
//! | `Date` | `"2026-12-02"` | [`Date`] |
//! | a `time` column | `"2000-01-01T14:28:00.000000Z"` | [`Time`] |
//! | binary String | `{"__binary": base64}` | `Vec<u8>` that is not ASCII |
//! | Array / Hash | array / object | `Vec`, slices, tuples / `serde_json::Value` |
//! | AR record | `{"__record": class, "attributes": {...}}` | a model (see [`ser_model!`](crate::ser_model)) |
//! | Exception | `{"__exception": class, "message": ..}` | `Err(loco_orm::Error)`, compared through `oracle/mappings.toml` |

use base64::Engine as _;
use loco_orm::__private::{Bind, Model};
use loco_orm::{
    AsText, Date, Decimal, Id, Json, NaiveDateTime, Serialized, SerializedBlob, Time, Timestamp,
    Uuid,
};
use serde_json::{json, Map, Value};

/// A value the oracle can compare: its JSON form under the Ruby recorder's rules.
pub trait Ser {
    /// The oracle JSON form of `self`.
    fn ser(&self) -> Value;
}

impl<T: Ser + ?Sized> Ser for &T {
    fn ser(&self) -> Value {
        (**self).ser()
    }
}

impl<T: Ser + ?Sized> Ser for Box<T> {
    fn ser(&self) -> Value {
        (**self).ser()
    }
}

/// A value before its cast (`title_before_type_cast`).
impl Ser for loco_orm::types::AttributeInput {
    fn ser(&self) -> Value {
        match self {
            Self::Nil => Value::Null,
            Self::Bool(v) => v.ser(),
            Self::Int(v) => v.ser(),
            Self::Float(v) => v.ser(),
            Self::Text(v) => v.ser(),
            other => panic!("no form for {other:?}"),
        }
    }
}

macro_rules! ser_int {
    ($($t:ty),*) => {$(
        impl Ser for $t {
            fn ser(&self) -> Value {
                json!(*self)
            }
        }
    )*};
}
// `u8` is left out: `Vec<u8>` and `[u8]` are bytes, as in Ruby.
ser_int!(i8, i16, i32, i64, u16, u32, u64, usize, isize);

/// A number past 64 bits is read from the trace as a float, so it is compared as one.
#[expect(clippy::cast_precision_loss, reason = "the trace lost the same digits")]
impl Ser for i128 {
    fn ser(&self) -> Value {
        i64::try_from(*self).map_or_else(|_| json!(*self as f64), |n| json!(n))
    }
}

impl Ser for loco_orm::raw::Cast {
    fn ser(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Int(i) => json!(i),
            Self::Float(f) => f.ser(),
            Self::Text(t) => json!(t),
        }
    }
}

impl Ser for loco_orm::raw::ResultRow {
    /// A Ruby hash: column name to value.
    fn ser(&self) -> Value {
        Value::Object(
            self.cells()
                .iter()
                .map(|(k, v)| (k.clone(), v.ser()))
                .collect(),
        )
    }
}

impl Ser for loco_orm::raw::CastType {
    /// The Rails type class a cast type stands for.
    fn ser(&self) -> Value {
        let class = match self {
            Self::Integer => "ActiveModel::Type::Integer",
            Self::Sqlite3Integer => {
                "ActiveRecord::ConnectionAdapters::SQLite3Adapter::SQLite3Integer"
            }
            Self::Date => "ActiveRecord::Type::Date",
            Self::DateTime => "ActiveRecord::Type::DateTime",
            Self::Float => "ActiveModel::Type::Float",
            Self::Enum => "ActiveRecord::ConnectionAdapters::PostgreSQL::OID::Enum",
            Self::Identity => "ActiveModel::Type::Value",
        };
        json!({ "__class": class })
    }
}

/// An `ActiveSupport::Duration` of whole hours, minutes and seconds.
impl Ser for std::time::Duration {
    fn ser(&self) -> Value {
        let secs = self.as_secs();
        let mut text = String::from("PT");
        for (count, unit) in [(secs / 3600, 'H'), (secs / 60 % 60, 'M'), (secs % 60, 'S')] {
            if count > 0 {
                text.push_str(&count.to_string());
                text.push(unit);
            }
        }
        if secs == 0 {
            text.push_str("0S");
        }
        json!({ "__duration": text })
    }
}

impl Ser for bool {
    fn ser(&self) -> Value {
        Value::Bool(*self)
    }
}

impl Ser for f64 {
    fn ser(&self) -> Value {
        float(*self)
    }
}

impl Ser for f32 {
    fn ser(&self) -> Value {
        // Through the shortest decimal form, so 0.1f32 is 0.1 and not 0.10000000149.
        float(self.to_string().parse().unwrap_or(f64::NAN))
    }
}

fn float(v: f64) -> Value {
    if v.is_finite() {
        json!(v)
    } else {
        let s = if v.is_nan() {
            "NaN"
        } else if v > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        };
        json!({ "__float": s })
    }
}

impl Ser for str {
    fn ser(&self) -> Value {
        Value::String(self.to_owned())
    }
}

impl Ser for String {
    fn ser(&self) -> Value {
        Value::String(self.clone())
    }
}

impl Ser for char {
    fn ser(&self) -> Value {
        Value::String(self.to_string())
    }
}

impl<T: Ser> Ser for Option<T> {
    fn ser(&self) -> Value {
        self.as_ref().map_or(Value::Null, Ser::ser)
    }
}

impl<T: Ser> Ser for [T] {
    fn ser(&self) -> Value {
        Value::Array(self.iter().map(Ser::ser).collect())
    }
}

impl<T: Ser> Ser for Vec<T> {
    fn ser(&self) -> Value {
        self.as_slice().ser()
    }
}

impl<T: Ser, const N: usize> Ser for [T; N] {
    fn ser(&self) -> Value {
        self.as_slice().ser()
    }
}

macro_rules! ser_tuple {
    ($($n:tt $t:ident),+) => {
        impl<$($t: Ser),+> Ser for ($($t,)+) {
            fn ser(&self) -> Value {
                Value::Array(vec![$(self.$n.ser()),+])
            }
        }
    };
}
ser_tuple!(0 A);
ser_tuple!(0 A, 1 B);
ser_tuple!(0 A, 1 B, 2 C);
ser_tuple!(0 A, 1 B, 2 C, 3 D);
ser_tuple!(0 A, 1 B, 2 C, 3 D, 4 E);
ser_tuple!(0 A, 1 B, 2 C, 3 D, 4 E, 5 F);

impl Ser for Value {
    fn ser(&self) -> Value {
        self.clone()
    }
}

impl<M, K: Ser> Ser for Id<M, K> {
    fn ser(&self) -> Value {
        self.get().ser()
    }
}

/// A document as JSON. A value that does not serialize is shown as an error marker, which no oracle value
/// equals, so the check fails loudly instead of reading as `null`.
fn document<T: serde::Serialize>(doc: &T) -> Value {
    serde_json::to_value(doc).unwrap_or_else(|e| json!({ "__ser_error": e.to_string() }))
}

impl<T: serde::Serialize> Ser for Json<T> {
    fn ser(&self) -> Value {
        document(&self.0)
    }
}

impl<T: serde::Serialize> Ser for Serialized<T> {
    fn ser(&self) -> Value {
        document(&self.0)
    }
}

impl<T: Ser> Ser for AsText<T> {
    fn ser(&self) -> Value {
        self.0.ser()
    }
}

impl<T: serde::Serialize> Ser for SerializedBlob<T> {
    fn ser(&self) -> Value {
        document(&self.0)
    }
}

impl Ser for Timestamp {
    fn ser(&self) -> Value {
        Value::String(self.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
    }
}

impl Ser for NaiveDateTime {
    fn ser(&self) -> Value {
        Value::String(self.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
    }
}

impl Ser for Date {
    fn ser(&self) -> Value {
        Value::String(self.format("%Y-%m-%d").to_string())
    }
}

impl Ser for Time {
    fn ser(&self) -> Value {
        // Rails reads a `time` column as a Time on 2000-01-01.
        Value::String(self.format("2000-01-01T%H:%M:%S%.6fZ").to_string())
    }
}

impl Ser for Decimal {
    fn ser(&self) -> Value {
        json!({ "__decimal": decimal_string(*self) })
    }
}

/// `BigDecimal#to_s("F")`: plain notation, at least one fractional digit.
#[must_use]
pub fn decimal_string(d: Decimal) -> String {
    let s = d.normalize().to_string();
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

impl Ser for Uuid {
    fn ser(&self) -> Value {
        Value::String(self.to_string())
    }
}

impl<T: Ser> Ser for loco_orm::Result<T> {
    fn ser(&self) -> Value {
        match self {
            Ok(v) => v.ser(),
            Err(e) => error_value(e),
        }
    }
}

/// `{"__exception": "<label>"}` for an error; [`crate::oracle`] maps the Rails class
/// to a label through `oracle/mappings.toml` before comparing.
#[must_use]
pub fn error_value(e: &loco_orm::Error) -> Value {
    json!({ "__exception": e.label(), "message": e.to_string() })
}

/// Bytes the way Ruby serialises a String read from a BLOB.
#[must_use]
pub fn bytes(b: &[u8]) -> Value {
    if b.is_ascii() {
        Value::String(String::from_utf8_lossy(b).into_owned())
    } else {
        json!({ "__binary": base64::engine::general_purpose::STANDARD.encode(b) })
    }
}

impl Ser for [u8] {
    fn ser(&self) -> Value {
        bytes(self)
    }
}

impl Ser for Vec<u8> {
    fn ser(&self) -> Value {
        bytes(self)
    }
}

/// One column value of a record.
#[must_use]
pub fn bind(b: &Bind) -> Value {
    match b {
        Bind::Bool(v) => v.ser(),
        Bind::I16(v) => v.ser(),
        Bind::I32(v) => v.ser(),
        Bind::I64(v) => v.ser(),
        Bind::F32(v) => v.ser(),
        Bind::F64(v) => v.ser(),
        Bind::Text(v) => v.ser(),
        Bind::Bytes(v) => bytes(v),
        Bind::Timestamp(v) => v.ser(),
        Bind::NaiveDateTime(v) => v.ser(),
        Bind::Date(v) => v.ser(),
        Bind::Time(v) => v.ser(),
        Bind::Uuid(v) => v.ser(),
        Bind::Decimal(v) => v.ser(),
        Bind::Numeric(v) => json!(v),
        Bind::Json(v) => v.clone(),
        // An `oid` is the number Rails reads (a PostgreSQL-only value travels as its text literal).
        Bind::Pg(loco_orm::pg::PgKind::Oid, held) => held
            .message()
            .parse::<i64>()
            .map_or(Value::Null, |n| json!(n)),
        // `infinity` in a date or timestamp column is Ruby's `Float::INFINITY`; a finite one is the usual text.
        Bind::Pg(
            loco_orm::pg::PgKind::Date
            | loco_orm::pg::PgKind::Timestamp
            | loco_orm::pg::PgKind::Timestamptz,
            held,
        ) => match held.message() {
            "infinity" => float(f64::INFINITY),
            "-infinity" => float(f64::NEG_INFINITY),
            text => chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
                .map_or_else(|_| Value::String(text.to_owned()), |n| n.ser()),
        },
        Bind::Unencodable(v) => json!({ "__opaque": "unencodable", "value": v }),
        // `Bind::Null` and any variant added later
        _ => Value::Null,
    }
}

/// `{"__record": .., "attributes": {column: value}}` for a model. The class name is
/// recorded for the diff only; the comparison looks at the attributes.
#[must_use]
pub fn record<M: Model>(m: &M) -> Value {
    record_of::<M>(m.__binds())
}

/// [`record`] for a trimmed `accounts` model: also the always-NULL wide column the oracle's
/// table has. Opt-in, so no other model's serialization changes.
#[must_use]
pub fn record_wide_null<M: Model>(m: &M) -> Value {
    record_with::<M>(m.__binds(), true)
}

/// [`record`] of the column values themselves (an unsaved record holds no model).
#[must_use]
pub fn record_of<M: Model>(binds: Vec<Bind>) -> Value {
    record_with::<M>(binds, false)
}

fn record_with<M: Model>(binds: Vec<Bind>, wide_null: bool) -> Value {
    let mut attrs = Map::new();
    for (col, b) in M::COLUMNS.iter().zip(binds) {
        // An integer enum attribute is its name, as Rails reads it.
        let stored = match b {
            Bind::I16(v) => Some(i64::from(v)),
            Bind::I32(v) => Some(i64::from(v)),
            Bind::I64(v) => Some(v),
            // `enum :boolean_status, { enabled: true, disabled: false }`
            Bind::Bool(v) => Some(i64::from(v)),
            _ => None,
        };
        let value = stored
            .and_then(|n| crate::int_enums::enum_name(M::TABLE, col.name, n))
            .map_or_else(|| bind(&b), |name| Value::String(name.to_owned()));
        // `enum :last_read, { forgotten: nil }`: NULL is printed as its label.
        let value = match (&value, crate::int_enums::null_label(M::TABLE, col.name)) {
            (Value::Null, Some(label)) => Value::String(label.to_owned()),
            _ => value,
        };
        // `accounts` carries a 64-letter column; PostgreSQL cuts identifiers at 63, so the
        // generated skeleton has 63 and the sqlite trace has the full 64.
        let name = if col.name.len() == 63 && col.name.bytes().all(|c| c == b'a') {
            let sqlite = crate::oracle::current_dialect() == Some(crate::oracle::Dialect::Sqlite);
            if sqlite {
                "a".repeat(64)
            } else {
                col.name.to_owned()
            }
        } else {
            col.name.to_owned()
        };
        attrs.insert(name, value);
    }
    if wide_null {
        // The 64-letter `accounts` column (63 on PostgreSQL) a trimmed model leaves out: NULL.
        let n = if crate::oracle::current_dialect() == Some(crate::oracle::Dialect::Sqlite) {
            64
        } else {
            63
        };
        attrs.insert("a".repeat(n), Value::Null);
    }
    json!({ "__record": M::NAME, "attributes": attrs })
}

impl<M: Model> Ser for loco_orm::write::Unsaved<M> {
    fn ser(&self) -> Value {
        record_of::<M>(self.__binds())
    }
}

/// Implement [`Ser`] for model types (a blanket impl would overlap the others).
/// `tools/gen_schema.py` emits one per skeleton.
#[macro_export]
macro_rules! ser_model {
    ($($t:ty),+ $(,)?) => {$(
        impl $crate::ser::Ser for $t {
            fn ser(&self) -> ::serde_json::Value {
                $crate::ser::record(self)
            }
        }
    )+};
}

/// A connection pool as the recorder writes it: the role and the shard that route to it.
#[must_use]
pub fn pool(routed: &loco_orm::Routed) -> Value {
    let role = match routed.role() {
        loco_orm::Role::Writing => "writing",
        loco_orm::Role::Reading => "reading",
        loco_orm::Role::Named(name) => name,
    };
    serde_json::json!({ "role": role, "shard": routed.shard().0 })
}
