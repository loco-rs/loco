//! A column whose text is produced and read by the app's own coder (Rails `serialize :content,
//! coder: SomeCoder`, and a custom attribute type over a text column; D396).
//!
//! A [`Codec`] names the Rust value and how it becomes the column text and back. The model field
//! is `Option<Coded<MyCodec>>`: [`Coded`] is only the column marker, the value is `.0`.
//!
//! ```ignore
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
}

/// A `text` column read and written through the [`Codec`] `C`.
pub struct Coded<C: Codec>(pub C::Value);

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
