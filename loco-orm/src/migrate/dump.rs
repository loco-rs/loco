//! The schema dump (SPEC §10.9): the live database read back as typed values, and
//! rendered as Loco migration source (Rails' `schema.rb`).
//!
//! `Db::dump_schema(&DumpOptions)` reads every table, index, foreign key and check
//! constraint; `SchemaDump::render()` turns that into one `pub fn schema(s: &mut Schema)`
//! that, run on an empty database, builds the same schema. Tables and indexes come in
//! name order and foreign keys last, so the text is the same on every run.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::ast::Statement;
use crate::error::{Dialect, Result};
use crate::exec::{Db, Executor};
use crate::render::reflect::{self, Reflect};
use crate::types::Bind;

/// A column's type as the dump names it.
#[derive(Clone, Debug, PartialEq)]
pub enum DumpType {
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
pub enum DumpDefault {
    /// A literal, as the DSL spells it (`0`, `"x"`, `false`).
    Literal(String),
    /// A SQL expression (`CURRENT_TIMESTAMP`), or a literal the DSL has no type for.
    Sql(String),
}

/// One column.
#[derive(Clone, Debug, PartialEq)]
pub struct DumpColumn {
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
pub struct DumpIndex {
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
pub struct DumpForeignKey {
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
pub struct DumpCheck {
    pub name: Option<String>,
    pub sql: String,
}

/// A table-level `UNIQUE` constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DumpUnique {
    pub name: String,
    pub columns: Vec<String>,
    pub deferrable: bool,
    pub immediate: bool,
    pub nulls_not_distinct: bool,
}

/// An exclusion constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DumpExclusion {
    pub name: String,
    pub expression: String,
    pub where_: Option<String>,
    pub using: String,
    pub deferrable: bool,
    pub immediate: bool,
}

/// One table.
#[derive(Clone, Debug, PartialEq)]
pub struct DumpTable {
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

/// A PostgreSQL enum type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DumpEnum {
    pub name: String,
    pub values: Vec<String>,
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
    pub enums: Vec<DumpEnum>,
    pub tables: Vec<DumpTable>,
}

impl Db {
    /// Read the schema (`SchemaDump`): tables in name order, each with its columns in
    /// table order, indexes and constraints in name order.
    pub async fn dump_schema(&self, options: &DumpOptions) -> Result<SchemaDump> {
        let mut dump = match self.dialect() {
            Dialect::Postgres => read_postgres(self, options).await?,
            _ => read_sqlite(self, options).await?,
        };
        // Names are dumped without the prefix and suffix; tables sort by their dumped name.
        for table in &mut dump.tables {
            table.name = options.strip(&table.name).to_owned();
            for fk in &mut table.foreign_keys {
                if let (Some(name), Some(unnamed)) = (&fk.name, &options.fk_unnamed) {
                    if unnamed(name) {
                        fk.name = None;
                    }
                }
                fk.table = options.strip(&fk.table).to_owned();
                fk.ref_table = options.strip(&fk.ref_table).to_owned();
            }
        }
        Ok(dump)
    }

    /// The `schema_migrations` versions as the statement that restores them, newest
    /// first; empty when nothing is applied (Rails `dump_schema_versions`).
    pub async fn dump_schema_versions(&self) -> Result<String> {
        let rows = self.fetch_text(reflect::versions(), vec![]).await?;
        let versions: Vec<String> = rows
            .into_iter()
            .filter_map(|r| r.into_iter().next().flatten())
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

    async fn fetch_text(&self, sql: &str, binds: Vec<Bind>) -> Result<Vec<Vec<Option<String>>>> {
        let rows = self
            .__fetch(Statement {
                sql: sql.to_owned(),
                binds,
                skip_cache: true,
                reports: Vec::new(),
            })
            .await?;
        rows.into_iter()
            .map(|row| (0..row.len()).map(|i| row.get_string(i)).collect())
            .collect()
    }

    /// Every table name, in order (what `Reflect::Tables` lists).
    pub(super) async fn table_names(&self) -> Result<Vec<String>> {
        self.reflect(Reflect::Tables)
            .await?
            .iter()
            .map(|r| s(r, 0))
            .collect()
    }

    async fn reflect(&self, what: Reflect) -> Result<Vec<crate::driver::Row>> {
        let Some(sql) = reflect::statement(self.dialect(), what) else {
            return Ok(Vec::new());
        };
        self.__fetch(Statement {
            sql: sql.to_owned(),
            binds: vec![],
            skip_cache: true,
            reports: Vec::new(),
        })
        .await
    }
}

fn s(row: &crate::driver::Row, i: usize) -> Result<String> {
    Ok(row.get_string(i)?.unwrap_or_default())
}

fn flag(row: &crate::driver::Row, i: usize) -> Result<bool> {
    Ok(row.get_i64(i)?.unwrap_or(0) != 0)
}

fn pg_action(code: &str) -> Option<&'static str> {
    match code {
        "c" => Some("Cascade"),
        "n" => Some("SetNull"),
        "d" => Some("SetDefault"),
        "r" => Some("Restrict"),
        _ => None,
    }
}

fn sqlite_action(text: &str) -> Option<&'static str> {
    match text.to_ascii_uppercase().as_str() {
        "CASCADE" => Some("Cascade"),
        "SET NULL" => Some("SetNull"),
        "SET DEFAULT" => Some("SetDefault"),
        "RESTRICT" => Some("Restrict"),
        _ => None,
    }
}

// ---------------------------------------------------------------- PostgreSQL

#[allow(clippy::too_many_lines)]
async fn read_postgres(db: &Db, options: &DumpOptions) -> Result<SchemaDump> {
    let mut dump = SchemaDump {
        dialect: Dialect::Postgres,
        extensions: Vec::new(),
        enums: Vec::new(),
        tables: Vec::new(),
    };
    for row in db.reflect(Reflect::Extensions).await? {
        dump.extensions.push(s(&row, 0)?);
    }
    for row in db.reflect(Reflect::Enums).await? {
        dump.enums.push(DumpEnum {
            name: s(&row, 0)?,
            values: row.get_array_string(1)?.unwrap_or_default(),
        });
    }
    let enum_names: Vec<String> = dump.enums.iter().map(|e| e.name.clone()).collect();
    let mut tables: BTreeMap<String, DumpTable> = BTreeMap::new();
    for row in db.reflect(Reflect::Tables).await? {
        let name = s(&row, 0)?;
        if options.ignored(&name) {
            continue;
        }
        tables.insert(
            name.clone(),
            DumpTable {
                name,
                comment: row.get_string(1)?,
                columns: Vec::new(),
                indexes: Vec::new(),
                foreign_keys: Vec::new(),
                checks: Vec::new(),
                uniques: Vec::new(),
                exclusions: Vec::new(),
            },
        );
    }
    let keys = pg_primary_keys(db).await?;
    for row in db.reflect(Reflect::Columns).await? {
        let table = s(&row, 0)?;
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let name = s(&row, 1)?;
        let type_text = s(&row, 2)?;
        let not_null = flag(&row, 3)?;
        let default = row.get_string(4)?;
        let identity = !s(&row, 5)?.is_empty();
        let generated = if s(&row, 6)?.is_empty() {
            None
        } else {
            default.clone()
        };
        let ty = pg_type(&type_text, &enum_names);
        let serial = default
            .as_deref()
            .is_some_and(|d| d.starts_with("nextval("));
        let primary_key = keys
            .get(&table)
            .is_some_and(|cols| cols.iter().any(|c| *c == name));
        t.columns.push(DumpColumn {
            default: if generated.is_some() || serial {
                None
            } else {
                default.as_deref().map(|d| pg_default(d, &ty))
            },
            name,
            null: !not_null,
            primary_key,
            identity: identity || serial,
            comment: row.get_string(7)?,
            generated,
            ty,
        });
    }
    for row in db.reflect(Reflect::Indexes).await? {
        let table = s(&row, 0)?;
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let parts = row.get_array_string(5)?.unwrap_or_default();
        let options_text = s(&row, 6)?;
        let flags: Vec<i32> = options_text
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let names: Vec<String> = parts.iter().map(|p| unquote(p)).collect();
        let all_columns = names.iter().all(|n| t.columns.iter().any(|c| &c.name == n));
        let (columns, expression) = if all_columns {
            (names.clone(), None)
        } else {
            let texts: Vec<String> = parts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let p = p
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace("( ", "(")
                        .replace(" )", ")");
                    if flags.get(i).is_some_and(|f| f & 1 == 1) {
                        format!("{p} DESC")
                    } else {
                        p
                    }
                })
                .collect();
            (Vec::new(), Some(texts.join(", ")))
        };
        let desc = if all_columns {
            names
                .iter()
                .enumerate()
                .filter(|(i, _)| flags.get(*i).is_some_and(|f| f & 1 == 1))
                .map(|(_, n)| n.clone())
                .collect()
        } else {
            Vec::new()
        };
        let method = s(&row, 3)?;
        t.indexes.push(DumpIndex {
            name: s(&row, 1)?,
            columns,
            expression,
            unique: flag(&row, 2)?,
            where_: row.get_string(4)?,
            using: (method != "btree").then_some(method),
            desc,
            nulls_not_distinct: row.get_string(7)?.as_deref() == Some("true"),
        });
    }
    for row in db.reflect(Reflect::ForeignKeys).await? {
        let table = s(&row, 0)?;
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let on_update = pg_action(&s(&row, 3)?);
        let on_delete = pg_action(&s(&row, 4)?);
        let deferrable = flag(&row, 5)?;
        t.foreign_keys.push(DumpForeignKey {
            name: Some(s(&row, 1)?),
            table,
            ref_table: s(&row, 2)?,
            on_update,
            on_delete,
            deferrable,
            immediate: deferrable && !flag(&row, 6)?,
            validate: flag(&row, 7)?,
            columns: row.get_array_string(8)?.unwrap_or_default(),
            ref_columns: row.get_array_string(9)?.unwrap_or_default(),
        });
    }
    for row in db.reflect(Reflect::Checks).await? {
        if let Some(t) = tables.get_mut(&s(&row, 0)?) {
            t.checks.push(DumpCheck {
                name: Some(s(&row, 1)?),
                sql: strip_check(&s(&row, 2)?),
            });
        }
    }
    for row in db.reflect(Reflect::UniqueConstraints).await? {
        if let Some(t) = tables.get_mut(&s(&row, 0)?) {
            let deferrable = flag(&row, 2)?;
            t.uniques.push(DumpUnique {
                name: s(&row, 1)?,
                deferrable,
                immediate: deferrable && !flag(&row, 3)?,
                nulls_not_distinct: row.get_string(4)?.as_deref() == Some("true"),
                columns: row.get_array_string(5)?.unwrap_or_default(),
            });
        }
    }
    for row in db.reflect(Reflect::Exclusions).await? {
        if let Some(t) = tables.get_mut(&s(&row, 0)?) {
            let def = s(&row, 2)?;
            let deferrable = flag(&row, 3)?;
            if let Some(e) = parse_exclusion(&s(&row, 1)?, &def, deferrable, !flag(&row, 4)?) {
                t.exclusions.push(e);
            }
        }
    }
    dump.tables = tables.into_values().collect();
    if options.no_foreign_keys {
        for t in &mut dump.tables {
            t.foreign_keys.clear();
        }
    }
    Ok(dump)
}

async fn pg_primary_keys(db: &Db) -> Result<BTreeMap<String, Vec<String>>> {
    let mut out = BTreeMap::new();
    for row in db.reflect(Reflect::PrimaryKeys).await? {
        out.insert(s(&row, 0)?, row.get_array_string(1)?.unwrap_or_default());
    }
    Ok(out)
}

fn unquote(name: &str) -> String {
    name.strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .map_or_else(|| name.to_owned(), |n| n.replace("\"\"", "\""))
}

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

fn strip_check(def: &str) -> String {
    let mut text = def.trim();
    if let Some(rest) = text.strip_prefix("CHECK") {
        text = rest.trim();
    }
    while let Some(inner) = unwrap_parens(text) {
        text = inner;
    }
    // `(0)::numeric` is how PostgreSQL spells a number it cast; it is `0` to the reader.
    let mut out = String::new();
    let mut rest = text.trim();
    while let Some(at) = rest.find('(') {
        let tail = &rest[at + 1..];
        let number: String = tail
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
            .collect();
        let cast = tail[number.len()..].strip_prefix(")::").and_then(|after| {
            [
                "numeric",
                "integer",
                "bigint",
                "smallint",
                "double precision",
            ]
            .iter()
            .find(|ty| after.starts_with(**ty))
            .map(|ty| after.len() - ty.len())
        });
        match cast {
            Some(left) if !number.is_empty() => {
                out.push_str(&rest[..at]);
                out.push_str(&number);
                rest = &tail[tail.len() - left..];
            }
            _ => {
                out.push_str(&rest[..=at]);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// `(a)` -> `a` when the first `(` closes at the end.
fn unwrap_parens(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0i32;
    let mut quote = false;
    for c in inner.chars() {
        match c {
            '\'' => quote = !quote,
            '(' if !quote => depth += 1,
            ')' if !quote => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(inner.trim())
}

/// `EXCLUDE USING gist (daterange(a, b) WITH &&) WHERE ((a IS NOT NULL))` and the
/// deferral words.
fn parse_exclusion(
    name: &str,
    def: &str,
    deferrable: bool,
    immediate: bool,
) -> Option<DumpExclusion> {
    let rest = def.strip_prefix("EXCLUDE USING ")?;
    let (using, rest) = rest.split_once(' ')?;
    let open = rest.find('(')?;
    let mut depth = 0i32;
    let mut close = None;
    for (i, c) in rest.char_indices().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let expression = rest[open + 1..close].to_owned();
    let tail = &rest[close + 1..];
    let where_ = tail.find("WHERE ").map(|at| {
        let clause = &tail[at + 6..];
        let end = clause.find(" DEFERRABLE").unwrap_or(clause.len());
        let mut w = clause[..end].trim();
        while let Some(inner) = unwrap_parens(w) {
            w = inner;
        }
        w.to_owned()
    });
    Some(DumpExclusion {
        name: name.to_owned(),
        expression,
        where_,
        using: using.to_owned(),
        deferrable,
        immediate: deferrable && immediate,
    })
}

// -------------------------------------------------------------------- SQLite

/// The SQL words of a `CREATE TABLE`, split into top-level comma separated parts.
fn table_parts(sql: &str) -> Vec<String> {
    let Some(open) = sql.find('(') else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut cur = String::new();
    for c in sql[open..].chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' => {
                depth += 1;
                if depth > 1 {
                    cur.push(c);
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                cur.push(c);
            }
            ',' if depth == 1 => {
                parts.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts.into_iter().map(|p| p.trim().to_owned()).collect()
}

fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = match text.chars().next() {
        Some(q @ ('"' | '`' | '[')) => {
            let close = if q == '[' { ']' } else { q };
            text[1..].find(close).map_or(text.len(), |i| i + 2)
        }
        _ => text.find(char::is_whitespace).unwrap_or(text.len()),
    };
    (&text[..end], &text[end..])
}

fn bare(name: &str) -> String {
    name.trim_matches(['"', '`', '[', ']']).to_owned()
}

/// A balanced `( … )` at the start of `text`: the inside and what follows.
fn balanced(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if !text.starts_with('(') {
        return None;
    }
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[1..i].trim(), &text[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

struct SqliteTableText {
    checks: Vec<DumpCheck>,
    /// `(columns, name, deferrable, immediate)` per foreign key clause, by its column list.
    foreign: Vec<(Vec<String>, Option<String>, bool, bool)>,
    autoincrement: bool,
}

fn sqlite_table_text(sql: &str) -> SqliteTableText {
    let mut out = SqliteTableText {
        checks: Vec::new(),
        foreign: Vec::new(),
        autoincrement: sql.to_ascii_uppercase().contains("AUTOINCREMENT"),
    };
    for part in table_parts(sql) {
        let upper = part.to_ascii_uppercase();
        let mut name = None;
        let mut body = part.as_str();
        if upper.starts_with("CONSTRAINT") {
            let (_, rest) = first_word(body);
            let (n, rest) = first_word(rest);
            name = Some(bare(n));
            body = rest.trim_start();
        }
        let upper_body = body.to_ascii_uppercase();
        if upper_body.starts_with("CHECK") {
            if let Some((expr, _)) = balanced(&body[5..]) {
                out.checks.push(DumpCheck {
                    name,
                    sql: expr.to_owned(),
                });
            }
        } else if upper_body.starts_with("FOREIGN KEY") {
            if let Some((cols, rest)) = balanced(&body[11..]) {
                let cols: Vec<String> = cols.split(',').map(|c| bare(c.trim())).collect();
                let rest = rest.to_ascii_uppercase();
                let deferrable = rest.contains("DEFERRABLE") && !rest.contains("NOT DEFERRABLE");
                let immediate = deferrable && !rest.contains("INITIALLY DEFERRED");
                out.foreign.push((cols, name, deferrable, immediate));
            }
        } else {
            // A column definition: an inline `CHECK (…)` or `REFERENCES`.
            let (col, rest) = first_word(body);
            let rest_upper = rest.to_ascii_uppercase();
            // A column may carry several `CHECK (…)` clauses; the ones loco-orm writes for a
            // `varchar(n)` length or an integer's range are the type, not a constraint.
            let mut from = 0;
            while let Some(at) = rest_upper[from..].find("CHECK") {
                let start = from + at + 5;
                let Some((expr, after)) = balanced(&rest[start..]) else {
                    break;
                };
                if !is_type_check(expr) {
                    out.checks.push(DumpCheck {
                        name: None,
                        sql: expr.to_owned(),
                    });
                }
                from = rest.len() - after.len();
            }
            if rest_upper.contains("REFERENCES") {
                let deferrable =
                    rest_upper.contains("DEFERRABLE") && !rest_upper.contains("NOT DEFERRABLE");
                let immediate = deferrable && !rest_upper.contains("INITIALLY DEFERRED");
                out.foreign
                    .push((vec![bare(col)], None, deferrable, immediate));
            }
        }
    }
    out
}

/// `length("name") <= 40`, `"score" BETWEEN -2147483648 AND 2147483647`: the checks that
/// give a SQLite column the range of its declared type.
fn is_type_check(expr: &str) -> bool {
    let e = expr.trim();
    if let Some(rest) = e.strip_prefix("length(") {
        return rest
            .split_once(") <= ")
            .is_some_and(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    }
    e.split_once(" BETWEEN ").is_some_and(|(col, range)| {
        col.starts_with('"')
            && range.split_once(" AND ").is_some_and(|(lo, hi)| {
                lo.trim_start_matches('-')
                    .chars()
                    .all(|c| c.is_ascii_digit())
                    && hi.chars().all(|c| c.is_ascii_digit())
            })
    })
}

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

#[allow(clippy::too_many_lines)]
async fn read_sqlite(db: &Db, options: &DumpOptions) -> Result<SchemaDump> {
    let mut dump = SchemaDump {
        dialect: Dialect::Sqlite,
        extensions: Vec::new(),
        enums: Vec::new(),
        tables: Vec::new(),
    };
    let mut tables: BTreeMap<String, DumpTable> = BTreeMap::new();
    for row in db.reflect(Reflect::Tables).await? {
        let name = s(&row, 0)?;
        if options.ignored(&name) {
            continue;
        }
        tables.insert(
            name.clone(),
            DumpTable {
                name,
                comment: None,
                columns: Vec::new(),
                indexes: Vec::new(),
                foreign_keys: Vec::new(),
                checks: Vec::new(),
                uniques: Vec::new(),
                exclusions: Vec::new(),
            },
        );
    }
    let mut texts: BTreeMap<String, SqliteTableText> = BTreeMap::new();
    for row in db.reflect(Reflect::TableSql).await? {
        texts.insert(s(&row, 0)?, sqlite_table_text(&s(&row, 1)?));
    }
    let mut index_sql: BTreeMap<String, String> = BTreeMap::new();
    for row in db.reflect(Reflect::IndexSql).await? {
        index_sql.insert(s(&row, 0)?, s(&row, 1)?);
    }
    for row in db.reflect(Reflect::Columns).await? {
        let table = s(&row, 0)?;
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let hidden = row.get_i64(6)?.unwrap_or(0);
        // 1 is a hidden virtual-table column; 2 and 3 are generated.
        if hidden == 1 {
            continue;
        }
        let type_text = s(&row, 2)?;
        let ty = sqlite_type(&type_text);
        let pk = row.get_i64(5)?.unwrap_or(0) > 0;
        let autoincrement = pk && texts.get(&table).is_some_and(|x| x.autoincrement);
        t.columns.push(DumpColumn {
            name: s(&row, 1)?,
            default: if hidden >= 2 {
                None
            } else {
                row.get_string(4)?.map(|d| sqlite_default(&d, &ty))
            },
            null: !flag(&row, 3)? && !pk,
            primary_key: pk,
            identity: autoincrement,
            comment: None,
            generated: None,
            ty,
        });
    }
    // One row per key column; group them by index, keeping the key order.
    struct Found {
        table: String,
        name: String,
        unique: bool,
        partial: bool,
        columns: Vec<String>,
        desc: Vec<String>,
        expression: bool,
    }
    let mut found: Vec<Found> = Vec::new();
    for row in db.reflect(Reflect::Indexes).await? {
        let table = s(&row, 0)?;
        let name = s(&row, 1)?;
        if s(&row, 4)? == "pk" || name.starts_with("sqlite_autoindex") {
            continue;
        }
        if found
            .last()
            .is_none_or(|f| f.table != table || f.name != name)
        {
            found.push(Found {
                table,
                name,
                unique: flag(&row, 2)?,
                partial: flag(&row, 3)?,
                columns: Vec::new(),
                desc: Vec::new(),
                expression: false,
            });
        }
        let Some(last) = found.last_mut() else {
            continue;
        };
        match row.get_string(5)? {
            Some(c) => {
                if row.get_i64(6)?.unwrap_or(0) == 1 {
                    last.desc.push(c.clone());
                }
                last.columns.push(c);
            }
            None => last.expression = true,
        }
    }
    for Found {
        table,
        name,
        unique,
        partial,
        columns,
        desc,
        expression,
    } in found
    {
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let sql = index_sql.get(&name).cloned().unwrap_or_default();
        let upper = sql.to_ascii_uppercase();
        let where_ = if partial {
            upper
                .rfind(" WHERE ")
                .map(|at| sql[at + 7..].trim().to_owned())
        } else {
            None
        };
        let expr = if expression {
            // `CREATE INDEX n ON t (expr, …) WHERE …`: what is inside the first group
            // that follows the table name.
            sql.find(" ON ").and_then(|on| {
                let after = &sql[on + 4..];
                after
                    .find('(')
                    .and_then(|at| balanced(&after[at..]))
                    .map(|(inner, _)| inner.to_owned())
            })
        } else {
            None
        };
        t.indexes.push(DumpIndex {
            name,
            columns: if expression { Vec::new() } else { columns },
            expression: expr,
            unique,
            where_,
            using: None,
            desc: if expression { Vec::new() } else { desc },
            nulls_not_distinct: false,
        });
    }
    let mut grouped: BTreeMap<(String, i64), Vec<(String, String, String, String, String)>> =
        BTreeMap::new();
    for row in db.reflect(Reflect::ForeignKeys).await? {
        grouped
            .entry((s(&row, 0)?, row.get_i64(1)?.unwrap_or(0)))
            .or_default()
            .push((
                s(&row, 3)?,
                s(&row, 4)?,
                row.get_string(5)?.unwrap_or_else(|| "id".to_owned()),
                s(&row, 6)?,
                s(&row, 7)?,
            ));
    }
    for ((table, _), rows) in grouped {
        let Some(t) = tables.get_mut(&table) else {
            continue;
        };
        let columns: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
        let text = texts
            .get(&table)
            .and_then(|x| x.foreign.iter().find(|f| f.0 == columns));
        t.foreign_keys.push(DumpForeignKey {
            name: text.and_then(|f| f.1.clone()),
            table: table.clone(),
            ref_table: rows[0].0.clone(),
            ref_columns: rows.iter().map(|r| r.2.clone()).collect(),
            on_update: sqlite_action(&rows[0].3),
            on_delete: sqlite_action(&rows[0].4),
            deferrable: text.is_some_and(|f| f.2),
            immediate: text.is_some_and(|f| f.3),
            validate: true,
            columns,
        });
    }
    for (table, text) in texts {
        if let Some(t) = tables.get_mut(&table) {
            t.checks = text.checks;
        }
    }
    dump.tables = tables.into_values().collect();
    if options.no_foreign_keys {
        for t in &mut dump.tables {
            t.foreign_keys.clear();
        }
    }
    Ok(dump)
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
        for table in &self.tables {
            self.render_table(table, &mut out);
        }
        let mut any = false;
        for table in &self.tables {
            for fk in &table.foreign_keys {
                if !any {
                    any = true;
                }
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
