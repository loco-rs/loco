//! Renders `ast::ddl` into DDL text (SPEC §10.5), all of it written here as text (D142 S6).
//! Every statement is literal SQL with no binds, so `Migrator::plan` can print it.
//!
//! Quirks kept byte for byte: Q7 SQLite drops `CONSTRAINT "name"` before an inline
//! foreign key (PostgreSQL keeps it); Q8 `CREATE TABLE` ends with ` )`; Q9 the rebuild's
//! `DROP`/`RENAME` and `RENAME TABLE` quote `schema.t` as one identifier; Q10 a foreign
//! key name containing `"` is `Unsupported`.

use std::fmt::Write as _;

use super::dialect::Sqlite;
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DdlOp, DefaultDef, Deferral, ExclusionDef,
    FkAction, ForeignKeyDef, IndexDef, Precision, TableDef, UniqueDef,
};
use crate::error::{Dialect, Error, Result};
use crate::pg_value::PgKind;
use crate::types::Bind;

const MAX_NAME: usize = 63;
const SQLITE_TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S%.6f";
/// Rails' SQLite spelling of a `time` (ActiveModel::Type::Time serialises onto 2000-01-01).
const SQLITE_TIME: &str = "2000-01-01 %H:%M:%S%.6f";

pub(super) const fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

/// A quoted identifier (`SinkExt::ident`).
pub fn quote(ident: &str) -> String {
    let mut out = SqlBuf::<Sqlite>::default();
    out.ident(ident);
    out.as_sql().to_owned()
}

/// `CREATE DATABASE "name" <options>` as Rails' PostgreSQL `create_database` writes it: each
/// option is ` KEY = value`, identifiers double-quoted and strings single-quoted (D1368).
pub fn create_database(name: &str, options: &crate::ast::ddl::CreateDatabase) -> String {
    fn text(value: &str) -> String {
        format!("'{}'", value.replace('\'', "''"))
    }
    let mut sql = format!("CREATE DATABASE {}", quote(name));
    let _ = write!(sql, " ENCODING = {}", text(&options.encoding));
    if let Some(owner) = &options.owner {
        let _ = write!(sql, " OWNER = {}", quote(owner));
    }
    if let Some(template) = &options.template {
        let _ = write!(sql, " TEMPLATE = {}", quote(template));
    }
    if let Some(provider) = options.locale_provider {
        let _ = write!(sql, " LOCALE_PROVIDER = {}", text(provider.sql()));
    }
    if let Some(locale) = &options.locale {
        let _ = write!(sql, " LOCALE = {}", text(locale));
    }
    if let Some(collation) = &options.collation {
        let _ = write!(sql, " LC_COLLATE = {}", text(collation));
    }
    if let Some(ctype) = &options.ctype {
        let _ = write!(sql, " LC_CTYPE = {}", text(ctype));
    }
    if let Some(tablespace) = &options.tablespace {
        let _ = write!(sql, " TABLESPACE = {}", quote(tablespace));
    }
    if let Some(limit) = options.connection_limit {
        let _ = write!(sql, " CONNECTION LIMIT = {limit}");
    }
    sql
}

impl crate::ast::ddl::CreateDatabase {
    /// The `CREATE DATABASE` statement these options render for `name`.
    ///
    /// ```
    /// let sql = loco_orm::CreateDatabase::new().encoding("latin1").sql("app");
    /// assert_eq!(sql, r#"CREATE DATABASE "app" ENCODING = 'latin1'"#);
    /// ```
    #[must_use]
    pub fn sql(&self, name: &str) -> String {
        create_database(name, self)
    }
}

/// A table name split into (schema, table), honouring pre-quoted parts as Rails'
/// `Utils.extract_schema_qualified_name` does: `test_schema."things.table"` is
/// `("test_schema", "things.table")`, `"table.name"` is `(None, "table.name")`. Unquoted names
/// split on the FIRST `.` only (schema, rest), as sea-query's `table_ref` did: `a.b.c` is
/// `("a", "b.c")`.
pub fn split_table_name(name: &str) -> (Option<String>, String) {
    // A `"` only quotes a part at its start or after a `.`; a lone one inside a name (`we"ird`)
    // is a character of the name, and `quote` doubles it.
    if !(name.starts_with('"') || name.contains(".\"")) {
        return match name.split_once('.') {
            Some((schema, table)) => (Some(schema.to_owned()), table.to_owned()),
            None => (None, name.to_owned()),
        };
    }
    let mut parts = split_quoted_parts(name);
    if parts.len() == 1 {
        return (None, parts.remove(0));
    }
    let schema = parts.remove(0);
    (Some(schema), parts.join("."))
}

/// The `.`-separated parts of a name that has quoted parts, with the quotes removed.
fn split_quoted_parts(name: &str) -> Vec<String> {
    let mut parts: Vec<String> = vec![String::new()];
    let mut quoted = false;
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                if let Some(p) = parts.last_mut() {
                    p.push('"');
                }
            }
            // A quote inside an unquoted part is part of the name (`hel"lo`), not a delimiter.
            '"' if !quoted && parts.last().is_some_and(|p| !p.is_empty()) => {
                if let Some(p) = parts.last_mut() {
                    p.push('"');
                }
            }
            '"' => quoted = !quoted,
            '.' if !quoted => parts.push(String::new()),
            _ => {
                if let Some(p) = parts.last_mut() {
                    p.push(c);
                }
            }
        }
    }
    parts
}

/// A table name, quoted per part: `schema.t` is `"schema"."t"`; parts already quoted are kept
/// as one part (`schema."t.u"` is `"schema"."t.u"`, `"a.b"` is `"a.b"`); see
/// [`split_table_name`].
pub fn quote_table(name: &str) -> String {
    let mut out = SqlBuf::<Sqlite>::default();
    match split_table_name(name) {
        (Some(schema), table) => {
            out.ident(&schema);
            out.push_char('.');
            out.ident(&table);
        }
        (None, table) => out.ident(&table),
    }
    out.as_sql().to_owned()
}

fn quote_list(idents: &[String]) -> String {
    idents
        .iter()
        .map(|i| quote(i))
        .collect::<Vec<_>>()
        .join(", ")
}

fn text_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// An identifier no longer than 63 bytes: a longer one keeps its first 54 bytes and
/// gains `_` and eight hex digits of its FNV-1a hash (§10.3).
pub fn short_name(name: &str) -> String {
    if name.len() <= MAX_NAME {
        return name.to_owned();
    }
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let mut cut = 54;
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}_{hash:08x}", &name[..cut])
}

/// PostgreSQL's text form of an array: `{1,2}`, `{"a","b \"quoted\""}`.
fn array_literal(items: &[Bind]) -> Result<String> {
    let mut out = String::from("{");
    for (n, item) in items.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        match item {
            Bind::Array(_, inner) => out.push_str(&array_literal(inner)?),
            other => write_array_scalar(&mut out, other)?,
        }
    }
    out.push('}');
    Ok(out)
}

/// One non-array element of [`array_literal`].
fn write_array_scalar(out: &mut String, item: &Bind) -> Result<()> {
    // Writing to a `String` cannot fail.
    let _ = match item {
        Bind::Null(_) => write!(out, "NULL"),
        Bind::Bool(v) => write!(out, "{}", if *v { 't' } else { 'f' }),
        Bind::I16(v) => write!(out, "{v}"),
        Bind::I32(v) => write!(out, "{v}"),
        Bind::I64(v) => write!(out, "{v}"),
        Bind::F64(v) => write_array_float(out, *v),
        Bind::Uuid(v) => write!(out, "{}", v.hyphenated()),
        Bind::Decimal(v) => write!(out, "{v}"),
        Bind::NaiveDateTime(v) => write!(out, "\"{}\"", v.format("%Y-%m-%d %H:%M:%S%.6f")),
        Bind::Timestamp(v) => write!(out, "\"{}\"", v.format("%Y-%m-%d %H:%M:%S%.6f+00")),
        Bind::Text(v) | Bind::Enum(_, v) => {
            out.push('"');
            for c in v.chars() {
                if matches!(c, '"' | '\\') {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
            Ok(())
        }
        other => {
            return Err(Error::Configuration(format!(
                "{other:?} cannot be an array element"
            )));
        }
    };
    Ok(())
}

fn write_array_float(out: &mut String, v: f64) -> std::fmt::Result {
    if v.is_nan() {
        write!(out, "NaN")
    } else if v.is_infinite() {
        write!(out, "{}Infinity", if v < 0.0 { "-" } else { "" })
    } else {
        write!(out, "{v:?}")
    }
}

/// A value written into DDL (defaults, backfills).
pub fn literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    match bind {
        Bind::Null(_)
        | Bind::Bool(_)
        | Bind::I16(_)
        | Bind::I32(_)
        | Bind::I64(_)
        | Bind::F32(_)
        | Bind::F64(_)
        | Bind::Decimal(_)
        | Bind::Numeric(_) => numeric_literal(bind, dialect),
        Bind::Text(_) | Bind::Bytes(_) | Bind::Uuid(_) | Bind::Json(_) | Bind::Enum(..) => {
            textual_literal(bind, dialect)
        }
        Bind::Timestamp(_) | Bind::NaiveDateTime(_) | Bind::Date(_) | Bind::Time(_) => {
            temporal_literal(bind, dialect)
        }
        Bind::Pg(..) | Bind::Array(..) | Bind::Unencodable(_) | Bind::Held(_) | Bind::Row(_) => {
            special_literal(bind, dialect)
        }
    }
}

fn misrouted_literal() -> Error {
    Error::Configuration("a value was routed to the wrong literal renderer".to_owned())
}

fn numeric_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    let sqlite = dialect == Dialect::Sqlite;
    Ok(match bind {
        Bind::Null(_) => "NULL".to_owned(),
        Bind::Bool(v) => match (sqlite, *v) {
            (true, true) => "1".to_owned(),
            (true, false) => "0".to_owned(),
            (false, true) => "TRUE".to_owned(),
            (false, false) => "FALSE".to_owned(),
        },
        Bind::I16(v) => v.to_string(),
        Bind::I32(v) => v.to_string(),
        Bind::I64(v) => v.to_string(),
        Bind::F32(_) | Bind::F64(_) => return float_literal(bind, dialect),
        Bind::Decimal(v) if sqlite => text_literal(&v.to_string()),
        Bind::Decimal(v) => v.to_string(),
        // A bare literal on both dialects, as Rails writes a `BigDecimal` or a big integer.
        Bind::Numeric(v) => v.clone(),
        _ => return Err(misrouted_literal()),
    })
}

fn float_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    Ok(match bind {
        Bind::F32(v) if v.is_finite() => format!("{v:?}"),
        Bind::F64(v) if v.is_finite() => format!("{v:?}"),
        // PostgreSQL spells them as quoted words (Rails `quote(Float::NAN)` is `'NaN'`).
        Bind::F32(_) | Bind::F64(_) if dialect == Dialect::Sqlite => {
            return Err(unsupported("a non-finite float in DDL", dialect));
        }
        Bind::F32(v) => nonfinite_literal(f64::from(*v)),
        Bind::F64(v) => nonfinite_literal(*v),
        _ => return Err(misrouted_literal()),
    })
}

fn textual_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    let sqlite = dialect == Dialect::Sqlite;
    Ok(match bind {
        Bind::Text(v) => text_literal(v),
        Bind::Bytes(v) => {
            let mut out = String::from(if sqlite { "X'" } else { "'\\x" });
            for b in v {
                let _ = write!(out, "{b:02x}");
            }
            out.push('\'');
            out
        }
        Bind::Uuid(v) => text_literal(&v.hyphenated().to_string()),
        Bind::Json(v) => text_literal(&v.to_string()),
        Bind::Enum(_, label) if sqlite => text_literal(label),
        Bind::Enum(ty, label) => format!("{}::{ty}", text_literal(label)),
        _ => return Err(misrouted_literal()),
    })
}

fn temporal_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    let sqlite = dialect == Dialect::Sqlite;
    Ok(match bind {
        Bind::Timestamp(v) if sqlite => {
            text_literal(&v.naive_utc().format(SQLITE_TIMESTAMP).to_string())
        }
        Bind::Timestamp(v) => text_literal(&v.format("%Y-%m-%d %H:%M:%S%.6f+00").to_string()),
        Bind::NaiveDateTime(v) => text_literal(&v.format(SQLITE_TIMESTAMP).to_string()),
        Bind::Date(v) => text_literal(&v.format("%Y-%m-%d").to_string()),
        Bind::Time(v) if sqlite => text_literal(&v.format(SQLITE_TIME).to_string()),
        Bind::Time(v) => text_literal(&v.format("%H:%M:%S%.6f").to_string()),
        _ => return Err(misrouted_literal()),
    })
}

fn special_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    let sqlite = dialect == Dialect::Sqlite;
    Ok(match bind {
        Bind::Pg(kind, _) if sqlite => return Err(unsupported(kind.feature(), dialect)),
        Bind::Pg(kind, held) => format!("{}::{}", text_literal(held.message()), kind.cast()),
        Bind::Array(..) if sqlite => return Err(unsupported("array columns", dialect)),
        Bind::Array(_, items) => text_literal(&array_literal(items)?),
        Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
        Bind::Held(held) => return Err(Error::Configuration(held.message().to_owned())),
        Bind::Row(_) => {
            return Err(Error::Configuration(
                "a row value is not a column default".to_owned(),
            ));
        }
        _ => return Err(misrouted_literal()),
    })
}

fn nonfinite_literal(v: f64) -> String {
    if v.is_nan() {
        "'NaN'".to_owned()
    } else if v > 0.0 {
        "'Infinity'".to_owned()
    } else {
        "'-Infinity'".to_owned()
    }
}

/// A value in a migration's DDL or backfill: Rails writes it with `quote`, and a boolean is
/// `TRUE`/`FALSE` there on SQLite too (`DEFAULT TRUE`), where a query's value is `1`/`0`
/// (`abstract/quoting.rb` `quoted_true`; `unquoted_true` is for binds).
fn ddl_literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    Ok(match bind {
        Bind::Bool(true) => "TRUE".to_owned(),
        Bind::Bool(false) => "FALSE".to_owned(),
        _ => literal(bind, dialect)?,
    })
}

fn default_sql(default: &DefaultDef, dialect: Dialect) -> Result<String> {
    Ok(match default {
        DefaultDef::Value(bind) => ddl_literal(bind, dialect)?,
        // A bare number is a literal, not an expression: Rails dumps a decimal default as `"0.0"`.
        DefaultDef::Sql(sql)
            if sql.parse::<f64>().is_ok()
                && sql
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-')) =>
        {
            sql.clone()
        }
        DefaultDef::Sql(sql) => format!("({sql})"),
    })
}

/// `base(n)`, or `base` with no digits.
fn with_digits(base: &str, digits: Option<u32>) -> String {
    digits.map_or_else(|| base.to_owned(), |n| format!("{base}({n})"))
}

/// The column type as the dialect spells it (§2.4). `precision` is the
/// fractional-second digits of a temporal type: timestamps default to six (as
/// Rails), `time` to six on PostgreSQL and to the bare type on SQLite.
pub fn type_sql(ty: &ColType, precision: Precision, dialect: Dialect) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    // Rails raises `ArgumentError` for a precision no timestamp type has (D266).
    if let Precision::Digits(n @ 7..) = precision
        && matches!(ty, ColType::Time | ColType::Timestamp | ColType::DateTime)
    {
        return Err(Error::Configuration(format!(
            "No {} type has precision of {n}. The allowed range of precision is from 0 to 6",
            match (ty, pg) {
                (ColType::Time, _) => "time",
                (_, true) => "timestamp",
                (_, false) => "datetime",
            }
        )));
    }
    match ty {
        ColType::Boolean
        | ColType::SmallInt
        | ColType::EnumInt(_)
        | ColType::Integer
        | ColType::BigInt
        | ColType::JoinKey => Ok(integer_type_sql(ty, pg)),
        ColType::Float | ColType::Real | ColType::Double | ColType::Decimal(_) => {
            Ok(fractional_type_sql(ty, pg))
        }
        ColType::String(Some(_))
        | ColType::Char(_)
        | ColType::Binary
        | ColType::Date
        | ColType::Uuid
        | ColType::Text => Ok(plain_type_sql(ty, pg)),
        ColType::Time | ColType::Timestamp | ColType::DateTime => {
            Ok(temporal_type_sql(ty, precision, pg))
        }
        ColType::Pg(_) | ColType::Bits { .. } | ColType::Json | ColType::Jsonb => {
            special_type_sql(ty, precision, dialect)
        }
        ColType::Xml
        | ColType::EnumNative { .. }
        | ColType::String(None)
        | ColType::EnumText(_)
        | ColType::Array(_)
        | ColType::Raw(_) => composite_type_sql(ty, dialect),
    }
}

/// The fractional-second digits a temporal type writes under `precision`.
const fn digits_for(precision: Precision, default: Option<u32>) -> Option<u32> {
    match precision {
        Precision::Default => default,
        Precision::Unset => None,
        Precision::Digits(n) => Some(n),
    }
}

fn integer_type_sql(ty: &ColType, pg: bool) -> String {
    match ty {
        ColType::Boolean => "boolean",
        ColType::SmallInt | ColType::EnumInt(_) => "smallint",
        ColType::BigInt => "bigint",
        ColType::JoinKey if pg => "bigint",
        ColType::JoinKey => "integer",
        _ => "integer",
    }
    .to_owned()
}

fn fractional_type_sql(ty: &ColType, pg: bool) -> String {
    match ty {
        ColType::Float if pg => "double precision".to_owned(),
        ColType::Float => "float".to_owned(),
        ColType::Real => "real".to_owned(),
        ColType::Double if pg => "double precision".to_owned(),
        ColType::Double => "double".to_owned(),
        ColType::Decimal(Some((p, s))) if pg => format!("numeric({p}, {s})"),
        ColType::Decimal(None) if pg => "numeric".to_owned(),
        // Rails writes `decimal(10,2)` on SQLite, and its reader finds the scale in that spelling only
        // (`extract_scale` does not skip a space): a Rails model over `decimal(10, 2)` has no scale.
        ColType::Decimal(Some((p, s))) => format!("decimal({p},{s})"),
        _ => "decimal".to_owned(),
    }
}

fn plain_type_sql(ty: &ColType, pg: bool) -> String {
    match ty {
        ColType::String(Some(n)) => format!("varchar({n})"),
        ColType::Char(n) => format!("char({n})"),
        ColType::Binary if pg => "bytea".to_owned(),
        ColType::Binary => "blob".to_owned(),
        ColType::Date => "date".to_owned(),
        ColType::Uuid if pg => "uuid".to_owned(),
        ColType::Uuid => "char(36)".to_owned(),
        _ => "text".to_owned(),
    }
}

fn temporal_type_sql(ty: &ColType, precision: Precision, pg: bool) -> String {
    let digits = |default: Option<u32>| digits_for(precision, default);
    match ty {
        ColType::Time if pg => with_digits("time", digits(Some(6))),
        ColType::Time => with_digits("time", digits(None)),
        ColType::Timestamp if pg => {
            format!(
                "{} with time zone",
                with_digits("timestamp", digits(Some(6)))
            )
        }
        ColType::DateTime if pg => with_digits("timestamp", digits(Some(6))),
        // SQLite: the declared type Rails gives a datetime column (`datetime(6)`).
        _ => with_digits("datetime", digits(Some(6))),
    }
}

fn special_type_sql(ty: &ColType, precision: Precision, dialect: Dialect) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    Ok(match ty {
        // `interval(p)`: the fractional-second digits of the seconds field.
        ColType::Pg(PgKind::Interval) if pg => match digits_for(precision, None) {
            Some(n) => format!("interval({n})"),
            None => "interval".to_owned(),
        },
        ColType::Pg(kind) if pg => kind.cast().to_owned(),
        ColType::Pg(kind) => return Err(unsupported(kind.feature(), dialect)),
        ColType::Bits { varying, length } if pg => {
            let name = if *varying { "bit varying" } else { "bit" };
            length.map_or_else(|| name.to_owned(), |n| format!("{name}({n})"))
        }
        ColType::Bits { .. } => {
            return Err(unsupported(
                crate::pg_value::PgKind::Bits.feature(),
                dialect,
            ));
        }
        ColType::Jsonb if pg => "jsonb".to_owned(),
        _ => "json".to_owned(),
    })
}

fn composite_type_sql(ty: &ColType, dialect: Dialect) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    Ok(match ty {
        ColType::EnumNative { type_name, .. } if pg => quote_table(type_name),
        ColType::Array(element) if pg => {
            format!("{}[]", type_sql(element, Precision::Default, dialect)?)
        }
        ColType::Array(_) => return Err(unsupported("array columns", dialect)),
        ColType::Raw(declared) => declared.clone(),
        ColType::Xml if pg => "xml".to_owned(),
        ColType::Xml => return Err(unsupported("xml columns", dialect)),
        _ => "varchar".to_owned(),
    })
}

fn collation_sql(collation: &CollationDef, dialect: Dialect) -> Result<String> {
    Ok(match (collation, dialect) {
        (CollationDef::Binary, Dialect::Postgres) => "COLLATE \"C\"".to_owned(),
        (CollationDef::Binary, _) => "COLLATE BINARY".to_owned(),
        (CollationDef::NoCase, Dialect::Postgres) => {
            return Err(unsupported(
                "Collation::NoCase (use an expression index on lower(col))",
                dialect,
            ));
        }
        (CollationDef::NoCase, _) => "COLLATE NOCASE".to_owned(),
        (CollationDef::Named(name), _) => format!("COLLATE {}", quote(name)),
    })
}

/// The checks Loco derives from a column's type: enum membership on both dialects,
/// and on SQLite the range and length checks of §9.6.
fn derived_checks(column: &ColumnDef, dialect: Dialect) -> Vec<String> {
    let name = quote(&column.name);
    let mut out = Vec::new();
    match &column.ty {
        ColType::EnumText(values) => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        ColType::EnumNative { values, .. } if dialect == Dialect::Sqlite => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        ColType::EnumInt(values) => {
            let list: Vec<String> = values.iter().map(ToString::to_string).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        _ => {}
    }
    out
}

/// Everything after the type: nullability, default, keys, collation, checks.
fn column_spec(column: &ColumnDef, dialect: Dialect) -> Result<String> {
    let mut parts: Vec<String> = Vec::new();
    if column.identity {
        identity_spec(column, dialect, &mut parts)?;
        return Ok(parts.join(" "));
    }
    // Rails writes `type [DEFAULT ..] [NOT NULL]` (the sqlite3 adapter puts `COLLATE ..` before the default): a nullable column says nothing.
    let sqlite = dialect == Dialect::Sqlite;
    if sqlite && let Some(collation) = &column.collation {
        parts.push(collation_sql(collation, dialect)?);
    }
    if let Some(default) = &column.default {
        parts.push(column_default(column, default, dialect)?);
    }
    if let Some(generated) = &column.generated {
        let kind = if column.generated_virtual {
            "VIRTUAL"
        } else {
            "STORED"
        };
        parts.push(format!("GENERATED ALWAYS AS ({generated}) {kind}"));
    }
    constraint_flags(column, &mut parts);
    if let Some(collation) = column.collation.as_ref().filter(|_| !sqlite) {
        parts.push(collation_sql(collation, dialect)?);
    }
    if let Some(check) = &column.check {
        parts.push(format!("CHECK ({check})"));
    }
    parts.extend(derived_checks(column, dialect));
    Ok(parts.join(" "))
}

/// `NOT NULL`, `PRIMARY KEY` and `UNIQUE`, as the column asks.
fn constraint_flags(column: &ColumnDef, parts: &mut Vec<String>) {
    if !column.null {
        parts.push("NOT NULL".to_owned());
    }
    if column.primary_key {
        parts.push("PRIMARY KEY".to_owned());
    }
    if column.unique {
        parts.push("UNIQUE".to_owned());
    }
}

/// The spec of an identity column.
fn identity_spec(column: &ColumnDef, dialect: Dialect, parts: &mut Vec<String>) -> Result<()> {
    if dialect == Dialect::Sqlite {
        if !column.primary_key {
            return Err(unsupported("identity on a non-key column", dialect));
        }
        // Rails' sqlite3 adapter: `"id" integer PRIMARY KEY AUTOINCREMENT NOT NULL`.
        parts.push("PRIMARY KEY AUTOINCREMENT NOT NULL".to_owned());
    } else if column.serial && column.primary_key {
        // Rails' default `id`: `bigserial primary key`.
        parts.push("PRIMARY KEY".to_owned());
    } else {
        parts.push("NOT NULL GENERATED BY DEFAULT AS IDENTITY".to_owned());
        if column.primary_key {
            parts.push("PRIMARY KEY".to_owned());
        }
    }
    Ok(())
}

/// `DEFAULT ..` for a column.
fn column_default(column: &ColumnDef, default: &DefaultDef, dialect: Dialect) -> Result<String> {
    let mut text = default_sql(default, dialect)?;
    // Rails writes a whole number given as the default of a float or decimal column as `0.0`.
    if matches!(
        column.ty,
        ColType::Float | ColType::Real | ColType::Double | ColType::Decimal(_)
    ) && !text.is_empty()
        && text
            .trim_start_matches('-')
            .bytes()
            .all(|b| b.is_ascii_digit())
    {
        text.push_str(".0");
    }
    Ok(format!("DEFAULT {text}"))
}

fn column_type_sql(column: &ColumnDef, dialect: Dialect) -> Result<String> {
    if column.identity && dialect == Dialect::Sqlite {
        return Ok("integer".to_owned());
    }
    if column.identity && column.serial && column.primary_key && dialect == Dialect::Postgres {
        match column.ty {
            ColType::SmallInt => return Ok("smallserial".to_owned()),
            ColType::Integer => return Ok("serial".to_owned()),
            ColType::BigInt => return Ok("bigserial".to_owned()),
            _ => {}
        }
    }
    if dialect == Dialect::Postgres {
        // Rails: `text` and `bytea` are limitless, but a limit past 1 GB - 1 byte is an error.
        if let (Some(limit), Some(name)) = (
            column.limit,
            match column.ty {
                ColType::Text => Some("text"),
                ColType::Binary => Some("binary"),
                _ => None,
            },
        ) && limit > 0x3fff_ffff
        {
            return Err(Error::Configuration(format!(
                "No {name} type has byte size {limit}. The limit on {name} can be at most 1GB - 1byte."
            )));
        }
    }
    type_sql(&column.ty, column.precision, dialect)
}

const fn fk_action_sql(action: FkAction) -> &'static str {
    match action {
        FkAction::Restrict => "RESTRICT",
        FkAction::Cascade => "CASCADE",
        FkAction::SetNull => "SET NULL",
        FkAction::NoAction => "NO ACTION",
        FkAction::SetDefault => "SET DEFAULT",
    }
}

/// One table-level item of `CREATE TABLE ( .. )`.
fn push_item(out: &mut String, first: &mut bool, item: &str) {
    if !*first {
        out.push_str(", ");
    }
    *first = false;
    out.push_str(item);
}

/// `FOREIGN KEY (..) REFERENCES <ref_table> (..) [ON DELETE ..] [ON UPDATE ..]`.
fn fk_core(fk: &ForeignKeyDef, ref_table: &str) -> String {
    let mut sql = format!(
        "FOREIGN KEY ({}) REFERENCES {ref_table} ({})",
        quote_list(&fk.columns),
        quote_list(&fk.ref_columns)
    );
    if let Some(action) = fk.on_delete {
        let _ = write!(sql, " ON DELETE {}", fk_action_sql(action));
    }
    if let Some(action) = fk.on_update {
        let _ = write!(sql, " ON UPDATE {}", fk_action_sql(action));
    }
    sql
}

/// The foreign key written inside `CREATE TABLE`; PostgreSQL names it
/// (`CONSTRAINT "n"`), SQLite does not (Q7). On SQLite a schema-qualified `ref_table`
/// is written with its table part only (the legacy writer's `"r"`; SQLite rejects a
/// schema there).
fn inline_foreign_key(fk: &ForeignKeyDef, dialect: Dialect) -> Result<String> {
    // The name goes between quotes undoubled in the legacy writer (Q10).
    if fk.name.contains('"') {
        return Err(unsupported(
            "a foreign key name containing a double quote",
            dialect,
        ));
    }
    if dialect == Dialect::Postgres {
        return Ok(format!(
            "CONSTRAINT {} {}",
            quote(&fk.name),
            fk_core(fk, &quote_table(&fk.ref_table))
        ));
    }
    let table = fk
        .ref_table
        .split_once('.')
        .map_or(fk.ref_table.as_str(), |(_, table)| table);
    // Rails' sqlite3 adapter names an inline foreign key too and breaks it over lines:
    // `CONSTRAINT "fk_rails_.."\nFOREIGN KEY ("c")\n  REFERENCES "t" ("id")\n ON DELETE CASCADE` (D1854, D1943).
    let mut sql = format!(
        "CONSTRAINT {}\nFOREIGN KEY ({})\n  REFERENCES {} ({})\n ",
        quote(&fk.name),
        quote_list(&fk.columns),
        quote(table),
        quote_list(&fk.ref_columns)
    );
    let mut actions = Vec::new();
    if let Some(action) = fk.on_delete {
        actions.push(format!("ON DELETE {}", fk_action_sql(action)));
    }
    if let Some(action) = fk.on_update {
        actions.push(format!("ON UPDATE {}", fk_action_sql(action)));
    }
    sql.push_str(&actions.join(" "));
    Ok(sql)
}

/// `CREATE TABLE`, under `as_name` (the rebuild's `<table>__new`) when given.
fn create_table(
    def: &TableDef,
    as_name: &str,
    dialect: Dialect,
    if_not_exists: bool,
) -> Result<Vec<String>> {
    let mut items: Vec<String> = Vec::new();
    for column in &def.columns {
        items.push(
            format!(
                "{} {} {}",
                quote(&column.name),
                column_type_sql(column, dialect)?,
                column_spec(column, dialect)?
            )
            .trim_end()
            .to_owned(),
        );
    }
    if !def.primary_key.is_empty() {
        items.push(format!("PRIMARY KEY ({})", quote_list(&def.primary_key)));
    }
    let (inline, later) = foreign_key_items(def, dialect, &mut items)?;
    for check in &def.checks {
        // Rails' sqlite3 adapter writes the name as given: `CONSTRAINT age_ok CHECK (age >= 0)`.
        let name = if dialect == Dialect::Sqlite {
            check.name.clone()
        } else {
            quote(&check.name)
        };
        items.push(format!("CONSTRAINT {name} CHECK ({})", check.sql));
    }
    if !inline.is_empty() && items.is_empty() {
        // No parenthesised body to put the clause in.
        return Err(unsupported("a deferrable foreign key", dialect));
    }
    items.extend(inline);
    let mut statement = format!(
        "CREATE {}TABLE {}{}",
        if def.temporary {
            "TEMPORARY "
        } else if def.unlogged && dialect == Dialect::Postgres {
            "UNLOGGED "
        } else {
            ""
        },
        if if_not_exists { "IF NOT EXISTS " } else { "" },
        quote_table(as_name)
    );
    push_table_body(&mut statement, &items, dialect);
    if let Some(options) = &def.options {
        statement.push(' ');
        statement.push_str(options);
    }
    let mut out = vec![statement];
    out.extend(later);
    out.extend(comments(as_name, &def.columns, dialect));
    Ok(out)
}

/// The parenthesised body of a `CREATE TABLE`, when there are items.
fn push_table_body(statement: &mut String, items: &[String], dialect: Dialect) {
    if items.is_empty() {
        return;
    }
    let mut first = true;
    // Rails' sqlite3 adapter writes `("id" .., "x" ..)`, the other dialects keep ` ( .. )` (Q8).
    let (open, close) = if dialect == Dialect::Sqlite {
        (" (", ")")
    } else {
        (" ( ", " )")
    };
    statement.push_str(open);
    for item in items {
        push_item(statement, &mut first, item);
    }
    statement.push_str(close);
}

/// The foreign keys of a `CREATE TABLE`: inline ones are pushed to `items`; the result is the
/// (deferrable SQLite keys, `ALTER TABLE` statements for the rest).
fn foreign_key_items(
    def: &TableDef,
    dialect: Dialect,
    items: &mut Vec<String>,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut later = Vec::new();
    // Deferrable keys on SQLite go inline after the checks; on PostgreSQL (and a key
    // that is not validated) they are an ALTER TABLE after the CREATE.
    let mut inline = Vec::new();
    for fk in &def.foreign_keys {
        if fk.deferrable && dialect == Dialect::Sqlite {
            inline.push(format!(
                "CONSTRAINT {} {}",
                quote(&fk.name),
                foreign_key_clause(fk, dialect)
            ));
            continue;
        }
        if fk.deferrable || (!fk.validate && dialect == Dialect::Postgres) {
            later.push(add_foreign_key(fk, dialect));
            continue;
        }
        items.push(inline_foreign_key(fk, dialect)?);
    }
    Ok((inline, later))
}

/// A comment's text, or `NULL` for none; a blank one is none, as in Rails.
fn comment_literal(text: Option<&str>) -> String {
    match text {
        Some(text) if !text.trim().is_empty() => text_literal(text),
        _ => "NULL".to_owned(),
    }
}

fn comments(table: &str, columns: &[ColumnDef], dialect: Dialect) -> Vec<String> {
    if dialect != Dialect::Postgres {
        return Vec::new();
    }
    columns
        .iter()
        .filter_map(|c| {
            c.comment.as_ref().map(|text| {
                format!(
                    "COMMENT ON COLUMN {}.{} IS {}",
                    quote_table(table),
                    quote(&c.name),
                    comment_literal(Some(text))
                )
            })
        })
        .collect()
}

/// `CREATE INDEX`, and its `COMMENT ON INDEX` (PostgreSQL).
fn create_index_with_comment(
    index: &IndexDef,
    dialect: Dialect,
    if_not_exists: bool,
) -> Result<Vec<String>> {
    let mut out = vec![create_index(index, dialect, if_not_exists)?];
    if dialect == Dialect::Postgres
        && let Some(text) = &index.comment
    {
        out.push(format!(
            "COMMENT ON INDEX {} IS {}",
            quote(&index.name),
            comment_literal(Some(text))
        ));
    }
    Ok(out)
}

/// One column of an index: quoted, with its operator class and order.
fn index_column_text(index: &IndexDef, c: &String, dialect: Dialect) -> String {
    let mut text = quote(c);
    if let Some((_, class)) = index
        .opclass
        .iter()
        .find(|(col, _)| col == c && dialect == Dialect::Postgres)
    {
        text = format!("{text} {class}");
    }
    if let Some((_, order)) = index
        .order_text
        .iter()
        .find(|(col, _)| col == c && dialect == Dialect::Postgres)
    {
        text = format!("{text} {order}");
    } else if index.desc.contains(c) {
        text.push_str(" DESC");
    } else if let (Some(order), true) = (&index.order_all, dialect == Dialect::Postgres) {
        text = format!("{text} {order}");
    }
    text
}

fn create_index(index: &IndexDef, dialect: Dialect, if_not_exists: bool) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    let mut sql = String::from("CREATE ");
    if index.unique {
        sql.push_str("UNIQUE ");
    }
    sql.push_str("INDEX ");
    if index.concurrently && pg {
        sql.push_str("CONCURRENTLY ");
    }
    if if_not_exists {
        sql.push_str("IF NOT EXISTS ");
    }
    let _ = write!(
        sql,
        "{} ON {}",
        quote(&index.name),
        quote_table(&index.table)
    );
    if let (Some(method), true) = (&index.using, pg) {
        let _ = write!(sql, " USING {method}");
    }
    if let Some(expression) = &index.expression {
        let _ = write!(sql, " ({expression})");
    } else {
        // `lengths` is never rendered: Rails uses it on MySQL only (D76.4).
        let columns: Vec<String> = index
            .columns
            .iter()
            .map(|c| index_column_text(index, c, dialect))
            .collect();
        let _ = write!(sql, " ({})", columns.join(", "));
    }
    if !index.include.is_empty() {
        if !pg {
            return Err(unsupported("index include", dialect));
        }
        let _ = write!(sql, " INCLUDE ({})", quote_list(&index.include));
    }
    if index.nulls_not_distinct {
        if !pg {
            return Err(unsupported("nulls_not_distinct", dialect));
        }
        sql.push_str(" NULLS NOT DISTINCT");
    }
    if let Some(predicate) = &index.where_ {
        let _ = write!(sql, " WHERE {predicate}");
    }
    Ok(sql)
}

/// An index name, in the schema of its table when the table is `schema.table`: an index
/// lives next to its table, which a bare name does not find outside the search path. A name
/// that already carries its schema (`test_schema.things_Index`, as Rails accepts) is quoted
/// part by part instead (D1830).
fn index_ref(table: &str, name: &str) -> String {
    // Rails' PostgreSQL `remove_index`: a `schema.` prefix on the name counts only when it is the
    // table's schema (or the table has none); a generated name such as
    // `index_m2_schema.values_on_value` keeps its dot and takes the table's schema.
    let table_schema = table.split_once('.').map(|(schema, _)| schema);
    if let Some((schema, bare)) = name.split_once('.')
        && table_schema.is_none_or(|t| t == schema)
    {
        return format!("{}.{}", quote(schema), quote(bare));
    }
    match table.split_once('.') {
        Some((schema, _)) => format!("{}.{}", quote(schema), quote(name)),
        None => quote(name),
    }
}

fn drop_index(index: &IndexDef, dialect: Dialect) -> String {
    let name = index_ref(&index.table, &index.name);
    let concurrently = if index.concurrently && dialect == Dialect::Postgres {
        "CONCURRENTLY "
    } else {
        ""
    };
    let if_exists = if index.if_exists { "IF EXISTS " } else { "" };
    format!("DROP INDEX {concurrently}{if_exists}{name}")
}

/// `FOREIGN KEY (…) REFERENCES … [ON …] [DEFERRABLE INITIALLY …] [NOT VALID]`.
fn foreign_key_clause(fk: &ForeignKeyDef, dialect: Dialect) -> String {
    let mut sql = fk_core(fk, &quote_table(&fk.ref_table));
    if fk.deferrable {
        sql.push_str(if fk.immediate {
            " DEFERRABLE INITIALLY IMMEDIATE"
        } else {
            " DEFERRABLE INITIALLY DEFERRED"
        });
    }
    // SQLite has no unvalidated constraints; Rails ignores `validate: false` there.
    if !fk.validate && dialect == Dialect::Postgres {
        sql.push_str(" NOT VALID");
    }
    sql
}

fn add_foreign_key(fk: &ForeignKeyDef, dialect: Dialect) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} {}",
        quote_table(&fk.table),
        quote(&fk.name),
        foreign_key_clause(fk, dialect)
    )
}

fn add_check(table: &str, check: &CheckDef) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({})",
        quote_table(table),
        quote(&check.name),
        check.sql
    ) + if check.validate { "" } else { " NOT VALID" }
}

/// `VALIDATE CONSTRAINT`; SQLite has no `NOT VALID` state, so nothing is left to validate.
fn validate_constraint(table: &str, name: &str, dialect: Dialect) -> Vec<String> {
    if dialect == Dialect::Postgres {
        vec![format!(
            "ALTER TABLE {} VALIDATE CONSTRAINT {}",
            quote_table(table),
            quote(name)
        )]
    } else {
        Vec::new()
    }
}

/// The steps of a bulk `change_table`: on PostgreSQL the consecutive column changes are one
/// `ALTER TABLE` (the other statements they bring, comments, follow it); anything else ends
/// the group and runs as it is. Elsewhere, one statement per step.
fn render_bulk(table: &str, ops: &[DdlOp], dialect: Dialect) -> Result<Vec<String>> {
    let prefix = format!("ALTER TABLE {} ", quote_table(table));
    let mut out = Vec::new();
    let mut actions: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    let flush = |out: &mut Vec<String>, actions: &mut Vec<String>, after: &mut Vec<String>| {
        if !actions.is_empty() {
            out.push(format!("{prefix}{}", actions.join(", ")));
            actions.clear();
        }
        out.append(after);
    };
    for op in ops {
        let statements = render(op, dialect)?;
        let combinable = dialect == Dialect::Postgres
            && matches!(
                op,
                DdlOp::AddColumn { .. }
                    | DdlOp::RemoveColumn { .. }
                    | DdlOp::ChangeColumn { .. }
                    | DdlOp::ChangeNull { .. }
                    | DdlOp::ChangeDefault { .. }
            );
        if combinable {
            for statement in statements {
                match statement.strip_prefix(&prefix) {
                    Some(action) => actions.push(action.to_owned()),
                    None => after.push(statement),
                }
            }
        } else {
            flush(&mut out, &mut actions, &mut after);
            out.extend(statements);
        }
    }
    flush(&mut out, &mut actions, &mut after);
    Ok(out)
}

fn deferral_sql(deferrable: Option<Deferral>) -> &'static str {
    match deferrable {
        None => "",
        Some(Deferral::Immediate) => " DEFERRABLE INITIALLY IMMEDIATE",
        Some(Deferral::Deferred) => " DEFERRABLE INITIALLY DEFERRED",
    }
}

fn add_unique(u: &UniqueDef) -> String {
    let body = match &u.using_index {
        Some(index) => format!("UNIQUE USING INDEX {}", quote(index)),
        None if u.nulls_not_distinct => {
            format!("UNIQUE NULLS NOT DISTINCT ({})", quote_list(&u.columns))
        }
        None => format!("UNIQUE ({})", quote_list(&u.columns)),
    };
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} {body}{}",
        quote_table(&u.table),
        quote(&u.name),
        deferral_sql(u.deferrable)
    )
}

fn add_exclusion(e: &ExclusionDef) -> String {
    let mut sql = format!(
        "ALTER TABLE {} ADD CONSTRAINT {} EXCLUDE",
        quote_table(&e.table),
        quote(&e.name)
    );
    if let Some(using) = &e.using {
        let _ = write!(sql, " USING {using}");
    }
    let _ = write!(sql, " ({})", e.expression);
    if let Some(predicate) = &e.where_ {
        let _ = write!(sql, " WHERE ({predicate})");
    }
    sql + deferral_sql(e.deferrable)
}

fn drop_constraint(table: &str, name: &str) -> String {
    format!(
        "ALTER TABLE {} DROP CONSTRAINT {}",
        quote_table(table),
        quote(name)
    )
}

fn alter(table: &str, action: &str) -> String {
    format!("ALTER TABLE {} {action}", quote_table(table))
}

/// `DROP TABLE`, quoted per part.
fn drop_table(name: &str, if_exists: bool) -> String {
    format!(
        "DROP TABLE {}{}",
        if if_exists { "IF EXISTS " } else { "" },
        quote_table(name)
    )
}

/// `ALTER TABLE a RENAME TO b`; both names are one identifier each (Q9), so a dotted
/// name is not split.
/// What Rails' PostgreSQL `rename_table` does besides `ALTER TABLE .. RENAME`: the primary key
/// index follows the table name, and so does each sequence the table owns when it is named
/// after the table and the column (`<table>_<column>_seq`, a serial or identity key).
/// The sequence is addressed through its own schema, so a schema-qualified table renames too.
fn rename_table_objects(from: &str, to: &str) -> Vec<String> {
    // Rails renames the new name's table part inside the old table's schema.
    let (schema, from) = split_table_name(from);
    let (_, to) = split_table_name(to);
    let (from, to) = (from.as_str(), to.as_str());
    let in_schema = |name: &str| match &schema {
        Some(schema) => format!("{}.{}", quote(schema), quote(name)),
        None => quote(name),
    };
    let lit = |s: &str| format!("'{}'", s.replace('\'', "''"));
    // PostgreSQL cuts identifiers at 63 bytes: a long table name makes `<to>_pkey`
    // the table's own name, which cannot be taken twice, so that rename is skipped.
    let new_pkey = format!("{to}_pkey");
    let cut = (0..=63.min(new_pkey.len()))
        .rev()
        .find(|&i| new_pkey.is_char_boundary(i))
        .unwrap_or(0);
    let to_cut = (0..=63.min(to.len()))
        .rev()
        .find(|&i| to.is_char_boundary(i))
        .unwrap_or(0);
    let mut out = Vec::new();
    if new_pkey[..cut] != to[..to_cut] {
        out.push(format!(
            "ALTER INDEX IF EXISTS {} RENAME TO {}",
            in_schema(&format!("{from}_pkey")),
            quote(&new_pkey)
        ));
    }
    out.push(format!(
            "DO $$ DECLARE r record; BEGIN \
             FOR r IN SELECT n.nspname AS sch, s.relname AS seq, a.attname AS col FROM pg_depend d \
             JOIN pg_class s ON s.oid = d.objid AND s.relkind = 'S' \
             JOIN pg_namespace n ON n.oid = s.relnamespace \
             JOIN pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid \
             WHERE d.refobjid = to_regclass({to_q})::oid AND d.deptype IN ('a', 'i') \
             AND s.relname = {from_l} || '_' || a.attname || '_seq' \
             AND left({to_l} || '_' || a.attname || '_seq', 63) <> {to_cut_l} LOOP \
             EXECUTE format('ALTER SEQUENCE %I.%I RENAME TO %I', r.sch, r.seq, {to_l} || '_' || r.col || '_seq'); \
             END LOOP; END $$",
            to_q = lit(&in_schema(to)),
            from_l = lit(from),
            to_l = lit(to),
            to_cut_l = lit(&to[..to_cut]),
        ));
    out
}

fn rename_table(from: &str, to: &str) -> String {
    // The new name is the table part only: the table stays in its schema.
    let (_, to) = split_table_name(to);
    format!("ALTER TABLE {} RENAME TO {}", quote_table(from), quote(&to))
}

fn add_column(
    table: &str,
    column: &ColumnDef,
    dialect: Dialect,
    if_not_exists: bool,
) -> Result<String> {
    Ok(alter(
        table,
        format!(
            "ADD {}{}{} {} {}",
            // Rails' sqlite3 adapter writes `ADD "x" ..`.
            if dialect == Dialect::Sqlite {
                ""
            } else {
                "COLUMN "
            },
            if if_not_exists { "IF NOT EXISTS " } else { "" },
            quote(&column.name),
            column_type_sql(column, dialect)?,
            column_spec(column, dialect)?
        )
        .trim_end(),
    ))
}

fn pg_only(op: &'static str, dialect: Dialect) -> Result<()> {
    if dialect == Dialect::Postgres {
        Ok(())
    } else {
        // `migrate` turns these into a table rebuild on SQLite (§10.6).
        Err(unsupported(op, dialect))
    }
}

fn change_column(
    table: &str,
    column: &ColumnDef,
    using: Option<&str>,
    dialect: Dialect,
) -> Result<Vec<String>> {
    pg_only("change_column without a rebuild", dialect)?;
    let t = quote_table(table);
    let c = quote(&column.name);
    let ty = type_sql(&column.ty, column.precision, dialect)?;
    let mut ty_clause = format!("ALTER TABLE {t} ALTER COLUMN {c} TYPE {ty}");
    if let Some(collation) = &column.collation {
        let _ = write!(ty_clause, " {}", collation_sql(collation, dialect)?);
    }
    // Rails (`change_column_for_alter`, postgresql/schema_statements.rb) adds no `USING`
    // unless `using:` or `cast_as:` is given: PostgreSQL then refuses a type with no
    // automatic cast (`varchar` to `varchar[]`).
    match using {
        Some(expr) if expr == crate::ast::ddl::CAST_AS_USING => {
            let _ = write!(ty_clause, " USING CAST({c} AS {ty})");
        }
        Some(expr) => {
            let _ = write!(ty_clause, " USING {expr}");
        }
        None => {}
    }
    // The old default goes first: PostgreSQL casts it with the column, and refuses when it
    // has no automatic cast (`'3'::varchar` to `integer`). The new one is set below.
    let mut out = Vec::new();
    if !column.keep_default {
        out.push(format!("ALTER TABLE {t} ALTER COLUMN {c} DROP DEFAULT"));
    }
    out.push(ty_clause);
    // Rails changes the nullability only when `null:` is given (`change_column_null_for_alter`).
    if !column.keep_null {
        out.push(format!(
            "ALTER TABLE {t} ALTER COLUMN {c} {}",
            if column.null {
                "DROP NOT NULL"
            } else {
                "SET NOT NULL"
            }
        ));
    }
    // Likewise the default (Rails: `if options.key?(:default)`).
    if !column.keep_default {
        out.push(match &column.default {
            Some(default) => format!(
                "ALTER TABLE {t} ALTER COLUMN {c} SET DEFAULT {}",
                default_sql(default, dialect)?
            ),
            None => format!("ALTER TABLE {t} ALTER COLUMN {c} DROP DEFAULT"),
        });
    }
    out.extend(comments(table, std::slice::from_ref(column), dialect));
    Ok(out)
}

fn rebuild(
    def: &TableDef,
    indexes: &[IndexDef],
    copy: &[String],
    dialect: Dialect,
) -> Result<Vec<String>> {
    let temp = format!("{}__new", def.name);
    let mut out = create_table(def, &temp, dialect, false)?;
    if !copy.is_empty() {
        let list: Vec<String> = copy.iter().map(|name| quote(name)).collect();
        let list = list.join(", ");
        out.push(format!(
            "INSERT INTO {} ({list}) SELECT {list} FROM {}",
            quote_table(&temp),
            quote_table(&def.name)
        ));
    }
    // The table names are read like `create_table` and `rename_table` read them (D694): a
    // `schema.t` name stays in its schema in every statement of the rebuild.
    out.push(format!("DROP TABLE {}", quote_table(&def.name)));
    out.push(rename_table(&temp, &def.name));
    for index in indexes {
        out.push(create_index(index, dialect, false)?);
    }
    Ok(out)
}

/// Renders the table operations.
#[allow(clippy::too_many_lines)]
fn render_table_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::CreateTable { def, indexes, cond } => {
            let mut out = create_table(def, &def.name, dialect, cond.skip)?;
            for index in indexes {
                out.extend(create_index_with_comment(index, dialect, cond.skip)?);
            }
            out
        }
        DdlOp::DropTable { name, cond } => vec![drop_table(name, cond.skip)],
        DdlOp::DropTableCascade { name } => vec![format!(
            "DROP TABLE IF EXISTS {}{}",
            quote_table(name),
            if pg { " CASCADE" } else { "" }
        )],
        DdlOp::CreateTableAs {
            name,
            postgres,
            sqlite,
        } => {
            // The query text is raw SQL (`create_table_as`) or a typed query's own rendering.
            let sql = if pg { postgres } else { sqlite };
            let Some(sql) = sql else {
                return Err(unsupported("create_table_as of this query", dialect));
            };
            vec![format!("CREATE TABLE {} AS {sql}", quote_table(name))]
        }
        DdlOp::RenameTable { from, to } => {
            let mut out = vec![rename_table(from, to)];
            if pg {
                out.extend(rename_table_objects(from, to));
            }
            out
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the column operations.
#[allow(clippy::too_many_lines)]
fn render_column_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::AddColumn {
            table,
            column,
            cond,
        } => {
            let mut out = vec![add_column(table, column, dialect, cond.skip && pg)?];
            out.extend(comments(table, std::slice::from_ref(column), dialect));
            out
        }
        DdlOp::RemoveColumn { table, name, cond } => {
            vec![alter(
                table,
                &format!(
                    "DROP COLUMN {}{}",
                    if cond.skip { "IF EXISTS " } else { "" },
                    quote(name)
                ),
            )]
        }
        DdlOp::RenameColumn { table, from, to } => vec![alter(
            table,
            &format!("RENAME COLUMN {} TO {}", quote(from), quote(to)),
        )],
        DdlOp::ChangeColumn {
            table,
            column,
            using,
        } => change_column(table, column, using.as_deref(), dialect)?,
        DdlOp::ChangeNull {
            table,
            column,
            null,
        } => {
            pg_only("change_null without a rebuild", dialect)?;
            vec![format!(
                "ALTER TABLE {} ALTER COLUMN {} {}",
                quote_table(table),
                quote(column),
                if *null {
                    "DROP NOT NULL"
                } else {
                    "SET NOT NULL"
                }
            )]
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the default, backfill and comment operations.
#[allow(clippy::too_many_lines)]
fn render_default_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::ChangeDefault { table, column, to } => {
            pg_only("change_default without a rebuild", dialect)?;
            vec![match to {
                Some(default) => format!(
                    "ALTER TABLE {} ALTER COLUMN {} SET DEFAULT {}",
                    quote_table(table),
                    quote(column),
                    default_sql(default, dialect)?
                ),
                None => format!(
                    "ALTER TABLE {} ALTER COLUMN {} DROP DEFAULT",
                    quote_table(table),
                    quote(column)
                ),
            }]
        }
        DdlOp::Backfill {
            table,
            column,
            value,
        } => vec![format!(
            "UPDATE {} SET {c} = {} WHERE {c} IS NULL",
            quote_table(table),
            ddl_literal(value, dialect)?,
            c = quote(column)
        )],
        DdlOp::SetTableComment {
            table,
            comment,
            alter,
        } => {
            if pg {
                vec![format!(
                    "COMMENT ON TABLE {} IS {}",
                    quote_table(table),
                    comment_literal(comment.as_deref())
                )]
            } else if *alter {
                // Rails: "SQLite3Adapter does not support changing table comments".
                return Err(unsupported("change_table_comment", dialect));
            } else {
                Vec::new()
            }
        }
        DdlOp::SetColumnComment {
            table,
            column,
            comment,
        } => {
            if pg {
                vec![format!(
                    "COMMENT ON COLUMN {}.{} IS {}",
                    quote_table(table),
                    quote(column),
                    comment_literal(comment.as_deref())
                )]
            } else {
                // Rails: "SQLite3Adapter does not support changing column comments".
                return Err(unsupported("change_column_comment", dialect));
            }
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the index operations.
#[allow(clippy::too_many_lines)]
fn render_index_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::AddIndex(index) => create_index_with_comment(index, dialect, index.if_exists)?,
        DdlOp::RemoveIndex(index) => vec![drop_index(index, dialect)],
        DdlOp::RenameIndex { from, to } if pg => vec![format!(
            "ALTER INDEX {} RENAME TO {}",
            index_ref(&to.table, from),
            quote(&to.name)
        )],
        DdlOp::RenameIndex { from, to } => vec![
            format!("DROP INDEX {}", quote(from)),
            create_index(to, dialect, false)?,
        ],
        DdlOp::RenameIndexTo { table, from, to } if pg => vec![format!(
            "ALTER INDEX {} RENAME TO {}",
            index_ref(table, from),
            quote(to)
        )],
        DdlOp::RenameIndexTo { .. } => {
            return Err(unsupported(
                "rename_index of a table the migrations did not make",
                dialect,
            ))
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the foreign key and constraint-name operations.
#[allow(clippy::too_many_lines)]
fn render_foreign_key_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::AddForeignKey(fk) => {
            pg_only("add_foreign_key without a rebuild", dialect)?;
            vec![add_foreign_key(fk, dialect)]
        }
        DdlOp::RemoveForeignKey(fk) => {
            pg_only("remove_foreign_key without a rebuild", dialect)?;
            vec![drop_constraint(&fk.table, &fk.name)]
        }
        DdlOp::ValidateForeignKey(fk) => validate_constraint(&fk.table, &fk.name, dialect),
        DdlOp::ValidateConstraint { table, name } => validate_constraint(table, name, dialect),
        DdlOp::RenameConstraint { table, from, to } if pg => vec![format!(
            "ALTER TABLE {} RENAME CONSTRAINT {} TO {}",
            quote_table(table),
            quote(from),
            quote(to)
        )],
        DdlOp::RenameConstraint { .. } => return Err(unsupported("rename_constraint", dialect)),
        _ => return Err(misrouted_op()),
    })
}

/// Renders the unique, exclusion and check operations.
#[allow(clippy::too_many_lines)]
fn render_key_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    Ok(match op {
        DdlOp::AddUnique(u) => {
            pg_only("unique constraints", dialect)?;
            vec![add_unique(u)]
        }
        DdlOp::RemoveUnique(u) => {
            pg_only("unique constraints", dialect)?;
            vec![drop_constraint(&u.table, &u.name)]
        }
        DdlOp::AddExclusion(e) => {
            pg_only("exclusion constraints", dialect)?;
            vec![add_exclusion(e)]
        }
        DdlOp::RemoveExclusion(e) => {
            pg_only("exclusion constraints", dialect)?;
            vec![drop_constraint(&e.table, &e.name)]
        }
        DdlOp::AddCheck { table, check } => {
            pg_only("add_check without a rebuild", dialect)?;
            vec![add_check(table, check)]
        }
        DdlOp::RemoveCheck { table, check } => {
            pg_only("remove_check without a rebuild", dialect)?;
            vec![drop_constraint(table, &check.name)]
        }
        DdlOp::ValidateCheck { table, name } => {
            pg_only("validate_check", dialect)?;
            vec![format!(
                "ALTER TABLE {} VALIDATE CONSTRAINT {}",
                quote_table(table),
                quote(name)
            )]
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the enum operations.
#[allow(clippy::too_many_lines)]
fn render_enum_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::CreateEnum { name, values } if pg => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            // Rails' `create_enum` creates the type only when it is not there (a guarded `DO` block).
            let (schema, bare) = split_table_name(name);
            let schema = schema.map_or_else(|| "current_schema()".to_owned(), |s| text_literal(&s));
            vec![format!(
                "DO $$\nBEGIN\n    IF NOT EXISTS (\n      SELECT 1\n      FROM pg_type t\n      JOIN pg_namespace n ON t.typnamespace = n.oid\n      WHERE t.typname = {}\n        AND n.nspname = {schema}\n    ) THEN\n        CREATE TYPE {} AS ENUM ({});\n    END IF;\nEND\n$$;",
                text_literal(&bare),
                quote_table(name),
                list.join(", ")
            )]
        }
        DdlOp::DropEnum { name, if_exists } if pg => vec![format!(
            "DROP TYPE {}{}",
            if *if_exists { "IF EXISTS " } else { "" },
            quote_table(name)
        )],
        DdlOp::AddEnumValue { name, value } if pg => vec![format!(
            "ALTER TYPE {} ADD VALUE {}",
            quote_table(name),
            text_literal(value)
        )],
        DdlOp::RenameEnum { from, to } if pg => vec![format!(
            "ALTER TYPE {} RENAME TO {}",
            quote_table(from),
            quote(to.rsplit_once('.').map_or(to.as_str(), |(_, t)| t))
        )],
        DdlOp::RenameEnumValue { name, from, to } if pg => vec![format!(
            "ALTER TYPE {} RENAME VALUE {} TO {}",
            quote_table(name),
            text_literal(from),
            text_literal(to)
        )],
        // SQLite has no enum types: `enum_native` columns carry a CHECK instead.
        DdlOp::CreateEnum { .. }
        | DdlOp::DropEnum { .. }
        | DdlOp::AddEnumValue { .. }
        | DdlOp::RenameEnum { .. }
        | DdlOp::RenameEnumValue { .. } => Vec::new(),
        _ => return Err(misrouted_op()),
    })
}

/// Renders the type and domain operations.
#[allow(clippy::too_many_lines)]
fn render_type_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    Ok(match op {
        DdlOp::CreateType { name, fields } => {
            pg_only("create_type", dialect)?;
            let list = fields
                .iter()
                .map(|(n, t)| {
                    Ok(format!(
                        "{} {}",
                        quote(n),
                        type_sql(t, Precision::Default, dialect)?
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            vec![format!(
                "CREATE TYPE {} AS ({})",
                quote_table(name),
                list.join(", ")
            )]
        }
        DdlOp::DropType { name } => {
            pg_only("drop_type", dialect)?;
            vec![format!("DROP TYPE {}", quote_table(name))]
        }
        DdlOp::CreateDomain { name, base } => {
            pg_only("create_domain", dialect)?;
            vec![format!(
                "CREATE DOMAIN {} AS {}",
                quote_table(name),
                type_sql(base, Precision::Default, dialect)?
            )]
        }
        DdlOp::DropDomain { name } => {
            pg_only("drop_domain", dialect)?;
            vec![format!("DROP DOMAIN {}", quote_table(name))]
        }
        _ => return Err(misrouted_op()),
    })
}

/// Renders the views, raw SQL, virtual tables and rebuilds.
#[allow(clippy::too_many_lines)]
fn render_raw_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::Bulk { table, ops } => render_bulk(table, ops, dialect)?,
        DdlOp::Rebuild { def, indexes, copy } => rebuild(def, indexes, copy, dialect)?,

        // `module` and `args` are raw SQL, as in Rails.
        DdlOp::CreateVirtualTable { name, module, args } if !pg => vec![format!(
            "CREATE VIRTUAL TABLE {} USING {module}({})",
            quote_table(name),
            args.join(", ")
        )],
        DdlOp::DropVirtualTable { name } if !pg => {
            vec![format!("DROP TABLE {}", quote_table(name))]
        }
        DdlOp::CreateVirtualTable { .. } => {
            return Err(unsupported("create_virtual_table", dialect));
        }
        DdlOp::DropVirtualTable { .. } => return Err(unsupported("drop_virtual_table", dialect)),
        DdlOp::CreateView { name, sql } => {
            vec![format!("CREATE VIEW {} AS {sql}", quote(name))]
        }
        DdlOp::DropView { name } => vec![format!("DROP VIEW {}", quote(name))],
        DdlOp::Execute(sql) => vec![sql.clone()],
        DdlOp::Data { .. } => Vec::new(),
        _ => return Err(misrouted_op()),
    })
}

/// Renders the extension and range type operations.
#[allow(clippy::too_many_lines)]
fn render_extension_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::CreateRangeType {
            name,
            subtype,
            subtype_diff,
            collation,
        } => {
            pg_only("create_range_type", dialect)?;
            let mut opts = vec![format!(
                "subtype = {}",
                type_sql(subtype, Precision::Default, dialect)?
            )];
            if let Some(f) = subtype_diff {
                opts.push(format!("subtype_diff = {f}"));
            }
            if let Some(c) = collation {
                opts.push(format!("collation = {}", quote(c)));
            }
            vec![format!(
                "CREATE TYPE {} AS RANGE ({})",
                quote_table(name),
                opts.join(", ")
            )]
        }
        DdlOp::EnableExtension { name } if pg => {
            // Rails: `schema.name` is `CREATE EXTENSION IF NOT EXISTS "name" SCHEMA schema`.
            let (schema, ext) = match name.rsplit_once('.') {
                Some((schema, ext)) => (Some(schema), ext),
                None => (None, name.as_str()),
            };
            vec![format!(
                "CREATE EXTENSION IF NOT EXISTS {}{}",
                quote(ext),
                schema.map_or_else(String::new, |s| format!(" SCHEMA {}", quote(s)))
            )]
        }
        // An extension is unique per database, so a `schema.name` drops by its name.
        DdlOp::DisableExtension { name, cascade } if pg => vec![format!(
            "DROP EXTENSION IF EXISTS {}{}",
            quote(name.rsplit('.').next().unwrap_or(name)),
            if *cascade { " CASCADE" } else { "" }
        )],
        DdlOp::EnableExtension { .. } => return Err(unsupported("enable_extension", dialect)),
        DdlOp::DisableExtension { .. } => return Err(unsupported("disable_extension", dialect)),
        _ => return Err(misrouted_op()),
    })
}

/// Renders the schema operations.
#[allow(clippy::too_many_lines)]
fn render_schema_op(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::CreateSchema {
            name,
            if_not_exists,
            force,
        } if pg => {
            let mut out = Vec::new();
            if *force {
                out.push(format!("DROP SCHEMA IF EXISTS {} CASCADE", quote(name)));
            }
            out.push(format!(
                "CREATE SCHEMA {}{}",
                if *if_not_exists { "IF NOT EXISTS " } else { "" },
                quote(name)
            ));
            out
        }
        DdlOp::DropSchema { name, if_exists } if pg => vec![format!(
            "DROP SCHEMA {}{} CASCADE",
            if *if_exists { "IF EXISTS " } else { "" },
            quote(name)
        )],
        DdlOp::RenameSchema { from, to } if pg => vec![format!(
            "ALTER SCHEMA {} RENAME TO {}",
            quote(from),
            quote(to)
        )],
        DdlOp::CreateSchema { .. } => return Err(unsupported("create_schema", dialect)),
        DdlOp::DropSchema { .. } => return Err(unsupported("drop_schema", dialect)),
        DdlOp::RenameSchema { .. } => return Err(unsupported("rename_schema", dialect)),
        _ => return Err(misrouted_op()),
    })
}

/// The statements for one operation, as text.
pub fn render(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    match op {
        DdlOp::CreateTable { .. }
        | DdlOp::DropTable { .. }
        | DdlOp::DropTableCascade { .. }
        | DdlOp::CreateTableAs { .. }
        | DdlOp::RenameTable { .. } => render_table_op(op, dialect),
        DdlOp::AddColumn { .. }
        | DdlOp::RemoveColumn { .. }
        | DdlOp::RenameColumn { .. }
        | DdlOp::ChangeColumn { .. }
        | DdlOp::ChangeNull { .. } => render_column_op(op, dialect),
        DdlOp::ChangeDefault { .. }
        | DdlOp::Backfill { .. }
        | DdlOp::SetTableComment { .. }
        | DdlOp::SetColumnComment { .. } => render_default_op(op, dialect),
        DdlOp::AddIndex(_)
        | DdlOp::RemoveIndex(_)
        | DdlOp::RenameIndex { .. }
        | DdlOp::RenameIndexTo { .. } => render_index_op(op, dialect),
        DdlOp::AddForeignKey(_)
        | DdlOp::RemoveForeignKey(_)
        | DdlOp::ValidateForeignKey(_)
        | DdlOp::ValidateConstraint { .. }
        | DdlOp::RenameConstraint { .. } => render_foreign_key_op(op, dialect),
        DdlOp::AddUnique(_)
        | DdlOp::RemoveUnique(_)
        | DdlOp::AddExclusion(_)
        | DdlOp::RemoveExclusion(_)
        | DdlOp::AddCheck { .. }
        | DdlOp::RemoveCheck { .. }
        | DdlOp::ValidateCheck { .. } => render_key_op(op, dialect),
        DdlOp::CreateEnum { .. }
        | DdlOp::DropEnum { .. }
        | DdlOp::AddEnumValue { .. }
        | DdlOp::RenameEnum { .. }
        | DdlOp::RenameEnumValue { .. } => render_enum_op(op, dialect),
        DdlOp::CreateType { .. }
        | DdlOp::DropType { .. }
        | DdlOp::CreateDomain { .. }
        | DdlOp::DropDomain { .. } => render_type_op(op, dialect),
        DdlOp::CreateView { .. }
        | DdlOp::DropView { .. }
        | DdlOp::Execute(_)
        | DdlOp::Data { .. }
        | DdlOp::CreateVirtualTable { .. }
        | DdlOp::DropVirtualTable { .. }
        | DdlOp::Rebuild { .. }
        | DdlOp::Bulk { .. } => render_raw_op(op, dialect),
        DdlOp::EnableExtension { .. }
        | DdlOp::DisableExtension { .. }
        | DdlOp::CreateRangeType { .. } => render_extension_op(op, dialect),
        DdlOp::CreateSchema { .. } | DdlOp::DropSchema { .. } | DdlOp::RenameSchema { .. } => {
            render_schema_op(op, dialect)
        }
    }
}

fn misrouted_op() -> Error {
    Error::Configuration("an operation was routed to the wrong renderer".to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn quote_table_keeps_quoted_parts_whole() {
        assert_eq!(super::quote_table("a.b"), r#""a"."b""#);
        assert_eq!(
            super::quote_table(r#"schema_name."table.name""#),
            r#""schema_name"."table.name""#
        );
        assert_eq!(super::quote_table(r#""table.name""#), r#""table.name""#);
        assert_eq!(super::quote_table(r#"s."Things""#), r#""s"."Things""#);
        assert_eq!(super::split_table_name("t"), (None, "t".to_owned()));
    }

    use super::{quote_table, render};
    use crate::ast::ddl::{
        CheckDef, ColType, ColumnDef, DdlOp, FkAction, ForeignKeyDef, IndexDef, Presence, TableDef,
    };
    use crate::error::{Dialect, Error};

    fn fk(name: &str) -> ForeignKeyDef {
        ForeignKeyDef {
            name: name.to_owned(),
            table: "posts".to_owned(),
            columns: vec!["user_id".to_owned()],
            ref_table: "users".to_owned(),
            ref_columns: vec!["id".to_owned()],
            on_delete: Some(FkAction::Cascade),
            on_update: None,
            deferrable: false,
            immediate: false,
            validate: true,
            if_exists: false,
            undo: false,
            any_column: false,
        }
    }

    fn posts(fk_name: &str) -> TableDef {
        let mut id = ColumnDef::new("id", ColType::BigInt);
        id.identity = true;
        id.primary_key = true;
        TableDef {
            name: "posts".to_owned(),
            columns: vec![id, ColumnDef::new("user_id", ColType::BigInt)],
            primary_key: Vec::new(),
            foreign_keys: vec![fk(fk_name)],
            checks: vec![CheckDef {
                validate: true,
                name: "posts_ck".to_owned(),
                sql: "user_id > 0".to_owned(),
                if_exists: false,
                undo: false,
            }],
            temporary: false,
            unlogged: false,
            options: None,
        }
    }

    fn tags() -> TableDef {
        TableDef {
            name: "tags".to_owned(),
            columns: vec![
                ColumnDef::new("post_id", ColType::BigInt),
                ColumnDef::new("tag", ColType::Text),
            ],
            primary_key: vec!["post_id".to_owned(), "tag".to_owned()],
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            temporary: false,
            unlogged: false,
            options: None,
        }
    }

    /// Every op that used to reach a sea-query schema builder (`PANIC_AUDIT.md`, U4), on
    /// both dialects, pinned by text.
    #[test]
    fn ddl_ops_render_on_both_dialects() {
        let index = IndexDef {
            name: "tags_tag".to_owned(),
            table: "tags".to_owned(),
            columns: vec!["tag".to_owned()],
            expression: None,
            unique: false,
            where_: None,
            nulls_not_distinct: false,
            concurrently: false,
            using: None,
            include: Vec::new(),
            desc: Vec::new(),
            order_text: Vec::new(),
            order_all: None,
            opclass: Vec::new(),
            lengths: Vec::new(),
            comment: None,
            if_exists: false,
            undo: false,
        };
        let ops = [
            DdlOp::CreateTable {
                def: posts("posts_user_fk"),
                indexes: Vec::new(),
                cond: Presence::default(),
            },
            DdlOp::CreateTable {
                def: tags(),
                indexes: vec![index.clone()],
                cond: Presence::default(),
            },
            DdlOp::DropTable {
                name: "tags".to_owned(),
                cond: Presence::default(),
            },
            DdlOp::RenameTable {
                from: "tags".to_owned(),
                to: "labels".to_owned(),
            },
            DdlOp::AddColumn {
                table: "posts".to_owned(),
                column: ColumnDef::new("title", ColType::String(Some(80))),
                cond: Presence::default(),
            },
            DdlOp::RemoveColumn {
                table: "posts".to_owned(),
                name: "title".to_owned(),
                cond: Presence::default(),
            },
            DdlOp::RenameColumn {
                table: "posts".to_owned(),
                from: "title".to_owned(),
                to: "name".to_owned(),
            },
            DdlOp::Rebuild {
                def: tags(),
                indexes: vec![index],
                copy: vec!["post_id".to_owned(), "tag".to_owned()],
            },
        ];
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            for op in &ops {
                let sql = render(op, dialect);
                assert!(sql.is_ok(), "{op:?} on {dialect:?}: {sql:?}");
            }
        }
    }

    #[test]
    fn foreign_key_name_with_a_quote_is_a_capability_check() {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let op = DdlOp::CreateTable {
                def: posts("bad\"name"),
                indexes: Vec::new(),
                cond: Presence::default(),
            };
            assert!(matches!(
                render(&op, dialect),
                Err(Error::Unsupported { .. })
            ));
        }
    }

    /// sea-query's SQLite builder omits `CONSTRAINT "<name>"` before an inline
    /// foreign key (PostgreSQL keeps it). Accepted: SQLite never reports FK names,
    /// the catalog keeps them, and removing one on SQLite is a rebuild (§10.6).
    #[test]
    fn sqlite_inline_foreign_key_keeps_its_name() {
        let op = DdlOp::CreateTable {
            def: posts("posts_user_fk"),
            indexes: Vec::new(),
            cond: Presence::default(),
        };
        let sqlite = render(&op, Dialect::Sqlite).unwrap_or_default().join(";");
        let pg = render(&op, Dialect::Postgres).unwrap_or_default().join(";");
        assert!(
            sqlite.contains(
                "CONSTRAINT \"posts_user_fk\"\nFOREIGN KEY (\"user_id\")\n  REFERENCES \"users\" (\"id\")\n ON DELETE CASCADE"
            ),
            "{sqlite}"
        );
        assert!(
            pg.contains(r#"CONSTRAINT "posts_user_fk" FOREIGN KEY"#),
            "{pg}"
        );
        assert!(sqlite.contains("CONSTRAINT posts_ck CHECK (user_id > 0)"));
        assert!(pg.contains(r#"CONSTRAINT "posts_ck" CHECK (user_id > 0)"#));
    }

    fn show(op: &DdlOp, dialect: Dialect) -> String {
        render(op, dialect).unwrap_or_default().join(" ; ")
    }

    fn col(name: &str) -> ColumnDef {
        ColumnDef::new(name, ColType::Text)
    }

    fn table_def(name: &str, columns: Vec<ColumnDef>) -> TableDef {
        TableDef {
            name: name.to_owned(),
            columns,
            primary_key: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            temporary: false,
            unlogged: false,
            options: None,
        }
    }

    /// The text per dialect: SQLite writes Rails' `("x" ..)` (D1943), PostgreSQL ` ( .. )`.
    fn pin_each(op: &DdlOp, sqlite: &str, pg: &str) {
        assert_eq!(show(op, Dialect::Sqlite), sqlite, "Sqlite");
        assert_eq!(show(op, Dialect::Postgres), pg, "Postgres");
    }

    /// The same text on both dialects; pins the strings.
    fn pin(op: &DdlOp, expected: &str) {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            assert_eq!(show(op, dialect), expected, "{dialect:?}");
        }
    }

    #[test]
    fn quotes_defaults_and_generated_columns_are_pinned() {
        use crate::ast::ddl::DefaultDef;
        let mut weird = col("we\"ird");
        weird.default = Some(DefaultDef::Sql("lower('X')".to_owned()));
        let mut full = col("full");
        full.null = true;
        full.generated = Some("a || b".to_owned());
        let mut quoted = col("n");
        quoted.default = Some(DefaultDef::Value(crate::types::Bind::Text(
            "it's".to_owned(),
        )));
        pin_each(
            &DdlOp::CreateTable {
                def: table_def("sch.t", vec![weird, full, quoted]),
                indexes: Vec::new(),
                cond: Presence::default(),
            },
            r#"CREATE TABLE "sch"."t" ("we""ird" text DEFAULT (lower('X')) NOT NULL, "full" text GENERATED ALWAYS AS (a || b) STORED, "n" text DEFAULT 'it''s' NOT NULL)"#,
            r#"CREATE TABLE "sch"."t" ( "we""ird" text DEFAULT (lower('X')) NOT NULL, "full" text GENERATED ALWAYS AS (a || b) STORED, "n" text DEFAULT 'it''s' NOT NULL )"#,
        );
    }

    /// Ruling (D142.S6): a table name splits on the FIRST dot only (`a.b.c` is
    /// `"a"."b.c"`); `RENAME TABLE` keeps the table in its schema and renames to the table part (D694).
    #[test]
    fn dotted_table_names_split_on_the_first_dot() {
        let t = || "a.b.c".to_owned();
        pin_each(
            &DdlOp::CreateTable {
                def: table_def("a.b.c", vec![col("x")]),
                indexes: Vec::new(),
                cond: Presence::default(),
            },
            r#"CREATE TABLE "a"."b.c" ("x" text NOT NULL)"#,
            r#"CREATE TABLE "a"."b.c" ( "x" text NOT NULL )"#,
        );
        pin(
            &DdlOp::DropTable {
                name: t(),
                cond: Presence::default(),
            },
            r#"DROP TABLE "a"."b.c""#,
        );
        let rename = DdlOp::RenameTable {
            from: t(),
            to: "s.u".to_owned(),
        };
        assert_eq!(
            show(&rename, Dialect::Sqlite),
            r#"ALTER TABLE "a"."b.c" RENAME TO "u""#
        );
        assert!(
            show(&rename, Dialect::Postgres).starts_with(r#"ALTER TABLE "a"."b.c" RENAME TO "u""#)
        );
        pin_each(
            &DdlOp::AddColumn {
                table: t(),
                column: col("x"),
                cond: Presence::default(),
            },
            r#"ALTER TABLE "a"."b.c" ADD "x" text NOT NULL"#,
            r#"ALTER TABLE "a"."b.c" ADD COLUMN "x" text NOT NULL"#,
        );
        pin(
            &DdlOp::RemoveColumn {
                table: t(),
                name: "x\"y".to_owned(),
                cond: Presence::default(),
            },
            r#"ALTER TABLE "a"."b.c" DROP COLUMN "x""y""#,
        );
        pin(
            &DdlOp::RenameColumn {
                table: t(),
                from: "x".to_owned(),
                to: "y".to_owned(),
            },
            r#"ALTER TABLE "a"."b.c" RENAME COLUMN "x" TO "y""#,
        );
    }

    /// The rebuild keeps `schema.t` in its schema in every statement (D694; Q9 read it as one identifier).
    #[test]
    fn rebuild_quotes_the_table_as_one_identifier() {
        let op = DdlOp::Rebuild {
            def: table_def("s.t", vec![col("x")]),
            indexes: Vec::new(),
            copy: vec!["x".to_owned()],
        };
        pin_each(
            &op,
            r#"CREATE TABLE "s"."t__new" ("x" text NOT NULL) ; INSERT INTO "s"."t__new" ("x") SELECT "x" FROM "s"."t" ; DROP TABLE "s"."t" ; ALTER TABLE "s"."t__new" RENAME TO "t""#,
            r#"CREATE TABLE "s"."t__new" ( "x" text NOT NULL ) ; INSERT INTO "s"."t__new" ("x") SELECT "x" FROM "s"."t" ; DROP TABLE "s"."t" ; ALTER TABLE "s"."t__new" RENAME TO "t""#,
        );
    }

    /// A schema-qualified `ref_table` keeps its schema on PostgreSQL; SQLite writes the
    /// table part only.
    #[test]
    fn inline_foreign_key_schema_qualified_target() {
        let mut f = fk("fk1");
        f.ref_table = "s.r".to_owned();
        let mut t = posts("x");
        t.foreign_keys = vec![f];
        let op = DdlOp::CreateTable {
            def: t,
            indexes: Vec::new(),
            cond: Presence::default(),
        };
        assert!(show(&op, Dialect::Sqlite).contains(
            "FOREIGN KEY (\"user_id\")\n  REFERENCES \"r\" (\"id\")\n ON DELETE CASCADE"
        ));
        assert!(show(&op, Dialect::Postgres).contains(
            r#"CONSTRAINT "fk1" FOREIGN KEY ("user_id") REFERENCES "s"."r" ("id") ON DELETE CASCADE"#
        ));
    }

    /// A `schema.table` name is quoted per part (Rails' `"test_schema.trades"`, D395 / the
    /// `reflect-schema-qualified` rows); the split is on the first dot only.
    #[test]
    fn schema_qualified_table_names_quote_per_part() {
        assert_eq!(quote_table("trades"), "\"trades\"");
        assert_eq!(
            quote_table("test_schema.trades"),
            "\"test_schema\".\"trades\""
        );
        assert_eq!(quote_table("a.b.c"), "\"a\".\"b.c\"");
    }
}

/// Golden transcript of the DDL writer (D1426): every operation, type and literal on both
/// dialects, one line each, so a mutated branch of this file changes the text. The lines
/// are today's output, which the conformance suites pin against Rails; this is the
/// unit-level pin that `--lib` mutation runs can see.
#[cfg(test)]
mod golden {
    use super::*;
    use crate::ast::ddl::Presence;
    use crate::types::{Element, LogicalType};

    const GOLDEN: &str = include_str!("testdata/st_ddl_golden.txt");

    fn s(v: &str) -> String {
        v.to_owned()
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn fk() -> ForeignKeyDef {
        ForeignKeyDef {
            name: s("fk_a"),
            table: s("posts"),
            columns: strs(&["user_id"]),
            ref_table: s("users"),
            ref_columns: strs(&["id"]),
            on_delete: Some(FkAction::SetNull),
            on_update: Some(FkAction::Restrict),
            deferrable: false,
            immediate: false,
            validate: true,
            if_exists: false,
            undo: false,
            any_column: false,
        }
    }

    fn index() -> IndexDef {
        IndexDef {
            name: s("ix_a"),
            table: s("posts"),
            columns: strs(&["a", "b"]),
            expression: None,
            unique: false,
            where_: None,
            nulls_not_distinct: false,
            concurrently: false,
            using: None,
            include: Vec::new(),
            order_text: Vec::new(),
            order_all: None,
            desc: Vec::new(),
            lengths: Vec::new(),
            opclass: Vec::new(),
            comment: None,
            if_exists: false,
            undo: false,
        }
    }

    fn table(name: &str, columns: Vec<ColumnDef>) -> TableDef {
        TableDef {
            name: s(name),
            columns,
            primary_key: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            temporary: false,
            unlogged: false,
            options: None,
        }
    }

    fn col(name: &str, ty: ColType) -> ColumnDef {
        ColumnDef::new(name, ty)
    }

    fn check(validate: bool) -> CheckDef {
        CheckDef {
            validate,
            name: s("ck"),
            sql: s("a > 0"),
            if_exists: false,
            undo: false,
        }
    }

    fn unique() -> UniqueDef {
        UniqueDef {
            table: s("s.posts"),
            name: s("uq"),
            columns: strs(&["a", "b"]),
            using_index: None,
            nulls_not_distinct: false,
            deferrable: None,
        }
    }

    fn exclusion() -> ExclusionDef {
        ExclusionDef {
            table: s("posts"),
            name: s("ex"),
            expression: s("a WITH ="),
            using: None,
            where_: None,
            deferrable: None,
        }
    }

    fn show(r: Result<Vec<String>>) -> String {
        match r {
            Ok(v) if v.is_empty() => "(none)".to_owned(),
            Ok(v) => v.join(" ; "),
            Err(e) => format!("ERR {e}"),
        }
    }

    fn both(out: &mut String, name: &str, f: impl Fn(Dialect) -> Result<Vec<String>>) {
        for (tag, dialect) in [("lite", Dialect::Sqlite), ("pg", Dialect::Postgres)] {
            out.push_str(&format!("{name} [{tag}] {}\n", show(f(dialect))));
        }
    }

    fn one(out: &mut String, name: &str, op: &DdlOp) {
        both(out, name, |d| render(op, d));
    }

    fn types(out: &mut String) {
        let all = [
            ColType::Boolean,
            ColType::SmallInt,
            ColType::Integer,
            ColType::BigInt,
            ColType::JoinKey,
            ColType::Float,
            ColType::Double,
            ColType::Decimal(Some((10, 2))),
            ColType::Decimal(None),
            ColType::String(Some(40)),
            ColType::String(None),
            ColType::Char(3),
            ColType::Text,
            ColType::Binary,
            ColType::Date,
            ColType::Time,
            ColType::Timestamp,
            ColType::DateTime,
            ColType::Uuid,
            ColType::Json,
            ColType::Xml,
            ColType::EnumText(strs(&["a", "b'c"])),
            ColType::EnumInt(vec![1, 2]),
            ColType::EnumNative {
                type_name: s("s.mood"),
                values: strs(&["x", "y"]),
            },
            ColType::Array(Box::new(ColType::Integer)),
            ColType::Pg(PgKind::Interval),
            ColType::Pg(PgKind::Citext),
            ColType::Pg(PgKind::Point),
            ColType::Bits {
                varying: true,
                length: Some(8),
            },
            ColType::Bits {
                varying: false,
                length: None,
            },
        ];
        let precisions = [
            ("default", Precision::Default),
            ("unset", Precision::Unset),
            ("p3", Precision::Digits(3)),
            ("p7", Precision::Digits(7)),
        ];
        for ty in &all {
            for (pname, precision) in precisions {
                for (tag, dialect) in [("lite", Dialect::Sqlite), ("pg", Dialect::Postgres)] {
                    let text = match type_sql(ty, precision, dialect) {
                        Ok(t) => t,
                        Err(e) => format!("ERR {e}"),
                    };
                    out.push_str(&format!("type {ty:?} {pname} [{tag}] {text}\n"));
                }
            }
        }
    }

    fn literals(out: &mut String) {
        let ts = chrono::DateTime::from_timestamp(1_700_000_000, 123_456_000).unwrap();
        let binds = vec![
            Bind::Null(LogicalType::Text),
            Bind::Bool(true),
            Bind::Bool(false),
            Bind::I16(-3),
            Bind::I32(7),
            Bind::I64(i64::MIN),
            Bind::F32(1.5),
            Bind::F32(f32::NAN),
            Bind::F64(-2.25),
            Bind::F64(f64::INFINITY),
            Bind::Decimal(rust_decimal::Decimal::new(12345, 2)),
            Bind::Numeric(s("123456789012345678901234567890")),
            Bind::Text(s("it's")),
            Bind::Bytes(vec![0, 1, 255]),
            Bind::Timestamp(ts),
            Bind::NaiveDateTime(ts.naive_utc()),
            Bind::Date(ts.date_naive()),
            Bind::Time(ts.time()),
            Bind::Uuid(uuid::Uuid::nil()),
            Bind::Json(serde_json::json!({"a": [1, null]})),
            Bind::Pg(PgKind::Citext, crate::types::Held::by_text(s("Ab'c"), ())),
            Bind::Unencodable(s("nope")),
            Bind::Row(vec![Bind::I64(1)]),
            Bind::Array(Element::Bool, vec![Bind::Bool(true), Bind::Bool(false)]),
            Bind::Array(Element::SmallInt, vec![Bind::I16(1), Bind::I16(-2)]),
            Bind::Array(Element::Integer, vec![Bind::I32(1)]),
            Bind::Array(Element::BigInt, vec![Bind::I64(9)]),
            Bind::Array(
                Element::Double,
                vec![
                    Bind::F64(1.5),
                    Bind::F64(f64::NAN),
                    Bind::F64(f64::INFINITY),
                    Bind::F64(f64::NEG_INFINITY),
                ],
            ),
            Bind::Array(
                Element::Text,
                vec![Bind::Text(s("a\"b\\c")), Bind::Text(s("d"))],
            ),
            Bind::Array(Element::Uuid, vec![Bind::Uuid(uuid::Uuid::nil())]),
            Bind::Array(Element::Integer, Vec::new()),
            Bind::Array(Element::Integer, vec![Bind::Bytes(vec![])]),
        ];
        for bind in &binds {
            for (tag, dialect) in [("lite", Dialect::Sqlite), ("pg", Dialect::Postgres)] {
                let text = match literal(bind, dialect) {
                    Ok(t) => t,
                    Err(e) => format!("ERR {e}"),
                };
                out.push_str(&format!("literal {bind:?} [{tag}] {text}\n"));
            }
        }
    }

    fn names(out: &mut String) {
        for name in [
            "t",
            "a.b",
            "a.b.c",
            r#""a.b""#,
            r#"s."t.u""#,
            r#""s"."t""#,
            r#""a""b".c"#,
            r#"s."""#,
            r#""x"."y"."z""#,
        ] {
            out.push_str(&format!(
                "split {name} => {:?} / {}\n",
                split_table_name(name),
                quote_table(name)
            ));
        }
        let long = "x".repeat(70);
        let multi = format!("{}é{}", "y".repeat(53), "z".repeat(20));
        for name in ["short", &"n".repeat(63), &"n".repeat(64), &long, &multi, ""] {
            out.push_str(&format!("short {} => {}\n", name.len(), short_name(name)));
        }
    }

    fn columns(out: &mut String) {
        let mut id = col("id", ColType::BigInt);
        id.identity = true;
        id.primary_key = true;
        let mut serial = col("n", ColType::Integer);
        serial.identity = true;
        let mut full = col("full", ColType::String(Some(9)));
        full.null = true;
        full.default = Some(DefaultDef::Value(Bind::Text(s("d"))));
        full.unique = true;
        full.collation = Some(CollationDef::NoCase);
        full.check = Some(s("length(full) > 1"));
        full.comment = Some(s("it's full"));
        let mut generated = col("g", ColType::Integer);
        generated.generated = Some(s("a + 1"));
        let mut virt = col("v", ColType::Integer);
        virt.generated = Some(s("a + 2"));
        virt.generated_virtual = true;
        let mut pk = col("code", ColType::Char(2));
        pk.primary_key = true;
        let mut sql_default = col("sd", ColType::Text);
        sql_default.default = Some(DefaultDef::Sql(s("lower('X')")));
        let mut binary = col("bin", ColType::Text);
        binary.collation = Some(CollationDef::Binary);
        let mut named = col("nm", ColType::Text);
        named.collation = Some(CollationDef::Named(s("de_DE")));
        let mut blank = col("blank", ColType::Text);
        blank.comment = Some(s("  "));
        let mut small = col("sm", ColType::SmallInt);
        small.null = true;
        let mut enum_text = col("et", ColType::EnumText(strs(&["a", "b"])));
        enum_text.null = true;
        let mut enum_int = col("ei", ColType::EnumInt(vec![1, 2]));
        enum_int.null = true;
        let enum_native = col(
            "en",
            ColType::EnumNative {
                type_name: s("mood"),
                values: strs(&["x", "y'z"]),
            },
        );
        let all = vec![
            id,
            serial,
            full,
            generated,
            virt,
            pk,
            sql_default,
            binary,
            named,
            blank,
            small,
            col("int", ColType::Integer),
            col("big", ColType::BigInt),
            col("ch", ColType::Char(4)),
            col("txt", ColType::Text),
            enum_text,
            enum_int,
            enum_native,
        ];
        for column in &all {
            let t = table("cols", vec![column.clone()]);
            let op = DdlOp::CreateTable {
                def: t,
                indexes: Vec::new(),
                cond: Presence::default(),
            };
            one(out, &format!("column {}", column.name), &op);
            let op = DdlOp::AddColumn {
                table: s("cols"),
                column: column.clone(),
                cond: Presence::default(),
            };
            one(out, &format!("add_column {}", column.name), &op);
        }
        // A long table name gives a hashed range-check name.
        let long = "q".repeat(60);
        let t = table(
            &long,
            vec![
                col("c", ColType::Integer),
                col("d", ColType::String(Some(5))),
            ],
        );
        one(
            out,
            "long_table",
            &DdlOp::CreateTable {
                def: t,
                indexes: Vec::new(),
                cond: Presence::default(),
            },
        );
        let mut nopk = col("v", ColType::Integer);
        nopk.identity = true;
        one(
            out,
            "identity_not_key",
            &DdlOp::CreateTable {
                def: table("t", vec![nopk]),
                indexes: Vec::new(),
                cond: Presence::default(),
            },
        );
        let mut id = col("id", ColType::BigInt);
        id.identity = true;
        id.primary_key = true;
        let mut with_comment = col("note", ColType::Text);
        with_comment.comment = Some(s("n"));
        one(
            out,
            "add_column_if_not_exists",
            &DdlOp::AddColumn {
                table: s("s.t"),
                column: with_comment,
                cond: Presence {
                    skip: true,
                    undo: false,
                },
            },
        );
    }

    fn tables(out: &mut String) {
        let mut def = table(
            "posts",
            vec![col("a", ColType::Integer), col("b", ColType::Text)],
        );
        def.primary_key = strs(&["a", "b"]);
        def.foreign_keys = vec![fk()];
        def.checks = vec![check(true)];
        let plain = |def: TableDef, skip: bool| DdlOp::CreateTable {
            def,
            indexes: Vec::new(),
            cond: Presence { skip, undo: false },
        };
        one(out, "table full", &plain(def.clone(), false));
        one(out, "table if_not_exists", &plain(def.clone(), true));
        let mut temp = def.clone();
        temp.temporary = true;
        one(out, "table temporary", &plain(temp, false));
        let mut unlogged = def.clone();
        unlogged.unlogged = true;
        one(out, "table unlogged", &plain(unlogged, false));
        let mut both_flags = def.clone();
        both_flags.unlogged = true;
        both_flags.temporary = true;
        one(out, "table temp+unlogged", &plain(both_flags, false));
        one(out, "table empty", &plain(table("e", Vec::new()), false));
        // Foreign keys: deferrable (immediate / deferred), unvalidated, quoted names.
        for (label, deferrable, immediate, validate) in [
            ("deferred", true, false, true),
            ("immediate", true, true, true),
            ("not_valid", false, false, false),
            ("deferred_not_valid", true, false, false),
        ] {
            let mut d = table("posts", vec![col("user_id", ColType::Integer)]);
            let mut f = fk();
            f.deferrable = deferrable;
            f.immediate = immediate;
            f.validate = validate;
            d.foreign_keys = vec![f];
            one(out, &format!("table fk {label}"), &plain(d, false));
        }
        let mut only_fk = table("posts", Vec::new());
        let mut f = fk();
        f.deferrable = true;
        only_fk.foreign_keys = vec![f];
        one(out, "table fk deferrable no body", &plain(only_fk, false));
        let mut schema_fk = table("posts", vec![col("user_id", ColType::Integer)]);
        let mut f = fk();
        f.ref_table = s("auth.users");
        f.on_delete = Some(FkAction::NoAction);
        f.on_update = Some(FkAction::SetDefault);
        schema_fk.foreign_keys = vec![f];
        one(out, "table fk schema", &plain(schema_fk, false));
        let mut bare_fk = table("posts", vec![col("user_id", ColType::Integer)]);
        let mut f = fk();
        f.on_delete = Some(FkAction::Cascade);
        f.on_update = None;
        bare_fk.foreign_keys = vec![f];
        one(out, "table fk cascade", &plain(bare_fk, false));
        let mut with_index = index();
        with_index.comment = Some(s("why"));
        one(
            out,
            "table with index",
            &DdlOp::CreateTable {
                def: table("posts", vec![col("a", ColType::Integer)]),
                indexes: vec![with_index],
                cond: Presence {
                    skip: true,
                    undo: false,
                },
            },
        );
        for skip in [false, true] {
            one(
                out,
                &format!("drop_table skip={skip}"),
                &DdlOp::DropTable {
                    name: s("s.t"),
                    cond: Presence { skip, undo: false },
                },
            );
        }
        one(
            out,
            "drop_cascade",
            &DdlOp::DropTableCascade { name: s("t") },
        );
        one(
            out,
            "create_table_as",
            &DdlOp::CreateTableAs {
                name: s("c"),
                postgres: Some(s("SELECT 1")),
                sqlite: None,
            },
        );
        one(
            out,
            "create_table_as other",
            &DdlOp::CreateTableAs {
                name: s("c"),
                postgres: None,
                sqlite: Some(s("SELECT 2")),
            },
        );
        for (from, to) in [("tags", "labels"), ("s.tags", "s.labels"), ("a", "b'c")] {
            one(
                out,
                &format!("rename_table {from}"),
                &DdlOp::RenameTable {
                    from: s(from),
                    to: s(to),
                },
            );
        }
        let long_to = "l".repeat(58);
        one(
            out,
            "rename_table long",
            &DdlOp::RenameTable {
                from: s("t"),
                to: long_to,
            },
        );
        let long_to = "l".repeat(57);
        one(
            out,
            "rename_table long57",
            &DdlOp::RenameTable {
                from: s("t"),
                to: long_to,
            },
        );
        let long_to = format!("{}é", "l".repeat(61));
        one(
            out,
            "rename_table multibyte",
            &DdlOp::RenameTable {
                from: s("t"),
                to: long_to,
            },
        );
    }

    fn indexes(out: &mut String) {
        let mut variants: Vec<(&str, IndexDef)> = vec![("plain", index())];
        let mut i = index();
        i.unique = true;
        i.concurrently = true;
        i.using = Some(s("gin"));
        i.where_ = Some(s("a > 1"));
        i.desc = strs(&["b"]);
        i.lengths = vec![(s("a"), 4)];
        i.comment = Some(s("c'mt"));
        variants.push(("full", i));
        let mut i = index();
        i.expression = Some(s("lower(a)"));
        i.table = s("s.posts");
        variants.push(("expression", i));
        let mut i = index();
        i.include = strs(&["c"]);
        variants.push(("include", i));
        let mut i = index();
        i.nulls_not_distinct = true;
        i.unique = true;
        variants.push(("nulls_not_distinct", i));
        let mut i = index();
        i.comment = Some(s("  "));
        variants.push(("blank_comment", i));
        let mut i = index();
        i.concurrently = true;
        i.table = s("s.posts");
        variants.push(("concurrently_schema", i));
        for (label, ix) in variants {
            one(
                out,
                &format!("add_index {label}"),
                &DdlOp::AddIndex(ix.clone()),
            );
            one(
                out,
                &format!("remove_index {label}"),
                &DdlOp::RemoveIndex(ix.clone()),
            );
            both(out, &format!("create_index if_not_exists {label}"), |d| {
                create_index_with_comment(&ix, d, true)
            });
            one(
                out,
                &format!("rename_index {label}"),
                &DdlOp::RenameIndex {
                    from: s("old"),
                    to: ix.clone(),
                },
            );
            one(
                out,
                &format!("rename_index_to {label}"),
                &DdlOp::RenameIndexTo {
                    table: ix.table.clone(),
                    from: s("old"),
                    to: s("new"),
                },
            );
        }
        let mut d = table("tags", vec![col("tag", ColType::Text)]);
        d.primary_key = strs(&["tag"]);
        let mut ix = index();
        ix.table = s("tags");
        ix.columns = strs(&["tag"]);
        one(
            out,
            "rebuild",
            &DdlOp::Rebuild {
                def: d.clone(),
                indexes: vec![ix.clone()],
                copy: strs(&["tag"]),
            },
        );
        one(
            out,
            "rebuild no copy",
            &DdlOp::Rebuild {
                def: d,
                indexes: Vec::new(),
                copy: Vec::new(),
            },
        );
        let mut d = table("s.tags", vec![col("tag", ColType::Text)]);
        d.primary_key = strs(&["tag"]);
        one(
            out,
            "rebuild schema",
            &DdlOp::Rebuild {
                def: d,
                indexes: vec![ix],
                copy: strs(&["tag"]),
            },
        );
    }

    fn constraints(out: &mut String) {
        let mut valid = fk();
        valid.validate = true;
        let mut not_valid = fk();
        not_valid.validate = false;
        let mut deferred = fk();
        deferred.deferrable = true;
        let mut immediate = fk();
        immediate.deferrable = true;
        immediate.immediate = true;
        for (label, f) in [
            ("valid", valid),
            ("not_valid", not_valid),
            ("deferred", deferred),
            ("immediate", immediate),
        ] {
            one(
                out,
                &format!("add_fk {label}"),
                &DdlOp::AddForeignKey(f.clone()),
            );
            one(
                out,
                &format!("remove_fk {label}"),
                &DdlOp::RemoveForeignKey(f.clone()),
            );
            one(
                out,
                &format!("validate_fk {label}"),
                &DdlOp::ValidateForeignKey(f),
            );
        }
        one(
            out,
            "validate_constraint",
            &DdlOp::ValidateConstraint {
                table: s("s.t"),
                name: s("c"),
            },
        );
        for validate in [true, false] {
            one(
                out,
                &format!("add_check validate={validate}"),
                &DdlOp::AddCheck {
                    table: s("s.t"),
                    check: check(validate),
                },
            );
        }
        one(
            out,
            "remove_check",
            &DdlOp::RemoveCheck {
                table: s("s.t"),
                check: check(true),
            },
        );
        one(
            out,
            "validate_check",
            &DdlOp::ValidateCheck {
                table: s("s.t"),
                name: s("ck"),
            },
        );
        let mut variants = vec![("plain", unique())];
        let mut u = unique();
        u.nulls_not_distinct = true;
        u.deferrable = Some(Deferral::Immediate);
        variants.push(("nulls_not_distinct", u));
        let mut u = unique();
        u.using_index = Some(s("ix"));
        u.nulls_not_distinct = true;
        u.deferrable = Some(Deferral::Deferred);
        variants.push(("using_index", u));
        for (label, u) in variants {
            one(
                out,
                &format!("add_unique {label}"),
                &DdlOp::AddUnique(u.clone()),
            );
            one(
                out,
                &format!("remove_unique {label}"),
                &DdlOp::RemoveUnique(u),
            );
        }
        let mut variants = vec![("plain", exclusion())];
        let mut e = exclusion();
        e.using = Some(s("gist"));
        e.where_ = Some(s("b > 1"));
        e.deferrable = Some(Deferral::Deferred);
        variants.push(("full", e));
        let mut e = exclusion();
        e.deferrable = Some(Deferral::Immediate);
        variants.push(("immediate", e));
        for (label, e) in variants {
            one(
                out,
                &format!("add_exclusion {label}"),
                &DdlOp::AddExclusion(e.clone()),
            );
            one(
                out,
                &format!("remove_exclusion {label}"),
                &DdlOp::RemoveExclusion(e),
            );
        }
        one(
            out,
            "rename_constraint",
            &DdlOp::RenameConstraint {
                table: s("s.t"),
                from: s("a"),
                to: s("b"),
            },
        );
    }

    fn alters(out: &mut String) {
        let mut changed = col("c", ColType::Integer);
        changed.null = true;
        changed.default = Some(DefaultDef::Value(Bind::I32(5)));
        changed.collation = Some(CollationDef::Binary);
        changed.comment = Some(s("changed"));
        let plain = col("c", ColType::Text);
        let mut ts = col("ts", ColType::Timestamp);
        ts.precision = Precision::Digits(3);
        for (label, column, using) in [
            ("full", changed, Some(s("c::int"))),
            ("plain", plain, None),
            ("precision", ts, None),
        ] {
            one(
                out,
                &format!("change_column {label}"),
                &DdlOp::ChangeColumn {
                    table: s("s.t"),
                    column,
                    using,
                },
            );
        }
        for null in [true, false] {
            one(
                out,
                &format!("change_null {null}"),
                &DdlOp::ChangeNull {
                    table: s("s.t"),
                    column: s("c"),
                    null,
                },
            );
        }
        for to in [
            None,
            Some(DefaultDef::Value(Bind::Text(s("x")))),
            Some(DefaultDef::Sql(s("now()"))),
        ] {
            one(
                out,
                &format!("change_default {to:?}"),
                &DdlOp::ChangeDefault {
                    table: s("s.t"),
                    column: s("c"),
                    to,
                },
            );
        }
        one(
            out,
            "backfill",
            &DdlOp::Backfill {
                table: s("s.t"),
                column: s("c"),
                value: Bind::Text(s("v'v")),
            },
        );
        one(
            out,
            "backfill unencodable",
            &DdlOp::Backfill {
                table: s("t"),
                column: s("c"),
                value: Bind::Unencodable(s("bad")),
            },
        );
        for skip in [false, true] {
            one(
                out,
                &format!("remove_column skip={skip}"),
                &DdlOp::RemoveColumn {
                    table: s("s.t"),
                    name: s("c"),
                    cond: Presence { skip, undo: false },
                },
            );
        }
        one(
            out,
            "rename_column",
            &DdlOp::RenameColumn {
                table: s("s.t"),
                from: s("a"),
                to: s("b"),
            },
        );
        for comment in [Some(s("it's")), Some(s(" ")), None] {
            one(
                out,
                &format!("table_comment {comment:?}"),
                &DdlOp::SetTableComment {
                    table: s("s.t"),
                    comment: comment.clone(),
                    alter: true,
                },
            );
            one(
                out,
                &format!("column_comment {comment:?}"),
                &DdlOp::SetColumnComment {
                    table: s("s.t"),
                    column: s("c"),
                    comment,
                },
            );
        }
        let add = |name: &str, ty: ColType| DdlOp::AddColumn {
            table: s("s.t"),
            column: col(name, ty),
            cond: Presence::default(),
        };
        let mut commented = col("k", ColType::Text);
        commented.comment = Some(s("kk"));
        let bulks = [
            (
                "columns",
                vec![
                    add("a", ColType::Integer),
                    add("b", ColType::Text),
                    DdlOp::RemoveColumn {
                        table: s("s.t"),
                        name: s("z"),
                        cond: Presence::default(),
                    },
                    DdlOp::ChangeNull {
                        table: s("s.t"),
                        column: s("c"),
                        null: true,
                    },
                    DdlOp::ChangeDefault {
                        table: s("s.t"),
                        column: s("c"),
                        to: None,
                    },
                ],
            ),
            (
                "with_comment",
                vec![
                    DdlOp::AddColumn {
                        table: s("s.t"),
                        column: commented,
                        cond: Presence::default(),
                    },
                    add("e", ColType::Integer),
                ],
            ),
            (
                "mixed",
                vec![
                    add("a", ColType::Integer),
                    DdlOp::RenameColumn {
                        table: s("s.t"),
                        from: s("a"),
                        to: s("b"),
                    },
                    add("c", ColType::Integer),
                    DdlOp::AddIndex(index()),
                ],
            ),
            ("empty", Vec::new()),
        ];
        for (label, ops) in bulks {
            one(
                out,
                &format!("bulk {label}"),
                &DdlOp::Bulk {
                    table: s("s.t"),
                    ops,
                },
            );
        }
    }

    fn others(out: &mut String) {
        let ops = [
            (
                "create_enum",
                DdlOp::CreateEnum {
                    name: s("s.mood"),
                    values: strs(&["a", "b'c"]),
                },
            ),
            (
                "drop_enum",
                DdlOp::DropEnum {
                    name: s("mood"),
                    if_exists: true,
                },
            ),
            (
                "drop_enum plain",
                DdlOp::DropEnum {
                    name: s("mood"),
                    if_exists: false,
                },
            ),
            (
                "add_enum_value",
                DdlOp::AddEnumValue {
                    name: s("mood"),
                    value: s("v'v"),
                },
            ),
            (
                "rename_enum",
                DdlOp::RenameEnum {
                    from: s("s.a"),
                    to: s("s.b"),
                },
            ),
            (
                "rename_enum bare",
                DdlOp::RenameEnum {
                    from: s("a"),
                    to: s("b"),
                },
            ),
            (
                "rename_enum_value",
                DdlOp::RenameEnumValue {
                    name: s("mood"),
                    from: s("a"),
                    to: s("b"),
                },
            ),
            (
                "create_type",
                DdlOp::CreateType {
                    name: s("s.pair"),
                    fields: vec![
                        (s("x"), ColType::Integer),
                        (s("y"), ColType::Array(Box::new(ColType::Text))),
                    ],
                },
            ),
            ("drop_type", DdlOp::DropType { name: s("s.pair") }),
            (
                "create_domain",
                DdlOp::CreateDomain {
                    name: s("s.dom"),
                    base: ColType::String(Some(4)),
                },
            ),
            ("drop_domain", DdlOp::DropDomain { name: s("s.dom") }),
            (
                "create_virtual_table",
                DdlOp::CreateVirtualTable {
                    name: s("v"),
                    module: s("fts5"),
                    args: strs(&["a", "b"]),
                },
            ),
            (
                "drop_virtual_table",
                DdlOp::DropVirtualTable { name: s("v") },
            ),
            (
                "enable_extension",
                DdlOp::EnableExtension { name: s("hstore") },
            ),
            (
                "enable_extension schema",
                DdlOp::EnableExtension {
                    name: s("s.hstore"),
                },
            ),
            (
                "disable_extension",
                DdlOp::DisableExtension {
                    name: s("s.hstore"),
                    cascade: true,
                },
            ),
            (
                "disable_extension plain",
                DdlOp::DisableExtension {
                    name: s("hstore"),
                    cascade: false,
                },
            ),
            (
                "create_schema",
                DdlOp::CreateSchema {
                    name: s("s"),
                    if_not_exists: true,
                    force: true,
                },
            ),
            (
                "create_schema plain",
                DdlOp::CreateSchema {
                    name: s("s"),
                    if_not_exists: false,
                    force: false,
                },
            ),
            (
                "drop_schema",
                DdlOp::DropSchema {
                    name: s("s"),
                    if_exists: true,
                },
            ),
            (
                "drop_schema plain",
                DdlOp::DropSchema {
                    name: s("s"),
                    if_exists: false,
                },
            ),
            (
                "rename_schema",
                DdlOp::RenameSchema {
                    from: s("a"),
                    to: s("b"),
                },
            ),
            (
                "create_view",
                DdlOp::CreateView {
                    name: s("v"),
                    sql: s("SELECT 1"),
                },
            ),
            ("drop_view", DdlOp::DropView { name: s("v") }),
            ("execute", DdlOp::Execute(s("VACUUM"))),
        ];
        for (label, op) in &ops {
            one(out, label, op);
        }
    }

    fn transcript() -> String {
        let mut out = String::new();
        types(&mut out);
        literals(&mut out);
        names(&mut out);
        columns(&mut out);
        tables(&mut out);
        indexes(&mut out);
        constraints(&mut out);
        alters(&mut out);
        others(&mut out);
        out
    }

    /// Rewrites the golden file: `cargo test -p loco-orm --lib bless_ddl_golden -- --ignored`.
    #[test]
    #[ignore = "writes the golden file"]
    fn bless_ddl_golden() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/render/testdata/st_ddl_golden.txt"
        );
        std::fs::write(path, transcript()).unwrap();
    }

    #[test]
    fn ddl_text_matches_the_golden_transcript() {
        let got = transcript();
        let want: Vec<&str> = GOLDEN.lines().collect();
        let have: Vec<&str> = got.lines().collect();
        for (n, line) in have.iter().enumerate() {
            assert_eq!(Some(line), want.get(n), "line {}", n + 1);
        }
        assert_eq!(have.len(), want.len());
    }
}
