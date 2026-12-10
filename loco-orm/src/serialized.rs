//! Rails' `serialize :content, type: Hash` (D254-F3): a typed document whose NULL reads as the
//! type's default.
//!
//! [`Json<T>`](crate::Json) reads SQL NULL as `None`. A Rails class-constrained `serialize`
//! reads NULL (and the JSON text `null`, and a blank blob) as the class' empty value: `{}` for
//! `Hash`, `[]` for `Array`. [`Serialized<T>`] is that reading for a JSON or `text` column and
//! [`SerializedBlob<T>`] for a `binary` column that holds the document's bytes. Only the read
//! side differs from `Json<T>`: a value is written as the document; `None` and the empty value
//! (`{}`, `[]`) are written as NULL.

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::ast::Node;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::expr::{Fragment, IntoExpr, JsonType, Operand, Present, Value};
use crate::types::{Bind, Json, LogicalType, NotNull, SqlType};

/// A JSON (or `text`) column holding a typed document; NULL reads as `T::default()`.
///
/// Declare the column `Option<Serialized<Hash>>`: it is nullable and, once read, always
/// `Some`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Serialized<T>(pub T);

/// A `binary` column holding a typed document as JSON bytes; NULL and a blank blob read as
/// `T::default()`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SerializedBlob<T>(pub T);

impl<T> SqlType for Serialized<T>
where
    T: Serialize + DeserializeOwned + Default + PartialEq + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Json;
    /// The empty value is written as NULL, as Rails dumps `{}` / `[]` of a class-constrained
    /// `serialize` as `nil`; a NULL reads back as the empty value, so the round trip holds.
    fn to_bind(&self) -> Bind {
        if self.0 == T::default() {
            Bind::Null(LogicalType::Json)
        } else {
            Json(self.0.clone()).to_bind()
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_json(index)? {
            None | Some(serde_json::Value::Null) => Ok(Some(Self(T::default()))),
            Some(value) => serde_json::from_value(value)
                .map(|v| Some(Self(v)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            // A stored NULL (or JSON `null`) is the class' empty value, as it is when a row is read:
            // `attribute_was` of a NULL `serialize :prefs, type: Hash` is `{}`.
            Bind::Null(_) | Bind::Json(serde_json::Value::Null) => Some(Self(T::default())),
            other => Json::<T>::from_bind(other).map(|j| Self(j.0)),
        }
    }
}

impl<T> SqlType for SerializedBlob<T>
where
    T: Serialize + DeserializeOwned + Default + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Bytes;
    fn to_bind(&self) -> Bind {
        match serde_json::to_vec(&self.0) {
            Ok(bytes) => Bind::Bytes(bytes),
            Err(e) => Bind::Unencodable(format!("JSON value cannot be serialized: {e}")),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_bytes(index)? {
            Some(bytes) if !bytes.iter().all(u8::is_ascii_whitespace) => {
                serde_json::from_slice::<Option<T>>(&bytes)
                    .map(|v| Some(Self(v.unwrap_or_default())))
                    .map_err(|e| Error::decode(index, e.to_string()))
            }
            _ => Ok(Some(Self(T::default()))),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Bytes(bytes) => serde_json::from_slice(bytes).ok().map(Self),
            _ => None,
        }
    }
}

macro_rules! serialized_operands {
    ($($ty:ident),+) => {$(
        impl<X, T> Operand<X, Self> for $ty<T>
        where
            Self: SqlType,
            X: IntoExpr<Type = Self>,
        {
            type Out = X::Scope;
            type Null = NotNull;
            fn operand_node(self) -> Fragment {
                Fragment(Node::Bind(self.to_bind()))
            }
        }
        impl<X, T> Value<X, Self> for $ty<T>
        where
            Self: SqlType,
        {
            fn into_bind(self) -> Bind {
                self.to_bind()
            }
        }
        impl<X, T, U> Present<X, T> for $ty<U> {}
    )+};
}
serialized_operands!(Serialized, SerializedBlob);

impl<T> JsonType for Serialized<T> where Self: SqlType {}

/// A typed document stored in a `text` (or `varchar`) column: `serialize :content, coder: JSON`
/// on a `text` column. `AsText<Json<T>>` / `AsText<Serialized<T>>` read as the inner type does and
/// bind as the document's JSON *text*, so `content.eq(AsText(Json(doc)))` compares
/// `"content" = $1` with a `text` parameter; a bare `Json<T>` binds `jsonb`, which PostgreSQL
/// does not compare with `text` (D395, `serialized-where-text`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AsText<T>(pub T);

impl<T: SqlType> SqlType for AsText<T> {
    const LOGICAL: LogicalType = LogicalType::Text;
    fn to_bind(&self) -> Bind {
        match self.0.to_bind() {
            Bind::Json(value) => Bind::Text(value.to_string()),
            other => other,
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        T::decode(row, index).map(|v| v.map(Self))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => serde_json::from_str(text)
                .ok()
                .and_then(|v| T::from_bind(&Bind::Json(v)))
                .map(Self),
            other => T::from_bind(other).map(Self),
        }
    }
}

impl<X, T> Operand<X, Self> for AsText<T>
where
    Self: SqlType,
    X: IntoExpr<Type = Self>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}
impl<X, T> Value<X, Self> for AsText<T>
where
    Self: SqlType,
{
    fn into_bind(self) -> Bind {
        self.to_bind()
    }
}
impl<X, U> Present<X, AsText<U>> for AsText<U> {}
