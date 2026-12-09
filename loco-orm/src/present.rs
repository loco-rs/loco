//! Attribute predicates (D254): Rails `attribute_present?(:title)` and `title?`.
//!
//! Both are decided on the value a column holds, never on a column name: `row.present(Topic::title)`
//! takes the typed marker, `value.predicate()` takes a value read from anywhere (a typed projection
//! of a computed column included).

use serde_json::Value as Json;

use crate::model::{Column, Model};
use crate::types::{Bind, SqlType};

fn json_empty(value: &Json) -> bool {
    match value {
        Json::Null => true,
        Json::String(s) => s.is_empty(),
        Json::Array(a) => a.is_empty(),
        Json::Object(o) => o.is_empty(),
        Json::Bool(_) | Json::Number(_) => false,
    }
}

/// Rails `attribute_present?`: not NULL and not an empty string, document, byte string or array.
fn bind_present(bind: &Bind) -> bool {
    match bind {
        Bind::Null(_) | Bind::Unencodable(_) | Bind::Held(_) => false,
        Bind::Text(s) => !s.is_empty(),
        Bind::Bytes(b) => !b.is_empty(),
        Bind::Json(v) => !json_empty(v),
        Bind::Array(_, items) | Bind::Row(items) => !items.is_empty(),
        _ => true,
    }
}

/// Rails `attr?` (`query_attribute`): a boolean is itself, a number is non-zero, anything else is
/// present and not blank.
fn bind_predicate(bind: &Bind) -> bool {
    match bind {
        Bind::Null(_) | Bind::Unencodable(_) | Bind::Held(_) => false,
        Bind::Bool(b) => *b,
        Bind::I16(n) => *n != 0,
        Bind::I32(n) => *n != 0,
        Bind::I64(n) => *n != 0,
        Bind::F32(n) => *n != 0.0,
        Bind::F64(n) => *n != 0.0,
        Bind::Decimal(d) => !d.is_zero(),
        Bind::Numeric(s) => s.bytes().any(|b| matches!(b, b'1'..=b'9')),
        Bind::Text(s) | Bind::Xml(s) => !s.trim().is_empty(),
        Bind::Bytes(b) => !b.is_empty(),
        Bind::Json(v) => match v {
            Json::Bool(b) => *b,
            Json::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
            Json::String(s) => !s.trim().is_empty(),
            other => !json_empty(other),
        },
        Bind::Array(_, items) | Bind::Row(items) => !items.is_empty(),
        _ => true,
    }
}

/// A value an attribute predicate can be asked about: every column type and `Option` of one.
pub trait Attribute {
    /// Rails `attribute_present?`: the value is not NULL and not empty (`false` and `0` are present).
    fn present(&self) -> bool;
    /// Rails `attr?`: `false` for NULL, `false`, zero and a blank string, `true` otherwise.
    fn predicate(&self) -> bool;
}

impl<T: SqlType> Attribute for T {
    fn present(&self) -> bool {
        bind_present(&self.to_bind())
    }
    fn predicate(&self) -> bool {
        bind_predicate(&self.to_bind())
    }
}

impl<T: SqlType> Attribute for Option<T> {
    fn present(&self) -> bool {
        self.as_ref().is_some_and(Attribute::present)
    }
    fn predicate(&self) -> bool {
        self.as_ref().is_some_and(Attribute::predicate)
    }
}

/// `row.present(Topic::title)` and `row.predicate(Topic::title)` on any record.
pub trait Attributes: Model {
    /// Rails `attribute_present?(:title)`.
    fn present<C: Column<Model = Self>>(&self, column: C) -> bool {
        crate::write::dirty::attribute::<Self, C>(self, column).present()
    }
    /// Rails `title?`.
    fn predicate<C: Column<Model = Self>>(&self, column: C) -> bool {
        crate::write::dirty::attribute::<Self, C>(self, column).predicate()
    }
}

impl<M: Model> Attributes for M {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_and_zero() {
        assert!(!Some(String::new()).present());
        assert!("  ".to_owned().present());
        assert!(!"  ".to_owned().predicate());
        assert!(false.present());
        assert!(!false.predicate());
        assert!(0_i32.present());
        assert!(!0_i32.predicate());
        assert!(!None::<i32>.present());
    }
}
