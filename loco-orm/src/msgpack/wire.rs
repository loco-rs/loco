//! Record wire formats: a `#[model(wire)]` record written to and read from Rails' own formats.
//!
//! - [`RailsYaml`]: `YAML.dump(record)` of Active Record 7+ (`active_record_yaml_version: 2`): a `!ruby/object:Model`
//!   document with `concise_attributes` (a name and the value before type cast for each column) and `new_record`.
//!   The Rails 6 era version-1 format (`attributes` and `raw_attributes` hashes) is read too; older formats are refused.
//! - [`MessagePackRecord`]: `ActiveRecord::MessagePack`: the record is `MessagePack` extension type 120, a time of day is
//!   extension 118 and a binary value is extension 119.
//!
//! A record is rebuilt from its named column values, so the model needs `#[model(wire)]`. The relations a query
//! loaded go with it in `MessagePack`, as Rails' cached associations do.

use std::fmt::Write as _;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

use crate::error::{Error, Result};
use crate::load::{
    Cardinality, CollectionMark, CountName, Include, Inverse, JoinedNested, Load, LoadSet,
    LooseMark, NPlusOneMark, Relation, Seeded, StrictMark, WireRow, WithCount,
};
use crate::model::Model;
use crate::query::Partial;
use crate::raw::WithValues;
use crate::types::{Bind, Date, Decimal, LogicalType, NaiveDateTime, Time, Timestamp, Uuid};
use crate::write::tracked::Tracked;
use crate::write::unsaved::Unsaved;

/// The `MessagePack` extension types Rails registers (`ActiveRecord::MessagePack::Extensions`).
pub const EXT_TIME_OF_DAY: i8 = 118;
/// `ActiveModel::Type::Binary::Data`.
pub const EXT_BINARY: i8 = 119;
/// `ActiveRecord::Base`.
pub const EXT_RECORD: i8 = 120;

const DATETIME: &str = "%Y-%m-%d %H:%M:%S%.f";

/// A column value in a wire format.
#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    /// A time of day (`HH:MM:SS.ffffff`).
    TimeOfDay(String),
}

fn unsupported(what: &str) -> Error {
    Error::Configuration(format!("the wire formats cannot carry {what}"))
}

fn cell_of(bind: &Bind) -> Result<Cell> {
    Ok(match bind {
        Bind::Null(_) => Cell::Nil,
        Bind::Bool(b) => Cell::Bool(*b),
        Bind::I16(n) => Cell::Int(i64::from(*n)),
        Bind::I32(n) => Cell::Int(i64::from(*n)),
        Bind::I64(n) => Cell::Int(*n),
        Bind::F32(n) => Cell::Float(f64::from(*n)),
        Bind::F64(n) => Cell::Float(*n),
        Bind::Text(t) | Bind::Numeric(t) => Cell::Text(t.clone()),
        Bind::Bytes(b) => Cell::Bytes(b.clone()),
        Bind::Uuid(u) => Cell::Text(u.to_string()),
        Bind::Decimal(d) => Cell::Text(d.to_string()),
        Bind::Json(v) => Cell::Text(v.to_string()),
        Bind::Pg(kind, held) if pg_bind(*kind, held.message()).is_some() => {
            Cell::Text(held.message().to_owned())
        }
        other => return moment_cell(other),
    })
}

/// A value of a PostgreSQL type read from the text the database has for it. Rails writes that text into the document.
/// `None` for a kind whose text is not read, such as an interval's.
fn pg_bind(kind: crate::pg_value::PgKind, text: &str) -> Option<Bind> {
    crate::pg_value::literal_bind(kind, text, crate::exec::DefaultTimezone::Utc)
}

/// A date or time as the text Rails stores it.
fn moment_cell(bind: &Bind) -> Result<Cell> {
    Ok(match bind {
        Bind::Timestamp(t) => Cell::Text(t.naive_utc().format(DATETIME).to_string()),
        Bind::NaiveDateTime(t) => Cell::Text(t.format(DATETIME).to_string()),
        Bind::Date(d) => Cell::Text(d.format("%Y-%m-%d").to_string()),
        Bind::Time(t) => Cell::TimeOfDay(t.format("%H:%M:%S%.f").to_string()),
        _ => return Err(unsupported("this column type")),
    })
}

fn text_of(cell: &Cell) -> Option<String> {
    match cell {
        Cell::Text(t) | Cell::TimeOfDay(t) => Some(t.clone()),
        Cell::Int(n) => Some(n.to_string()),
        Cell::Float(n) => Some(n.to_string()),
        Cell::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn bind_of(logical: LogicalType, cell: &Cell) -> Result<Bind> {
    if matches!(cell, Cell::Nil) {
        return Ok(Bind::Null(logical));
    }
    let bad = || Error::Configuration(format!("a value of the document is not a {logical:?}"));
    let text = text_of(cell);
    if let Some(bind) = scalar_bind(logical, cell, &text, &bad) {
        return bind;
    }
    if let Some(bind) = moment_bind(logical, &text, &bad) {
        return bind;
    }
    if let LogicalType::Pg(kind) = logical {
        return text.and_then(|t| pg_bind(kind, &t)).ok_or_else(bad);
    }
    Err(unsupported("this column type"))
}

/// A boolean, number, text or byte string; `None` for another logical type.
#[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
#[allow(clippy::ref_option, reason = "callers hold `&Option<T>`")]
fn scalar_bind(
    logical: LogicalType,
    cell: &Cell,
    text: &Option<String>,
    bad: &dyn Fn() -> Error,
) -> Option<Result<Bind>> {
    Some(match logical {
        LogicalType::Bool => match cell {
            Cell::Bool(b) => Ok(Bind::Bool(*b)),
            Cell::Int(n) => Ok(Bind::Bool(*n != 0)),
            _ => match text.as_deref() {
                Some("1" | "t" | "true") => Ok(Bind::Bool(true)),
                Some("0" | "f" | "false") => Ok(Bind::Bool(false)),
                _ => Err(bad()),
            },
        },
        LogicalType::SmallInt => int(cell, text)
            .and_then(|n| i16::try_from(n).ok())
            .map(Bind::I16)
            .ok_or_else(bad),
        LogicalType::Integer => int(cell, text)
            .and_then(|n| i32::try_from(n).ok())
            .map(Bind::I32)
            .ok_or_else(bad),
        LogicalType::BigInt => int(cell, text).map(Bind::I64).ok_or_else(bad),
        LogicalType::Real => float(cell, text)
            .map(|f| Bind::F32(f as f32))
            .ok_or_else(bad),
        LogicalType::Double => float(cell, text).map(Bind::F64).ok_or_else(bad),
        LogicalType::Text => text.clone().map(Bind::Text).ok_or_else(bad),
        LogicalType::Bytes => match cell {
            Cell::Bytes(b) => Ok(Bind::Bytes(b.clone())),
            _ => text
                .clone()
                .map(|t| Bind::Bytes(t.into_bytes()))
                .ok_or_else(bad),
        },
        _ => return None,
    })
}

/// A date, time, uuid, decimal or JSON value read from its text; `None` for another logical type.
#[allow(clippy::ref_option, reason = "callers hold `&Option<T>`")]
fn moment_bind(
    logical: LogicalType,
    text: &Option<String>,
    bad: &dyn Fn() -> Error,
) -> Option<Result<Bind>> {
    let text = || text.clone().ok_or_else(bad);
    Some(match logical {
        LogicalType::Timestamp => text().and_then(|t| {
            datetime(&t)
                .map(|d| Bind::Timestamp(d.and_utc()))
                .ok_or_else(bad)
        }),
        LogicalType::NaiveDateTime => {
            text().and_then(|t| datetime(&t).map(Bind::NaiveDateTime).ok_or_else(bad))
        }
        LogicalType::Date => text().and_then(|t| {
            Date::parse_from_str(&t, "%Y-%m-%d")
                .map(Bind::Date)
                .map_err(|_| bad())
        }),
        LogicalType::Time => text().and_then(|t| {
            // Rails stores a time of day on 2000-01-01.
            let t = t.trim_end_matches('Z').trim_end();
            let t = t.rsplit(' ').next().unwrap_or(t);
            Time::parse_from_str(t, "%H:%M:%S%.f")
                .map(Bind::Time)
                .map_err(|_| bad())
        }),
        LogicalType::Uuid => {
            text().and_then(|t| t.parse::<Uuid>().map(Bind::Uuid).map_err(|_| bad()))
        }
        LogicalType::Decimal => {
            text().and_then(|t| t.parse::<Decimal>().map(Bind::Decimal).map_err(|_| bad()))
        }
        LogicalType::Json => {
            text().and_then(|t| serde_json::from_str(&t).map(Bind::Json).map_err(|_| bad()))
        }
        _ => return None,
    })
}

#[allow(clippy::ref_option, reason = "callers hold `&Option<T>`")]
fn int(cell: &Cell, text: &Option<String>) -> Option<i64> {
    match cell {
        Cell::Int(n) => Some(*n),
        _ => text.as_deref().and_then(|t| t.parse().ok()),
    }
}

#[allow(clippy::cast_precision_loss, reason = "f64 rounding is the semantics")]
#[allow(clippy::ref_option, reason = "callers hold `&Option<T>`")]
fn float(cell: &Cell, text: &Option<String>) -> Option<f64> {
    match cell {
        Cell::Float(n) => Some(*n),
        Cell::Int(n) => Some(*n as f64),
        _ => text.as_deref().and_then(|t| t.parse().ok()),
    }
}

fn datetime(text: &str) -> Option<NaiveDateTime> {
    let text = text.trim_end_matches('Z').trim_end();
    NaiveDateTime::parse_from_str(text, DATETIME)
        .ok()
        .or_else(|| text.parse::<Timestamp>().ok().map(|t| t.naive_utc()))
}

/// The record rebuilt from `(column, cell)` pairs; a column the pairs lack is a decode error.
fn record_of<M: Model>(pairs: &[(String, Cell)]) -> Result<M> {
    let failure: std::cell::RefCell<Option<Error>> = std::cell::RefCell::new(None);
    let record = M::__from_named(&|name| {
        let column = crate::model::column_info(M::COLUMNS, name)?;
        let cell = pairs
            .iter()
            .find(|(n, _)| n == name)
            .map_or(&Cell::Nil, |(_, c)| c);
        match bind_of(column.logical, cell) {
            Ok(bind) => Some(bind),
            Err(e) => {
                *failure.borrow_mut() = Some(e);
                None
            }
        }
    });
    match failure.into_inner() {
        Some(e) => Err(e),
        None => record,
    }
}

fn cells_of<M: Model>(record: &M) -> Result<Vec<(&'static str, Cell)>> {
    M::COLUMNS
        .iter()
        .zip(record.__binds())
        .map(|(column, bind)| Ok((column.name, cell_of(&bind)?)))
        .collect()
}

// ---- Rails' YAML ------------------------------------------------------------------------------

/// What a document holds: the values, and what they were before they were assigned.
struct Document {
    pairs: Vec<(String, Cell)>,
    original: Vec<(String, Cell)>,
    new_record: bool,
}

/// The document of the column values `binds`, assigned over `base` where they differ.
fn document<M: Model>(binds: &[Bind], base: &[Bind], new_record: bool) -> Result<String> {
    let mut out = document_head::<M>();
    for ((column, bind), was) in M::COLUMNS.iter().zip(binds).zip(base) {
        let same = crate::write::same_value(crate::facts::facts::<M>(), column.name, bind, was);
        let was = if same {
            Loaded::Same
        } else {
            Loaded::With(scalar(was)?)
        };
        attribute_lines(&mut out, column.name, scalar(bind)?, &was);
    }
    document_end(&mut out, new_record);
    Ok(out)
}

fn document_head<M: Model>() -> String {
    format!("--- !ruby/object:{}\nconcise_attributes:\n", M::NAME)
}

fn document_end(out: &mut String, new_record: bool) {
    let _ = write!(
        out,
        "new_record: {new_record}\nactive_record_yaml_version: {}\n",
        RailsYaml::VERSION
    );
}

/// What an attribute was loaded with.
enum Loaded {
    /// The value it has.
    Same,
    /// Another one; it was assigned since.
    With(Option<String>),
}

/// The attribute `name` that holds `now`.
fn attribute_lines(out: &mut String, name: &str, now: Option<String>, was: &Loaded) {
    let kind = match was {
        Loaded::Same => "FromDatabase",
        Loaded::With(_) => "FromUser",
    };
    let _ = writeln!(
        out,
        "- !ruby/object:ActiveModel::Attribute::{kind}\n  name: {name}"
    );
    if let Some(value) = now {
        let _ = writeln!(out, "  value_before_type_cast: {value}");
    }
    if let Loaded::With(was) = was {
        let _ = writeln!(
            out,
            "  original_attribute: !ruby/object:ActiveModel::Attribute::FromDatabase\n    name: {name}"
        );
        if let Some(value) = was {
            let _ = writeln!(out, "    value_before_type_cast: {value}");
        }
    }
}

/// A value beside the model's columns, from its JSON form.
fn extra_cell(value: &serde_json::Value) -> Result<Cell> {
    Ok(match value {
        serde_json::Value::Null => Cell::Nil,
        serde_json::Value::Bool(b) => Cell::Bool(*b),
        serde_json::Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(n), _) => Cell::Int(n),
            (None, Some(n)) => Cell::Float(n),
            (None, None) => return Err(unsupported("this number")),
        },
        serde_json::Value::String(text) => Cell::Text(text.clone()),
        _ => return Err(unsupported("a list or an object beside the columns")),
    })
}

fn cell_json(cell: &Cell) -> serde_json::Value {
    match cell {
        Cell::Nil => serde_json::Value::Null,
        Cell::Bool(b) => (*b).into(),
        Cell::Int(n) => (*n).into(),
        Cell::Float(n) => (*n).into(),
        Cell::Text(t) | Cell::TimeOfDay(t) => t.as_str().into(),
        Cell::Bytes(b) => b.as_slice().into(),
    }
}

/// A value as a YAML scalar, `None` for NULL.
fn scalar(bind: &Bind) -> Result<Option<String>> {
    Ok(cell_scalar(&cell_of(bind)?))
}

fn cell_scalar(cell: &Cell) -> Option<String> {
    match cell {
        Cell::Nil => None,
        Cell::Bool(b) => Some(i64::from(*b).to_string()),
        Cell::Int(n) => Some(n.to_string()),
        Cell::Float(n) => Some(n.to_string()),
        Cell::Text(t) | Cell::TimeOfDay(t) => Some(yaml_scalar(t)),
        Cell::Bytes(b) => Some(match std::str::from_utf8(b) {
            Ok(text) => yaml_scalar(text),
            Err(_) => format!("!binary '{}'", STANDARD.encode(b)),
        }),
    }
}

/// The column values the pairs hold, in column order.
fn binds_of<M: Model>(pairs: &[(String, Cell)]) -> Result<Vec<Bind>> {
    let cell = |name| {
        let found = pairs.iter().find(|(n, _)| n == name);
        found.map_or(&Cell::Nil, |(_, cell)| cell)
    };
    (M::COLUMNS.iter())
        .map(|column| bind_of(column.logical, cell(column.name)))
        .collect()
}

/// Rails' YAML text of a record (`active_record_yaml_version: 2`).
pub struct RailsYaml;

impl RailsYaml {
    /// The `active_record_yaml_version` this writes.
    pub const VERSION: u64 = 2;

    /// `YAML.dump(record)`.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump<M: Model>(record: &M) -> Result<String> {
        Self::dump_binds::<M>(&record.__binds(), false)
    }

    /// The YAML of column values in column order (`new_record` is true for a record not yet saved).
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_binds<M: Model>(binds: &[Bind], new_record: bool) -> Result<String> {
        document::<M>(binds, binds, new_record)
    }

    /// `YAML.dump(record)` of a record with changes: each changed column has its value and the one it was
    /// loaded with, so [`load_tracked`](Self::load_tracked) answers the same `changes`.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_tracked<M: Model>(record: &Tracked<M>) -> Result<String> {
        document::<M>(&record.__binds(), &record.original().__binds(), false)
    }

    /// The record of [`dump_tracked`](Self::dump_tracked), with its changes.
    ///
    /// # Errors
    /// As [`load`](Self::load), and for the document of a record that was never saved.
    pub fn load_tracked<M: Model>(text: &str) -> Result<Tracked<M>> {
        let document = Self::document(text)?;
        if document.new_record {
            return Err(new_record_refused());
        }
        Ok(Tracked::changed_from(
            record_of(&document.original)?,
            record_of(&document.pairs)?,
        ))
    }

    /// `YAML.dump(Model.new(..))`: a record that is not saved.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_unsaved<M: Model>(record: &Unsaved<M>) -> Result<String> {
        let (binds, base) = record.columns();
        document::<M>(binds, base, true)
    }

    /// The new record of [`dump_unsaved`](Self::dump_unsaved): still not saved.
    ///
    /// # Errors
    /// As [`load`](Self::load), and for the document of a stored record.
    pub fn load_unsaved<M: Model>(text: &str) -> Result<Unsaved<M>> {
        let document = Self::document(text)?;
        if !document.new_record {
            return Err(Error::Configuration(
                "the YAML holds a stored record: read it with `RailsYaml::load`".to_owned(),
            ));
        }
        Ok(Unsaved::of_columns(
            binds_of::<M>(&document.pairs)?,
            binds_of::<M>(&document.original)?,
        ))
    }

    /// `YAML.unsafe_load(text)` of a record dumped by Active Record 6.0 (the `attributes` format) or 7+.
    ///
    /// # Errors
    /// `Error::Configuration` (Rails' `RuntimeError`) with the message `Active Record doesn't know how to load YAML with this format.` for a
    /// document of another version.
    pub fn load<M: Model>(text: &str) -> Result<M> {
        record_of::<M>(&Self::document(text)?.pairs)
    }

    /// The column values (in column order) a document holds, for a record that is not saved and so is not a model value.
    pub fn load_binds<M: Model>(text: &str) -> Result<Vec<Bind>> {
        binds_of::<M>(&Self::document(text)?.pairs)
    }

    /// `YAML.dump` of a list of records, such as the rows of a query (Rails `[Topic.all].to_yaml`).
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_list<'a, M: Model>(records: impl IntoIterator<Item = &'a M>) -> Result<String> {
        let mut out = String::from("---");
        for record in records {
            let document = Self::dump(record)?;
            let lines = document.strip_prefix("--- ").unwrap_or(&document).lines();
            for (at, line) in lines.enumerate() {
                let start = if at == 0 { "- " } else { "  " };
                let _ = write!(out, "\n{start}{line}");
            }
        }
        out.push_str(if out == "---" { " []\n" } else { "\n" });
        Ok(out)
    }

    /// The records of [`dump_list`](Self::dump_list).
    ///
    /// # Errors
    /// As [`load`](Self::load).
    pub fn load_list<M: Model>(text: &str) -> Result<Vec<M>> {
        let list: serde_yaml::Value = serde_yaml::from_str(text).map_err(|_| refused())?;
        let list = untag(&list).as_sequence().ok_or_else(refused)?;
        list.iter()
            .map(|item| record_of::<M>(&Self::document_of(item)?.pairs))
            .collect()
    }

    /// `YAML.dump` of a record that was loaded with some of its columns
    /// (`Topic::query().select_partial(Topic::title)`): the document has those attributes only.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_partial<M: Model>(record: &Partial<M>) -> Result<String> {
        let mut out = document_head::<M>();
        for (name, bind) in record.cells() {
            let value = bind.as_ref().map(scalar).transpose()?.flatten();
            attribute_lines(&mut out, name, value, &Loaded::Same);
        }
        document_end(&mut out, false);
        Ok(out)
    }

    /// The record of [`dump_partial`](Self::dump_partial): it has the columns the document has.
    ///
    /// # Errors
    /// As [`load`](Self::load), and for the document of a record that was never saved.
    pub fn load_partial<M: Model>(text: &str) -> Result<Partial<M>> {
        let document = Self::document(text)?;
        if document.new_record {
            return Err(new_record_refused());
        }
        let mut cells = Vec::with_capacity(document.pairs.len());
        for (name, cell) in &document.pairs {
            if let Some(column) = crate::model::column_info(M::COLUMNS, name) {
                let bind = bind_of(column.logical, cell)?;
                cells.push((
                    column.name,
                    (!matches!(bind, Bind::Null(_))).then_some(bind),
                ));
            }
        }
        Ok(Partial::of_cells(cells))
    }

    /// `YAML.dump` of a record with values beside its columns (`authors.*, count(posts.id) AS posts_count`): the
    /// fields of the values struct follow the model's columns.
    ///
    /// # Errors
    /// `Error::Configuration` for a type the format cannot carry, and for values that are no struct.
    pub fn dump_with_values<M: Model, V: serde::Serialize>(
        row: &WithValues<M, V>,
    ) -> Result<String> {
        let mut out = document_head::<M>();
        for (column, bind) in M::COLUMNS.iter().zip(row.model.__binds()) {
            attribute_lines(&mut out, column.name, scalar(&bind)?, &Loaded::Same);
        }
        let values = serde_json::to_value(&row.values)
            .map_err(|error| Error::Configuration(error.to_string()))?;
        let values = values
            .as_object()
            .ok_or_else(|| unsupported("values without names: use a struct"))?;
        for (name, value) in values {
            attribute_lines(
                &mut out,
                name,
                cell_scalar(&extra_cell(value)?),
                &Loaded::Same,
            );
        }
        document_end(&mut out, false);
        Ok(out)
    }

    /// The record of [`dump_with_values`](Self::dump_with_values), with its values.
    ///
    /// # Errors
    /// As [`load`](Self::load), and for values that are not those of `V`.
    pub fn load_with_values<M: Model, V: serde::de::DeserializeOwned>(
        text: &str,
    ) -> Result<WithValues<M, V>> {
        let pairs = Self::document(text)?.pairs;
        let beside = (pairs.iter())
            .filter(|(name, _)| crate::model::column_index(M::COLUMNS, name).is_none())
            .map(|(name, cell)| (name.clone(), cell_json(cell)))
            .collect();
        let values = serde_json::from_value(serde_json::Value::Object(beside))
            .map_err(|error| Error::Configuration(error.to_string()))?;
        Ok(WithValues {
            model: record_of(&pairs)?,
            values,
        })
    }

    fn document(text: &str) -> Result<Document> {
        Self::document_of(&serde_yaml::from_str(text).map_err(|_| refused())?)
    }

    fn document_of(doc: &serde_yaml::Value) -> Result<Document> {
        let refuse = refused;
        let map = untag(doc).as_mapping().ok_or_else(refuse)?;
        let get = |key: &str| map.get(serde_yaml::Value::from(key)).map(untag);
        let mut pairs: Vec<(String, Cell)> = Vec::new();
        let mut original: Vec<(String, Cell)> = Vec::new();
        match get("active_record_yaml_version").and_then(serde_yaml::Value::as_u64) {
            Some(2) => {
                let list = get("concise_attributes")
                    .and_then(serde_yaml::Value::as_sequence)
                    .ok_or_else(refuse)?;
                for item in list {
                    let attr = untag(item).as_mapping().ok_or_else(refuse)?;
                    let name = attr
                        .get(serde_yaml::Value::from("name"))
                        .and_then(serde_yaml::Value::as_str)
                        .ok_or_else(refuse)?;
                    let cell = |attr: &serde_yaml::Mapping| {
                        attr.get(serde_yaml::Value::from("value_before_type_cast"))
                            .map_or(Cell::Nil, yaml_cell)
                    };
                    // `FromUser`: assigned over the attribute it was loaded with.
                    let was = attr
                        .get(serde_yaml::Value::from("original_attribute"))
                        .and_then(|was| untag(was).as_mapping());
                    original.push((name.to_owned(), cell(was.unwrap_or(attr))));
                    pairs.push((name.to_owned(), cell(attr)));
                }
            }
            // Version 1 (Rails 6.0): the values before type cast in `raw_attributes`.
            Some(1) => {
                let attrs = get("raw_attributes")
                    .or_else(|| get("attributes"))
                    .and_then(serde_yaml::Value::as_mapping)
                    .ok_or_else(refuse)?;
                for (k, v) in attrs {
                    if let Some(name) = k.as_str() {
                        pairs.push((name.to_owned(), yaml_cell(v)));
                    }
                }
                original.clone_from(&pairs);
            }
            _ => return Err(refuse()),
        }
        let new_record = get("new_record").and_then(serde_yaml::Value::as_bool);
        Ok(Document {
            pairs,
            original,
            new_record: new_record.unwrap_or(false),
        })
    }
}

fn refused() -> Error {
    Error::Configuration("Active Record doesn't know how to load YAML with this format.".to_owned())
}

fn new_record_refused() -> Error {
    Error::Configuration(
        "the YAML holds a new record: read it with `RailsYaml::load_unsaved`".to_owned(),
    )
}

fn untag(v: &serde_yaml::Value) -> &serde_yaml::Value {
    match v {
        serde_yaml::Value::Tagged(t) => untag(&t.value),
        other => other,
    }
}

fn yaml_cell(v: &serde_yaml::Value) -> Cell {
    if let serde_yaml::Value::Tagged(tagged) = v
        && tagged.tag.to_string().ends_with("binary")
        && let Some(text) = tagged.value.as_str()
    {
        let text: String = text.split_whitespace().collect();
        return STANDARD.decode(text).map_or(Cell::Nil, Cell::Bytes);
    }
    match untag(v) {
        serde_yaml::Value::Bool(b) => Cell::Bool(*b),
        serde_yaml::Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Cell::Float(n.as_f64().unwrap_or(0.0)), Cell::Int),
        serde_yaml::Value::String(s) => Cell::Text(s.clone()),
        _ => Cell::Nil,
    }
}

fn yaml_scalar(text: &str) -> String {
    let shown = |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '@' | '-');
    // Plain when it reads as this very text, and not as a number, a boolean or null. Ruby reads YAML 1.1, where `Yes`,
    // `1_000` and `2014-01-01` are not texts either.
    if text.chars().all(shown)
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && matches!(serde_yaml::from_str(text), Ok(serde_yaml::Value::String(read)) if read == text)
        && !matches!(
            text.to_ascii_lowercase().as_str(),
            "yes" | "no" | "on" | "off" | "y" | "n"
        )
    {
        return text.to_owned();
    }
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}');
    if !text.chars().any(breaks) {
        return format!("'{}'", text.replace('\'', "''"));
    }
    // Single quotes fold a line break into a space, and what is not printable has to be escaped.
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if breaks(c) => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---- MessagePack ------------------------------------------------------------------------------

/// `ActiveRecord::MessagePack`: a record as `MessagePack`.
pub struct MessagePackRecord;

impl MessagePackRecord {
    /// The bytes of the record: extension 120 holding `[class, new_record, {column => value}]`, and a fourth
    /// part `{association => records}` for a row with loaded relations
    /// (`Post::query().includes(Post::author)`), as Rails' document has the cached associations.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump<T>(row: &T) -> Result<Vec<u8>>
    where
        T: WireRow,
        T::Loads: WireSet<T::Model>,
    {
        Self::dump_as(<T::Model as Model>::NAME, row)
    }

    /// [`dump`](Self::dump) under another class name (a record whose class has since been removed).
    pub fn dump_as<T>(class: &str, row: &T) -> Result<Vec<u8>>
    where
        T: WireRow,
        T::Loads: WireSet<T::Model>,
    {
        let (record, values) = row.__parts();
        let mut associations = Vec::new();
        <T::Loads as WireSet<T::Model>>::write(values, &mut associations)?;
        Ok(record_bytes(class, cells_of(record)?, false, &associations))
    }

    /// The record the bytes hold. `T` says which of the associations come with it: `Post` none of them,
    /// `post::With<(post::author,)>` the author. An association the bytes do not hold is an error.
    ///
    /// # Errors
    /// `Error::Configuration` ("the record class no longer exists", Rails `MissingClassError`) when the class is not
    /// the model's; `Error::Decode` for bytes that are not such a record.
    pub fn load<T>(bytes: &[u8]) -> Result<T>
    where
        T: WireRow,
        T::Loads: WireSet<T::Model>,
    {
        let (record, associations) = read_record::<T::Model>(bytes)?;
        let values = <T::Loads as WireSet<T::Model>>::read(&associations)?;
        Ok(T::__join(record, values))
    }

    /// The bytes of a record that is not saved (`Post::new().unsaved(&db)`).
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump_unsaved<M: Model>(record: &Unsaved<M>) -> Result<Vec<u8>> {
        let (binds, _) = record.columns();
        let cells = (M::COLUMNS.iter().zip(binds))
            .map(|(column, bind)| Ok((column.name, cell_of(bind)?)))
            .collect::<Result<_>>()?;
        Ok(record_bytes(M::NAME, cells, true, &[]))
    }

    /// The new record of [`dump_unsaved`](Self::dump_unsaved): still not saved, and unchanged, as the format holds
    /// no earlier values.
    ///
    /// # Errors
    /// As [`load`](Self::load), and for the bytes of a stored record.
    pub fn load_unsaved<M: Model>(bytes: &[u8]) -> Result<Unsaved<M>> {
        let packed = packed::<M>(bytes)?;
        if !packed.new_record {
            return Err(Error::Configuration(
                "the bytes hold a stored record: read them with `MessagePackRecord::load`"
                    .to_owned(),
            ));
        }
        let binds = binds_of::<M>(&packed.pairs)?;
        Ok(Unsaved::of_columns(binds.clone(), binds))
    }

    /// The extension types [`dump`](Self::dump) uses for `record`, sorted: Rails' `registered_types`.
    #[must_use]
    pub fn extension_types(bytes: &[u8]) -> Vec<i8> {
        let mut found = Vec::new();
        scan_ext(bytes, &mut found);
        found.sort_unstable();
        found.dedup();
        found
    }
}

fn array_header(out: &mut Vec<u8>, n: usize) {
    if n < 16 {
        out.push(0x90 | u8::try_from(n).unwrap_or(15));
    } else {
        out.push(0xdd);
        out.extend(u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes());
    }
}

/// The associations written next to a record: a name and its value's bytes.
type Associations = Vec<(String, Vec<u8>)>;

fn not_a_record(model: &'static str, message: &str) -> Error {
    Error::Decode {
        model,
        column: String::new(),
        message: message.to_owned(),
    }
}

fn record_bytes(
    class: &str,
    cells: Vec<(&'static str, Cell)>,
    new_record: bool,
    associations: &[(String, Vec<u8>)],
) -> Vec<u8> {
    let mut body = Vec::new();
    array_header(&mut body, if associations.is_empty() { 3 } else { 4 });
    str_bytes(&mut body, class);
    body.push(if new_record { 0xc3 } else { 0xc2 });
    map_header(&mut body, cells.len());
    for (name, cell) in cells {
        str_bytes(&mut body, name);
        write_cell(&mut body, &cell);
    }
    if !associations.is_empty() {
        map_header(&mut body, associations.len());
        for (name, value) in associations {
            str_bytes(&mut body, name);
            body.extend(value);
        }
    }
    let mut out = Vec::new();
    ext(&mut out, EXT_RECORD, &body);
    out
}

/// What the bytes of a record hold.
struct Packed {
    pairs: Vec<(String, Cell)>,
    new_record: bool,
    associations: Associations,
}

fn read_record<M: Model>(bytes: &[u8]) -> Result<(M, Associations)> {
    let packed = packed::<M>(bytes)?;
    if packed.new_record {
        return Err(Error::Configuration(
            "the bytes hold a new record: read them with `MessagePackRecord::load_unsaved`"
                .to_owned(),
        ));
    }
    Ok((record_of(&packed.pairs)?, packed.associations))
}

fn packed<M: Model>(bytes: &[u8]) -> Result<Packed> {
    let bad = |m: &str| not_a_record(M::NAME, m);
    let mut r = Reader { bytes, at: 0 };
    let (kind, body) = r.ext().ok_or_else(|| bad("not a MessagePack extension"))?;
    if kind != EXT_RECORD {
        return Err(bad("not a record"));
    }
    let mut r = Reader { bytes: body, at: 0 };
    let parts = r.array_len().filter(|n| matches!(n, 3 | 4));
    let parts = parts.ok_or_else(|| bad("not a record"))?;
    let class = r.string().ok_or_else(|| bad("no class name"))?;
    if class != M::NAME {
        return Err(Error::Configuration(format!(
            "MissingClassError: the record class `{class}` no longer exists"
        )));
    }
    let new_record = r.cell() == Some(Cell::Bool(true));
    let n = r.map_len().ok_or_else(|| bad("no attributes"))?;
    let mut pairs = Vec::with_capacity(n);
    for _ in 0..n {
        let name = r.string().ok_or_else(|| bad("bad attribute name"))?;
        let cell = r.cell().ok_or_else(|| bad("bad attribute value"))?;
        pairs.push((name, cell));
    }
    let mut associations = Vec::new();
    if parts == 4 {
        for _ in 0..r.map_len().ok_or_else(|| bad("no associations"))? {
            let name = r.string().ok_or_else(|| bad("bad association name"))?;
            let value = r.value().ok_or_else(|| bad("bad association"))?;
            associations.push((name, value.to_vec()));
        }
    }
    Ok(Packed {
        pairs,
        new_record,
        associations,
    })
}

/// The value of the association `name`.
fn association<'a>(
    from: &'a [(String, Vec<u8>)],
    model: &'static str,
    name: &str,
) -> Result<Reader<'a>> {
    let found = from.iter().find(|(n, _)| n == name);
    let (_, bytes) = found
        .ok_or_else(|| not_a_record(model, &format!("the record was dumped without `{name}`")))?;
    Ok(Reader { bytes, at: 0 })
}

/// A load list a record is written and read with.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a record with these loaded relations has no wire format",
    note = "relations to one model have one; a `#[polymorphic]` reference has none"
)]
pub trait WireSet<M: Model>: LoadSet<M> {
    fn write(values: Self::Values, to: &mut Vec<(String, Vec<u8>)>) -> Result<()>;
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Values>;
}

impl<M: Model> WireSet<M> for () {
    fn write((): (), _to: &mut Associations) -> Result<()> {
        Ok(())
    }
    fn read(_from: &[(String, Vec<u8>)]) -> Result<()> {
        Ok(())
    }
}

impl<M: Model, H: WireLoad<M>, T: WireSet<M>> WireSet<M> for (H, T) {
    fn write(values: Self::Values, to: &mut Associations) -> Result<()> {
        <H as WireLoad<M>>::write(values.0, to)?;
        <T as WireSet<M>>::write(values.1, to)
    }
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Values> {
        Ok((
            <H as WireLoad<M>>::read(from)?,
            <T as WireSet<M>>::read(from)?,
        ))
    }
}

/// One loaded thing of a [`WireSet`].
#[doc(hidden)]
pub trait WireLoad<M: Model>: Load<M> {
    fn write(value: Self::Value, to: &mut Vec<(String, Vec<u8>)>) -> Result<()>;
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Value>;
}

/// The records of a relation, each with what `L` loaded for it.
fn write_related<C, T, L>(
    name: &str,
    value: C::Wrap<L::Output>,
    to: &mut Associations,
) -> Result<()>
where
    C: Cardinality,
    T: Model,
    L: WireSet<T>,
{
    let items = C::items(value);
    let mut bytes = Vec::new();
    array_header(&mut bytes, items.len());
    for item in items {
        let (record, values) = L::unwrap(item);
        let mut nested = Vec::new();
        L::write(values, &mut nested)?;
        bytes.extend(record_bytes(T::NAME, cells_of(&record)?, false, &nested));
    }
    to.push((name.to_owned(), bytes));
    Ok(())
}

fn read_related<C, T, L>(
    from: &[(String, Vec<u8>)],
    model: &'static str,
    name: &str,
) -> Result<C::Wrap<L::Output>>
where
    C: Cardinality,
    T: Model,
    L: WireSet<T>,
{
    let bad = || not_a_record(model, &format!("`{name}` is not a list of records"));
    let mut r = association(from, model, name)?;
    let mut items = Vec::new();
    for _ in 0..r.array_len().ok_or_else(bad)? {
        let (record, nested) = read_record::<T>(r.value().ok_or_else(bad)?)?;
        items.push(L::wrap(record, L::read(&nested)?));
    }
    C::collect(items, T::NAME)
}

impl<R, N> WireLoad<R::Source> for Include<R, N>
where
    R: Relation,
    N: LoadSet<R::Target>,
    <R::Inv as Inverse<R>>::Set<N>: WireSet<R::Target>,
{
    fn write(value: Self::Value, to: &mut Associations) -> Result<()> {
        write_related::<R::Card, R::Target, <R::Inv as Inverse<R>>::Set<N>>(R::NAME, value, to)
    }
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Value> {
        let model = <R::Source as Model>::NAME;
        read_related::<R::Card, R::Target, <R::Inv as Inverse<R>>::Set<N>>(from, model, R::NAME)
    }
}

impl<R, N> WireLoad<R::Source> for JoinedNested<Include<R, N>>
where
    R: Relation,
    N: LoadSet<R::Target>,
    Self: Load<R::Source, Value = <Include<R, N> as Load<R::Source>>::Value>,
    Include<R, N>: WireLoad<R::Source>,
{
    fn write(value: Self::Value, to: &mut Associations) -> Result<()> {
        <Include<R, N> as WireLoad<R::Source>>::write(value, to)
    }
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Value> {
        <Include<R, N> as WireLoad<R::Source>>::read(from)
    }
}

/// The owner an `inverse_of` put on the records it was read with. Its name is marked: the relation may be
/// loaded as well, with more under it.
impl<I: Relation> WireLoad<I::Source> for Seeded<I> {
    fn write(value: Self::Value, to: &mut Associations) -> Result<()> {
        write_related::<I::Card, I::Target, ()>(&format!("~{}", I::NAME), value, to)
    }
    fn read(from: &[(String, Vec<u8>)]) -> Result<Self::Value> {
        let model = <I::Source as Model>::NAME;
        read_related::<I::Card, I::Target, ()>(from, model, &format!("~{}", I::NAME))
    }
}

/// The name a count is written under.
fn count_name<R: Relation, A: CountName>() -> String {
    format!("#{}", A::key(R::COUNT_KEY).unwrap_or(R::NAME))
}

impl<R: Relation, A: CountName> WireLoad<R::Source> for WithCount<R, A> {
    fn write(value: i64, to: &mut Associations) -> Result<()> {
        let mut bytes = Vec::new();
        write_cell(&mut bytes, &Cell::Int(value));
        to.push((count_name::<R, A>(), bytes));
        Ok(())
    }
    fn read(from: &[(String, Vec<u8>)]) -> Result<i64> {
        let (model, name) = (<R::Source as Model>::NAME, count_name::<R, A>());
        match association(from, model, &name)?.cell() {
            Some(Cell::Int(n)) => Ok(n),
            _ => Err(not_a_record(model, &format!("`{name}` is not a count"))),
        }
    }
}

impl<M: Model> WireLoad<M> for StrictMark {
    fn write((): (), _to: &mut Associations) -> Result<()> {
        Ok(())
    }
    fn read(_from: &[(String, Vec<u8>)]) -> Result<()> {
        Ok(())
    }
}

impl<M: Model> WireLoad<M> for LooseMark {
    fn write((): (), _to: &mut Associations) -> Result<()> {
        Ok(())
    }
    fn read(_from: &[(String, Vec<u8>)]) -> Result<()> {
        Ok(())
    }
}

impl<M: Model> WireLoad<M> for CollectionMark {
    fn write((): (), _to: &mut Associations) -> Result<()> {
        Ok(())
    }
    fn read(_from: &[(String, Vec<u8>)]) -> Result<()> {
        Ok(())
    }
}

impl<M: Model> WireLoad<M> for NPlusOneMark {
    fn write((): (), _to: &mut Associations) -> Result<()> {
        Ok(())
    }
    fn read(_from: &[(String, Vec<u8>)]) -> Result<()> {
        Ok(())
    }
}

fn map_header(out: &mut Vec<u8>, n: usize) {
    if n < 16 {
        out.push(0x80 | u8::try_from(n).unwrap_or(15));
    } else {
        out.push(0xde);
        out.extend(u16::try_from(n).unwrap_or(u16::MAX).to_be_bytes());
    }
}

fn str_bytes(out: &mut Vec<u8>, s: &str) {
    let n = s.len();
    if n < 32 {
        out.push(0xa0 | u8::try_from(n).unwrap_or(31));
    } else if let Ok(n) = u8::try_from(n) {
        out.extend([0xd9, n]);
    } else {
        out.push(0xdb);
        out.extend(u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes());
    }
    out.extend(s.as_bytes());
}

#[allow(clippy::cast_sign_loss, reason = "bit pattern or known non-negative")]
fn ext(out: &mut Vec<u8>, kind: i8, body: &[u8]) {
    let n = body.len();
    if let Ok(n) = u8::try_from(n) {
        out.extend([0xc7, n]);
    } else if let Ok(n) = u16::try_from(n) {
        out.push(0xc8);
        out.extend(n.to_be_bytes());
    } else {
        out.push(0xc9);
        out.extend(u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes());
    }
    out.push(kind as u8);
    out.extend(body);
}

fn write_cell(out: &mut Vec<u8>, cell: &Cell) {
    match cell {
        Cell::Nil => out.push(0xc0),
        Cell::Bool(b) => out.push(if *b { 0xc3 } else { 0xc2 }),
        Cell::Int(n) => {
            out.push(0xd3);
            out.extend(n.to_be_bytes());
        }
        Cell::Float(n) => {
            out.push(0xcb);
            out.extend(n.to_be_bytes());
        }
        Cell::Text(t) => str_bytes(out, t),
        Cell::Bytes(b) => ext(out, EXT_BINARY, b),
        Cell::TimeOfDay(t) => ext(out, EXT_TIME_OF_DAY, t.as_bytes()),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
    fn ext(&mut self) -> Option<(i8, &'a [u8])> {
        let tag = self.byte()?;
        let n = match tag {
            0xc7 => usize::from(self.byte()?),
            0xc8 => usize::from(u16::from_be_bytes(self.take(2)?.try_into().ok()?)),
            0xc9 => u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize,
            _ => return None,
        };
        let kind = self.byte()? as i8;
        Some((kind, self.take(n)?))
    }

    fn array_len(&mut self) -> Option<usize> {
        let b = self.byte()?;
        if b == 0xdd {
            return Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize);
        }
        (b & 0xf0 == 0x90).then_some(usize::from(b & 0x0f))
    }

    /// The bytes of the next value: a list of records, a record, or what [`cell`](Self::cell) reads.
    fn value(&mut self) -> Option<&'a [u8]> {
        let from = self.at;
        let items = match self.bytes.get(from)? {
            0x90..=0x9f | 0xdd => self.array_len()?,
            _ => 1,
        };
        // A list holds records alone, so lists do not nest.
        for _ in 0..items {
            match self.bytes.get(self.at)? {
                0xc7..=0xc9 => drop(self.ext()?),
                _ => drop(self.cell()?),
            }
        }
        self.bytes.get(from..self.at)
    }

    fn map_len(&mut self) -> Option<usize> {
        let b = self.byte()?;
        match b {
            0x80..=0x8f => Some(usize::from(b & 0x0f)),
            0xde => Some(usize::from(u16::from_be_bytes(
                self.take(2)?.try_into().ok()?,
            ))),
            _ => None,
        }
    }

    fn string(&mut self) -> Option<String> {
        let b = self.byte()?;
        let n = match b {
            0xa0..=0xbf => usize::from(b & 0x1f),
            0xd9 => usize::from(self.byte()?),
            0xdb => u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize,
            _ => return None,
        };
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }

    fn cell(&mut self) -> Option<Cell> {
        let b = *self.bytes.get(self.at)?;
        Some(match b {
            0xc0 => {
                self.at += 1;
                Cell::Nil
            }
            0xc2 | 0xc3 => {
                self.at += 1;
                Cell::Bool(b == 0xc3)
            }
            0xd3 => {
                self.at += 1;
                Cell::Int(i64::from_be_bytes(self.take(8)?.try_into().ok()?))
            }
            0xcb => {
                self.at += 1;
                Cell::Float(f64::from_be_bytes(self.take(8)?.try_into().ok()?))
            }
            0xc7..=0xc9 => {
                let (kind, body) = self.ext()?;
                match kind {
                    EXT_BINARY => Cell::Bytes(body.to_vec()),
                    EXT_TIME_OF_DAY => Cell::TimeOfDay(String::from_utf8(body.to_vec()).ok()?),
                    _ => return None,
                }
            }
            _ => Cell::Text(self.string()?),
        })
    }
}

/// Every extension type in `bytes`, looking inside records and lists.
fn scan_ext(bytes: &[u8], found: &mut Vec<i8>) {
    let mut r = Reader { bytes, at: 0 };
    while let Some(tag) = r.bytes.get(r.at).copied() {
        match tag {
            0x90..=0x9f | 0xdd => {
                r.array_len();
            }
            0x80..=0x8f | 0xde => {
                r.map_len();
            }
            0xc7..=0xc9 => {
                let Some((kind, body)) = r.ext() else { return };
                found.push(kind);
                if kind == EXT_RECORD {
                    scan_ext(body, found);
                }
            }
            _ if r.cell().is_none() => return,
            _ => {}
        }
    }
}
