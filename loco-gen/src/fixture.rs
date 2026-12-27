//! The rows `generate model` writes to `tests/fixtures/<table>.yml`, as Rails'
//! model generator does: `one` and `two`, with a value for every column.
//!
//! Every test loads them, so they must go in next to what the generated
//! request tests create: no value is one of [`crate::scaffold`]'s samples.

use serde_json::{json, Value};

use crate::{
    column::{Column, ColumnKind, ScalarType},
    inflect::table_name,
    RRgen,
};

const LABELS: [&str; 2] = ["one", "two"];

/// The template vars: `rows`, each a `label` and its `values`, or, when a
/// required column has no value to invent, `missing` with the names of those.
pub fn vars(rrgen: &RRgen, columns: &[Column]) -> Value {
    let mut missing: Vec<&str> = Vec::new();
    let mut rows = Vec::new();
    for (row, label) in LABELS.iter().enumerate() {
        let mut values = Vec::new();
        for col in columns {
            match value(rrgen, col, row) {
                Some((key, value)) => values.push(json!({"key": yaml_key(key), "value": value})),
                None if !col.nullable && !missing.contains(&col.name.as_str()) => {
                    missing.push(&col.name);
                }
                None => {}
            }
        }
        rows.push(json!({"label": label, "values": values}));
    }
    json!({"rows": rows, "missing": missing})
}

/// `null`, `true` and `false` are values to YAML, not names.
fn yaml_key(key: String) -> String {
    if ["null", "true", "false"].contains(&key.as_str()) {
        format!("\"{key}\"")
    } else {
        key
    }
}

/// The key and the YAML value of `col` in one row, or `None` when there is
/// none to invent: a reference to a table without fixtures, or a unique
/// column with too few values to choose from.
fn value(rrgen: &RRgen, col: &Column, row: usize) -> Option<(String, String)> {
    let value = match &col.kind {
        ColumnKind::Scalar(scalar) => scalar_value(scalar, col.unique, row)?,
        // Two rows, and the one a request test makes, would share the value.
        ColumnKind::Array(_) | ColumnKind::Reference { .. } if col.unique => return None,
        ColumnKind::Array(_) => "[]".to_string(),
        ColumnKind::Reference { target, fk_field } => {
            // A label goes under the key's name without `_id`.
            let relation = match fk_field {
                Some(fk) => fk.strip_suffix("_id")?.to_string(),
                None => col.name.clone(),
            };
            return Some((relation, label_in(rrgen, &table_name(target))?));
        }
        ColumnKind::Morph { targets } => {
            let target = targets.first()?;
            format!("{} ({target})", label_in(rrgen, &table_name(target))?)
        }
    };
    Some((col.name.clone(), value))
}

fn scalar_value(scalar: &ScalarType, unique: bool, row: usize) -> Option<String> {
    let n = row + 2;
    Some(match scalar {
        ScalarType::String
        | ScalarType::Text
        | ScalarType::Blob
        | ScalarType::VarBinary { .. }
        | ScalarType::BinaryLen { .. } => LABELS[row].to_string(),
        ScalarType::SmallInt
        | ScalarType::Int
        | ScalarType::BigInt
        | ScalarType::SmallUnsigned
        | ScalarType::Unsigned
        | ScalarType::BigUnsigned => n.to_string(),
        ScalarType::Float | ScalarType::Double => format!("{n}.5"),
        ScalarType::Decimal | ScalarType::Money => format!("\"{n}.5\""),
        // The last digit, which fits whatever the precision.
        ScalarType::DecimalLen { scale: 0, .. } => format!("\"{n}\""),
        ScalarType::DecimalLen { scale, .. } => {
            format!("\"0.{n:0>width$}\"", width = *scale as usize)
        }
        ScalarType::Date => format!("2024-03-0{n}"),
        ScalarType::Time => format!("\"0{n}:30:00\""),
        ScalarType::DateTime => format!("\"2024-03-0{n}T12:30:00\""),
        ScalarType::DateTimeTz => format!("\"2024-03-0{n}T12:30:00Z\""),
        ScalarType::Uuid => format!("5f0c1c1e-4d5b-4a8e-9d3c-00000000000{n}"),
        ScalarType::Bool | ScalarType::Enum { .. } | ScalarType::Json | ScalarType::Jsonb
            if unique =>
        {
            return None;
        }
        ScalarType::Bool => (row == 0).to_string(),
        // Quoted: a variant such as `null` is a word to YAML.
        ScalarType::Enum { values } => json!(values.get(row % values.len().max(1))?).to_string(),
        ScalarType::Json | ScalarType::Jsonb => "{}".to_string(),
    })
}

/// The first label of a table's fixture file.
fn label_in(rrgen: &RRgen, table: &str) -> Option<String> {
    let file = rrgen.read(&format!("tests/fixtures/{table}.yml"))?;
    file.lines().find_map(|line| {
        let (label, _) = line.split_once(':')?;
        (!label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .then(|| label.to_string())
    })
}
