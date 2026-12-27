//! The adapter's public quoting surface (Rails `Quoting`): `quote`, `quote_string`, `type_cast`,
//! `quote_rational`, and the wide-integer guard. Values are [`Bind`]s; the dialect picks the spelling.

use crate::error::{Dialect, Error, Result};
use crate::render::ddl;
use crate::types::Bind;

/// `quote_string`: the text with `'` doubled (no surrounding quotes).
#[must_use]
pub fn quote_string(text: &str) -> String {
    crate::render::quote::escaped(text)
}

/// `quote_string` of Rails' abstract `Quoting` (the one an adapter without its own override inherits): the backslash is
/// doubled first, then `'`. Neither dialect of this crate writes strings so; it is the abstract surface.
#[must_use]
pub fn abstract_quote_string(text: &str) -> String {
    crate::render::quote::escaped(&text.replace('\\', "\\\\"))
}

/// `quote` of a text value on the abstract `Quoting`: the string quoted with [`abstract_quote_string`].
#[must_use]
pub fn abstract_quote_text(text: &str) -> String {
    format!("'{}'", abstract_quote_string(text))
}

/// `quote_column_name`: `"foo"`, with `"` doubled.
#[must_use]
pub fn quote_column_name(name: &str) -> String {
    ddl::quote(name)
}

/// `quote_table_name`: `"schema"."t"`, splitting on the first `.`.
#[must_use]
pub fn quote_table_name(name: &str) -> String {
    ddl::quote_table(name)
}

/// `quote(value)`: the value as a SQL literal. Non-finite floats are the quoted words PostgreSQL
/// and SQLite both read (`'NaN'`, `'Infinity'`, `'-Infinity'`); a time of day is pinned to
/// `2000-01-01` (`quoted_time`); a decimal is bare on both dialects (`BigDecimal#to_s("F")`); a bool is `TRUE`/`FALSE` on both
/// (`quoted_true`/`quoted_false`, which the SQLite adapter inherits).
pub fn quote(value: &Bind, dialect: Dialect) -> Result<String> {
    Ok(match value {
        Bind::F32(v) if !v.is_finite() => ddl::non_finite(f64::from(*v)),
        Bind::F64(v) if !v.is_finite() => ddl::non_finite(*v),
        Bind::Decimal(d) => d.to_string(),
        Bind::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Bind::Time(t) => format!("'{}'", crate::types::quoted_time(*t)),
        other => ddl::literal(other, dialect)?,
    })
}

/// Rails' `quoted_time(value)` of an instant: its time of day as a `time` column holds it. The time is put on
/// `2000-01-01` in its own offset before the zone is asked, as Rails does, so a time in July is written
/// at the zone's winter offset. A time of day of its own, `NaiveTime`, is in no zone.
#[must_use]
pub fn quoted_time<Z: chrono::TimeZone>(
    instant: &chrono::DateTime<Z>,
    zone: crate::exec::DefaultTimezone,
) -> String {
    let time = instant.naive_local().time();
    let day = chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or_default();
    let utc = day.and_time(time) - chrono::Offset::fix(instant.offset());
    let wall = match zone {
        crate::exec::DefaultTimezone::Utc => utc,
        crate::exec::DefaultTimezone::Local => {
            utc.and_utc().with_timezone(&chrono::Local).naive_local()
        }
    };
    let text = crate::types::quoted_date(&wall);
    text.split_once(' ')
        .map_or_else(|| text.clone(), |(_, time)| time.to_owned())
}

/// [`quote`] under `ActiveRecord.default_timezone`: with `DefaultTimezone::Local` a timestamp is
/// written as the wall time of the process zone (Rails `quoted_date` of `t.getlocal`), with
/// `DefaultTimezone::Utc` as UTC; every other value is as [`quote`] writes it.
pub fn quote_with_timezone(
    value: &Bind,
    dialect: Dialect,
    zone: crate::exec::DefaultTimezone,
) -> Result<String> {
    match (value, zone) {
        (Bind::Timestamp(t), crate::exec::DefaultTimezone::Local) => ddl::literal(
            &Bind::NaiveDateTime(t.with_timezone(&chrono::Local).naive_local()),
            dialect,
        ),
        _ => quote(value, dialect),
    }
}

/// `quote` for an integer of any width. PostgreSQL raises beyond 64 bits unless
/// `raise_int_wider_than_64bit` is false (`IntegerOutOf64BitRange`); SQLite writes it as is.
pub fn quote_integer(
    value: i128,
    dialect: Dialect,
    raise_wider_than_64bit: bool,
) -> Result<String> {
    let wide = i64::try_from(value).is_err();
    if wide && dialect == Dialect::Postgres && raise_wider_than_64bit {
        return Err(Error::ValueOutOfRange {
            column: None,
            message: format!("{value} is out of range for 64-bit integer"),
        });
    }
    Ok(value.to_string())
}

/// `quote(Rational(n, d))`: `n/d`, bare.
#[must_use]
pub fn quote_rational(numerator: i64, denominator: i64) -> String {
    format!("{numerator}/{denominator}")
}

/// `type_cast(value)`: the value as the driver is handed it. SQLite has no boolean or decimal
/// type: `true` is `1`, `false` is `0` and a `BigDecimal` is its float; PostgreSQL keeps them.
#[must_use]
pub fn type_cast(value: Bind, dialect: Dialect) -> Bind {
    if dialect != Dialect::Sqlite {
        return value;
    }
    match value {
        Bind::Bool(b) => Bind::I64(i64::from(b)),
        Bind::Decimal(d) => d
            .to_string()
            .parse::<f64>()
            .map_or(Bind::Decimal(d), Bind::F64),
        other => other,
    }
}

/// Rails' PostgreSQL `columns_for_distinct(columns, orders)`: each non-blank order expression with
/// its `ASC`/`DESC` and `NULLS FIRST`/`NULLS LAST` modifiers removed, as `expr AS alias_N`, ahead of
/// `columns`. PostgreSQL requires every `ORDER BY` expression of a `SELECT DISTINCT` in its list.
#[must_use]
pub fn columns_for_distinct(columns: &str, orders: &[&str]) -> String {
    let mut parts: Vec<String> = orders
        .iter()
        .map(|order| strip_order_modifiers(order))
        .filter(|order| !order.trim().is_empty())
        .enumerate()
        .map(|(i, order)| format!("{order} AS alias_{i}"))
        .collect();
    parts.push(columns.to_string());
    parts.join(", ")
}

/// `gsub(/\s+(?:ASC|DESC)\b/i, "").gsub(/\s+NULLS\s+(?:FIRST|LAST)\b/i, "")`.
fn strip_order_modifiers(order: &str) -> String {
    let without_direction = remove_keyword(order, &["ASC", "DESC"], false);
    remove_keyword(&without_direction, &["FIRST", "LAST"], true)
}

/// Remove every `\s+WORD\b` (or, with `nulls`, `\s+NULLS\s+WORD\b`) match, ASCII case-insensitive.
#[allow(clippy::unwrap_used, reason = "`i < text.len()` on a char boundary")]
fn remove_keyword(text: &str, words: &[&str], nulls: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace()
            && let Some(end) = keyword_end(text, i, words, nulls)
        {
            i = end;
            continue;
        }
        // reason: the loop runs while `i < text.len()` on a char boundary
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// The match of [`remove_keyword`] starting at the whitespace `text[i]`: the index just past it,
/// or `None` when no keyword follows.
fn keyword_end(text: &str, i: usize, words: &[&str], nulls: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut j = i;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    let mut k = j;
    let mut ok = true;
    if nulls {
        ok = text[k..].len() >= 5 && text[k..k + 5].eq_ignore_ascii_case("NULLS");
        if ok {
            k += 5;
            let ws = k;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            ok = k > ws;
        }
    }
    if !ok {
        return None;
    }
    for w in words {
        let end = k + w.len();
        if end <= bytes.len()
            && text.is_char_boundary(end)
            && text[k..end].eq_ignore_ascii_case(w)
            && bytes.get(end).is_none_or(|b| !is_word(*b))
        {
            return Some(end);
        }
    }
    None
}

/// `table_alias_length`: the longest table alias the dialect accepts (PostgreSQL 63, SQLite 64).
#[must_use]
pub const fn table_alias_length(dialect: Dialect) -> usize {
    match dialect {
        Dialect::Postgres => 63,
        _ => 64,
    }
}

/// Rails' `native_database_types` keys: the column types a migration may name (`t.<type>`), in the adapter's order.
#[must_use]
pub const fn native_database_types(dialect: Dialect) -> &'static [&'static str] {
    match dialect {
        Dialect::Postgres => &[
            "primary_key",
            "string",
            "text",
            "integer",
            "bigint",
            "float",
            "decimal",
            "datetime",
            "timestamp",
            "timestamptz",
            "time",
            "date",
            "daterange",
            "numrange",
            "tsrange",
            "tstzrange",
            "int4range",
            "int8range",
            "binary",
            "boolean",
            "xml",
            "tsvector",
            "hstore",
            "inet",
            "cidr",
            "macaddr",
            "uuid",
            "json",
            "jsonb",
            "ltree",
            "citext",
            "point",
            "line",
            "lseg",
            "box",
            "path",
            "polygon",
            "circle",
            "bit",
            "bit_varying",
            "money",
            "interval",
            "oid",
            "enum",
        ],
        _ => &[
            "primary_key",
            "string",
            "text",
            "integer",
            "float",
            "decimal",
            "datetime",
            "time",
            "date",
            "binary",
            "boolean",
            "json",
        ],
    }
}

/// Rails' `valid_type?(type)`: the dialect has a native type of that name.
#[must_use]
pub fn valid_type(dialect: Dialect, name: &str) -> bool {
    native_database_types(dialect).contains(&name)
}

/// `table_alias_for(name)` with the dialect's alias length: the name cut to `length` bytes (back to
/// a character boundary) and `.` written as `_`.
#[must_use]
pub fn table_alias_for(name: &str, length: usize) -> String {
    let mut end = length.min(name.len());
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].replace('.', "_")
}

/// A schema-qualified name (Rails `PostgreSQL::Name`): the schema is optional, a part given
/// quoted (`"quoted_table"`) is held unquoted, `Display` is `schema.name` and [`QualifiedName::quoted`] quotes each part.
/// Equal when schema and name are, so it is a hash key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QualifiedName {
    schema: Option<String>,
    name: String,
}

impl QualifiedName {
    /// `Name.new(schema, identifier)`: a part wrapped in `"` is unwrapped.
    #[must_use]
    pub fn new(schema: Option<&str>, name: &str) -> Self {
        let unquote = |part: &str| {
            part.strip_prefix('"')
                .and_then(|p| p.strip_suffix('"'))
                .unwrap_or(part)
                .to_owned()
        };
        Self {
            schema: schema.map(unquote),
            name: unquote(name),
        }
    }

    /// The name as the database holds it: a `"` in it is part of it.
    pub(crate) const fn held(schema: String, name: String) -> Self {
        Self {
            schema: Some(schema),
            name,
        }
    }

    /// `Utils.extract_schema_qualified_name(string)`: `schema."table.name"` is
    /// `("schema", "table.name")`, `table` is `(None, "table")`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let (schema, name) = ddl::split_table_name(text);
        Self { schema, name }
    }

    /// The schema, when there is one.
    #[must_use]
    pub fn schema(&self) -> Option<&str> {
        self.schema.as_deref()
    }

    /// The identifier.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `Name#quoted`: `"schema"."name"`, each part quoted, `"` doubled.
    #[must_use]
    pub fn quoted(&self) -> String {
        match &self.schema {
            Some(schema) => format!("{}.{}", ddl::quote(schema), ddl::quote(&self.name)),
            None => ddl::quote(&self.name),
        }
    }
}

impl std::fmt::Display for QualifiedName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.schema {
            Some(schema) => write!(f, "{schema}.{}", self.name),
            None => f.write_str(&self.name),
        }
    }
}
