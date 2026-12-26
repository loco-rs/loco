//! loco-orm's error values in the shapes the recorder gives Rails' (symbols as `{"__sym": ..}`, symbol
//! keys with a leading colon).

use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::types::Bind;
use loco_orm::write::Built;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

/// A Ruby symbol.
pub fn sym(name: &str) -> Value {
    json!({ "__sym": name })
}

/// A Ruby hash with symbol keys.
pub fn hash(map: Map<String, Value>) -> Value {
    map.into_iter().map(|(k, v)| (format!(":{k}"), v)).collect()
}

/// A hash of options; the texts of those named in `symbols` are symbols in Ruby.
pub fn options(map: Map<String, Value>, symbols: &[&str]) -> Value {
    hash(
        map.into_iter()
            .map(|(name, value)| {
                let value = match &value {
                    Value::String(text) if symbols.contains(&name.as_str()) => sym(text),
                    _ => value,
                };
                (name, value)
            })
            .collect(),
    )
}

/// The details of one failure: its `error` is a symbol unless the message is the caller's own.
pub fn details(kind: &ErrorKind, map: Map<String, Value>, symbols: &[&str]) -> Value {
    let error: &[&str] = if *kind == ErrorKind::Custom {
        &[]
    } else {
        &["error"]
    };
    options(map, &[error, symbols].concat())
}

/// `errors.details`.
pub fn all_details(errors: &ValidationErrors) -> Value {
    let kinds = errors.group_by_attribute();
    let lists = errors.details_json().into_iter().zip(&kinds);
    hash(
        lists
            .map(|((name, list), (_, objects))| {
                let list = list.as_array().unwrap().iter().zip(objects);
                let list = list.map(|(one, object)| {
                    details(object.kind(), one.as_object().unwrap().clone(), &[])
                });
                (name, list.collect())
            })
            .collect(),
    )
}

/// An `ActiveModel::Errors`.
pub fn set(errors: &ValidationErrors) -> Value {
    json!({ "__errors": hash(errors.to_json()) })
}

/// An `ActiveModel::Error` of a model `M` whose attributes are named by `names`.
pub fn error<M: Model>(error: &ValidationError, names: &Messages, symbols: &[&str]) -> Value {
    json!({ "__error": {
        "class": "ActiveModel::Error",
        "attribute": error.attribute(),
        "type": sym(error.kind().code()),
        "options": options(error.options(), symbols),
        "message": error.message(),
        "full_message": names.full_message_at::<M>(error.attribute(), &error.message()),
    }})
}

/// Rails answers `nil`, loco-orm an empty list, when nothing was deleted.
pub fn or_nil(messages: Vec<String>) -> Option<Vec<String>> {
    (!messages.is_empty()).then_some(messages)
}

/// A value of a column.
pub fn bind(value: &Bind) -> Value {
    match value {
        Bind::Null(_) => Value::Null,
        Bind::Text(text) => json!(text),
        Bind::I64(number) => json!(number),
        other => panic!("no recorded value has this type: {other:?}"),
    }
}

/// A list of them.
pub fn binds(values: Vec<Bind>) -> Vec<Value> {
    values.iter().map(bind).collect()
}

/// An unsaved record, as the recorder shows an object of a class with attributes.
pub fn object<M: Model>(built: &Built<M>) -> Value {
    let set = built.__set_values().iter();
    let attributes: Value = set
        .map(|(name, value)| ((*name).to_owned(), bind(value)))
        .collect();
    json!({ "__model": M::model_name().name, "attributes": attributes })
}
