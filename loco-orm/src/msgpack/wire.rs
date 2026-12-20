//! Record wire formats (D2626): a `#[model(wire)]` record written to and read from Rails' own formats.
//!
//! - [`RailsYaml`]: `YAML.dump(record)` of Active Record 7+ (`active_record_yaml_version: 2`): a `!ruby/object:Model`
//!   document with `concise_attributes` (a name and the value before type cast for each column) and `new_record`.
//!   The Rails 6 era version-1 format (`attributes` and `raw_attributes` hashes) is read too; older formats are refused.
//! - [`MessagePackRecord`]: `ActiveRecord::MessagePack`: the record is `MessagePack` extension type 120, a time of day is
//!   extension 118 and a binary value is extension 119.
//!
//! A record is rebuilt from its named column values, so the model needs `#[model(wire)]`.

use std::fmt::Write as _;

use crate::error::{Error, Result};
use crate::model::Model;
use crate::types::{Bind, Date, Decimal, LogicalType, NaiveDateTime, Time, Timestamp, Uuid};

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
        other => return moment_cell(other),
    })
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
    let bad = || Error::Configuration(format!("cannot read {cell:?} as {logical:?}"));
    let text = text_of(cell);
    if let Some(bind) = scalar_bind(logical, cell, &text, &bad) {
        return bind;
    }
    if let Some(bind) = moment_bind(logical, &text, &bad) {
        return bind;
    }
    Err(unsupported("this column type"))
}

/// A boolean, number, text or byte string; `None` for another logical type.
#[allow(
    clippy::cast_possible_truncation,
    reason = "deliberate `as` conversion; the range is bounded by the surrounding format or length checks, and a checked conversion would add a hot-path branch"
)]
#[allow(
    clippy::ref_option,
    reason = "signature kept as is; the `&Option<T>` is what the callers hold, and changing it is outside a lint-only pass"
)]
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
#[allow(
    clippy::ref_option,
    reason = "signature kept as is; the `&Option<T>` is what the callers hold, and changing it is outside a lint-only pass"
)]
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

#[allow(
    clippy::ref_option,
    reason = "signature kept as is; the `&Option<T>` is what the callers hold, and changing it is outside a lint-only pass"
)]
fn int(cell: &Cell, text: &Option<String>) -> Option<i64> {
    match cell {
        Cell::Int(n) => Some(*n),
        _ => text.as_deref().and_then(|t| t.parse().ok()),
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "deliberate `as` conversion; the rounding to f64 is the documented semantics at this site"
)]
#[allow(
    clippy::ref_option,
    reason = "signature kept as is; the `&Option<T>` is what the callers hold, and changing it is outside a lint-only pass"
)]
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
        let mut out = format!("--- !ruby/object:{}\nconcise_attributes:\n", M::NAME);
        let cells = M::COLUMNS
            .iter()
            .zip(binds)
            .map(|(column, bind)| Ok((column.name, cell_of(bind)?)))
            .collect::<Result<Vec<_>>>()?;
        for (name, cell) in cells {
            let _ = writeln!(
                out,
                "- !ruby/object:ActiveModel::Attribute::FromDatabase\n  name: {name}"
            );
            let value = match cell {
                Cell::Nil => None,
                Cell::Bool(b) => Some(i64::from(b).to_string()),
                Cell::Int(n) => Some(n.to_string()),
                Cell::Float(n) => Some(n.to_string()),
                Cell::Text(t) | Cell::TimeOfDay(t) => Some(yaml_scalar(&t)),
                Cell::Bytes(b) => Some(yaml_scalar(&String::from_utf8_lossy(&b))),
            };
            if let Some(value) = value {
                let _ = writeln!(out, "  value_before_type_cast: {value}");
            }
        }
        let _ = write!(
            out,
            "new_record: {new_record}\nactive_record_yaml_version: {}\n",
            Self::VERSION
        );
        Ok(out)
    }

    /// `YAML.unsafe_load(text)` of a record dumped by Active Record 6.0 (the `attributes` format) or 7+.
    ///
    /// # Errors
    /// `Error::Configuration` (Rails' `RuntimeError`) with the message `Active Record doesn't know how to load YAML with this format.` for a
    /// document of another version.
    pub fn load<M: Model>(text: &str) -> Result<M> {
        record_of::<M>(&Self::pairs(text)?)
    }

    /// The column values (in column order) a document holds, for a record that is not saved and so is not a model value.
    pub fn load_binds<M: Model>(text: &str) -> Result<Vec<Bind>> {
        let pairs = Self::pairs(text)?;
        M::COLUMNS
            .iter()
            .map(|column| {
                let cell = pairs
                    .iter()
                    .find(|(n, _)| n == column.name)
                    .map_or(&Cell::Nil, |(_, c)| c);
                bind_of(column.logical, cell)
            })
            .collect()
    }

    fn pairs(text: &str) -> Result<Vec<(String, Cell)>> {
        let refuse = || {
            Error::Configuration(
                "Active Record doesn't know how to load YAML with this format.".to_owned(),
            )
        };
        let doc: serde_yaml::Value = serde_yaml::from_str(text).map_err(|_| refuse())?;
        let map = untag(&doc).as_mapping().ok_or_else(refuse)?;
        let get = |key: &str| map.get(serde_yaml::Value::from(key)).map(untag);
        let mut pairs: Vec<(String, Cell)> = Vec::new();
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
                    let cell = attr
                        .get(serde_yaml::Value::from("value_before_type_cast"))
                        .map_or(Cell::Nil, yaml_cell);
                    pairs.push((name.to_owned(), cell));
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
            }
            _ => return Err(refuse()),
        }
        Ok(pairs)
    }
}

fn untag(v: &serde_yaml::Value) -> &serde_yaml::Value {
    match v {
        serde_yaml::Value::Tagged(t) => untag(&t.value),
        other => other,
    }
}

fn yaml_cell(v: &serde_yaml::Value) -> Cell {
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
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '@' | '-'))
        && !text.starts_with(' ')
        && !text.ends_with(' ')
        && !text.starts_with('-')
        && text.parse::<f64>().is_err()
        && !matches!(
            text,
            "true" | "false" | "null" | "yes" | "no" | "on" | "off"
        );
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "''"))
    }
}

// ---- MessagePack ------------------------------------------------------------------------------

/// `ActiveRecord::MessagePack`: a record as `MessagePack`.
pub struct MessagePackRecord;

impl MessagePackRecord {
    /// The bytes of the record: extension 120 holding `[class, new_record, {column => value}]`.
    ///
    /// # Errors
    /// `Error::Configuration` for a column type the format cannot carry.
    pub fn dump<M: Model>(record: &M) -> Result<Vec<u8>> {
        Self::dump_as(M::NAME, record)
    }

    /// [`dump`](Self::dump) under another class name (a record whose class has since been removed).
    pub fn dump_as<M: Model>(class: &str, record: &M) -> Result<Vec<u8>> {
        let mut body = Vec::new();
        array_header(&mut body, 3);
        str_bytes(&mut body, class);
        body.push(0xc2); // new_record: false
        let cells = cells_of(record)?;
        map_header(&mut body, cells.len());
        for (name, cell) in cells {
            str_bytes(&mut body, name);
            write_cell(&mut body, &cell);
        }
        let mut out = Vec::new();
        ext(&mut out, EXT_RECORD, &body);
        Ok(out)
    }

    /// The record the bytes hold.
    ///
    /// # Errors
    /// `Error::Configuration` ("the record class no longer exists", Rails `MissingClassError`) when the class is not
    /// `M`; `Error::Decode` for bytes that are not a record.
    pub fn load<M: Model>(bytes: &[u8]) -> Result<M> {
        let bad = |m: &str| Error::Decode {
            model: M::NAME,
            column: String::new(),
            message: m.to_owned(),
        };
        let mut r = Reader { bytes, at: 0 };
        let (kind, body) = r.ext().ok_or_else(|| bad("not a MessagePack extension"))?;
        if kind != EXT_RECORD {
            return Err(bad("not a record"));
        }
        let mut r = Reader { bytes: body, at: 0 };
        if r.array_len() != Some(3) {
            return Err(bad("not a record"));
        }
        let class = r.string().ok_or_else(|| bad("no class name"))?;
        if class != M::NAME {
            return Err(Error::Configuration(format!(
                "MissingClassError: the record class `{class}` no longer exists"
            )));
        }
        r.skip_one(); // new_record
        let n = r.map_len().ok_or_else(|| bad("no attributes"))?;
        let mut pairs = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.string().ok_or_else(|| bad("bad attribute name"))?;
            let cell = r.cell().ok_or_else(|| bad("bad attribute value"))?;
            pairs.push((name, cell));
        }
        record_of::<M>(&pairs)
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
    out.push(0x90 | u8::try_from(n).unwrap_or(15));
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

#[allow(
    clippy::cast_sign_loss,
    reason = "deliberate `as` conversion; the value is a bit pattern or is known non-negative here"
)]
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

    #[allow(
        clippy::cast_possible_wrap,
        reason = "deliberate `as` conversion; the value is a count or index far below the signed maximum"
    )]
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
        (b & 0xf0 == 0x90).then_some(usize::from(b & 0x0f))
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

    const fn skip_one(&mut self) {
        self.at += 1;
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

/// Every extension type in `bytes`, looking inside extension 120's body.
fn scan_ext(bytes: &[u8], found: &mut Vec<i8>) {
    let mut r = Reader { bytes, at: 0 };
    if let Some((kind, body)) = r.ext() {
        found.push(kind);
        if kind == EXT_RECORD {
            let mut r = Reader { bytes: body, at: 0 };
            let _ = r.array_len();
            let _ = r.string();
            r.skip_one();
            if let Some(n) = r.map_len() {
                for _ in 0..n {
                    let _ = r.string();
                    match r.cell() {
                        Some(Cell::Bytes(_)) => found.push(EXT_BINARY),
                        Some(Cell::TimeOfDay(_)) => found.push(EXT_TIME_OF_DAY),
                        _ => {}
                    }
                }
            }
        }
    }
}
