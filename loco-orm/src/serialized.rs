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
        match row.get_json(index) {
            Ok(None | Some(serde_json::Value::Null)) => Ok(Some(Self(T::default()))),
            Ok(Some(value)) => serde_json::from_value(value)
                .map(|v| Some(Self(v)))
                .map_err(|e| Error::decode(index, e.to_string())),
            // Rails' JSON coder: `decode(json) unless json.blank?`, so a blank stored text (a
            // `DEFAULT ''` column) reads as the class' empty value.
            Err(e) => match row.get_string(index) {
                Ok(Some(text)) if text.trim().is_empty() => Ok(Some(Self(T::default()))),
                _ => Err(e),
            },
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

/// Read a store by key name (Rails `record.settings[:color]`, which is the same as `["color"]`, D2115):
/// a typed store has one spelling of a key, a `&str`. An absent or null key is `None`; the NULL store
/// of an `Option` is `None` for every key. `stored_keys` lists the keys the document holds.
pub trait Stored {
    /// The value under `key`, as JSON.
    fn stored(&self, key: &str) -> Option<serde_json::Value>;
    /// The keys the document holds, in document order.
    fn stored_keys(&self) -> Vec<String>;
}

fn document<T: serde::Serialize>(value: &T) -> Option<serde_json::Map<String, serde_json::Value>> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::Object(map)) => Some(map),
        _ => None,
    }
}

impl<T: serde::Serialize> Stored for Serialized<T> {
    fn stored(&self, key: &str) -> Option<serde_json::Value> {
        document(&self.0)?.remove(key).filter(|v| !v.is_null())
    }
    fn stored_keys(&self) -> Vec<String> {
        document(&self.0)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }
}

impl<T: serde::Serialize> Stored for Json<T> {
    fn stored(&self, key: &str) -> Option<serde_json::Value> {
        document(&self.0)?.remove(key).filter(|v| !v.is_null())
    }
    fn stored_keys(&self) -> Vec<String> {
        document(&self.0)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }
}

impl<S: Stored> Stored for AsText<S> {
    fn stored(&self, key: &str) -> Option<serde_json::Value> {
        self.0.stored(key)
    }
    fn stored_keys(&self) -> Vec<String> {
        self.0.stored_keys()
    }
}

impl<S: Stored> Stored for Option<S> {
    fn stored(&self, key: &str) -> Option<serde_json::Value> {
        self.as_ref()?.stored(key)
    }
    fn stored_keys(&self) -> Vec<String> {
        self.as_ref().map(Stored::stored_keys).unwrap_or_default()
    }
}
