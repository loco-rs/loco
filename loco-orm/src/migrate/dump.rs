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

use super::reflect::{DbAction, DbColumn, DbEnum, DbTable, Reflect as _};
use crate::ast::Statement;
use crate::error::{Dialect, Result};
use crate::exec::{Db, Executor};
use crate::render::reflect::{statement, Reflect};

/// A column's type as the dump names it.
#[derive(Clone, Debug, PartialEq)]
enum DumpType {
    Boolean,
    SmallInt,
    /// `integer`, with the byte width SQLite declares (`integer(3)`).
    Integer(Option<u32>),
    BigInt,
    Float,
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
    Timestamp(Option<u32>),
    /// Without time zone.
    DateTime(Option<u32>),
    Uuid,
    Json,
    /// A PostgreSQL enum type.
    Enum(String),
    Array(Box<DumpType>),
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
struct DumpColumn {
    pub name: String,
    pub ty: DumpType,
    pub null: bool,
    pub default: Option<DumpDefault>,
    /// Part of the primary key.
    pub primary_key: bool,
    /// Filled by the database (`bigserial`, identity, `AUTOINCREMENT`).
    pub identity: bool,
    pub comment: Option<String>,
    /// A generated column's expression.
    pub generated: Option<String>,
}

/// One index.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpIndex {
    pub name: String,
    pub columns: Vec<String>,
    /// An index on an expression instead of columns.
    pub expression: Option<String>,
    pub unique: bool,
    pub where_: Option<String>,
    pub using: Option<String>,
    pub desc: Vec<String>,
    pub nulls_not_distinct: bool,
}

/// One foreign key.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpForeignKey {
    /// The constraint name; `None` where the database does not report one (SQLite).
    pub name: Option<String>,
    pub table: String,
    pub columns: Vec<String>,
    pub ref_table: String,
    pub ref_columns: Vec<String>,
    pub on_delete: Option<&'static str>,
    pub on_update: Option<&'static str>,
    pub deferrable: bool,
    /// With `deferrable`: `INITIALLY IMMEDIATE`.
    pub immediate: bool,
    pub validate: bool,
}

/// A `CHECK` constraint.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpCheck {
    pub name: Option<String>,
    pub sql: String,
}

/// A table-level `UNIQUE` constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpUnique {
    pub name: String,
    pub columns: Vec<String>,
    pub deferrable: bool,
    pub immediate: bool,
    pub nulls_not_distinct: bool,
}

/// An exclusion constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpExclusion {
    pub name: String,
    pub expression: String,
    pub where_: Option<String>,
    pub using: String,
    pub deferrable: bool,
    pub immediate: bool,
}

/// One table.
#[derive(Clone, Debug, PartialEq)]
struct DumpTable {
    pub name: String,
    pub comment: Option<String>,
    pub columns: Vec<DumpColumn>,
    pub indexes: Vec<DumpIndex>,
    pub foreign_keys: Vec<DumpForeignKey>,
    pub checks: Vec<DumpCheck>,
    pub uniques: Vec<DumpUnique>,
    pub exclusions: Vec<DumpExclusion>,
}

impl DumpTable {
    /// The primary key columns, in column order.
    #[must_use]
    pub fn primary_key(&self) -> Vec<&str> {
        self.columns
            .iter()
            .filter(|c| c.primary_key)
            .map(|c| c.name.as_str())
            .collect()
    }
}

/// What to leave out of, or strip from, a dump.
#[derive(Default)]
pub struct DumpOptions {
    ignore: Vec<Box<dyn Fn(&str) -> bool + Send + Sync>>,
    fk_unnamed: Option<Box<dyn Fn(&str) -> bool + Send + Sync>>,
    no_foreign_keys: bool,
    prefix: String,
    suffix: String,
}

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
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaDump {
    pub dialect: Dialect,
    pub extensions: Vec<String>,
    pub enums: Vec<DbEnum>,
    pub tables: Vec<DbTable>,
}

impl Db {
    /// Read the schema (`SchemaDump`): tables in name order, each with its columns in
    /// table order, indexes and constraints in name order.
    pub async fn dump_schema(&self, options: &DumpOptions) -> Result<SchemaDump> {
        let schema = self.schema();
        let mut dump = SchemaDump {
            dialect: self.dialect(),
            extensions: schema.extensions().await?,
            enums: schema.enums().await?,
            tables: schema
                .all_tables()
                .await?
                .into_iter()
                .filter(|t| !options.ignored(&t.name))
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
                if let (Some(name), Some(unnamed)) = (&fk.name, &options.fk_unnamed) {
                    if unnamed(name) {
                        fk.name = None;
                    }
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

    /// The `schema_migrations` versions as the statement that restores them, newest
    /// first; empty when nothing is applied (Rails `dump_schema_versions`).
    pub async fn dump_schema_versions(&self) -> Result<String> {
        let Some(sql) = statement(self.dialect(), Reflect::Versions) else {
            return Ok(String::new());
        };
        let rows = self
            .__fetch(Statement {
                sql: sql.to_owned(),
                binds: vec![],
                skip_cache: true,
                reports: Vec::new(),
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
            DumpType::Char(_) | DumpType::Enum(_) | DumpType::Other(_) | DumpType::Array(_) => {
                DumpType::Other(text.to_owned())
            }
            element => DumpType::Array(Box::new(element)),
        };
    }
    let base = text.split('(').next().unwrap_or(text).trim();
    let digits = params(text).and_then(|p| p.trim().parse::<u32>().ok());
    // `timestamp(3) with time zone` carries the precision before the zone words.
    let zone = text.contains("with time zone");
    match base {
        "boolean" => DumpType::Boolean,
        "smallint" => DumpType::SmallInt,
        "integer" => DumpType::Integer(None),
        "bigint" => DumpType::BigInt,
        "real" => DumpType::Float,
        "double precision" => DumpType::Double,
        "numeric" => DumpType::Decimal(params(text).and_then(|p| {
            let mut it = p.split(',');
            let precision = it.next()?.trim().parse().ok()?;
            let scale = it.next().map_or(Some(0), |v| v.trim().parse().ok())?;
            Some((precision, scale))
        })),
        "character varying" => DumpType::Varchar(digits),
        "character" => DumpType::Char(digits.unwrap_or(1)),
        "text" => DumpType::Text,
        "bytea" => DumpType::Binary,
        "date" => DumpType::Date,
        "uuid" => DumpType::Uuid,
        "json" | "jsonb" => DumpType::Json,
        t if t.starts_with("timestamp") => {
            let digits = digits.or(Some(6)).filter(|d| *d != 6);
            if zone {
                DumpType::Timestamp(digits)
            } else {
                DumpType::DateTime(digits)
            }
        }
        t if t.starts_with("time") => DumpType::Time(digits),
        t if enums.iter().any(|e| e == t.trim_matches('"')) => {
            DumpType::Enum(t.trim_matches('"').to_owned())
        }
        _ => DumpType::Other(text.to_owned()),
    }
}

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

/// A default as literal or SQL, from the text and, if it was a quoted string, its body.
fn literal(text: &str, quoted: Option<String>, ty: &DumpType) -> DumpDefault {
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
        (DumpType::Float | DumpType::Double, quoted) => {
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

fn sqlite_type(text: &str) -> DumpType {
    let lower = text.trim().to_ascii_lowercase();
    let base = lower.split('(').next().unwrap_or(&lower).trim();
    let numbers: Vec<u32> = params(&lower)
        .map(|p| p.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .unwrap_or_default();
    let first = numbers.first().copied();
    match base {
        "boolean" | "bool" => DumpType::Boolean,
        "smallint" => DumpType::SmallInt,
        "integer" | "int" | "mediumint" | "tinyint" => DumpType::Integer(first),
        "bigint" => DumpType::BigInt,
        "float" | "real" => DumpType::Float,
        "double" | "double precision" => DumpType::Double,
        "decimal" | "numeric" => {
            DumpType::Decimal(first.map(|p| (p, numbers.get(1).copied().unwrap_or(0))))
        }
        "varchar" | "character varying" | "nvarchar" => DumpType::Varchar(first),
        "char" | "character" => DumpType::Char(first.unwrap_or(1)),
        "text" | "clob" => DumpType::Text,
        "blob" | "binary" | "varbinary" => DumpType::Binary,
        "date" => DumpType::Date,
        "time" => DumpType::Time(first),
        "datetime" => DumpType::DateTime(first.filter(|d| *d != 6)),
        "timestamp" => DumpType::Timestamp(first.filter(|d| *d != 6)),
        "uuid" => DumpType::Uuid,
        "json" | "jsonb" => DumpType::Json,
        _ => DumpType::Other(text.trim().to_owned()),
    }
}

fn sqlite_default(raw: &str, ty: &DumpType) -> DumpDefault {
    let text = raw.trim();
    let quoted = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .map(|b| b.replace("''", "'"));
    literal(text, quoted, ty)
}

/// A catalog table as the dump words it: the DSL's type names and defaults, the SQLite
/// quirks (a primary key is never null; a generated column carries no default).
fn lower(t: &DbTable, dialect: Dialect, enums: &[String]) -> DumpTable {
    let pg = dialect == Dialect::Postgres;
    let act = |a: DbAction| match a {
        DbAction::NoAction => None,
        DbAction::Restrict => Some("Restrict"),
        DbAction::Cascade => Some("Cascade"),
        DbAction::SetNull => Some("SetNull"),
        DbAction::SetDefault => Some("SetDefault"),
    };
    DumpTable {
        name: t.name.clone(),
        comment: t.comment.clone(),
        columns: t
            .columns
            .iter()
            .map(|c| lower_column(c, pg, enums))
            .collect(),
        indexes: t
            .indexes
            .iter()
            .map(|i| DumpIndex {
                name: i.name.clone(),
                columns: i.columns.clone(),
                expression: (!i.expressions.is_empty()).then(|| i.expressions.join(", ")),
                unique: i.unique,
                where_: i.where_clause.clone(),
                using: i.using.clone(),
                desc: i.desc.clone(),
                nulls_not_distinct: i.nulls_not_distinct,
            })
            .collect(),
        foreign_keys: t
            .foreign_keys
            .iter()
            .map(|k| DumpForeignKey {
                name: k.name.clone(),
                table: k.from_table.clone(),
                columns: k.columns.clone(),
                ref_table: k.to_table.clone(),
                ref_columns: k.primary_keys.clone(),
                on_delete: act(k.on_delete),
                on_update: act(k.on_update),
                deferrable: k.deferrable,
                immediate: k.deferrable && !k.initially_deferred,
                validate: k.validated,
            })
            .collect(),
        checks: t
            .checks
            .iter()
            .map(|c| DumpCheck {
                name: c.name.clone(),
                sql: c.expression.clone(),
            })
            .collect(),
        uniques: t
            .uniques
            .iter()
            .map(|u| DumpUnique {
                name: u.name.clone(),
                columns: u.columns.clone(),
                deferrable: u.deferrable,
                immediate: u.deferrable && !u.initially_deferred,
                nulls_not_distinct: u.nulls_not_distinct,
            })
            .collect(),
        exclusions: t
            .exclusions
            .iter()
            .map(|e| DumpExclusion {
                name: e.name.clone(),
                expression: e.expression.clone(),
                where_: e.where_clause.clone(),
                using: e.using.clone(),
                deferrable: e.deferrable,
                immediate: e.deferrable && !e.initially_deferred,
            })
            .collect(),
    }
}

fn lower_column(c: &DbColumn, pg: bool, enums: &[String]) -> DumpColumn {
    let ty = if pg {
        pg_type(&c.sql_type, enums)
    } else {
        sqlite_type(&c.sql_type)
    };
    let serial = pg
        && c.default_sql
            .as_deref()
            .is_some_and(|d| d.starts_with("nextval("));
    // SQLite does not report a generated column's expression; it is dumped as a plain one.
    let generated = if pg { c.generated.clone() } else { None };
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
        comment: c.comment.clone(),
        generated,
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
    fn render(&self, sole_key: bool, dialect: Dialect) -> String {
        let n = rust_str(&self.name);
        let mut tail = String::new();
        let mut call = match &self.ty {
            DumpType::Boolean => format!("t.boolean({n})"),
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
                    tail.push_str(&format!(".limit({l})"));
                }
                format!("t.integer({n})")
            }
            DumpType::BigInt => {
                if sole_key && self.name == "id" && self.primary_key && self.identity {
                    "t.id()".to_owned()
                } else {
                    format!("t.big_integer({n})")
                }
            }
            DumpType::Float => format!("t.float({n})"),
            DumpType::Double => format!("t.double({n})"),
            DumpType::Decimal(Some((p, sc))) => format!("t.decimal({n}, {p}, {sc})"),
            DumpType::Decimal(None) => format!("t.decimal_unbounded({n})"),
            DumpType::Varchar(limit) => {
                if let Some(l) = limit {
                    tail.push_str(&format!(".limit({l})"));
                }
                format!("t.string({n})")
            }
            DumpType::Char(l) => format!("t.char({n}, {l})"),
            DumpType::Text => format!("t.text({n})"),
            DumpType::Binary => format!("t.binary({n})"),
            DumpType::Date => format!("t.date({n})"),
            DumpType::Time(p) => {
                if let Some(p) = p {
                    tail.push_str(&format!(".precision({p})"));
                }
                format!("t.time({n})")
            }
            DumpType::Timestamp(p) => {
                if let Some(p) = p {
                    tail.push_str(&format!(".precision({p})"));
                }
                format!("t.timestamp({n})")
            }
            DumpType::DateTime(p) => {
                if let Some(p) = p {
                    tail.push_str(&format!(".precision({p})"));
                }
                format!("t.datetime({n})")
            }
            DumpType::Uuid => format!("t.uuid({n})"),
            DumpType::Json => format!("t.json({n})"),
            DumpType::Enum(name) => format!("t.enum_native({n}, {})", rust_str(name)),
            DumpType::Array(inner) => {
                let element = match &**inner {
                    DumpType::Boolean => "boolean",
                    DumpType::SmallInt => "small_integer",
                    DumpType::Integer(_) => "integer",
                    DumpType::BigInt => "big_integer",
                    DumpType::Float => "float",
                    DumpType::Double => "double",
                    DumpType::Decimal(_) => "decimal_unbounded",
                    DumpType::Varchar(_) => "string",
                    DumpType::Text => "text",
                    DumpType::Binary => "binary",
                    DumpType::Date => "date",
                    DumpType::Time(_) => "time",
                    DumpType::Timestamp(_) => "timestamp",
                    DumpType::DateTime(_) => "datetime",
                    DumpType::Uuid => "uuid",
                    DumpType::Json => "json",
                    _ => "text",
                };
                format!("t.array({n}, |e| {{ e.{element}(); }})")
            }
            // Written after the table, as an `ALTER TABLE .. ADD COLUMN`.
            DumpType::Other(_) => return String::new(),
        };
        if call == "t.id()" {
            return format!("{call};");
        }
        call.push_str(&tail);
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
            let _ = write!(call, ".generated({})", rust_str(g));
        }
        if let Some(c) = &self.comment {
            let _ = write!(call, ".comment({})", rust_str(c));
        }
        call.push(';');
        call
    }
}

impl DumpIndex {
    fn render(&self) -> String {
        let mut out = match &self.expression {
            Some(e) => format!("t.index(Vec::<&str>::new()).expression({})", rust_str(e)),
            None => format!("t.index({})", list(&self.columns)),
        };
        let _ = write!(out, ".name({})", rust_str(&self.name));
        if self.unique {
            out.push_str(".unique()");
        }
        if self.nulls_not_distinct {
            out.push_str(".nulls_not_distinct()");
        }
        if let Some(w) = &self.where_ {
            let _ = write!(out, ".where_({})", rust_str(w));
        }
        if let Some(u) = &self.using {
            let _ = write!(out, ".using({})", rust_str(u));
        }
        for c in &self.desc {
            let _ = write!(out, ".desc({})", rust_str(c));
        }
        out.push(';');
        out
    }
}

impl DumpForeignKey {
    fn render(&self) -> String {
        let mut out = format!(
            "s.add_foreign_key({}, {}, {}, {})",
            rust_str(&self.table),
            list(&self.columns),
            rust_str(&self.ref_table),
            list(&self.ref_columns)
        );
        let derived = format!("fk_{}_{}", self.table, self.columns.join("_"));
        if let Some(n) = self
            .name
            .as_deref()
            .filter(|n| !n.starts_with("fk_rails_") && **n != derived)
        {
            let _ = write!(out, ".name({})", rust_str(n));
        }
        if let Some(a) = self.on_delete {
            let _ = write!(out, ".on_delete({})", action(a));
        }
        if let Some(a) = self.on_update {
            let _ = write!(
                out,
                ".on_update({})",
                action(a).replace("OnDelete", "OnDelete")
            );
        }
        if self.deferrable {
            out.push_str(if self.immediate {
                ".deferrable_immediate()"
            } else {
                ".deferrable()"
            });
        }
        if !self.validate {
            out.push_str(".validate(false)");
        }
        out.push(';');
        out
    }
}

impl SchemaDump {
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
        if !self.extensions.is_empty() {
            out.push_str("    // These are extensions that must be enabled in order to support this database\n");
            let mut names = self.extensions.clone();
            names.sort();
            for name in names {
                let _ = writeln!(
                    out,
                    "    s.execute({});",
                    rust_str(&format!("CREATE EXTENSION IF NOT EXISTS \"{name}\""))
                );
            }
            out.push('\n');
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
        let enum_names: Vec<String> = self.enums.iter().map(|e| e.name.clone()).collect();
        let tables: Vec<DumpTable> = self
            .tables
            .iter()
            .map(|t| lower(t, self.dialect, &enum_names))
            .collect();
        for table in &tables {
            self.render_table(table, &mut out);
        }
        for table in &tables {
            for fk in &table.foreign_keys {
                let _ = writeln!(out, "    {}", fk.render());
            }
        }
        out.push_str("}\n");
        out
    }

    fn render_table(&self, table: &DumpTable, out: &mut String) {
        let key = table.primary_key();
        let sole = key.len() == 1;
        let _ = writeln!(out, "    s.create_table({}, |t| {{", rust_str(&table.name));
        for column in &table.columns {
            let line = column.render(sole, self.dialect);
            if !line.is_empty() {
                let _ = writeln!(out, "        {line}");
            }
        }
        if key.len() > 1 {
            let keys: Vec<String> = key.iter().map(|k| (*k).to_owned()).collect();
            let _ = writeln!(out, "        t.primary_key({});", list_array(&keys));
        }
        for index in &table.indexes {
            let _ = writeln!(out, "        {}", index.render());
        }
        for (i, check) in table.checks.iter().enumerate() {
            let prefix = format!("ck_{}_", table.name);
            let name = match &check.name {
                Some(n) => n.strip_prefix(&prefix).unwrap_or(n).to_owned(),
                None => format!("check_{}", i + 1),
            };
            let _ = writeln!(
                out,
                "        t.check({}, {});",
                rust_str(&name),
                rust_str(&check.sql)
            );
        }
        out.push_str("    });\n");
        for column in &table.columns {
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
            let mut sql = format!(
                "ALTER TABLE \"{}\" ADD CONSTRAINT \"{}\" UNIQUE{} ({})",
                table.name,
                u.name,
                if u.nulls_not_distinct {
                    " NULLS NOT DISTINCT"
                } else {
                    ""
                },
                cols.join(", ")
            );
            if u.deferrable {
                sql.push_str(if u.immediate {
                    " DEFERRABLE INITIALLY IMMEDIATE"
                } else {
                    " DEFERRABLE INITIALLY DEFERRED"
                });
            }
            let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
        }
        for e in &table.exclusions {
            let mut sql = format!(
                "ALTER TABLE \"{}\" ADD CONSTRAINT \"{}\" EXCLUDE USING {} ({})",
                table.name, e.name, e.using, e.expression
            );
            if let Some(w) = &e.where_ {
                let _ = write!(sql, " WHERE ({w})");
            }
            if e.deferrable {
                sql.push_str(if e.immediate {
                    " DEFERRABLE INITIALLY IMMEDIATE"
                } else {
                    " DEFERRABLE INITIALLY DEFERRED"
                });
            }
            let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
        }
        out.push('\n');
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
