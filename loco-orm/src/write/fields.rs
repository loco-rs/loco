//! What the `NewPost` and `PostChanges` structs `#[model]` generates call into: one line
//! per field there, the work here, so a model's expansion stays small.

use serde::de::{DeserializeOwned, Error};
use serde_json::{Map, Value};

use crate::types::{Bind, SqlType};

/// Request params as a map, each field read out of it by name.
#[doc(hidden)]
pub struct DeMap(Map<String, Value>);

impl DeMap {
    pub fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        serde::Deserialize::deserialize(d).map(Self)
    }

    /// A field that must be there.
    pub fn req<T: DeserializeOwned, E: Error>(&mut self, name: &'static str) -> Result<T, E> {
        let value = self.0.remove(name).ok_or_else(|| E::missing_field(name))?;
        parse(name, &value)
    }

    /// Absent or null is `None`.
    pub fn opt<T: DeserializeOwned, E: Error>(&mut self, name: &str) -> Result<Option<T>, E> {
        match self.0.remove(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => parse(name, &value).map(Some),
        }
    }

    /// Absent is `None`; a given null reaches `T` (an `Option`, so `Some(None)`).
    pub fn given<T: DeserializeOwned, E: Error>(&mut self, name: &str) -> Result<Option<T>, E> {
        self.0
            .remove(name)
            .map(|value| parse(name, &value))
            .transpose()
    }
}

/// A form sends every value as text: `"5"` for a number reads as the number.
fn parse<T: DeserializeOwned, E: Error>(name: &str, value: &Value) -> Result<T, E> {
    T::deserialize(value)
        .or_else(|e| match value {
            Value::String(text) => serde_json::from_str(text).map_err(|_| e),
            _ => Err(e),
        })
        .map_err(|e| E::custom(format_args!("{name}: {e}")))
}

/// Push `column = value` when a value is given.
#[doc(hidden)]
pub fn put<T: SqlType>(out: &mut Vec<(&'static str, Bind)>, column: &'static str, v: Option<&T>) {
    if let Some(v) = v {
        out.push((column, v.to_bind()));
    }
}

/// [`put`] for a nullable column: `Some(None)` writes NULL.
#[doc(hidden)]
pub fn put_null<T: SqlType>(
    out: &mut Vec<(&'static str, Bind)>,
    column: &'static str,
    v: Option<&Option<T>>,
) {
    match v {
        Some(Some(v)) => out.push((column, v.to_bind())),
        Some(None) => out.push((column, Bind::Null(T::LOGICAL))),
        None => {}
    }
}
