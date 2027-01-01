//! PostgreSQL `COPY FROM STDIN` for large multi-row `INSERT`s.
//!
//! The renderer emits `INSERT INTO t (a, b) VALUES ($1, $2), ($3, $4)`. When that is the
//! whole statement (no `RETURNING`, no `ON CONFLICT`) and it carries at least the
//! configured number of rows, the same rows go through `COPY t (a, b) FROM STDIN` in the
//! text format instead: one message stream, no bind limit, no per-row parse. The server
//! parses every field with the column's own input function, so what is stored is what the
//! `INSERT` would have stored, and constraint errors carry the same SQLSTATEs.
//!
//! Detection is by shape, and the expected `VALUES` tail is rebuilt and compared byte for
//! byte: if the renderer's output ever changes shape, this declines and the `INSERT` runs.

use std::fmt::Write as _;

use crate::types::{Bind, Element};

/// The pieces of a plain multi-row insert.
pub(super) struct Plan {
    /// `COPY "t" ("a", "b") FROM STDIN`.
    pub command: String,
    /// The table as written (`"t"`), for the catalog lookup.
    pub table: String,
    /// The unquoted column names, in order.
    pub columns: Vec<String>,
    pub width: usize,
}

fn unquote(name: &str) -> String {
    let name = name.trim();
    name.strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .map_or_else(|| name.to_owned(), |n| n.replace("\"\"", "\""))
}

/// Whether COPY's text parsing stores exactly what binding `bind` would store in a column
/// of PostgreSQL type `ty` (`regtype` text). INSERT binds typed values and lets the server
/// cast them; COPY parses text with the column's input function, which differs for floats
/// into numeric or integer columns, for `json` (INSERT binds `jsonb`), and for anything the
/// server would cast. Only exact matches and lossless integer widening pass.
pub(super) fn accepts(bind: &Bind, ty: &str) -> bool {
    match bind {
        Bind::Null(_) => true,
        Bind::Bool(_) => ty == "boolean",
        Bind::I16(_) => matches!(ty, "smallint" | "integer" | "bigint"),
        Bind::I32(_) => matches!(ty, "integer" | "bigint"),
        Bind::I64(_) => ty == "bigint",
        Bind::F32(_) => matches!(ty, "real" | "double precision"),
        Bind::F64(_) => ty == "double precision",
        Bind::Text(_) => matches!(ty, "text" | "character varying" | "character"),
        Bind::Bytes(_) => ty == "bytea",
        Bind::Timestamp(_) => ty == "timestamp with time zone",
        Bind::NaiveDateTime(_) => ty == "timestamp without time zone",
        Bind::Date(_) => ty == "date",
        Bind::Time(_) => ty == "time without time zone",
        Bind::Uuid(_) => ty == "uuid",
        Bind::Decimal(_) | Bind::Numeric(_) => ty == "numeric",
        Bind::Json(_)
        | Bind::Unencodable(_)
        | Bind::Held(_)
        | Bind::Row(_)
        | Bind::Pg(..)
        | Bind::Enum(..) => false,
        Bind::Array(element, _) => {
            ty == match element {
                Element::Bool => "boolean[]",
                Element::SmallInt => "smallint[]",
                Element::Integer => "integer[]",
                Element::BigInt => "bigint[]",
                Element::Real => "real[]",
                Element::Double => "double precision[]",
                Element::Date => "date[]",
                Element::Time => "time without time zone[]",
                Element::Bytes => "bytea[]",
                Element::Text => "text[]",
                Element::Uuid => "uuid[]",
                Element::NaiveDateTime => "timestamp without time zone[]",
                Element::Timestamp => "timestamp with time zone[]",
                Element::Decimal => "numeric[]",
                Element::Json => "jsonb[]",
                Element::Enum(..) => return false,
            }
        }
    }
}

/// Whether `sql` with `binds` is a plain multi-row insert of at least `threshold` rows.
pub(super) fn plan(sql: &str, binds: &[Bind], threshold: usize) -> Option<Plan> {
    let rest = sql.strip_prefix("INSERT INTO ")?;
    let (target, tail) = rest.split_once(" VALUES ")?;
    // `"t" ("a", "b")`: a column list is required (`DEFAULT VALUES` has none).
    let open = target.find(" (")?;
    if !target.ends_with(')') {
        return None;
    }
    let columns = &target[open + 2..target.len() - 1];
    // A name with ` (` or `,` in it was cut in two: leave that statement an `INSERT`.
    let whole = |name: &str| name.matches('"').count().is_multiple_of(2);
    if !whole(&target[..open]) || !columns.split(',').all(whole) {
        return None;
    }
    let width = columns.split(',').count();
    if width == 0 || binds.is_empty() || !binds.len().is_multiple_of(width) {
        return None;
    }
    let rows = binds.len() / width;
    if rows < threshold.max(2) {
        return None;
    }
    let mut expected = String::with_capacity(tail.len());
    let mut n = 1;
    for row in 0..rows {
        if row > 0 {
            expected.push_str(", ");
        }
        expected.push('(');
        for col in 0..width {
            if col > 0 {
                expected.push_str(", ");
            }
            write!(expected, "${n}").ok()?;
            n += 1;
        }
        expected.push(')');
    }
    if expected != tail {
        return None;
    }
    Some(Plan {
        command: format!("COPY {target} FROM STDIN"),
        table: target[..open].to_owned(),
        columns: columns.split(',').map(unquote).collect(),
        width,
    })
}

/// The rows as COPY text, or `None` when a value has no exact text form here (the caller
/// then sends the `INSERT`).
pub(super) fn encode(binds: &[Bind], width: usize) -> Option<Vec<u8>> {
    let mut out = String::with_capacity(binds.len() * 8);
    for row in binds.chunks(width) {
        for (i, bind) in row.iter().enumerate() {
            if i > 0 {
                out.push('\t');
            }
            field(&mut out, bind)?;
        }
        out.push('\n');
    }
    Some(out.into_bytes())
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
}

fn float(out: &mut String, v: f64) {
    if v.is_nan() {
        out.push_str("NaN");
    } else if v.is_infinite() {
        out.push_str(if v > 0.0 { "Infinity" } else { "-Infinity" });
    } else {
        write!(out, "{v}").ok();
    }
}

/// Years outside 1..=9999 print differently in chrono and PostgreSQL; leave them to INSERT.
fn plain_year(year: i32) -> bool {
    (1..=9999).contains(&year)
}

fn field(out: &mut String, bind: &Bind) -> Option<()> {
    use chrono::Datelike as _;
    match bind {
        Bind::Null(_) => out.push_str("\\N"),
        Bind::Bool(v) => out.push(if *v { 't' } else { 'f' }),
        Bind::I16(v) => write!(out, "{v}").ok()?,
        Bind::I32(v) => write!(out, "{v}").ok()?,
        Bind::I64(v) => write!(out, "{v}").ok()?,
        // Widened, so a float4 column gets the nearest float4 and a float8 column the exact
        // widened value, as with a bound `f32`.
        Bind::F32(v) => float(out, f64::from(*v)),
        Bind::F64(v) => float(out, *v),
        Bind::Text(v) => {
            if v.contains('\0') {
                return None;
            }
            escape(out, v);
        }
        Bind::Bytes(v) => {
            out.push_str("\\\\x");
            for byte in v {
                write!(out, "{byte:02x}").ok()?;
            }
        }
        Bind::Timestamp(v) => {
            if !plain_year(v.year()) {
                return None;
            }
            write!(out, "{}+00", v.naive_utc().format("%Y-%m-%d %H:%M:%S%.6f")).ok()?;
        }
        Bind::NaiveDateTime(v) => {
            if !plain_year(v.year()) {
                return None;
            }
            write!(out, "{}", v.format("%Y-%m-%d %H:%M:%S%.6f")).ok()?;
        }
        Bind::Date(v) => {
            if !plain_year(v.year()) {
                return None;
            }
            write!(out, "{}", v.format("%Y-%m-%d")).ok()?;
        }
        Bind::Time(v) => write!(out, "{}", v.format("%H:%M:%S%.6f")).ok()?,
        Bind::Uuid(v) => write!(out, "{}", v.hyphenated()).ok()?,
        Bind::Decimal(v) => write!(out, "{v}").ok()?,
        Bind::Numeric(v) => out.push_str(v),
        // `INSERT` binds `jsonb`, whose text form is normalised; COPY would store the
        // text as is in a `json` column. Declined (see `accepts`).
        Bind::Json(_)
        | Bind::Pg(..)
        | Bind::Enum(..)
        | Bind::Unencodable(_)
        | Bind::Held(_)
        | Bind::Row(_) => return None,
        Bind::Array(element, items) => {
            let mut literal = String::from("{");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    literal.push(',');
                }
                array_element(&mut literal, *element, item)?;
            }
            literal.push('}');
            escape(out, &literal);
        }
    }
    Some(())
}

fn array_element(out: &mut String, element: Element, item: &Bind) -> Option<()> {
    match (element, item) {
        (Element::Bool, Bind::Bool(v)) => out.push(if *v { 't' } else { 'f' }),
        (Element::SmallInt, Bind::I16(v)) => write!(out, "{v}").ok()?,
        (Element::Integer, Bind::I32(v)) => write!(out, "{v}").ok()?,
        (Element::BigInt, Bind::I64(v)) => write!(out, "{v}").ok()?,
        (Element::Real, Bind::F32(v)) => float(out, f64::from(*v)),
        (Element::Double, Bind::F64(v)) => float(out, *v),
        (Element::Uuid, Bind::Uuid(v)) => write!(out, "{}", v.hyphenated()).ok()?,
        (Element::Json, Bind::Json(v)) => {
            let text = crate::types::json_text(v);
            if text.contains('\0') {
                return None;
            }
            out.push('"');
            for c in text.chars() {
                if matches!(c, '"' | '\\') {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        }
        (Element::Text, Bind::Text(v)) => {
            if v.contains('\0') {
                return None;
            }
            out.push('"');
            for c in v.chars() {
                if matches!(c, '"' | '\\') {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        }
        _ => return None,
    }
    Some(())
}
