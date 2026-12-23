//! `Ser` impls for types of other crates (D268).
//!
//! The orphan rule lets only the crate that owns `Ser` (`loco-orm-conformance-core`) implement it for a
//! `loco_orm` type, so these live here and not in the model layer that uses them. A new
//! `impl Ser for <foreign type>` goes here too.

use crate::ser::Ser;
use loco_orm::error::ErrorKind;
use loco_orm::Isolation;
use serde_json::{json, Value};

/// `error.inner_error`, an `ActiveModel::Error`: what its `==` compares, as the oracle records it. `base` is the
/// child it is about, which Rails' error holds and [`loco_orm::InnerError`] does not.
///
/// # Panics
/// On an [`ErrorKind`] no recorded nested error has.
#[must_use]
pub fn inner_error(error: &loco_orm::InnerError<'_>, base: &Value) -> Value {
    let options = match error.kind {
        ErrorKind::Blank => json!({}),
        ErrorKind::NotANumber { value } => json!({ ":value": value }),
        other => panic!("inner_error: the options of {other:?} are not spelled yet"),
    };
    let code = json!({ "__sym": error.kind.code() });
    json!({
        "__object": "ActiveModel::Error",
        "ivars": {
            "@base": base,
            "@attribute": { "__sym": error.attribute },
            "@raw_type": code,
            "@type": code,
            "@options": options,
        }
    })
}

impl<T: Ser> Ser for loco_orm::Readonly<T> {
    fn ser(&self) -> Value {
        self.__row().ser()
    }
}

impl Ser for loco_orm::AggregateInfo {
    fn ser(&self) -> Value {
        json!({
            "__aggregate": self.name,
            "class": self.class,
            "allow_nil": self.allow_nil,
            "mapping": self
                .mapping
                .iter()
                .map(|(column, attribute)| json!([column.name(), attribute]))
                .collect::<Vec<_>>(),
        })
    }
}

/// `:read_committed`, `:repeatable_read`, ..: a level is a symbol in the trace.
impl Ser for Isolation {
    fn ser(&self) -> Value {
        let name = match self {
            Self::ReadUncommitted => "read_uncommitted",
            Self::ReadCommitted => "read_committed",
            Self::RepeatableRead => "repeatable_read",
            Self::Serializable => "serializable",
        };
        json!({ "__sym": name })
    }
}
