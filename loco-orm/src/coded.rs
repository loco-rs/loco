//! A column whose text is produced and read by the app's own coder (Rails `serialize :content,
//! coder: SomeCoder`, and a custom attribute type over a text column; D396).
//!
//! A [`Codec`] names the Rust value and how it becomes the column text and back. The model field
//! is `Option<Coded<MyCodec>>`: [`Coded`] is only the column marker, the value is `.0`.
//!
//! ```
//! # use loco_orm::prelude::*;
//! struct Upper;
//! impl Codec for Upper {
//!     type Value = String;
//!     fn dump(value: &String) -> Option<String> { Some(value.to_uppercase()) }
//!     fn load(text: Option<&str>) -> Result<String, String> { Ok(text.unwrap_or("").to_lowercase()) }
//! }
//! ```

use crate::ast::Node;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::types::{Bind, LogicalType, NotNull, SqlType};

/// How a value is stored in a `text` column.
pub trait Codec: Send + Sync + 'static {
    /// The Rust value the column holds.
    type Value: Clone + Send + Sync + 'static;
    /// Whether a value equal to what the coder loads from NULL is written as NULL: Rails'
    /// `serialize` does (`Type::Serialized#serialize`, `default_value?`, D2118), a custom attribute
    /// type over a text column does not. `true` is the `serialize` reading; a codec standing for
    /// a plain attribute type sets it `false`.
    const NULL_FOR_DEFAULT: bool = true;
    /// The column text for a value; `None` writes SQL NULL (Rails' coder `dump` returning nil).
    fn dump(value: &Self::Value) -> Option<String>;
    /// The value for the column text; `None` is SQL NULL. An `Err` is a decode error.
    fn load(text: Option<&str>) -> std::result::Result<Self::Value, String>;
    /// The value as Rails' `inspect` shows it, as JSON (`["a", 1]`, `"text"`, `{"k": 1}`); `None`
    /// shows the column text. Rails inspects the deserialized value, not what is stored.
    fn inspect(value: &Self::Value) -> Option<serde_json::Value> {
        let _ = value;
        None
    }
}

/// The JSON value `inspect` shows, as a bind: a string is text (cut at 50 characters like any
/// string), `null` is NULL, anything else JSON.
fn inspect_bind(value: serde_json::Value) -> Bind {
    match value {
        serde_json::Value::Null => Bind::Null(LogicalType::Text),
        serde_json::Value::String(text) => Bind::Text(text),
        other => Bind::Json(other),
    }
}

/// Rails' `serialize :content` with its YAML coder (the `Psych` document form: `--- text` for a
/// scalar, `---\n- a\n- b` for a list). NULL and a blank text read as `T::default()`; the value
/// `inspect` shows is the decoded one.
#[cfg(feature = "yaml")]
pub struct Yaml<T>(std::marker::PhantomData<fn() -> T>);

#[cfg(feature = "yaml")]
impl<T> Codec for Yaml<T>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Default + Clone + Send + Sync + 'static,
{
    type Value = T;
    fn dump(value: &T) -> Option<String> {
        let tree = serde_json::to_value(value).ok()?;
        if tree.is_null() {
            return None;
        }
        let body = serde_yaml::to_string(value).ok()?;
        let block = matches!(&tree, serde_json::Value::Array(a) if !a.is_empty())
            || matches!(&tree, serde_json::Value::Object(o) if !o.is_empty());
        Some(if block {
            format!("---\n{body}")
        } else {
            format!("--- {body}")
        })
    }
    fn load(text: Option<&str>) -> std::result::Result<T, String> {
        match text {
            None => Ok(T::default()),
            Some(t) if t.trim().is_empty() => Ok(T::default()),
            Some(t) => serde_yaml::from_str(t).map_err(|e| e.to_string()),
        }
    }
    fn inspect(value: &T) -> Option<serde_json::Value> {
        serde_json::to_value(value).ok()
    }
}

/// Rails' `ActiveRecord::Coders::JSON` over a `text` column: the document is compact JSON text and a blank text
/// reads as nil (JSON `null`).
pub struct JsonText;

impl Codec for JsonText {
    type Value = serde_json::Value;
    const NULL_FOR_DEFAULT: bool = false;
    fn dump(value: &serde_json::Value) -> Option<String> {
        Some(value.to_string())
    }
    fn load(text: Option<&str>) -> std::result::Result<serde_json::Value, String> {
        match text {
            None => Ok(serde_json::Value::Null),
            Some("") => Ok(serde_json::Value::Null),
            Some(t) => serde_json::from_str(t).map_err(|e| e.to_string()),
        }
    }
}

/// [`JsonText`] with `encode_options: { escape: true }`: `<`, `>`, `&` and the line separators are written as
/// `\uXXXX` escapes, as ActiveSupport's JSON encoder does with `escape_html_entities_in_json`.
pub struct JsonEscaped;

impl Codec for JsonEscaped {
    type Value = serde_json::Value;
    const NULL_FOR_DEFAULT: bool = false;
    fn dump(value: &serde_json::Value) -> Option<String> {
        let text = value.to_string();
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '<' => out.push_str("\\u003c"),
                '>' => out.push_str("\\u003e"),
                '&' => out.push_str("\\u0026"),
                '\u{2028}' => out.push_str("\\u2028"),
                '\u{2029}' => out.push_str("\\u2029"),
                other => out.push(other),
            }
        }
        Some(out)
    }
    fn load(text: Option<&str>) -> std::result::Result<serde_json::Value, String> {
        JsonText::load(text)
    }
}

/// A `text` column read and written through the [`Codec`] `C`.
pub struct Coded<C: Codec>(pub C::Value);

/// A coded value serializes as the value it holds (a record dumped to JSON or YAML shows the decoded document).
impl<C: Codec> serde::Serialize for Coded<C>
where
    C::Value: serde::Serialize,
{
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, C: Codec> serde::Deserialize<'de> for Coded<C>
where
    C::Value: serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        C::Value::deserialize(deserializer).map(Self)
    }
}

impl<C: Codec> Clone for Coded<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: Codec> std::fmt::Debug for Coded<C>
where
    C::Value: std::fmt::Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Coded").field(&self.0).finish()
    }
}

impl<C: Codec> PartialEq for Coded<C>
where
    C::Value: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<C: Codec> SqlType for Coded<C> {
    const LOGICAL: LogicalType = LogicalType::Text;
    const INSPECT: Option<crate::types::InspectFn> = Some(crate::types::InspectFn(|bind| {
        let Bind::Text(text) = bind else {
            return None;
        };
        let value = C::load(Some(text)).ok()?;
        C::inspect(&value).map(inspect_bind)
    }));
    fn to_bind(&self) -> Bind {
        // Rails `Type::Serialized#serialize`: a value equal to what the coder loads from NULL is
        // written as NULL (`return if default_value?(value)`, D2118). Compared by its dump.
        let dumped = C::dump(&self.0);
        let default = C::NULL_FOR_DEFAULT
            .then(|| C::load(None).ok().and_then(|v| C::dump(&v)))
            .flatten();
        match dumped {
            Some(text) if default.as_deref() != Some(text.as_str()) => Bind::Text(text),
            _ => Bind::Null(LogicalType::Text),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let text = row.get_string(index)?;
        C::load(text.as_deref())
            .map(|v| Some(Self(v)))
            .map_err(|e| Error::decode(index, e))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => C::load(Some(text)).ok().map(Self),
            Bind::Null(_) => C::load(None).ok().map(Self),
            _ => None,
        }
    }
}

impl<X, C: Codec> Operand<X, Self> for Coded<C>
where
    X: IntoExpr<Type = Self>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}

impl<X, C: Codec> Value<X, Self> for Coded<C> {
    fn into_bind(self) -> Bind {
        self.to_bind()
    }
}

impl<X, T, C: Codec> Present<X, T> for Coded<C> {}

// ----- hstore coder (D708) -----------------------------------------------------------------

/// How a value is stored in an `hstore` column: Rails `serialize :tags, coder: TagCollection`
/// over an hstore (the hstore twin of [`Codec`]).
pub trait HstoreCodec: Send + Sync + 'static {
    /// The Rust value the column holds.
    type Value: Clone + Send + Sync + 'static;
    /// The store written for a value.
    fn dump(value: &Self::Value) -> crate::pg_value::Hstore;
    /// The value for a stored hstore.
    fn load(store: crate::pg_value::Hstore) -> Self::Value;
}

/// An `hstore` column read and written through the [`HstoreCodec`] `C`. The value is `.0`.
pub struct CodedHstore<C: HstoreCodec>(pub C::Value);

impl<C: HstoreCodec> Clone for CodedHstore<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: HstoreCodec> std::fmt::Debug for CodedHstore<C>
where
    C::Value: std::fmt::Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CodedHstore").field(&self.0).finish()
    }
}

impl<C: HstoreCodec> PartialEq for CodedHstore<C>
where
    C::Value: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<C: HstoreCodec> SqlType for CodedHstore<C> {
    const LOGICAL: LogicalType = <crate::pg_value::Hstore as SqlType>::LOGICAL;
    fn to_bind(&self) -> Bind {
        C::dump(&self.0).to_bind()
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        Ok(<crate::pg_value::Hstore as SqlType>::decode(row, index)?.map(|s| Self(C::load(s))))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        <crate::pg_value::Hstore as SqlType>::from_bind(bind).map(|s| Self(C::load(s)))
    }
}

impl<X, C: HstoreCodec> Operand<X, Self> for CodedHstore<C>
where
    X: IntoExpr<Type = Self>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}

impl<X, C: HstoreCodec> Value<X, Self> for CodedHstore<C> {
    fn into_bind(self) -> Bind {
        self.to_bind()
    }
}

impl<X, T, C: HstoreCodec> Present<X, T> for CodedHstore<C> {}
