//! The schema dump (SPEC §10.9): the live database read back as typed values, and
//! rendered as Loco migration source (Rails' `schema.rb`).
//!
//! `Db::dump_schema(&DumpOptions)` reads every table through `db.schema().all_tables()`
//! (the one catalog reader, D160), so a dump table is the `DbTable` that
//! `db.schema().table(name)` returns; `SchemaDump::render()` turns that into one
//! `pub fn schema(s: &mut Schema)`
//! that, run on an empty database, builds the same schema. Tables and indexes come in
//! name order and foreign keys last, so the text is the same on every run.

use std::fmt::Write as _;

use super::reflect::{
    DbAction, DbCheck, DbColumn, DbEnum, DbForeignKey, DbIndex, DbTable, DbView, DbVirtualTable,
    Reflect as _,
};
use crate::ast::Statement;
use crate::error::{Dialect, Result};
use crate::exec::{Db, Executor};
use crate::render::reflect::{statement, Reflect};

/// Fractional digits of a dumped `datetime` / `timestamp`: the six every such
/// column has by default (nothing written), none at all (Rails `precision: nil`,
/// written `.precision(None)`), or an explicit count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frac {
    Default,
    Unset,
    Digits(u32),
}

impl Frac {
    /// From the digits a type spelling carries: `None` is a bare type name.
    const fn of(digits: Option<u32>) -> Self {
        match digits {
            None => Self::Unset,
            Some(6) => Self::Default,
            Some(n) => Self::Digits(n),
        }
    }

    fn tail(self) -> Option<String> {
        match self {
            Self::Default => None,
            Self::Unset => Some(".precision(None)".to_owned()),
            Self::Digits(n) => Some(format!(".precision({n})")),
        }
    }
}

/// A column's type as the dump names it.
#[derive(Clone, Debug, PartialEq)]
enum DumpType {
    Boolean,
    SmallInt,
    /// `integer`, with the byte width SQLite declares (`integer(3)`).
    Integer(Option<u32>),
    BigInt,
    Float,
    Real,
    Double,
    Decimal(Option<(u32, u32)>),
    Varchar(Option<u32>),
    Char(u32),
    Text,
    Binary,
    Date,
    /// `time`, with its fractional digits.
    Time(Option<u32>),
    /// With time zone.
    Timestamp(Frac),
    /// Without time zone.
    DateTime(Frac),
    Uuid,
    Json,
    Jsonb,
    /// A PostgreSQL enum type.
    Enum(String),
    Array(Box<Self>),
    /// A PostgreSQL value type with its own DSL column (`point`, `inet`, ranges; D792).
    Pg(&'static str),
    /// `bit` / `bit varying` and its length (D794).
    Bits(bool, Option<u32>),
    /// A type the migration DSL has no name for; it is dumped as a comment.
    Other(String),
}

/// A column default.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DumpDefault {
    /// A literal, as the DSL spells it (`0`, `"x"`, `false`).
    Literal(String),
    /// A SQL expression (`CURRENT_TIMESTAMP`), or a literal the DSL has no type for.
    Sql(String),
}

/// One column.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent on/off switches read by name; a bitset or enum would only rename them"
)]
struct DumpColumn {
    pub name: String,
    pub ty: DumpType,
    pub null: bool,
    pub default: Option<DumpDefault>,
    /// Part of the primary key.
    pub primary_key: bool,
    /// Filled by the database (`bigserial`, identity, `AUTOINCREMENT`).
    pub identity: bool,
    /// With `identity` on PostgreSQL: `bigserial` (a `nextval` default), not `GENERATED .. AS IDENTITY` (D1861).
    pub serial: bool,
    pub comment: Option<String>,
    /// A collation other than the type's default.
    pub collation: Option<String>,
    /// A generated column's expression.
    pub generated: Option<String>,
    pub generated_virtual: bool,
}

/// A test on a table or constraint name.
type NamePredicate = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// What to leave out of, or strip from, a dump.
#[derive(Default)]
pub struct DumpOptions {
    ignore: Vec<NamePredicate>,
    fk_unnamed: Option<NamePredicate>,
    no_foreign_keys: bool,
    prefix: String,
    suffix: String,
    force_cascade: bool,
    datetime_type: Option<super::DatetimeType>,
    schemas: Option<DumpSchemas>,
}

/// Which PostgreSQL schemas a dump covers (Rails `ActiveRecord.dump_schemas`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DumpSchemas {
    /// Every schema except the system ones (`:all`).
    All,
    /// The schemas on the connection's search path (`:schema_search_path`).
    SearchPath,
    /// These schemas (`"test_schema,test_schema2"`).
    Named(Vec<String>),
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "Debug shows the identifying fields only; the rest are handles or closures with no useful Debug"
)]
impl std::fmt::Debug for DumpOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DumpOptions")
            .field("ignore", &self.ignore.len())
            .field("foreign_keys", &!self.no_foreign_keys)
            .field("prefix", &self.prefix)
            .field("suffix", &self.suffix)
            .finish()
    }
}

impl DumpOptions {
    /// Dump everything except `schema_migrations`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Leave the table out (Rails `ignore_tables = ["x"]`).
    #[must_use]
    pub fn ignore(mut self, table: &str) -> Self {
        let table = table.to_owned();
        self.ignore.push(Box::new(move |name| name == table));
        self
    }

    /// Leave out every table `skip` answers `true` for (Rails `ignore_tables = [/^x/]`).
    #[must_use]
    pub fn ignore_where(mut self, skip: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.ignore.push(Box::new(skip));
        self
    }

    /// Dump only these tables (Rails' `dump_table_schema`): every other table is ignored.
    #[must_use]
    pub fn only(self, tables: &[&str]) -> Self {
        let keep: Vec<String> = tables.iter().map(|t| (*t).to_owned()).collect();
        self.ignore_where(move |name| !keep.iter().any(|k| k == name))
    }

    /// Dump a foreign key without its name when `unnamed` answers `true` for the name
    /// (Rails `SchemaDumper.fk_ignore_pattern`). A name loco-orm derives
    /// (`fk_<table>_<columns>`) is never dumped.
    #[must_use]
    pub fn fk_ignore_where(
        mut self,
        unnamed: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.fk_unnamed = Some(Box::new(unnamed));
        self
    }

    /// Write each table as `create_table_force_cascade` (Rails' dump always says `force: :cascade`),
    /// so loading the file replaces a table that is already there. Off by default: a dump is also
    /// migration source, and a migration must not drop a table silently.
    #[must_use]
    pub const fn force_cascade(mut self) -> Self {
        self.force_cascade = true;
        self
    }

    /// Dump as if `datetime_type` were `setting` (Rails' `with_postgresql_datetime_type { dump }`);
    /// the process-wide setting otherwise.
    #[must_use]
    pub const fn datetime_type(mut self, setting: super::DatetimeType) -> Self {
        self.datetime_type = Some(setting);
        self
    }

    /// Dump these PostgreSQL schemas (Rails `dump_schemas`). A schema other than `public` is written as
    /// `s.create_schema(..)`; with more than one schema every table, enum, view and key name carries its schema
    /// (`test_schema.test_table`), with one the names stay as they are.
    #[must_use]
    pub fn schemas(mut self, schemas: DumpSchemas) -> Self {
        self.schemas = Some(schemas);
        self
    }

    /// Do not dump foreign keys (Rails `foreign_keys: false`).
    #[must_use]
    pub const fn without_foreign_keys(mut self) -> Self {
        self.no_foreign_keys = true;
        self
    }

    /// Dump table names without `prefix` and `suffix` (Rails `table_name_prefix` /
    /// `table_name_suffix`); `ignore` and `only` then compare the name left over.
    #[must_use]
    pub fn table_name(mut self, prefix: &str, suffix: &str) -> Self {
        prefix.clone_into(&mut self.prefix);
        suffix.clone_into(&mut self.suffix);
        self
    }

    /// `table` without the prefix and suffix, when it has both.
    fn strip<'a>(&self, table: &'a str) -> &'a str {
        if self.prefix.is_empty() && self.suffix.is_empty() {
            return table;
        }
        table
            .strip_prefix(self.prefix.as_str())
            .and_then(|t| t.strip_suffix(self.suffix.as_str()))
            .filter(|t| !t.is_empty())
            .unwrap_or(table)
    }

    fn ignored(&self, table: &str) -> bool {
        table == "schema_migrations"
            || table == "ar_internal_metadata"
            || self.ignore.iter().any(|skip| skip(self.strip(table)))
    }
}

/// A database's schema, read back and ready to render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaDump {
    /// The database the schema was read from; decides which dialect-only sections are written.
    pub dialect: Dialect,
    /// Write `create_table_force_cascade` ([`DumpOptions::force_cascade`]).
    pub force_cascade: bool,
    /// `datetime_type` the names below follow.
    pub datetime_type: super::DatetimeType,
    /// PostgreSQL extensions, written as `enable_extension` lines; empty on SQLite.
    pub extensions: Vec<String>,
    /// The PostgreSQL schemas a [`DumpOptions::schemas`] dump creates (not `public`).
    pub schemas: Vec<String>,
    /// PostgreSQL enum types, written as `create_enum` before the tables.
    pub enums: Vec<DbEnum>,
    /// SQLite virtual tables (written as `create_virtual_table`).
    pub virtual_tables: Vec<DbVirtualTable>,
    /// The tables in name order, without `schema_migrations` / `ar_internal_metadata` or ignored ones.
    pub tables: Vec<DbTable>,
    /// Views and PostgreSQL materialized views, written after the tables
    /// (`create_view`, `create_materialized_view`).
    pub views: Vec<DbView>,
}

impl Db {
    /// Read the schema (`SchemaDump`): tables in name order, each with its columns in
    /// table order, indexes and constraints in name order.
    pub async fn dump_schema(&self, options: &DumpOptions) -> Result<SchemaDump> {
        let Some(spec) = options
            .schemas
            .clone()
            .filter(|_| self.dialect() == Dialect::Postgres)
        else {
            return dump_on(self, options).await;
        };
        let names: Vec<String> = match spec {
            DumpSchemas::Named(names) => names,
            DumpSchemas::All => crate::raw::query::<(String,)>(
                "SELECT nspname::text FROM pg_namespace WHERE nspname !~ '^pg_' AND nspname <> 'information_schema' ORDER BY nspname",
            )
            .__in_all(self)
            .await?
            .into_iter()
            .map(|r| r.0)
            .collect(),
            DumpSchemas::SearchPath => crate::raw::query::<(String,)>(
                "SELECT unnest(current_schemas(false))::text",
            )
            .__in_all(self)
            .await?
            .into_iter()
            .map(|r| r.0)
            .collect(),
        };
        let qualify = names.len() > 1;
        let mut merged: Option<SchemaDump> = None;
        for name in &names {
            let quoted = crate::render::ddl::quote(name);
            let mut part: SchemaDump = self
                .transaction(async |tx| {
                    crate::raw::execute(&format!("SET LOCAL search_path TO {quoted}, pg_catalog"))
                        .__in_run(tx)
                        .await?;
                    dump_on(tx, options).await
                })
                .await?;
            if name != "public" {
                part.schemas.push(name.clone());
            }
            if qualify {
                part.qualify(name);
            }
            match &mut merged {
                None => merged = Some(part),
                Some(all) => {
                    all.schemas.extend(part.schemas);
                    all.enums.extend(part.enums);
                    all.virtual_tables.extend(part.virtual_tables);
                    all.tables.extend(part.tables);
                    all.views.extend(part.views);
                }
            }
        }
        let mut dump = match merged {
            Some(dump) => dump,
            None => dump_on(self, options).await?,
        };
        dump.tables.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(dump)
    }

    /// `REFRESH MATERIALIZED VIEW [CONCURRENTLY] <the model's view>` (PostgreSQL). A materialized view
    /// keeps the rows it was created or last refreshed with, so a model over one reads stale rows
    /// until this runs. `concurrently` keeps the view readable meanwhile and needs a unique index on
    /// it. SQLite has no materialized views: `Error::Unsupported`.
    pub async fn refresh_materialized_view<M: crate::model::Model>(
        &self,
        concurrently: bool,
    ) -> Result<()> {
        if self.dialect() != Dialect::Postgres {
            return Err(crate::error::Error::Unsupported {
                feature: "refresh_materialized_view",
                dialect: self.dialect(),
            });
        }
        let sql = format!(
            "REFRESH MATERIALIZED VIEW {}{}",
            if concurrently { "CONCURRENTLY " } else { "" },
            crate::render::ddl::quote(M::TABLE)
        );
        crate::raw::execute(&sql).__in_run(self).await?;
        Ok(())
    }

    /// The `schema_migrations` versions as the statement that restores them, newest
    /// first; empty when nothing is applied (Rails `dump_schema_versions`).
    pub async fn dump_schema_versions(&self) -> Result<String> {
        let Some(sql) = statement(self.dialect(), Reflect::Versions) else {
            return Ok(String::new());
        };
        let rows = self
            .__fetch(Statement {
                skip_cache: true,
                ..Statement::new(sql, vec![])
            })
            .await?;
        let versions: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get_string(0).ok().flatten())
            .collect();
        if versions.is_empty() {
            return Ok(String::new());
        }
        let values: Vec<String> = versions.iter().map(|v| format!("('{v}')")).collect();
        Ok(format!(
            "INSERT INTO \"schema_migrations\" (version) VALUES\n{};",
            values.join(",\n")
        ))
    }

    /// Every table name, in order (what `Reflect::Tables` lists).
    pub(super) async fn table_names(&self) -> Result<Vec<String>> {
        self.schema().tables().await
    }
}

// ------------------------------------------------------------ column types

fn params(text: &str) -> Option<&str> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    (close > open).then(|| &text[open + 1..close])
}

fn pg_type(text: &str, enums: &[String]) -> DumpType {
    if let Some(inner) = text.strip_suffix("[]") {
        // An array of a type the DSL has no element for stays the type it is.
        return match pg_type(inner, enums) {
            DumpType::Char(_)
            | DumpType::Enum(_)
            | DumpType::Pg(_)
            | DumpType::Bits(..)
            | DumpType::Other(_)
            | DumpType::Array(_) => DumpType::Other(text.to_owned()),
            element => DumpType::Array(Box::new(element)),
        };
    }
    let base = text.split('(').next().unwrap_or(text).trim();
    let digits = params(text).and_then(|p| p.trim().parse::<u32>().ok());
    // `timestamp(3) with time zone` carries the precision before the zone words.
    let zone = text.contains("with time zone");
    if let Some(ty) = pg_numeric_type(base, text) {
        return ty;
    }
    if let Some(ty) = pg_textual_type(base, digits) {
        return ty;
    }
    if let Some(kind) = pg_value_kind(base, text) {
        return DumpType::Pg(kind);
    }
    match base {
        "bit" => DumpType::Bits(false, digits),
        "bit varying" => DumpType::Bits(true, digits),
        t if t.starts_with("timestamp") => {
            let frac = Frac::of(digits);
            if zone {
                DumpType::Timestamp(frac)
            } else {
                DumpType::DateTime(frac)
            }
        }
        t if t.starts_with("time") => DumpType::Time(digits),
        t if enums.iter().any(|e| e == t.trim_matches('"')) => {
            DumpType::Enum(t.trim_matches('"').to_owned())
        }
        _ => DumpType::Other(text.to_owned()),
    }
}

/// The boolean and numeric PostgreSQL types by base name; `None` for every other name.
fn pg_numeric_type(base: &str, text: &str) -> Option<DumpType> {
    Some(match base {
        "boolean" => DumpType::Boolean,
        "smallint" => DumpType::SmallInt,
        "integer" => DumpType::Integer(None),
        "bigint" => DumpType::BigInt,
        "real" => DumpType::Real,
        "double precision" => DumpType::Float,
        "numeric" => DumpType::Decimal(params(text).and_then(|p| {
            let mut it = p.split(',');
            let precision = it.next()?.trim().parse().ok()?;
            let scale = it.next().map_or(Some(0), |v| v.trim().parse().ok())?;
            Some((precision, scale))
        })),
        _ => return None,
    })
}

/// The string, binary, date, uuid and JSON PostgreSQL types by base name; `None` for every other name.
fn pg_textual_type(base: &str, digits: Option<u32>) -> Option<DumpType> {
    Some(match base {
        "character varying" => DumpType::Varchar(digits),
        "character" => DumpType::Char(digits.unwrap_or(1)),
        "text" => DumpType::Text,
        "bytea" => DumpType::Binary,
        "date" => DumpType::Date,
        "uuid" => DumpType::Uuid,
        "json" => DumpType::Json,
        "jsonb" => DumpType::Jsonb,
        _ => return None,
    })
}

/// The DSL column of a PostgreSQL value type (`point`, `inet`, ranges) by base name.
fn pg_value_kind(base: &str, text: &str) -> Option<&'static str> {
    if base == "interval" && params(text).is_none() {
        return Some("interval");
    }
    PG_VALUE_TYPES
        .iter()
        .find(|(name, _)| *name == base)
        .map(|(_, kind)| *kind)
}

/// PostgreSQL value types with their own DSL column, by base name (`interval` only without a
/// precision, so it is matched on its own).
const PG_VALUE_TYPES: &[(&str, &str)] = &[
    ("point", "point"),
    ("line", "line"),
    ("lseg", "lseg"),
    ("box", "box_"),
    ("path", "path"),
    ("polygon", "polygon"),
    ("circle", "circle"),
    ("money", "money"),
    ("inet", "inet"),
    ("cidr", "cidr"),
    ("macaddr", "macaddr"),
    ("int4range", "int4range"),
    ("int8range", "int8range"),
    ("numrange", "numrange"),
    ("daterange", "daterange"),
    ("tsrange", "tsrange"),
    ("tstzrange", "tstzrange"),
    ("int4multirange", "int4multirange"),
    ("int8multirange", "int8multirange"),
    ("nummultirange", "nummultirange"),
    ("datemultirange", "datemultirange"),
    ("tsmultirange", "tsmultirange"),
    ("tstzmultirange", "tstzmultirange"),
    ("hstore", "hstore"),
    ("xml", "xml"),
    ("tsvector", "tsvector"),
    ("oid", "oid"),
    ("citext", "citext"),
    ("ltree", "ltree"),
];

fn pg_default(raw: &str, ty: &DumpType) -> DumpDefault {
    let mut text = raw.trim();
    // `(0)::bigint`, `(-1)::integer`: a number the server cast.
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|t| t.split_once(")::"))
        .map(|(n, _)| n)
        .filter(|n| n.parse::<f64>().is_ok())
    {
        text = inner;
    }
    let strip = |t: &str| -> Option<String> {
        // `'Hello!'::character varying`, `'x'::text`, `'2.78'::numeric`
        let body = t.strip_prefix('\'')?;
        let mut out = String::new();
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    out.push('\'');
                    chars.next();
                } else {
                    let rest: String = chars.collect();
                    return (rest.is_empty() || rest.starts_with("::")).then_some(out);
                }
            } else {
                out.push(c);
            }
        }
        None
    };
    literal(text, strip(text), ty)
}

/// The Rust expression that builds `range`, as the schema dump writes a range default (Rails'
/// `type_cast_for_schema` for a `Range`): `PgRange::<i32>::from(1_i32..10_i32)`. `None` for a
/// range the DSL has no literal for.
#[must_use]
pub fn range_schema_literal<T: crate::pg_value::RangeBound>(
    range: &crate::pg_value::PgRange<T>,
) -> Option<String> {
    use crate::pg_value::PgKind;
    let kind = match T::RANGE {
        PgKind::Int4Range => "int4range",
        PgKind::Int8Range => "int8range",
        PgKind::NumRange => "numrange",
        PgKind::DateRange => "daterange",
        PgKind::TsRange => "tsrange",
        PgKind::TstzRange => "tstzrange",
        _ => return None,
    };
    range_literal(kind, &range.to_string())
}

/// A range default as the Rust value that builds it (Rails `type_cast_for_schema` for ranges:
/// `1...10`, `nil..10`, `-Float::INFINITY..Float::INFINITY`), or `None` when the text is a
/// shape the DSL has no literal for (the default then stays `default_sql`).
fn range_literal(kind: &str, body: &str) -> Option<String> {
    let elem = range_elem(kind)?;
    let body = body.trim();
    if body == "empty" {
        return Some(format!("loco_orm::pg::PgRange::<{elem}>::empty()"));
    }
    let (lower_inc, upper_inc) = range_inclusivity(body)?;
    let inner = body.get(1..body.len() - 1)?;
    let (lo, hi) = split_bounds(inner)?;
    // `numrange` takes infinite bounds too (PostgreSQL 14+; `Infinitable<Decimal>`).
    let temporal = matches!(kind, "daterange" | "tsrange" | "tstzrange" | "numrange");
    let wrap = temporal
        && [&lo, &hi]
            .iter()
            .any(|b| b.as_deref().is_some_and(is_infinite));
    let (lo, hi) = (
        range_bound(kind, lo.as_deref(), wrap)?,
        range_bound(kind, hi.as_deref(), wrap)?,
    );
    let elem = if wrap {
        format!("loco_orm::pg::Infinitable<{elem}>")
    } else {
        elem.to_owned()
    };
    let range = format!("loco_orm::pg::PgRange::<{elem}>");
    Some(range_expr(&range, &lo, &hi, lower_inc, upper_inc))
}

/// The Rust element type of a range kind's literal; `None` for a kind the DSL has no literal for.
fn range_elem(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "int4range" => "i32",
        "int8range" => "i64",
        "numrange" => "loco_orm::Decimal",
        "daterange" => "loco_orm::Date",
        "tsrange" => "loco_orm::NaiveDateTime",
        "tstzrange" => "loco_orm::Timestamp",
        _ => return None,
    })
}

/// Whether a range text's lower and upper bounds are inclusive (`[`/`]`) or exclusive (`(`/`)`).
fn range_inclusivity(body: &str) -> Option<(bool, bool)> {
    let lower_inc = match body.chars().next()? {
        '[' => true,
        '(' => false,
        _ => return None,
    };
    let upper_inc = match body.chars().last()? {
        ']' => true,
        ')' => false,
        _ => return None,
    };
    Some((lower_inc, upper_inc))
}

/// `infinity` or `-infinity`.
fn is_infinite(t: &str) -> bool {
    matches!(t, "infinity" | "-infinity")
}

/// One bound as a Rust expression (`Some(None)` when unbounded), wrapped in `Infinitable` when
/// `wrap`; `None` for a bound the DSL cannot spell.
#[allow(
    clippy::option_option,
    reason = "signature kept as is; the outer Option is 'not given' and the inner one the given value, which may be absent"
)]
fn range_bound(kind: &str, text: Option<&str>, wrap: bool) -> Option<Option<String>> {
    let Some(text) = text else { return Some(None) };
    if wrap && is_infinite(text) {
        let v = if text == "infinity" {
            "Infinity"
        } else {
            "NegInfinity"
        };
        return Some(Some(format!("loco_orm::pg::Infinitable::{v}")));
    }
    let value = bound_value(kind, text)?;
    Some(Some(if wrap {
        format!("loco_orm::pg::Infinitable::Finite({value})")
    } else {
        value
    }))
}

/// The `PgRange` constructor call for the bounds: a Rust range when one spells it, `new` with
/// explicit `Bound`s otherwise.
#[allow(
    clippy::ref_option,
    reason = "signature kept as is; the `&Option<T>` is what the callers hold, and changing it is outside a lint-only pass"
)]
fn range_expr(
    range: &str,
    lo: &Option<String>,
    hi: &Option<String>,
    lower_inc: bool,
    upper_inc: bool,
) -> String {
    match (lo, hi, lower_inc, upper_inc) {
        (None, None, ..) => format!("{range}::from(..)"),
        (Some(a), None, true, _) => format!("{range}::from({a}..)"),
        (None, Some(b), _, false) => format!("{range}::from(..{b})"),
        (Some(a), Some(b), true, false) => format!("{range}::from({a}..{b})"),
        (Some(a), Some(b), true, true) => format!("{range}::from({a}..={b})"),
        _ => {
            let edge = |v: &Option<String>, inc: bool| match (v, inc) {
                (None, _) => "std::ops::Bound::Unbounded".to_owned(),
                (Some(v), true) => format!("std::ops::Bound::Included({v})"),
                (Some(v), false) => format!("std::ops::Bound::Excluded({v})"),
            };
            format!(
                "{range}::new({}, {})",
                edge(lo, lower_inc),
                edge(hi, upper_inc)
            )
        }
    }
}

/// `1,10` / `"a b","c"` / `,5` as its two bounds, `None` meaning unbounded.
fn split_bounds(inner: &str) -> Option<(Option<String>, Option<String>)> {
    let mut parts: Vec<Option<String>> = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut was_quoted = false;
    for c in inner.chars() {
        match c {
            '\\' => return None,
            '"' => {
                quoted = !quoted;
                was_quoted = true;
            }
            ',' if !quoted => {
                parts.push((was_quoted || !cur.is_empty()).then(|| std::mem::take(&mut cur)));
                was_quoted = false;
            }
            c => cur.push(c),
        }
    }
    parts.push((was_quoted || !cur.is_empty()).then_some(cur));
    <[_; 2]>::try_from(parts).ok().map(Into::into)
}

/// One finite bound as a Rust expression, `None` for text the DSL cannot spell.
fn bound_value(kind: &str, text: &str) -> Option<String> {
    match kind {
        "int4range" => text.parse::<i32>().ok().map(|n| format!("{n}_i32")),
        "int8range" => text.parse::<i64>().ok().map(|n| format!("{n}_i64")),
        "numrange" => numrange_value(text),
        "daterange" => {
            let (y, m, d) = ymd(text)?;
            Some(format!(
                "loco_orm::Date::from_ymd_opt({y}, {m}, {d}).expect(\"date\")"
            ))
        }
        "tsrange" | "tstzrange" => timestamp_value(kind, text),
        _ => None,
    }
}

/// One finite `numrange` bound as a `Decimal` expression.
fn numrange_value(text: &str) -> Option<String> {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let digits = int.strip_prefix('-').unwrap_or(int);
    if digits.is_empty()
        || !digits
            .chars()
            .chain(frac.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let mantissa: i64 = format!("{int}{frac}").parse().ok()?;
    Some(format!(
        "loco_orm::Decimal::new({mantissa}_i64, {})",
        frac.len()
    ))
}

/// One finite `tsrange`/`tstzrange` bound as a timestamp expression.
#[allow(
    clippy::many_single_char_names,
    reason = "short names follow the format or algorithm being implemented"
)]
fn timestamp_value(kind: &str, text: &str) -> Option<String> {
    let text = if kind == "tstzrange" {
        text.strip_suffix("+00").unwrap_or(text)
    } else {
        text
    };
    let (date, time) = text.split_once(' ')?;
    let (y, m, d) = ymd(date)?;
    let (h, mi, s, micros) = hms_micros(time)?;
    let base = format!(
        "loco_orm::Date::from_ymd_opt({y}, {m}, {d}).and_then(|d| d.and_hms_micro_opt({h}, {mi}, {s}, {micros})).expect(\"timestamp\")"
    );
    Some(if kind == "tstzrange" {
        format!("{base}.and_utc()")
    } else {
        base
    })
}

/// `hh:mm:ss[.ffffff]` as hours, minutes, seconds and microseconds.
fn hms_micros(time: &str) -> Option<(u32, u32, u32, u32)> {
    let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
    let mut t = hms.split(':').map(|p| p.parse::<u32>().ok());
    let (h, mi, s) = (t.next()??, t.next()??, t.next()??);
    if t.next().is_some() || frac.len() > 6 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let micros: u32 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<6}").parse().ok()?
    };
    Some((h, mi, s, micros))
}

fn ymd(text: &str) -> Option<(i32, u32, u32)> {
    let mut p = text.split('-');
    let out = (
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    );
    p.next().is_none().then_some(out)
}

/// A default as literal or SQL, from the text and, if it was a quoted string, its body.
fn literal(text: &str, quoted: Option<String>, ty: &DumpType) -> DumpDefault {
    if let (DumpType::Pg(kind), Some(body)) = (ty, &quoted)
        && let Some(lit) = range_literal(kind, body)
    {
        return DumpDefault::Literal(lit);
    }
    match (ty, quoted) {
        (DumpType::Boolean, _) => match text.trim_matches('\'').to_ascii_lowercase().as_str() {
            "true" | "1" | "t" => DumpDefault::Literal("true".into()),
            "false" | "0" | "f" => DumpDefault::Literal("false".into()),
            _ => DumpDefault::Sql(text.to_owned()),
        },
        (DumpType::SmallInt | DumpType::Integer(_) | DumpType::BigInt, quoted) => {
            let n = quoted.unwrap_or_else(|| text.to_owned());
            if n.parse::<i64>().is_ok() {
                DumpDefault::Literal(n)
            } else {
                DumpDefault::Sql(text.to_owned())
            }
        }
        (DumpType::Float | DumpType::Real | DumpType::Double, quoted) => {
            let n = quoted.unwrap_or_else(|| text.to_owned());
            if n.parse::<f64>().is_ok() && !n.contains(['n', 'N', 'i', 'I']) {
                let n = if n.contains(['.', 'e', 'E']) {
                    n
                } else {
                    format!("{n}.0")
                };
                DumpDefault::Literal(n)
            } else {
                DumpDefault::Sql(text.to_owned())
            }
        }
        (DumpType::Varchar(_) | DumpType::Char(_) | DumpType::Text, Some(body)) => {
            DumpDefault::Literal(rust_str(&body))
        }
        (_, Some(body)) => DumpDefault::Sql(format!("'{}'", body.replace('\'', "''"))),
        (_, None) => DumpDefault::Sql(text.to_owned()),
    }
}

fn rust_str(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// -------------------------------------------------------------------- SQLite

/// Rails' `type_map.lookup(sql_type).type` for SQLite: the column type a declared type string names
/// (`varchar(255)` is `string`, `number(2,8)` is `decimal`), `None` when the type map has no entry.
pub fn sqlite_type_name(text: &str) -> Option<&'static str> {
    Some(match sqlite_type(text) {
        DumpType::Boolean => "boolean",
        DumpType::SmallInt | DumpType::Integer(_) | DumpType::BigInt => "integer",
        DumpType::Float | DumpType::Real | DumpType::Double => "float",
        DumpType::Decimal(_) => "decimal",
        DumpType::Varchar(_) | DumpType::Char(_) => "string",
        DumpType::Text => "text",
        DumpType::Binary => "binary",
        DumpType::Date => "date",
        DumpType::Time(_) => "time",
        DumpType::Timestamp(_) | DumpType::DateTime(_) => "datetime",
        DumpType::Uuid => "uuid",
        DumpType::Json => "json",
        DumpType::Jsonb => "jsonb",
        _ => return None,
    })
}

fn sqlite_type(text: &str) -> DumpType {
    let lower = text.trim().to_ascii_lowercase();
    let base = lower.split('(').next().unwrap_or(&lower).trim();
    let numbers: Vec<u32> = params(&lower)
        .map(|p| p.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .unwrap_or_default();
    let first = numbers.first().copied();
    if let Some(ty) = sqlite_numeric_type(base, &numbers) {
        return ty;
    }
    match base {
        "varchar" | "character varying" | "nvarchar" => DumpType::Varchar(first),
        "char" | "character" => DumpType::Char(first.unwrap_or(1)),
        "text" | "clob" => DumpType::Text,
        "blob" | "binary" | "varbinary" => DumpType::Binary,
        "date" => DumpType::Date,
        "time" => DumpType::Time(first),
        "datetime" => DumpType::DateTime(Frac::of(first)),
        "timestamp" => DumpType::Timestamp(Frac::of(first)),
        "uuid" => DumpType::Uuid,
        "json" => DumpType::Json,
        "jsonb" => DumpType::Jsonb,
        _ => DumpType::Other(text.trim().to_owned()),
    }
}

/// The boolean and numeric SQLite types by base name; `None` for every other name.
fn sqlite_numeric_type(base: &str, numbers: &[u32]) -> Option<DumpType> {
    let first = numbers.first().copied();
    Some(match base {
        "boolean" | "bool" => DumpType::Boolean,
        "smallint" => DumpType::SmallInt,
        "integer" | "int" | "mediumint" | "tinyint" => DumpType::Integer(first),
        "bigint" => DumpType::BigInt,
        "float" => DumpType::Float,
        "real" => DumpType::Real,
        "double" | "double precision" => DumpType::Double,
        "decimal" | "numeric" | "number" => {
            DumpType::Decimal(first.map(|p| (p, numbers.get(1).copied().unwrap_or(0))))
        }
        _ => return None,
    })
}

fn sqlite_default(raw: &str, ty: &DumpType) -> DumpDefault {
    let text = raw.trim();
    let quoted = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .map(|b| b.replace("''", "'"));
    literal(text, quoted, ty)
}

/// A catalog column as the dump words it: the DSL's type names and defaults, the SQLite
/// quirks (a primary key is never null; a generated column carries no default).
fn lower_column(c: &DbColumn, pg: bool, enums: &[String]) -> DumpColumn {
    let mut ty = if pg {
        pg_type(&c.sql_type, enums)
    } else {
        sqlite_type(&c.sql_type)
    };
    // Rails `serial?`: the default draws from the sequence `serial` would have named. A default
    // drawing from any other sequence is kept as the SQL it is (`default: -> { "nextval(..)" }`).
    let serial = pg && c.serial;
    // A serial column other than the bigint `id` key is `t.serial` / `t.bigserial` /
    // `t.smallserial` (Rails `schema_dumper`, `serial_test.rb` `test_schema_dump_with_shorthand`).
    if serial && !(c.primary_key && matches!(ty, DumpType::BigInt)) {
        match ty {
            DumpType::SmallInt => ty = DumpType::Pg("smallserial"),
            DumpType::Integer(_) => ty = DumpType::Pg("serial"),
            DumpType::BigInt => ty = DumpType::Pg("bigserial"),
            _ => {}
        }
    }
    let generated = c.generated.clone();
    let default = if c.generated.is_some() || serial {
        None
    } else {
        c.default_sql.as_deref().map(|d| {
            if pg {
                pg_default(d, &ty)
            } else {
                sqlite_default(d, &ty)
            }
        })
    };
    DumpColumn {
        name: c.name.clone(),
        null: if pg { c.null } else { c.null && !c.primary_key },
        primary_key: c.primary_key,
        identity: c.identity,
        serial: c.serial,
        comment: c.comment.clone(),
        collation: c.collation.clone(),
        generated,
        generated_virtual: c.generated_virtual,
        default,
        ty,
    }
}

// ----------------------------------------------------------------- rendering

fn list(items: &[String]) -> String {
    if let [one] = items {
        return rust_str(one);
    }
    let inner: Vec<String> = items.iter().map(|i| rust_str(i)).collect();
    format!("[{}]", inner.join(", "))
}

fn action(a: &str) -> String {
    format!("OnDelete::{a}")
}

impl DumpColumn {
    /// `t.string("name").limit(10).null().default("x");`
    fn render(&self, sole_key: bool, dialect: Dialect, timestamptz: bool) -> String {
        let n = rust_str(&self.name);
        let mut tail = String::new();
        let Some(mut call) = self.type_call(&n, sole_key, dialect, timestamptz, &mut tail) else {
            // Written after the table, as an `ALTER TABLE .. ADD COLUMN`.
            return String::new();
        };
        if call == "t.id()" {
            return match &self.comment {
                Some(c) => format!("{call}.comment({});", rust_str(c)),
                None => format!("{call};"),
            };
        }
        call.push_str(&tail);
        self.push_modifiers(&mut call);
        call.push(';');
        call
    }

    /// The column's type call (`t.string("name")`), its type options pushed to `tail`; `None`
    /// for a type the DSL has no name for.
    fn type_call(
        &self,
        n: &str,
        sole_key: bool,
        dialect: Dialect,
        timestamptz: bool,
        tail: &mut String,
    ) -> Option<String> {
        Some(match &self.ty {
            DumpType::SmallInt | DumpType::Integer(_) | DumpType::BigInt => {
                self.integer_call(n, sole_key, dialect, tail)
            }
            DumpType::Boolean
            | DumpType::Float
            | DumpType::Real
            | DumpType::Double
            | DumpType::Decimal(_) => self.number_call(n),
            DumpType::Date | DumpType::Time(_) | DumpType::Timestamp(_) | DumpType::DateTime(_) => {
                self.temporal_call(n, timestamptz, tail)
            }
            DumpType::Pg(_) | DumpType::Bits(..) | DumpType::Enum(_) | DumpType::Array(_) => {
                self.pg_call(n)
            }
            DumpType::Other(_) => return None,
            _ => self.text_call(n, tail),
        })
    }

    /// The call of a `SmallInt`, `Integer` or `BigInt` column (`t.id()` for the sole identity `id` key).
    fn integer_call(&self, n: &str, sole_key: bool, dialect: Dialect, tail: &mut String) -> String {
        match &self.ty {
            // Rails' sqlite3 adapter reads a `smallint` column as a plain `integer` (no limit), so its
            // `schema.rb` says `t.integer`; PostgreSQL keeps `limit: 2`.
            DumpType::SmallInt if dialect == Dialect::Sqlite => format!("t.integer({n})"),
            DumpType::SmallInt => format!("t.small_integer({n})"),
            DumpType::Integer(None)
                if dialect == Dialect::Sqlite
                    && sole_key
                    && self.name == "id"
                    && self.primary_key
                    && self.identity =>
            {
                "t.id()".to_owned()
            }
            DumpType::Integer(limit) => {
                if let Some(l) = limit {
                    let _ = write!(tail, ".limit({l})");
                }
                format!("t.integer({n})")
            }
            _ => self.big_integer_call(n, sole_key, dialect),
        }
    }

    /// The call of a `BigInt` column (`t.id()` for the sole identity `id` key).
    fn big_integer_call(&self, n: &str, sole_key: bool, dialect: Dialect) -> String {
        if sole_key && self.name == "id" && self.primary_key && self.identity {
            // `t.id()` is a `bigserial` on PostgreSQL; an identity key says so.
            if dialect == Dialect::Postgres && !self.serial {
                "t.id().identity()".to_owned()
            } else {
                "t.id()".to_owned()
            }
        } else {
            format!("t.bigint({n})")
        }
    }

    /// The call of a `Boolean`, `Float`, `Real`, `Double` or `Decimal` column.
    fn number_call(&self, n: &str) -> String {
        match &self.ty {
            DumpType::Boolean => format!("t.boolean({n})"),
            DumpType::Float => format!("t.float({n})"),
            DumpType::Real => format!("t.real({n})"),
            DumpType::Double => format!("t.double({n})"),
            DumpType::Decimal(Some((p, sc))) => format!("t.decimal({n}, {p}, {sc})"),
            _ => format!("t.decimal_unbounded({n})"),
        }
    }

    /// The call of a string, binary, uuid or JSON column.
    fn text_call(&self, n: &str, tail: &mut String) -> String {
        match &self.ty {
            DumpType::Varchar(limit) => {
                if let Some(l) = limit {
                    let _ = write!(tail, ".limit({l})");
                }
                format!("t.string({n})")
            }
            DumpType::Char(l) => format!("t.char({n}, {l})"),
            DumpType::Text => format!("t.text({n})"),
            DumpType::Binary => format!("t.binary({n})"),
            DumpType::Uuid => format!("t.uuid({n})"),
            DumpType::Json => format!("t.json({n})"),
            _ => format!("t.jsonb({n})"),
        }
    }

    /// The call of a `Date`, `Time`, `Timestamp` or `DateTime` column.
    fn temporal_call(&self, n: &str, timestamptz: bool, tail: &mut String) -> String {
        match &self.ty {
            DumpType::Date => format!("t.date({n})"),
            DumpType::Time(p) => {
                if let Some(p) = p {
                    let _ = write!(tail, ".precision({p})");
                }
                format!("t.time({n})")
            }
            DumpType::Timestamp(p) => {
                if let Some(t) = p.tail() {
                    tail.push_str(&t);
                }
                // `datetime_type = :timestamptz`: `t.datetime` is the zoned column (Rails dumps it
                // as `datetime`).
                if timestamptz {
                    format!("t.datetime({n})")
                } else {
                    format!("t.timestamp({n})")
                }
            }
            DumpType::DateTime(p) => {
                if let Some(t) = p.tail() {
                    tail.push_str(&t);
                }
                // ... and a column without a zone is the explicit `timestamp_naive` (Rails: `timestamp`).
                if timestamptz {
                    format!("t.timestamp_naive({n})")
                } else {
                    format!("t.datetime({n})")
                }
            }
            _ => String::new(),
        }
    }

    /// The call of a PostgreSQL value, bit string, enum or array column.
    fn pg_call(&self, n: &str) -> String {
        match &self.ty {
            DumpType::Pg(method) => format!("t.{method}({n})"),
            DumpType::Bits(varying, limit) => match (varying, limit) {
                (false, Some(l)) => format!("t.bit({n}, {l})"),
                (true, Some(l)) => format!("t.bit_varying({n}, {l})"),
                (false, None) => format!("t.bit_unsized({n})"),
                (true, None) => format!("t.bit_varying_unsized({n})"),
            },
            DumpType::Enum(name) => format!("t.enum_native({n}, {})", rust_str(name)),
            DumpType::Array(inner) => {
                let element = array_element(inner);
                if let DumpType::Decimal(Some((p, sc))) = &**inner {
                    format!("t.array({n}, |e| {{ e.decimal({p}, {sc}); }})")
                } else {
                    format!("t.array({n}, |e| {{ e.{element}(); }})")
                }
            }
            _ => String::new(),
        }
    }

    /// Pushes the collation, key or null, default, generated and comment options to `call`.
    fn push_modifiers(&self, call: &mut String) {
        if let Some(collation) = &self.collation {
            let _ = write!(call, ".collation({})", collation_name(collation));
        }
        if self.primary_key {
            call.push_str(".primary_key()");
        } else if self.null {
            call.push_str(".null()");
        }
        match &self.default {
            Some(DumpDefault::Literal(v)) => {
                let _ = write!(call, ".default({v})");
            }
            Some(DumpDefault::Sql(v)) => {
                let _ = write!(call, ".default_sql({})", rust_str(v));
            }
            None => {}
        }
        if let Some(g) = &self.generated {
            let method = if self.generated_virtual {
                "virtual_as"
            } else {
                "generated"
            };
            let _ = write!(call, ".{method}({})", rust_str(g));
        }
        if let Some(c) = &self.comment {
            let _ = write!(call, ".comment({})", rust_str(c));
        }
    }
}

/// A collation as the DSL's `Collation` value.
fn collation_name(collation: &str) -> String {
    // `BINARY` (SQLite) and `"C"` (PostgreSQL) are the one byte-order collation.
    if collation.eq_ignore_ascii_case("binary") || collation == "C" {
        "Collation::Binary".to_owned()
    } else if collation.eq_ignore_ascii_case("nocase") {
        "Collation::NoCase".to_owned()
    } else {
        format!("Collation::Named({}.into())", rust_str(collation))
    }
}

/// The DSL method of an array's element type (`text` for one it has no element for).
const fn array_element(inner: &DumpType) -> &'static str {
    match inner {
        DumpType::Boolean => "boolean",
        DumpType::SmallInt => "small_integer",
        DumpType::Integer(_) => "integer",
        DumpType::BigInt => "bigint",
        DumpType::Float => "float",
        DumpType::Real => "real",
        DumpType::Double => "double",
        DumpType::Decimal(_) => "decimal_unbounded",
        _ => array_text_element(inner),
    }
}

/// The DSL method of a non-numeric array element type (`text` for one it has no element for).
const fn array_text_element(inner: &DumpType) -> &'static str {
    match inner {
        DumpType::Varchar(_) => "string",
        DumpType::Binary => "binary",
        DumpType::Date => "date",
        DumpType::Time(_) => "time",
        DumpType::Timestamp(_) => "timestamp",
        DumpType::DateTime(_) => "datetime",
        DumpType::Uuid => "uuid",
        DumpType::Json => "json",
        DumpType::Jsonb => "jsonb",
        _ => "text",
    }
}

fn render_index(i: &DbIndex) -> String {
    let mut out = if i.expressions.is_empty() {
        format!("t.index({})", list(&i.columns))
    } else {
        format!(
            "t.index(Vec::<&str>::new()).expression({})",
            rust_str(&i.expressions.join(", "))
        )
    };
    let _ = write!(out, ".name({})", rust_str(&i.name));
    if i.unique {
        out.push_str(".unique()");
    }
    if i.nulls_not_distinct {
        out.push_str(".nulls_not_distinct()");
    }
    if !i.include.is_empty() {
        let _ = write!(out, ".include({})", list(&i.include));
    }
    if let Some(w) = &i.where_clause {
        let _ = write!(out, ".where_({})", rust_str(w));
    }
    if let Some(u) = &i.using {
        let _ = write!(out, ".using({})", rust_str(u));
    }
    for (c, class) in &i.opclass {
        let _ = write!(out, ".opclass({}, {})", rust_str(c), rust_str(class));
    }
    for c in &i.desc {
        let _ = write!(out, ".desc({})", rust_str(c));
    }
    for (c, text) in &i.order {
        let _ = write!(out, ".order({}, {})", rust_str(c), rust_str(text));
    }
    if let Some(c) = i.comment.as_deref().filter(|c| !c.trim().is_empty()) {
        let _ = write!(out, ".comment({})", rust_str(c));
    }
    out.push(';');
    out
}

fn render_foreign_key(k: &DbForeignKey) -> String {
    let mut out = format!(
        "s.add_foreign_key({}, {}).column({})",
        rust_str(&k.from_table),
        rust_str(&k.to_table),
        list(&k.columns),
    );
    if k.primary_keys.len() != 1 || k.primary_keys[0] != "id" {
        let _ = write!(out, ".primary_key({})", list(&k.primary_keys));
    }
    let derived = format!("fk_{}_{}", k.from_table, k.columns.join("_"));
    if let Some(n) = k
        .name
        .as_deref()
        .filter(|n| !n.starts_with("fk_rails_") && **n != derived)
    {
        let _ = write!(out, ".name({})", rust_str(n));
    }
    if let Some(a) = action_name(k.on_delete) {
        let _ = write!(out, ".on_delete({})", action(a));
    }
    if let Some(a) = action_name(k.on_update) {
        let _ = write!(out, ".on_update({})", action(a));
    }
    if k.deferrable {
        out.push_str(if k.initially_deferred {
            ".deferrable()"
        } else {
            ".deferrable_immediate()"
        });
    }
    if !k.validated {
        out.push_str(".validate(false)");
    }
    out.push(';');
    out
}

const fn action_name(a: DbAction) -> Option<&'static str> {
    match a {
        DbAction::NoAction => None,
        DbAction::Restrict => Some("Restrict"),
        DbAction::Cascade => Some("Cascade"),
        DbAction::SetNull => Some("SetNull"),
        DbAction::SetDefault => Some("SetDefault"),
    }
}

/// `DEFERRABLE INITIALLY ..` for a constraint added by SQL.
const fn deferral(deferrable: bool, initially_deferred: bool) -> &'static str {
    match (deferrable, initially_deferred) {
        (false, _) => "",
        (true, false) => " DEFERRABLE INITIALLY IMMEDIATE",
        (true, true) => " DEFERRABLE INITIALLY DEFERRED",
    }
}

async fn dump_on<E: Executor>(exec: &E, options: &DumpOptions) -> Result<SchemaDump> {
    let schema = exec.schema();
    let mut dump = SchemaDump {
        dialect: exec.dialect(),
        force_cascade: options.force_cascade,
        datetime_type: options.datetime_type.unwrap_or_else(super::datetime_type),
        schemas: Vec::new(),
        extensions: schema.extensions().await?,
        enums: schema.enums().await?,
        virtual_tables: schema
            .virtual_tables()
            .await?
            .into_iter()
            .filter(|t| !options.ignored(&t.name))
            .collect(),
        tables: schema
            .all_tables()
            .await?
            .into_iter()
            .filter(|t| !options.ignored(&t.name))
            .collect(),
        // Views are data sources too: `only` / `ignore` filter them like tables (Rails `ignore_tables`).
        views: schema
            .view_definitions()
            .await?
            .into_iter()
            .filter(|v| !options.ignored(&v.name))
            .collect(),
    };
    // Names are dumped without the prefix and suffix; tables sort by their dumped name.
    for table in &mut dump.tables {
        table.name = options.strip(&table.name).to_owned();
        for i in &mut table.indexes {
            i.table = options.strip(&i.table).to_owned();
        }
        for c in &mut table.checks {
            c.table = options.strip(&c.table).to_owned();
        }
        for u in &mut table.uniques {
            u.table = options.strip(&u.table).to_owned();
        }
        for e in &mut table.exclusions {
            e.table = options.strip(&e.table).to_owned();
        }
        for fk in &mut table.foreign_keys {
            if let (Some(name), Some(unnamed)) = (&fk.name, &options.fk_unnamed)
                && unnamed(name)
            {
                fk.name = None;
            }
            fk.from_table = options.strip(&fk.from_table).to_owned();
            fk.to_table = options.strip(&fk.to_table).to_owned();
        }
        if options.no_foreign_keys {
            table.foreign_keys.clear();
        }
    }
    Ok(dump)
}

impl SchemaDump {
    /// Write every name with `schema.` in front (a dump of several schemas).
    fn qualify(&mut self, schema: &str) {
        let q = |name: &mut String| {
            if !name.contains('.') {
                *name = format!("{schema}.{name}");
            }
        };
        // A column of an enum type of this schema is typed by the qualified name too.
        let local: Vec<String> = self
            .enums
            .iter()
            .map(|e| e.name.clone())
            .filter(|n| !n.contains('.'))
            .collect();
        for t in &mut self.tables {
            for c in &mut t.columns {
                let bare = c.sql_type.trim_matches('"').to_owned();
                if local.contains(&bare) {
                    c.sql_type = format!("{schema}.{bare}");
                }
            }
        }
        for e in &mut self.enums {
            q(&mut e.name);
        }
        for v in &mut self.virtual_tables {
            q(&mut v.name);
        }
        for v in &mut self.views {
            q(&mut v.name);
        }
        for t in &mut self.tables {
            q(&mut t.name);
            for i in &mut t.indexes {
                q(&mut i.table);
            }
            for c in &mut t.checks {
                q(&mut c.table);
            }
            for u in &mut t.uniques {
                q(&mut u.table);
            }
            for e in &mut t.exclusions {
                q(&mut e.table);
            }
            for fk in &mut t.foreign_keys {
                q(&mut fk.from_table);
                q(&mut fk.to_table);
            }
        }
    }

    /// The dump as migration source, ending in a newline.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "// This file is auto-generated from the current state of the database. Instead\n\
             // of editing this file, please use the migrations feature to incrementally\n\
             // modify your database, and then regenerate this schema definition.\n\n\
             use loco_orm::migrate::prelude::*;\n\n\
             pub fn schema(s: &mut Schema) {\n",
        );
        self.render_preamble(&mut out);
        let enum_names: Vec<String> = self.enums.iter().map(|e| e.name.clone()).collect();
        for table in &self.tables {
            self.render_table(table, &enum_names, &mut out);
        }
        for table in &self.tables {
            for fk in &table.foreign_keys {
                let _ = writeln!(out, "    {}", render_foreign_key(fk));
            }
        }
        // Views read tables, so they come last (a materialized view is PostgreSQL's).
        for view in &self.views {
            let method = if view.materialized {
                "create_materialized_view"
            } else {
                "create_view"
            };
            let _ = writeln!(
                out,
                "    s.{method}({}, {});",
                rust_str(&view.name),
                rust_str(&view.sql)
            );
        }
        // D1366: no blank line before the closing brace (rustfmt strips it from committed dumps).
        while out.ends_with("\n\n") {
            out.pop();
        }
        out.push_str("}\n");
        out
    }

    /// Writes the schemas, extensions, enums and virtual tables that come before the tables.
    fn render_preamble(&self, out: &mut String) {
        for schema in &self.schemas {
            let _ = writeln!(out, "    s.create_schema({});", rust_str(schema));
        }
        if !self.schemas.is_empty() {
            out.push('\n');
        }
        if !self.extensions.is_empty() {
            out.push_str("    // These are extensions that must be enabled in order to support this database\n");
            let mut names = self.extensions.clone();
            names.sort();
            for name in names {
                let _ = writeln!(out, "    s.enable_extension({});", rust_str(&name));
            }
            out.push('\n');
        }
        if !self.enums.is_empty() {
            out.push_str(
                "    // Custom types defined in this database.\n    // Note that some types may not work with other database engines. Be careful if changing database.\n",
            );
        }
        for e in &self.enums {
            let _ = writeln!(
                out,
                "    s.create_enum({}, {});",
                rust_str(&e.name),
                list_array(&e.values)
            );
        }
        if !self.enums.is_empty() {
            out.push('\n');
        }
        for v in &self.virtual_tables {
            let _ = writeln!(
                out,
                "    s.create_virtual_table({}, {}, {});",
                rust_str(&v.name),
                rust_str(&v.module),
                list_array(&v.values)
            );
        }
        if !self.virtual_tables.is_empty() {
            out.push('\n');
        }
    }

    fn render_table(&self, table: &DbTable, enums: &[String], out: &mut String) {
        let pg = self.dialect == Dialect::Postgres;
        let columns: Vec<DumpColumn> = table
            .columns
            .iter()
            .map(|c| lower_column(c, pg, enums))
            .collect();
        let key = table.primary_key();
        let sole = key.len() == 1;
        let call = if self.force_cascade {
            "create_table_force_cascade"
        } else {
            "create_table"
        };
        let _ = writeln!(out, "    s.{call}({}, |t| {{", rust_str(&table.name));
        if let Some(c) = table.comment.as_deref().filter(|c| !c.trim().is_empty()) {
            let _ = writeln!(out, "        t.comment({});", rust_str(c));
        }
        if let Some(o) = table.options.as_deref() {
            let _ = writeln!(out, "        t.options({});", rust_str(o));
        }
        for column in &columns {
            let line = column.render(
                sole,
                self.dialect,
                self.datetime_type == super::DatetimeType::Timestamptz,
            );
            if !line.is_empty() {
                let _ = writeln!(out, "        {line}");
            }
        }
        if key.len() > 1 {
            let keys: Vec<String> = key.iter().map(|k| (*k).to_owned()).collect();
            let _ = writeln!(out, "        t.primary_key({});", list_array(&keys));
        }
        for index in &table.indexes {
            let _ = writeln!(out, "        {}", render_index(index));
        }
        for (i, check) in table.checks.iter().enumerate().filter(|(_, c)| c.validated) {
            let _ = writeln!(
                out,
                "        t.check_constraint({}, {});",
                rust_str(&check_name(i, check)),
                rust_str(&check.expression)
            );
        }
        out.push_str("    });\n");
        render_after_table(table, &columns, out);
        out.push('\n');
    }
}

/// A check's name, `check_<n>` (1-based) for an unnamed one.
fn check_name(i: usize, check: &DbCheck) -> String {
    match &check.name {
        Some(n) => n.clone(),
        None => format!("check_{}", i + 1),
    }
}

/// Writes what follows a table's block: its `NOT VALID` checks and the columns and constraints
/// the DSL cannot spell, as SQL.
fn render_after_table(table: &DbTable, columns: &[DumpColumn], out: &mut String) {
    // A check added `NOT VALID` is written after the table (Rails `validate: false`).
    for (i, check) in table
        .checks
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.validated)
    {
        let _ = writeln!(
            out,
            "    s.add_check_constraint_not_valid({}, {}, {});",
            rust_str(&table.name),
            rust_str(&check_name(i, check)),
            rust_str(&check.expression)
        );
    }
    for column in columns {
        if let DumpType::Other(ty) = &column.ty {
            let mut sql = format!(
                "ALTER TABLE \"{}\" ADD COLUMN \"{}\" {ty}",
                table.name, column.name
            );
            if !column.null {
                sql.push_str(" NOT NULL");
            }
            if let Some(DumpDefault::Sql(d) | DumpDefault::Literal(d)) = &column.default {
                let _ = write!(sql, " DEFAULT {d}");
            }
            let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
        }
    }
    for u in &table.uniques {
        let cols: Vec<String> = u.columns.iter().map(|c| format!("\"{c}\"")).collect();
        let sql = format!(
            "ALTER TABLE \"{}\" ADD CONSTRAINT \"{}\" UNIQUE{} ({}){}",
            table.name,
            u.name,
            if u.nulls_not_distinct {
                " NULLS NOT DISTINCT"
            } else {
                ""
            },
            cols.join(", "),
            deferral(u.deferrable, u.initially_deferred)
        );
        let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
    }
    for e in &table.exclusions {
        let mut sql = format!(
            "ALTER TABLE \"{}\" ADD CONSTRAINT \"{}\" EXCLUDE USING {} ({})",
            table.name, e.name, e.using, e.expression
        );
        if let Some(w) = &e.where_clause {
            let _ = write!(sql, " WHERE ({w})");
        }
        sql.push_str(deferral(e.deferrable, e.initially_deferred));
        let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
    }
}

fn list_array(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|i| rust_str(i)).collect();
    format!("[{}]", inner.join(", "))
}

impl std::fmt::Display for SchemaDump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}
