//! Ruby `Hash` values (a grouped calculation, `index_by`, `group_by`) in the
//! oracle's JSON form.
//!
//! The recorder writes each non-String key as `key.inspect`: `nil` is `"nil"`, `1`
//! is `"1"` and `[1, 2]` is `"[1, 2]"`. A key that serialises to a String is kept.

use crate::ser::Ser;
use serde_json::{Map, Value};

/// The object Rails would record for a hash with these pairs.
#[must_use]
pub fn map<K: Ser, V: Ser>(pairs: impl IntoIterator<Item = (K, V)>) -> Value {
    let mut out = Map::new();
    for (k, v) in pairs {
        let key = match k.ser() {
            Value::String(s) => s,
            other => inspect(&other),
        };
        out.insert(key, v.ser());
    }
    Value::Object(out)
}

/// `Object#inspect` for the JSON shapes a key can have.
fn inspect(v: &Value) -> String {
    match v {
        Value::Null => "nil".to_owned(),
        Value::String(s) => format!("{s:?}"),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(inspect).collect();
            format!("[{}]", parts.join(", "))
        }
        other => other.to_string(),
    }
}
