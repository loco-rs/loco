//! The schema dump: the live database read back as typed values, and
//! rendered as Loco migration source (Rails' `schema.rb`).
//!
//! `Db::dump_schema(&DumpOptions)` reads every table through `db.schema().all_tables()`
//! (the one catalog reader), so a dump table is the `DbTable` that
//! `db.schema().table(name)` returns; `SchemaDump::render()` turns that into one
//! `pub fn schema(s: &mut Schema)`
//! that, run on an empty database, builds the same schema. Tables and indexes come in
//! name order and foreign keys last, so the text is the same on every run.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use loco_orm_macros::boxed;

use super::dump_objects::{enum_key, relation_key, DumpObject, Need, Part, KEY, MADE};
use super::reflect::{
    strip_comments, unquote, DbAction, DbCheck, DbColumn, DbEnum, DbForeignKey, DbIndex, DbTable,
    DbView, DbVirtualTable, Reflect as _,
};
use crate::ast::Statement;
use crate::error::{Dialect, Result};
use crate::exec::{Db, Erased, Executor};
use crate::render::quote::{ident, table as quote_table};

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
    /// A PostgreSQL value type with its own DSL column (`point`, `inet`, ranges).
    Pg(&'static str),
    /// `bit` / `bit varying` and its length.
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
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
struct DumpColumn {
    pub name: String,
    pub ty: DumpType,
    pub null: bool,
    pub default: Option<DumpDefault>,
    /// Part of the primary key.
    pub primary_key: bool,
    /// Filled by the database (`bigserial`, identity, `AUTOINCREMENT`).
    pub identity: bool,
    /// With `identity` on PostgreSQL: `bigserial` (a `nextval` default), not `GENERATED .. AS IDENTITY`.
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
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct DumpOptions {
    ignore: Vec<NamePredicate>,
    fk_unnamed: Option<NamePredicate>,
    no_foreign_keys: bool,
    prefix: String,
    suffix: String,
    force_cascade: bool,
    datetime_type: Option<super::DatetimeType>,
    schemas: Option<DumpSchemas>,
    crate_path: Option<String>,
    versions: bool,
    /// [`DumpOptions::only`]: objects no kept table needs are left out too.
    partial: bool,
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

#[allow(clippy::missing_fields_in_debug, reason = "identifying fields only")]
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
    pub fn only(mut self, tables: &[&str]) -> Self {
        self.partial = true;
        let keep: Vec<String> = tables.iter().map(|t| (*t).to_owned()).collect();
        self.ignore_where(move |name| !keep.iter().any(|k| k == name))
    }

    /// Dump a foreign key without its name when `unnamed` answers `true` for the name
    /// (Rails `SchemaDumper.fk_ignore_pattern`). A name loco-orm derives
    /// (`fk_rails_<hash>`) is never dumped.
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

    /// The path the dump imports loco-orm by, `loco_orm` by default. A crate that has it as part
    /// of another one names that: `loco_rs::orm`.
    #[must_use]
    pub fn crate_path(mut self, path: &str) -> Self {
        self.crate_path = Some(path.to_owned());
        self
    }

    /// Write the migrations the schema holds as `s.versions([..])`, so that loading the dump records
    /// those and no others, and [`Migrator::prepare`](super::Migrator::prepare) runs the rest
    /// (Rails' `Schema.define(version: ..)`).
    #[must_use]
    pub const fn versions(mut self) -> Self {
        self.versions = true;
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

    /// Whether `table` is left out: one of the migrator's (`own`), or one `ignore` matches.
    pub(super) fn ignored(&self, own: &[String], table: &str) -> bool {
        own.iter()
            .any(|name| name == table || name == self.strip(table))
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
    /// (`create_view`, `create_materialized_view`), one that reads another after it.
    pub views: Vec<DbView>,
    /// With [`DumpOptions::versions`], the migrations recorded as applied. `None` when none are and
    /// the database has tables all the same.
    pub versions: Option<Vec<i64>>,
    /// What the DSL has no word for (sequences, functions, triggers, composite types), written as
    /// `s.execute(..)`.
    pub objects: Vec<DumpObject>,
    /// What the database has and the dump does not hold, by kind and name
    /// (`"operator <<<(integer,integer)"`), and what needs one of those. Loading the dump builds a
    /// database without these.
    pub not_dumped: Vec<String>,
    dependencies: Vec<Need>,
    /// PostgreSQL tables created `UNLOGGED`.
    unlogged: Vec<String>,
    /// The indexes that are part of an index of a partitioned table.
    attached: HashSet<String>,
    /// What only the text of a SQLite table says.
    sqlite: HashMap<String, SqliteTable>,
    /// The path of loco-orm in the text.
    crate_path: String,
}

/// What a SQLite table has that the catalog tables do not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SqliteTable {
    /// The `UNIQUE` constraints, each by its columns.
    uniques: Vec<Vec<String>>,
    /// The checks written on a column: the index in `DbTable::checks` and the column.
    column_checks: Vec<(usize, String)>,
    /// The table's and its indexes' own statements, for a table the DSL cannot spell.
    verbatim: Vec<String>,
}

impl Db {
    /// Read the schema (`SchemaDump`): tables in name order, each with its columns in
    /// table order, indexes and constraints in name order.
    #[boxed]
    pub async fn dump_schema(&self, options: &DumpOptions) -> Result<SchemaDump> {
        let mut dump = self.dump_schemas(options).await?;
        if !options.versions {
            return Ok(dump);
        }
        let versions = self.recorded_versions(options).await?;
        if versions.is_empty()
            && let Some(table) = dump
                .tables
                .iter()
                .find(|t| super::ledger::is_ledger(t.columns.iter().map(|c| c.name.as_str())))
        {
            return Err(super::ledger::unknown(
                &table.name,
                "the dump would name no migration",
            ));
        }
        if !versions.is_empty() || dump.tables.is_empty() {
            dump.versions = Some(versions);
        }
        Ok(dump)
    }

    /// The migrations recorded as finished, oldest first.
    async fn recorded_versions(&self, options: &DumpOptions) -> Result<Vec<i64>> {
        let schema = self.schema();
        let mut ledger = self.ledger_in_use().await?;
        if !schema.table_exists(&ledger).await? {
            // The names of the dump are the names of the migrator (Rails `table_name_prefix`).
            let affixed = format!("{}{ledger}{}", options.prefix, options.suffix);
            if affixed == ledger || !schema.table_exists(&affixed).await? {
                return Ok(Vec::new());
            }
            ledger = affixed;
        }
        // A table Rails made has no `dirty`.
        let columns = schema.columns(&ledger).await?;
        if !columns.iter().any(|c| c.name == "version") {
            let columns: Vec<String> = columns.into_iter().map(|c| c.name).collect();
            return Err(super::ledger::foreign(&ledger, &columns));
        }
        let finished = if columns.iter().any(|c| c.name == "dirty") {
            " WHERE NOT dirty"
        } else {
            ""
        };
        let rows: Vec<(String,)> = crate::raw::query(&format!(
            "SELECT CAST(version AS text) FROM {}{finished}",
            crate::render::ddl::quote(&ledger)
        ))
        .__in_all(self)
        .await?;
        let mut versions: Vec<i64> = rows
            .iter()
            .filter_map(|r| r.0.parse().ok())
            .filter(|v| *v != 0)
            .collect();
        versions.sort_unstable();
        Ok(versions)
    }

    async fn dump_schemas(&self, options: &DumpOptions) -> Result<SchemaDump> {
        let own = self.own_tables().names();
        let Some(spec) = options
            .schemas
            .clone()
            .filter(|_| self.dialect() == Dialect::Postgres)
        else {
            let mut dump = dump_on(Erased::new(self), options, &own, None).await?;
            dump.settle(options, &own);
            return Ok(dump);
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
                    crate::raw::execute(&format!("SET LOCAL search_path TO {quoted}"))
                        .__in_run(tx)
                        .await?;
                    dump_on(
                        Erased::new(tx),
                        options,
                        &own,
                        qualify.then_some(name.as_str()),
                    )
                    .await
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
                    // An extension is the database's: each part has its comment.
                    let known = all.objects.len();
                    for object in part.objects {
                        if object.key != "extension" || !all.objects[..known].contains(&object) {
                            all.objects.push(object);
                        }
                    }
                    all.dependencies.extend(part.dependencies);
                    all.unlogged.extend(part.unlogged);
                    all.attached.extend(part.attached);
                }
            }
        }
        let mut dump = match merged {
            Some(dump) => dump,
            None => dump_on(Erased::new(self), options, &own, None).await?,
        };
        if qualify && !options.partial {
            dump.not_dumped = self.schema().not_dumped(&names, &[], true).await?;
        }
        dump.settle(options, &own);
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

    /// The versions the ledger table holds as the statement that restores them, newest
    /// first; empty when nothing is applied (Rails `dump_schema_versions`).
    #[boxed]
    pub async fn dump_schema_versions(&self) -> Result<String> {
        let ledger = crate::render::ddl::quote(&self.ledger_in_use().await?);
        let sql = format!("SELECT CAST(version AS text) FROM {ledger} ORDER BY version DESC");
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
        let values: Vec<String> = versions
            .iter()
            .map(|v| format!("({})", crate::render::quote::text(v)))
            .collect();
        Ok(format!(
            "INSERT INTO {ledger} (version) VALUES\n{};",
            values.join(",\n")
        ))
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
            DumpType::Enum(_)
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
        // `time with time zone` has no column of its own.
        t if t.starts_with("time") && !zone => DumpType::Time(digits),
        // `"a.b"` keeps its quotes: it is one name.
        t => match enums.iter().find(|e| *e == t || **e == unquote(t)) {
            Some(name) => DumpType::Enum(name.clone()),
            None => DumpType::Other(text.to_owned()),
        },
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
        "numeric" => {
            let Some(given) = params(text) else {
                return Some(DumpType::Decimal(None));
            };
            let mut it = given.split(',');
            let precision = it.next().and_then(|v| v.trim().parse().ok());
            let scale = it.next().map_or(Some(0), |v| v.trim().parse().ok());
            match precision.zip(scale) {
                Some(size) => DumpType::Decimal(Some(size)),
                // `numeric(4,-2)`: the DSL's scale is not negative.
                None => DumpType::Other(text.to_owned()),
            }
        }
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
    ("tsquery", "tsquery"),
    ("oid", "oid"),
    ("citext", "citext"),
    ("ltree", "ltree"),
];

/// A literal of another type than the column's, which the plain literal would not be: `'x'::text` on
/// a `varchar` column. A number is the same either way, and so is a bit string (`B'101'` on a
/// `varbit` column), which Rails writes plain.
fn cast_to_another(default: &str, c: &DbColumn) -> bool {
    let declared = c.domain_base.as_deref().unwrap_or(&c.sql_type);
    let bare = |ty: &str| {
        let ty = ty.replace('"', "");
        let ty = match (ty.find('('), ty.find(')')) {
            (Some(from), Some(to)) => format!("{}{}", &ty[..from], &ty[to + 1..]),
            _ => ty,
        };
        ty.replace("bpchar", "character")
    };
    // `(2.7)::integer` is 3.
    if super::reflect::is_rounded(default) {
        return true;
    }
    let Some((literal, cast)) = default
        .strip_prefix('\'')
        .and_then(|literal| literal.rsplit_once("'::"))
    else {
        return false;
    };
    // `'abcdef'::character varying(3)` is `abc`, also in a wider column.
    if cast.contains('(') && cast.replace('"', "") != declared.replace('"', "") {
        return true;
    }
    let cast = bare(cast);
    let number = matches!(
        cast.as_str(),
        "smallint" | "integer" | "bigint" | "numeric" | "real" | "double precision"
    );
    let own = bare(declared);
    // `1e10` is a numeric, `10000000000` a bigint.
    let whole = cast == "numeric" && !literal.contains('.');
    let bits = cast == "bit" && own == "bit varying";
    (!number || whole) && !bits && cast != own
}

fn pg_default(raw: &str, ty: &DumpType) -> DumpDefault {
    let mut text = raw.trim();
    // `'{}'::numeric(6,2)[]`: a cast that says more than the column's type would.
    if text.ends_with(")[]") {
        return DumpDefault::Sql(text.to_owned());
    }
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
#[allow(clippy::option_option, reason = "outer: not given; inner: value")]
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
#[allow(clippy::ref_option, reason = "callers hold `&Option<T>`")]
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
    reason = "follow the algorithm's names"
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
            match n.parse::<i64>() {
                // A bare literal is an `i32` in Rust.
                Ok(v) if i32::try_from(v).is_err() => DumpDefault::Literal(format!("{v}_i64")),
                Ok(_) => DumpDefault::Literal(n),
                Err(_) => DumpDefault::Sql(text.to_owned()),
            }
        }
        (DumpType::Float | DumpType::Real | DumpType::Double, quoted) => {
            let n = quoted.unwrap_or_else(|| text.to_owned());
            if n.parse::<f64>().is_ok() && !n.contains(['n', 'N', 'i', 'I']) {
                if n.contains(['.', 'e', 'E']) {
                    DumpDefault::Literal(n)
                } else {
                    // `DEFAULT 0`, where `.default(0.0)` writes `0.0`.
                    DumpDefault::Sql(n)
                }
            } else {
                DumpDefault::Sql(text.to_owned())
            }
        }
        (DumpType::Varchar(_) | DumpType::Char(_) | DumpType::Text, Some(body)) => {
            DumpDefault::Literal(rust_str(&body))
        }
        (_, Some(body)) => DumpDefault::Sql(crate::render::quote::text(&body)),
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
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// -------------------------------------------------------------------- SQLite

/// SQL as a Rust literal: a raw string when it has several lines, so that a function reads as
/// written.
fn rust_sql(sql: &str) -> String {
    if !sql.contains('\n')
        || sql
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return rust_str(sql);
    }
    let mut hashes = "#".to_owned();
    while sql.contains(&format!("\"{hashes}")) {
        hashes.push('#');
    }
    format!("r{hashes}\"{sql}\"{hashes}")
}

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
        // `'a' || 'b'` only starts and ends as one text.
        .filter(|b| !b.replace("''", "").contains('\''))
        .map(|b| b.replace("''", "'"));
    literal(text, quoted, ty)
}

/// A catalog column as the dump words it: the DSL's type names and defaults, the SQLite
/// quirks (only an `INTEGER PRIMARY KEY` is never null there unless it says so; a generated column
/// carries no default).
fn lower_column(c: &DbColumn, pg: bool, sole_key: bool, enums: &[String]) -> DumpColumn {
    let mut ty = if pg {
        pg_type(&c.sql_type, enums)
    } else {
        sqlite_type(&c.sql_type)
    };
    // Rails `serial?`: the default draws from the sequence `serial` would have named. A default
    // drawing from any other sequence is kept as the SQL it is (`default: -> { "nextval(..)" }`).
    let serial = pg && c.serial;
    // A serial column other than the bigint `id` key (`t.id()`) is `t.serial` / `t.bigserial` /
    // `t.smallserial` (Rails `schema_dumper`, `serial_test.rb` `test_schema_dump_with_shorthand`).
    let id = sole_key && c.primary_key && c.name == "id" && matches!(ty, DumpType::BigInt);
    if serial && !id {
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
            if pg && cast_to_another(d, c) {
                DumpDefault::Sql(d.to_owned())
            } else if pg {
                pg_default(d, &ty)
            } else {
                sqlite_default(d, &ty)
            }
        })
    };
    let rowid = sole_key && c.sql_type.eq_ignore_ascii_case("integer");
    DumpColumn {
        name: c.name.clone(),
        null: c.null && !(c.primary_key && (pg || rowid)),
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
    fn render(&self, sole_key: bool, timestamptz: bool, table: &TableText<'_>) -> String {
        let n = rust_str(&self.name);
        let mut tail = String::new();
        let dialect = table.dialect;
        let mut call = match self.type_call(&n, sole_key, dialect, timestamptz, &mut tail) {
            Some(call) => call,
            None if table.added_later(self) => return String::new(),
            None => match &self.ty {
                DumpType::Other(ty) => format!("t.composite({n}, {})", rust_str(ty)),
                _ => return String::new(),
            },
        };
        if call == "t.id()" {
            return match &self.comment {
                Some(c) => format!("{call}.comment({});", rust_str(c)),
                None => format!("{call};"),
            };
        }
        call.push_str(&tail);
        // `GENERATED .. AS IDENTITY` on a column `t.id()` is not for.
        if dialect == Dialect::Postgres
            && self.identity
            && !self.serial
            && self.default.is_none()
            && !call.starts_with("t.id()")
        {
            call.push_str(".identity()");
        }
        self.push_modifiers(sole_key, table.uniques.contains(&self.name), &mut call);
        match table
            .column_checks
            .get(self.name.as_str())
            .map(Vec::as_slice)
        {
            None => {}
            Some([check]) => {
                let _ = write!(call, ".check({})", rust_str(check));
            }
            // A column takes one check.
            Some(checks) => {
                let _ = write!(
                    call,
                    ".check({})",
                    rust_str(&format!("({})", checks.join(") AND (")))
                );
            }
        }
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
                let (method, digits) = temporal(&self.ty, dialect, timestamptz);
                tail.push_str(&digits);
                format!("t.{method}({n})")
            }
            DumpType::Pg(_) | DumpType::Bits(..) | DumpType::Enum(_) | DumpType::Array(_) => {
                self.pg_call(n, dialect, timestamptz)
            }
            DumpType::Other(_) => return None,
            _ => self.text_call(n, tail),
        })
    }

    /// The call of a `SmallInt`, `Integer` or `BigInt` column (`t.id()` for the sole identity `id` key).
    fn integer_call(&self, n: &str, sole_key: bool, dialect: Dialect, tail: &mut String) -> String {
        match &self.ty {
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
        if sole_key
            && self.name == "id"
            && self.primary_key
            && self.identity
            && self.default.is_none()
        {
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

    /// The call of a PostgreSQL value, bit string, enum or array column.
    fn pg_call(&self, n: &str, dialect: Dialect, timestamptz: bool) -> String {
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
                let element = array_element(inner, dialect, timestamptz);
                format!("t.array({n}, |e| {{ e.{element}; }})")
            }
            _ => String::new(),
        }
    }

    /// Pushes the collation, key or null, default, generated and comment options to `call`.
    fn push_modifiers(&self, sole_key: bool, unique: bool, call: &mut String) {
        if let Some(collation) = &self.collation {
            let _ = write!(call, ".collation({})", collation_name(collation));
        }
        // A key of several columns is the table's (`t.primary_key([..])`).
        if self.primary_key && sole_key {
            call.push_str(".primary_key()");
        }
        if self.null {
            call.push_str(".null()");
        }
        if unique {
            call.push_str(".unique()");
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

/// The method and the `.precision(..)` of a `Date`, `Time`, `Timestamp` or `DateTime` type.
fn temporal(ty: &DumpType, dialect: Dialect, timestamptz: bool) -> (&'static str, String) {
    match ty {
        DumpType::Time(None) if dialect == Dialect::Postgres => {
            // `t.time(..)` is `time(6)` there.
            ("time", ".precision(None)".to_owned())
        }
        DumpType::Time(p) => (
            "time",
            p.map_or_else(String::new, |p| format!(".precision({p})")),
        ),
        // `datetime_type = :timestamptz`: `t.datetime` is the zoned column (Rails dumps it as
        // `datetime`), and a column without a zone is `timestamp_naive` (Rails: `timestamp`).
        DumpType::Timestamp(p) => (
            if timestamptz { "datetime" } else { "timestamp" },
            p.tail().unwrap_or_default(),
        ),
        DumpType::DateTime(p) => (
            if timestamptz {
                "timestamp_naive"
            } else {
                "datetime"
            },
            p.tail().unwrap_or_default(),
        ),
        _ => ("date", String::new()),
    }
}

/// The DSL call of an array's element type (`text()` for one it has no element for).
fn array_element(inner: &DumpType, dialect: Dialect, timestamptz: bool) -> String {
    match inner {
        DumpType::Varchar(Some(limit)) => return format!("string().limit({limit})"),
        DumpType::Char(length) => return format!("char({length})"),
        DumpType::Decimal(Some((p, sc))) => return format!("decimal({p}, {sc})"),
        DumpType::Date | DumpType::Time(_) | DumpType::Timestamp(_) | DumpType::DateTime(_) => {
            let (method, digits) = temporal(inner, dialect, timestamptz);
            return format!("{method}(){digits}");
        }
        _ => {}
    }
    let method = match inner {
        DumpType::Boolean => "boolean",
        DumpType::SmallInt => "small_integer",
        DumpType::Integer(_) => "integer",
        DumpType::BigInt => "bigint",
        // `e.float()` is `real[]`.
        DumpType::Real => "float",
        DumpType::Float | DumpType::Double => "double",
        DumpType::Decimal(_) => "decimal_unbounded",
        DumpType::Varchar(_) => "string",
        DumpType::Binary => "binary",
        DumpType::Uuid => "uuid",
        DumpType::Json => "json",
        DumpType::Jsonb => "jsonb",
        _ => "text",
    };
    format!("{method}()")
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
    // A name the loader would not derive again is written: a key keeps the name it was made
    // with when its table or column is renamed. (Rails leaves out every `fk_rails_` name, and a
    // loaded schema then differs from a migrated one.)
    let derived = super::schema::fk_name(&k.from_table, &k.columns);
    if let Some(n) = k.name.as_deref().filter(|n| **n != derived) {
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

/// The dump of the database `exec` is on: of its current schema on PostgreSQL. `part` is that
/// schema when it is one of several, whose names are then written with it.
async fn dump_on(
    exec: Erased<'_>,
    options: &DumpOptions,
    own: &[String],
    part: Option<&str>,
) -> Result<SchemaDump> {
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
            .filter(|t| !options.ignored(own, &t.name))
            .collect(),
        tables: schema
            .all_tables()
            .await?
            .into_iter()
            .filter(|t| !options.ignored(own, &t.name))
            .collect(),
        // Views are data sources too: `only` / `ignore` filter them like tables (Rails `ignore_tables`).
        views: schema
            .view_definitions()
            .await?
            .into_iter()
            .filter(|v| !options.ignored(own, &v.name))
            .collect(),
        versions: None,
        objects: Vec::new(),
        not_dumped: Vec::new(),
        dependencies: Vec::new(),
        unlogged: Vec::new(),
        attached: HashSet::new(),
        sqlite: HashMap::new(),
        crate_path: options
            .crate_path
            .clone()
            .unwrap_or_else(|| "loco_orm".to_owned()),
    };
    if dump.dialect == Dialect::Postgres {
        dump.read_postgres_objects(exec, options, part).await?;
    } else {
        dump.read_sqlite_objects(exec, options, own).await?;
    }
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
    if options.partial {
        dump.drop_unneeded_objects(part);
    }
    dump.quote_dotted_names(part);
    Ok(dump)
}

/// Whether `sql` says `word`, in any case, as a word of its own.
fn mentions(sql: &str, word: &str) -> bool {
    let (sql, word) = (sql.to_lowercase(), word.to_lowercase());
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    sql.match_indices(&word)
        .any(|(i, _)| !sql[..i].ends_with(inside) && !sql[i + word.len()..].starts_with(inside))
}

/// Key `index` by the text of its statement, which holds what the columns alone do not say: a
/// collation, the operator class or the place of `NULL` of an expression.
fn key_as_written(index: &mut DbIndex, sql: &str) {
    let Some(key) = crate::reflect::index_text_parts(sql).0 else {
        return;
    };
    let key = on_one_line(&key);
    if index.expressions.join(", ") == key {
        return;
    }
    index.columns.clear();
    index.desc.clear();
    index.order.clear();
    index.opclass.clear();
    index.expressions = vec![key];
}

/// `sql` with one space for the white space between two words, and none inside a parenthesis; what is
/// in quotes stays.
fn on_one_line(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut quote: Option<char> = None;
    let mut space = false;
    for c in sql.trim().chars() {
        if quote.is_none() && c.is_whitespace() {
            space = true;
            continue;
        }
        if std::mem::take(&mut space) && !out.ends_with('(') && c != ')' {
            out.push(' ');
        }
        match quote {
            Some(q) if c == q => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            _ => {}
        }
        out.push(c);
    }
    out
}

/// `sql` without what is in quotes, and with a space for every kind of white space.
fn bare(sql: &str) -> String {
    let mut bare = String::new();
    let mut quote: Option<char> = None;
    for c in sql.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '\'' | '"' | '`' => quote = Some(c),
                '[' => quote = Some(']'),
                _ => bare.push(if c.is_whitespace() { ' ' } else { c }),
            },
        }
    }
    bare
}

/// Whether a declared SQLite type is one the DSL writes by another name (`int`, `nvarchar(20)`).
fn sqlite_alias(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    let base = lower.split('(').next().unwrap_or(&lower).trim();
    matches!(
        base,
        "int"
            | "mediumint"
            | "tinyint"
            | "bool"
            | "double precision"
            | "numeric"
            | "number"
            | "character varying"
            | "nvarchar"
            | "character"
            | "clob"
            | "binary"
            | "varbinary"
            | "timestamp"
    ) || lower == "char"
}

/// Whether the DSL has no way to say what a SQLite `CREATE TABLE` (without comments) does: `STRICT`,
/// `WITHOUT ROWID`, an `ON CONFLICT` clause, a key with a `DESC` column, a name for a
/// primary key or a `UNIQUE`.
fn sqlite_only(sql: &str) -> bool {
    let after = sql.rsplit(')').next().unwrap_or_default();
    if !after.trim().is_empty() {
        return true;
    }
    let bare = bare(sql);
    if bare
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w.eq_ignore_ascii_case("desc"))
    {
        return true;
    }
    if has_conflict_clause(sql) {
        return true;
    }
    let words: Vec<&str> = bare.split_whitespace().collect();
    // `CONSTRAINT <name> PRIMARY KEY` and `UNIQUE`: the DSL gives neither a name. A quoted name is
    // no more in `bare`.
    words.iter().enumerate().any(|(i, w)| {
        w.trim_start_matches(['(', ','])
            .eq_ignore_ascii_case("constraint")
            && words[i + 1..].iter().take(2).any(|w| {
                let w = w.split('(').next().unwrap_or_default();
                w.eq_ignore_ascii_case("primary") || w.eq_ignore_ascii_case("unique")
            })
    })
}

/// Whether a constraint of a SQLite `CREATE TABLE` (without comments) has an `ON CONFLICT` clause.
pub(super) fn has_conflict_clause(sql: &str) -> bool {
    let bare = bare(sql);
    let words: Vec<&str> = bare
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    words
        .windows(2)
        .any(|w| w[0].eq_ignore_ascii_case("on") && w[1].eq_ignore_ascii_case("conflict"))
}

/// What of a table or a domain can be written after it, by a statement of its own.
const APART: &[&str] = &["index", "check", "default", "unique", "exclusion"];

/// What is written after all tables and views in any case.
const AFTER: &[&str] = &[
    "owner",
    "foreign key",
    "trigger",
    "rule",
    "policy",
    "statistics",
];

/// Whether `from` needs `to`, by way of any others.
fn reaches(needs: &[&Need], from: &str, to: &str) -> bool {
    let mut seen = HashSet::from([from]);
    let mut left = vec![from];
    while let Some(at) = left.pop() {
        if at == to {
            return true;
        }
        for need in needs.iter().filter(|n| n.dependent == at) {
            if seen.insert(&need.needed) {
                left.push(&need.needed);
            }
        }
    }
    false
}

/// Take an index, a constraint or a default from `table`.
fn take_part(table: &mut DbTable, (kind, name): &Part) {
    match kind.as_str() {
        "index" => table.indexes.retain(|i| i.name != *name),
        "unique" => table.uniques.retain(|u| u.name != *name),
        "exclusion" => table.exclusions.retain(|e| e.name != *name),
        "check" => table.checks.retain(|c| c.name.as_ref() != Some(name)),
        "foreign key" => table.foreign_keys.retain(|k| k.name.as_ref() != Some(name)),
        "default" => {
            for column in table.columns.iter_mut().filter(|c| c.name == *name) {
                column.default = None;
                column.default_sql = None;
                column.identity = false;
                column.serial = false;
            }
        }
        _ => {}
    }
}

/// Take the constraint that `add` (`ALTER DOMAIN .. ADD CONSTRAINT ..`) adds out of the domain's own
/// statement. Whether it was there.
fn cut_constraint(domain: &mut String, add: &str) -> bool {
    let Some(at) = add.find(" ADD CONSTRAINT ") else {
        return false;
    };
    let constraint = &add[at + " ADD".len()..];
    let Some(at) = domain.find(constraint) else {
        return false;
    };
    domain.replace_range(at..at + constraint.len(), "");
    true
}

impl SchemaDump {
    async fn read_postgres_objects(
        &mut self,
        exec: Erased<'_>,
        options: &DumpOptions,
        part: Option<&str>,
    ) -> Result<()> {
        let schema = exec.schema();
        let views: Vec<String> = self.views.iter().map(|v| v.name.clone()).collect();
        let schemas: Vec<String> = match part {
            Some(name) => {
                // With no schema of the app on the path, PostgreSQL writes every name with its own.
                schema
                    .schema_text("SELECT set_config('search_path', 'pg_catalog', true)".to_owned())
                    .await?;
                for [relation, column, ty, sql, collation] in schema.qualified_texts(name).await? {
                    let (relation, column) =
                        (relation.unwrap_or_default(), column.unwrap_or_default());
                    if column.is_empty() {
                        if let (Some(view), Some(sql)) =
                            (self.views.iter_mut().find(|v| v.name == relation), sql)
                        {
                            sql.trim()
                                .trim_end_matches(';')
                                .trim_end()
                                .clone_into(&mut view.sql);
                        }
                        continue;
                    }
                    let Some(c) = self
                        .tables
                        .iter_mut()
                        .find(|t| t.name == relation)
                        .and_then(|t| t.columns.iter_mut().find(|c| c.name == column))
                    else {
                        continue;
                    };
                    if let Some(ty) = ty {
                        c.sql_type = ty;
                    }
                    if collation.is_some() {
                        c.collation = collation;
                    }
                    if c.default_sql.is_some() && sql.is_some() {
                        c.default_sql = sql;
                    }
                }
                vec![name.to_owned()]
            }
            None => crate::raw::query::<(String,)>("SELECT unnest(current_schemas(false))::text")
                .__in_all(&exec)
                .await?
                .into_iter()
                .map(|r| r.0)
                .collect(),
        };
        let found = schema
            .dump_objects(&schemas, part.is_some(), &self.tables, &views)
            .await?;
        self.objects = found.objects;
        self.dependencies = found.dependencies;
        self.unlogged = found.unlogged;
        self.attached = found.attached;
        for table in &mut self.tables {
            let of = |name: &String| (table.name.clone(), name.clone());
            table.foreign_keys.retain(|k| {
                k.name.as_ref().is_none_or(|n| {
                    !found.derived_foreign_keys.contains(&of(n))
                        && !found.constraints.contains(&of(n))
                })
            });
            // `INHERITS` brings these. Written out, they would be the table's own as well.
            table
                .columns
                .retain(|c| !found.inherited.contains(&of(&c.name)));
            table.checks.retain(|c| {
                c.name.as_ref().is_none_or(|n| {
                    !found.constraints.contains(&of(n)) && !found.inherited.contains(&of(n))
                })
            });
            table
                .uniques
                .retain(|u| !found.constraints.contains(&of(&u.name)));
            table
                .exclusions
                .retain(|e| !found.constraints.contains(&of(&e.name)));
            table
                .indexes
                .retain(|i| !found.on_only.contains(&of(&i.name)));
            for column in &mut table.columns {
                column.serial &= found.serial.contains(&of(&column.name));
            }
            for index in &mut table.indexes {
                if let Some(sql) = found.indexes.get(&of(&index.name)) {
                    key_as_written(index, sql);
                }
            }
        }
        if part.is_none() && !options.partial {
            let (first, rest) = schemas.split_at(schemas.len().min(1));
            self.not_dumped = schema.not_dumped(first, rest, false).await?;
        }
        self.rekey(options, part);
        Ok(())
    }

    async fn read_sqlite_objects(
        &mut self,
        exec: Erased<'_>,
        options: &DumpOptions,
        own: &[String],
    ) -> Result<()> {
        let schema = exec.schema();
        let statements = schema.sqlite_statements().await?;
        // Triggers, each with the table or view it is on.
        for (relation, name, sql) in schema.sqlite_triggers().await? {
            if self.tables.iter().any(|t| t.name == relation)
                || self.views.iter().any(|v| v.name == relation)
            {
                self.objects.push(DumpObject {
                    kind: "trigger".to_owned(),
                    name,
                    sql,
                    key: relation_key(&relation),
                    after: true,
                });
            }
        }
        // A virtual table whose arguments the DSL cannot carry is written as it is.
        for (kind, name, _, sql) in &statements {
            let start = strip_comments(sql).to_uppercase();
            if kind == "table"
                && start.split_whitespace().nth(1) == Some("VIRTUAL")
                && !options.ignored(own, name)
                && !self.virtual_tables.iter().any(|v| v.name == *name)
            {
                self.objects.push(DumpObject {
                    kind: "virtual table".to_owned(),
                    name: name.clone(),
                    sql: sql.clone(),
                    key: relation_key(name),
                    after: false,
                });
            }
        }
        // SQLite does not say what a view reads; its text names it.
        for view in &self.views {
            for other in self.views.iter().filter(|o| o.name != view.name) {
                if mentions(&view.sql, &other.name) {
                    self.dependencies.push(Need {
                        dependent: relation_key(&view.name),
                        needed: relation_key(&other.name),
                        ..Need::default()
                    });
                }
            }
        }
        let mut uniques: Vec<(String, String, Vec<(String, String)>)> = Vec::new();
        for (table, index, column, collation) in schema.sqlite_unique_columns().await? {
            match uniques.last_mut() {
                Some((_, i, columns)) if *i == index => columns.push((column, collation)),
                _ => uniques.push((table, index, vec![(column, collation)])),
            }
        }
        let checks = schema.sqlite_column_checks().await?;
        for index in self.tables.iter_mut().flat_map(|t| &mut t.indexes) {
            let sql = statements
                .iter()
                .find(|(kind, _, name, _)| kind == "index" && *name == index.name)
                .map(|(.., sql)| sql);
            if let Some(sql) = sql.filter(|sql| bare(sql).to_lowercase().contains("collate")) {
                key_as_written(index, sql);
            }
        }
        for table in &self.tables {
            let mut read = SqliteTable {
                column_checks: checks
                    .iter()
                    .filter(|(t, ..)| *t == table.name)
                    .map(|(_, i, column)| (*i, column.clone()))
                    .collect(),
                ..SqliteTable::default()
            };
            let mut odd = table.columns.iter().any(|c| {
                sqlite_alias(&c.sql_type) || matches!(sqlite_type(&c.sql_type), DumpType::Other(_))
            });
            for (_, _, columns) in uniques.iter().filter(|(t, ..)| *t == table.name) {
                // `UNIQUE (name COLLATE NOCASE)` on a column that compares another way.
                odd |= columns.iter().any(|(name, collation)| {
                    let own = table
                        .columns
                        .iter()
                        .find(|c| c.name == *name)
                        .and_then(|c| c.collation.as_deref())
                        .unwrap_or("BINARY");
                    !own.eq_ignore_ascii_case(collation)
                });
                // `t.index(..).unique()` is an index, not a constraint; `t.id()` takes no options.
                odd |= !matches!(columns.as_slice(), [(one, _)] if takes_options(table, one));
                read.uniques
                    .push(columns.iter().map(|(name, _)| name.clone()).collect());
            }
            let own = statements.iter().filter(|(_, t, ..)| *t == table.name);
            odd |= own
                .clone()
                .any(|(kind, _, _, sql)| kind == "table" && sqlite_only(&strip_comments(sql)));
            if odd && options.strip(&table.name) == table.name {
                read.verbatim = own.map(|(.., sql)| sql.clone()).collect();
            }
            self.sqlite
                .insert(options.strip(&table.name).to_owned(), read);
        }
        self.rekey(options, None);
        Ok(())
    }

    /// Make every key that of the name a table or view is dumped by.
    fn rekey(&mut self, options: &DumpOptions, part: Option<&str>) {
        if options.prefix.is_empty() && options.suffix.is_empty() {
            return;
        }
        let dumped = |name: &str| match name.split_once('.').filter(|_| part.is_some()) {
            Some((schema, bare)) => format!("{schema}.{}", options.strip(bare)),
            None => options.strip(name).to_owned(),
        };
        let rekeyed = |key: &mut String| {
            if let Some(name) = key.strip_prefix(&relation_key("")) {
                *key = relation_key(&dumped(name));
            }
        };
        for object in &mut self.objects {
            rekeyed(&mut object.key);
        }
        for need in &mut self.dependencies {
            rekeyed(&mut need.dependent);
            rekeyed(&mut need.needed);
        }
        for name in &mut self.unlogged {
            *name = dumped(name);
        }
    }

    /// Quote the name of a table, view or enum that holds a dot, which the DSL reads as `schema.table`.
    fn quote_dotted_names(&mut self, part: Option<&str>) {
        let dotted: HashSet<String> = self
            .tables
            .iter()
            .map(|t| &t.name)
            .chain(self.views.iter().map(|v| &v.name))
            .chain(self.enums.iter().map(|e| &e.name))
            .filter(|name| name.contains('.'))
            .cloned()
            .collect();
        if dotted.is_empty() {
            return;
        }
        let quoted = |name: &mut String| {
            if dotted.contains(name.as_str()) {
                *name = ident(name);
            }
        };
        let schema = part.map(|p| format!("{p}.")).unwrap_or_default();
        let full = |name: &mut String| {
            if let Some(bare) = name.strip_prefix(&schema).filter(|n| dotted.contains(*n)) {
                *name = format!("{schema}{}", ident(bare));
            }
        };
        let key = |key: &mut String| {
            for made in [relation_key, enum_key] {
                if let Some(name) = key.strip_prefix(&made("")) {
                    let mut name = name.to_owned();
                    full(&mut name);
                    *key = made(&name);
                }
            }
        };
        for t in &mut self.tables {
            quoted(&mut t.name);
            t.indexes.iter_mut().for_each(|i| quoted(&mut i.table));
            t.checks.iter_mut().for_each(|c| quoted(&mut c.table));
            t.uniques.iter_mut().for_each(|u| quoted(&mut u.table));
            t.exclusions.iter_mut().for_each(|e| quoted(&mut e.table));
            for fk in &mut t.foreign_keys {
                quoted(&mut fk.from_table);
                quoted(&mut fk.to_table);
            }
        }
        self.views.iter_mut().for_each(|v| quoted(&mut v.name));
        self.enums.iter_mut().for_each(|e| quoted(&mut e.name));
        self.objects.iter_mut().for_each(|o| key(&mut o.key));
        for need in &mut self.dependencies {
            key(&mut need.dependent);
            key(&mut need.needed);
        }
        self.unlogged.iter_mut().for_each(full);
        self.sqlite = std::mem::take(&mut self.sqlite)
            .into_iter()
            .map(|(mut name, table)| {
                quoted(&mut name);
                (name, table)
            })
            .collect();
    }

    /// `UNLOGGED` is how one database keeps a table, so the dump leaves it out as Rails does, and
    /// says so.
    fn name_unlogged(&mut self) {
        let dumped = self.tables.iter().map(|t| &t.name);
        self.not_dumped.extend(
            dumped
                .filter(|name| self.unlogged.contains(name))
                .map(|name| format!("UNLOGGED of table {name}")),
        );
    }

    /// Write a list of `varchar` values in one way, whether this database ran the migrations or loaded a dump.
    fn settle_spelling(&mut self) {
        if self.dialect != Dialect::Postgres {
            return;
        }
        let settle = |sql: &mut String| {
            if let Some(settled) = super::spelling::settled(sql) {
                *sql = settled;
            }
        };
        for table in &mut self.tables {
            let columns = table.columns.iter_mut();
            columns
                .filter_map(|c| c.generated.as_mut())
                .for_each(settle);
            table
                .checks
                .iter_mut()
                .for_each(|c| settle(&mut c.expression));
            for index in &mut table.indexes {
                let text = index.expressions.iter_mut();
                text.chain(&mut index.where_clause).for_each(settle);
            }
            for exclusion in &mut table.exclusions {
                settle(&mut exclusion.expression);
                exclusion.where_clause.iter_mut().for_each(settle);
            }
        }
        self.views.iter_mut().for_each(|v| settle(&mut v.sql));
        let texts = self
            .objects
            .iter_mut()
            .filter(|o| o.kind == "domain" || APART.contains(&o.kind.as_str()));
        texts.for_each(|o| settle(&mut o.sql));
    }

    fn settle(&mut self, options: &DumpOptions, own: &[String]) {
        self.settle_made();
        if self.dialect == Dialect::Postgres && !options.partial {
            self.leave_out_dependents(own);
        }
        self.write_cycles_apart();
        self.settle_keys();
        self.settle_spelling();
        self.name_unlogged();
    }

    /// What needs a sequence that a table makes itself needs the table.
    fn settle_made(&mut self) {
        let (made, needs): (Vec<Need>, Vec<Need>) = std::mem::take(&mut self.dependencies)
            .into_iter()
            .partition(|n| n.part.0 == MADE);
        let made: HashMap<String, String> =
            made.into_iter().map(|n| (n.dependent, n.needed)).collect();
        let table = |key: String| made.get(&key).cloned().unwrap_or(key);
        for mut need in needs {
            need.dependent = table(need.dependent);
            need.needed = table(need.needed);
            if need.dependent != need.needed || !need.needed_part.0.is_empty() {
                self.dependencies.push(need);
            }
        }
    }

    /// Leave out what needs a thing the dump does not hold (an operator, a foreign table), and what
    /// needs that in turn, and name it: a dump always loads.
    fn leave_out_dependents(&mut self, own: &[String]) {
        // The loaded database has its own ledger.
        let mut known: HashSet<String> = own
            .iter()
            .flat_map(|name| [relation_key(name), relation_key(&format!("public.{name}"))])
            .collect();
        known.extend(self.enums.iter().map(|e| enum_key(&e.name)));
        known.extend(self.tables.iter().map(|t| relation_key(&t.name)));
        known.extend(self.views.iter().map(|v| relation_key(&v.name)));
        let objects = self.objects.iter().filter(|o| !o.after);
        known.extend(objects.map(|o| o.key.clone()));
        let mut gone: HashSet<(String, Part)> = HashSet::new();
        loop {
            let next = self.dependencies.iter().find(|n| {
                known.contains(&n.dependent)
                    && !gone.contains(&(n.dependent.clone(), n.part.clone()))
                    && (!known.contains(&n.needed)
                        || gone.contains(&(n.needed.clone(), n.needed_part.clone())))
            });
            let Some(need) = next.cloned().or_else(|| self.hopeless()) else {
                break;
            };
            self.leave_out(&need);
            if need.part.0.is_empty() {
                known.remove(&need.dependent);
                self.dependencies.retain(|n| n.dependent != need.dependent);
            }
            gone.insert((need.dependent, need.part));
        }
        self.dependencies
            .retain(|n| !gone.contains(&(n.dependent.clone(), n.part.clone())));
    }

    /// A thing that needs itself by way of others, with no part that can be written later.
    fn hopeless(&self) -> Option<Need> {
        let whole: Vec<&Need> = self
            .dependencies
            .iter()
            .filter(|n| n.part.0.is_empty())
            .collect();
        let found = whole
            .iter()
            .find(|n| reaches(&whole, &n.needed, &n.dependent));
        found.map(|n| (*n).clone())
    }

    /// Take the dependent of `need`, or the part of it that needs, out of the dump and name it.
    fn leave_out(&mut self, need: &Need) {
        let Need {
            dependent: key,
            part,
            ..
        } = need;
        let (kind, name) = part;
        let relation = key.strip_prefix(&relation_key("")).unwrap_or_default();
        if kind.is_empty() {
            let named = if self.tables.iter().any(|t| t.name == relation) {
                format!("table {relation}")
            } else if let Some(v) = self.views.iter().find(|v| v.name == relation) {
                let materialized = if v.materialized { "materialized " } else { "" };
                format!("{materialized}view {relation}")
            } else {
                let object = self.objects.iter().find(|o| o.key == *key && !o.after);
                object.map_or_else(|| key.clone(), |o| format!("{} {}", o.kind, o.name))
            };
            self.not_dumped.push(named);
            self.tables.retain(|t| t.name != relation);
            self.views.retain(|v| v.name != relation);
            self.objects.retain(|o| o.key != *key);
            return;
        }
        let view = self.views.iter().any(|v| v.name == relation);
        let mut of = format!("{} {relation}", if view { "view" } else { "table" });
        if let Some(o) = self.objects.iter_mut().find(|o| o.key == *key && !o.after) {
            of = format!("{} {}", o.kind, o.name);
            cut_constraint(&mut o.sql, &need.sql);
        }
        if kind == "owner" {
            self.not_dumped.push(format!("owner of {of}"));
        } else {
            self.not_dumped.push(format!("{kind} {name} of {of}"));
        }
        if let Some(table) = self.tables.iter_mut().find(|t| t.name == relation) {
            take_part(table, part);
            table
                .foreign_keys
                .retain(|k| kind != "foreign key" || relation_key(&k.to_table) != need.needed);
        }
        let index = matches!(kind.as_str(), "index" | "unique" | "exclusion");
        self.objects.retain(|o| {
            let on_it = match o.kind.as_str() {
                "comment" => kind != "default" && mentions(&o.name, name),
                "column" => {
                    kind == "default"
                        && o.sql.contains(" SET DEFAULT ")
                        && o.name.ends_with(&format!(".{name}"))
                }
                "sequence" => kind == "owner" && o.sql.contains(" OWNED BY "),
                "index column" => index && o.name.starts_with(&format!("{name}.")),
                "replica identity" => index && mentions(&o.sql, name),
                "materialized view index"
                | "attached index"
                | "storage options"
                | "clustered index" => index && o.name == *name,
                "constraint" | KEY => o.name == *name,
                other => other == kind && o.name == *name,
            };
            !(o.after && o.key == *key && on_it)
        });
    }

    /// An index by a function that takes a row of its own table needs that function, which needs the
    /// table. Write such a part of a table or a domain on its own, when all else is there.
    fn write_cycles_apart(&mut self) {
        let mut needs = std::mem::take(&mut self.dependencies);
        needs.retain(|n| {
            n.dependent != n.needed
                && !AFTER.contains(&n.part.0.as_str())
                && !(n.part.0 == "default"
                    && self
                        .views
                        .iter()
                        .any(|v| relation_key(&v.name) == n.dependent))
        });
        let all: Vec<&Need> = needs.iter().collect();
        let mut apart: Vec<Need> = needs
            .iter()
            .filter(|n| {
                APART.contains(&n.part.0.as_str()) && reaches(&all, &n.needed, &n.dependent)
            })
            .cloned()
            .collect();
        apart.sort_by(|a, b| (&a.dependent, &a.part).cmp(&(&b.dependent, &b.part)));
        apart.dedup_by(|a, b| a.dependent == b.dependent && a.part == b.part);
        let mut written = Vec::new();
        for need in apart {
            let relation = need.dependent.strip_prefix(&relation_key(""));
            let (kind, name) = &need.part;
            // It is after the tables already.
            if self.objects.iter().any(|o| {
                o.after
                    && o.key == need.dependent
                    && o.name == *name
                    && (o.kind == *kind || matches!(o.kind.as_str(), "constraint" | KEY))
            }) {
                needs.retain(|n| n.dependent != need.dependent || n.part != need.part);
                continue;
            }
            let mut comment = None;
            if let Some(t) = self.tables.iter_mut().find(|t| Some(&*t.name) == relation) {
                let index = t
                    .indexes
                    .iter()
                    .find(|i| kind == "index" && i.name == *name);
                comment = index.and_then(|i| i.comment.clone());
                take_part(t, &need.part);
            } else if !self.objects.iter_mut().any(|o| {
                o.key == need.dependent && !o.after && cut_constraint(&mut o.sql, &need.sql)
            }) {
                continue;
            }
            needs.retain(|n| n.dependent != need.dependent || n.part != need.part);
            let object = |kind: &str, sql: String| DumpObject {
                kind: kind.to_owned(),
                name: name.clone(),
                sql,
                key: need.dependent.clone(),
                after: true,
            };
            written.push(object(kind, need.sql.clone()));
            if let Some(comment) = comment {
                let schema = relation.and_then(|r| r.rsplit_once('.').map(|(schema, _)| schema));
                let index = schema.map_or_else(|| ident(name), |s| format!("{s}.{}", ident(name)));
                let sql = format!(
                    "COMMENT ON INDEX {index} IS {}",
                    crate::render::quote::text(&comment)
                );
                written.push(object("comment", sql));
            }
        }
        self.objects.splice(0..0, written);
        self.dependencies = needs;
    }

    /// Key the objects by name, not by the number this database gave them, and keep only the
    /// dependencies between things in the dump: equal schemas make equal dumps.
    fn settle_keys(&mut self) {
        let mut names: HashMap<String, String> = self
            .tables
            .iter()
            .map(|t| &t.name)
            .chain(self.views.iter().map(|v| &v.name))
            .map(|name| (relation_key(name), relation_key(name)))
            .collect();
        for object in self.objects.iter_mut().filter(|o| !o.after) {
            let name = format!("{} {}", object.kind, object.name);
            names.insert(std::mem::replace(&mut object.key, name.clone()), name);
        }
        let mut needs: HashMap<&str, Vec<&str>> = HashMap::new();
        for need in &self.dependencies {
            needs.entry(&need.dependent).or_default().push(&need.needed);
        }
        let mut settled = Vec::new();
        for (key, name) in &names {
            // Through what the dump does not hold (a table left out by name) to what it does.
            let mut seen: HashSet<&str> = HashSet::from([key.as_str()]);
            let mut left = vec![key.as_str()];
            while let Some(at) = left.pop() {
                for needed in needs.get(at).into_iter().flatten() {
                    if !seen.insert(needed) {
                        continue;
                    }
                    match names.get(*needed) {
                        Some(needed) => settled.push(Need {
                            dependent: name.clone(),
                            needed: needed.clone(),
                            ..Need::default()
                        }),
                        None => left.push(needed),
                    }
                }
            }
        }
        settled.sort_by(|a, b| (&a.dependent, &a.needed).cmp(&(&b.dependent, &b.needed)));
        self.dependencies = settled;
    }

    /// Leave out the objects no dumped table or view needs (a dump of a few tables).
    fn drop_unneeded_objects(&mut self, part: Option<&str>) {
        let schema = part.map(|p| format!("{p}.")).unwrap_or_default();
        let mut wanted: Vec<String> = self
            .tables
            .iter()
            .map(|t| &t.name)
            .chain(self.views.iter().map(|v| &v.name))
            .map(|name| relation_key(&format!("{schema}{name}")))
            .collect();
        let mut kept: HashSet<String> = HashSet::new();
        while let Some(key) = wanted.pop() {
            if !kept.insert(key.clone()) {
                continue;
            }
            wanted.extend(
                self.dependencies
                    .iter()
                    .filter(|n| n.dependent == key)
                    .map(|n| n.needed.clone()),
            );
        }
        self.objects.retain(|o| kept.contains(&o.key));
    }

    /// Everything the dump creates, each thing after those it needs, and otherwise types,
    /// sequences and functions first, then the tables and the views by name.
    fn ordered(&self) -> Vec<Node> {
        let mut keys: HashMap<&str, usize> = HashMap::new();
        let mut nodes: Vec<(String, Node)> = Vec::new();
        let rank = |o: &DumpObject| match o.kind.as_str() {
            "function" | "procedure" | "aggregate" => 2,
            "sequence" => 1,
            _ => 0,
        };
        let mut first: Vec<usize> = (0..self.objects.len())
            .filter(|i| !self.objects[*i].after)
            .collect();
        first.sort_by_key(|i| rank(&self.objects[*i]));
        nodes.extend(
            first
                .into_iter()
                .map(|i| (self.objects[i].key.clone(), Node::Object(i))),
        );
        nodes.extend(
            self.tables
                .iter()
                .enumerate()
                .map(|(i, t)| (relation_key(&t.name), Node::Table(i))),
        );
        nodes.extend(
            self.views
                .iter()
                .enumerate()
                .map(|(i, v)| (relation_key(&v.name), Node::View(i))),
        );
        for (i, (key, _)) in nodes.iter().enumerate() {
            keys.insert(key, i);
        }
        let mut needs: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for need in &self.dependencies {
            if let (Some(d), Some(n)) = (
                keys.get(need.dependent.as_str()),
                keys.get(need.needed.as_str()),
            ) {
                needs[*d].push(*n);
            }
        }
        for list in &mut needs {
            list.sort_unstable();
        }
        // Depth first, without recursion: a node is written when all it needs is.
        let mut seen = vec![false; nodes.len()];
        let mut out = Vec::with_capacity(nodes.len());
        for start in 0..nodes.len() {
            let mut stack = vec![(start, 0)];
            while let Some((node, next)) = stack.pop() {
                if next == 0 {
                    if seen[node] {
                        continue;
                    }
                    seen[node] = true;
                }
                if let Some(needed) = needs[node].get(next) {
                    stack.push((node, next + 1));
                    stack.push((*needed, 0));
                } else {
                    out.push(nodes[node].1);
                }
            }
        }
        out
    }

    /// Write every name with `schema.` in front (a dump of several schemas).
    fn qualify(&mut self, schema: &str) {
        let q = |name: &mut String| {
            // `"a.b"` is one name.
            if !name.contains('.') || (name.starts_with('"') && !name.contains("\".")) {
                *name = format!("{schema}.{name}");
            }
        };
        // A column of an enum type of this schema is typed by the qualified name too.
        let local: Vec<String> = self
            .enums
            .iter()
            .map(|e| e.name.clone())
            .filter(|n| !n.contains('.') || n.starts_with('"'))
            .collect();
        for t in &mut self.tables {
            for c in &mut t.columns {
                let bare = unquote(&c.sql_type);
                if let Some(name) = local.iter().find(|n| **n == bare || **n == c.sql_type) {
                    c.sql_type = format!("{schema}.{name}");
                }
            }
            if let Some(parents) = t.options.as_mut().filter(|o| o.starts_with("INHERITS (")) {
                let names = parents["INHERITS (".len()..].trim_end_matches(')');
                let names: Vec<String> = names
                    .split(", ")
                    .map(|name| match crate::render::ddl::split_table_name(name) {
                        (None, _) => format!("{}.{name}", ident(schema)),
                        _ => name.to_owned(),
                    })
                    .collect();
                *parents = format!("INHERITS ({})", names.join(", "));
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
             // modify your database, and then regenerate this schema definition.\n\n",
        );
        let _ = write!(
            out,
            "use {}::migrate::prelude::*;\n\npub fn schema(s: &mut Schema) {{\n",
            self.crate_path
        );
        // Rails' `ActiveRecord::Schema[8.1]`: the release whose defaults the lines below leave out.
        let _ = writeln!(out, "    s.compat(Compat::{:?});", super::Compat::Current);
        if let Some(versions) = &self.versions {
            self.render_versions(versions, &mut out);
        }
        self.render_preamble(&mut out);
        let enum_names: Vec<String> = self.enums.iter().map(|e| e.name.clone()).collect();
        let nodes = self.ordered();
        let last_table = nodes.iter().rposition(|n| matches!(n, Node::Table(_)));
        let mut raw = String::new();
        let mut functions = false;
        for (i, node) in nodes.iter().enumerate() {
            match *node {
                Node::Object(o) => {
                    let object = &self.objects[o];
                    if !functions && matches!(object.kind.as_str(), "function" | "procedure") {
                        // A body may name a table that comes later.
                        out.push_str("    s.execute(\"SET LOCAL check_function_bodies = off\");\n");
                        functions = true;
                    }
                    let _ = writeln!(out, "    s.execute({});", rust_sql(&object.sql));
                    if !matches!(nodes.get(i + 1), Some(Node::Object(_))) {
                        out.push('\n');
                    }
                }
                // SQLite adds a key by building its table again, which it refuses for one that an
                // `execute()` above names: a table written as its statement comes after the keys.
                Node::Table(t) if self.is_verbatim(&self.tables[t]) => {
                    self.render_table(&self.tables[t], &enum_names, &mut raw);
                }
                Node::Table(t) => self.render_table(&self.tables[t], &enum_names, &mut out),
                Node::View(v) => {
                    let view = &self.views[v];
                    // `create_view` takes the name for one word, whatever it holds.
                    let name = quote_table(&view.name);
                    if name == ident(&view.name) {
                        // A materialized view is PostgreSQL's.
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
                    } else {
                        let kind = if view.materialized {
                            "MATERIALIZED VIEW"
                        } else {
                            "VIEW"
                        };
                        let sql =
                            format!("CREATE {kind} {} AS {}", quote_table(&view.name), view.sql);
                        let _ = writeln!(out, "    s.execute({});", rust_sql(&sql));
                    }
                }
            }
            if last_table == Some(i) {
                let mut keys = self.objects.iter().filter(|o| o.kind == KEY).peekable();
                let any = keys.peek().is_some();
                for key in keys {
                    let _ = writeln!(out, "    s.execute({});", rust_sql(&key.sql));
                }
                if any {
                    out.push('\n');
                }
                for table in self.tables.iter().filter(|t| !self.is_verbatim(t)) {
                    // Sorted, as Rails does: SQLite lists them in no lasting order.
                    let mut keys: Vec<String> =
                        table.foreign_keys.iter().map(render_foreign_key).collect();
                    keys.sort();
                    for key in keys {
                        let _ = writeln!(out, "    {key}");
                    }
                }
                if !raw.is_empty() && !out.ends_with("\n\n") {
                    out.push('\n');
                }
                out.push_str(&raw);
            }
        }
        // What is on a table or a view comes once all of them are there.
        for object in self.objects.iter().filter(|o| o.after && o.kind != KEY) {
            let _ = writeln!(out, "    s.execute({});", rust_sql(&object.sql));
        }
        // No blank line before the closing brace (rustfmt strips it from committed dumps).
        while out.ends_with("\n\n") {
            out.pop();
        }
        out.push_str("}\n");
        out
    }

    fn is_verbatim(&self, table: &DbTable) -> bool {
        self.sqlite
            .get(&table.name)
            .is_some_and(|t| !t.verbatim.is_empty())
    }

    /// Writes `s.versions([..])`, one version a line, so that two branches seldom touch the same.
    #[allow(clippy::unused_self, reason = "beside the other parts of `render`")]
    fn render_versions(&self, versions: &[i64], out: &mut String) {
        out.push_str("    // The migrations this schema holds.\n");
        if versions.is_empty() {
            out.push_str("    s.versions([]);\n\n");
            return;
        }
        out.push_str("    s.versions([\n");
        for version in versions {
            let _ = writeln!(out, "        {version},");
        }
        out.push_str("    ]);\n\n");
    }

    /// Writes the schemas, extensions, enums and virtual tables that come before the tables.
    fn render_preamble(&self, out: &mut String) {
        for schema in &self.schemas {
            let _ = writeln!(out, "    s.create_schema({});", rust_str(schema));
        }
        if !self.schemas.is_empty() {
            out.push('\n');
        }
        // The schema of an extension that is in none of the dumped ones.
        let mut homes: Vec<&str> = self
            .extensions
            .iter()
            .filter_map(|e| e.split_once('.').map(|(schema, _)| schema))
            .filter(|s| !matches!(*s, "public" | "pg_catalog"))
            .filter(|s| !self.schemas.iter().any(|known| known == s))
            .collect();
        homes.sort_unstable();
        homes.dedup();
        for schema in &homes {
            let _ = writeln!(
                out,
                "    s.create_schema_if_not_exists({});",
                rust_str(schema)
            );
        }
        if !homes.is_empty() {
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
            if e.values.is_empty() {
                let sql = format!("CREATE TYPE {} AS ENUM ()", quote_table(&e.name));
                let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
                continue;
            }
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
        let own = SqliteTable::default();
        let sqlite = self.sqlite.get(&table.name).unwrap_or(&own);
        if !sqlite.verbatim.is_empty() {
            if self.force_cascade {
                let drop = format!("DROP TABLE IF EXISTS {}", quote_table(&table.name));
                let _ = writeln!(out, "    s.execute({});", rust_str(&drop));
            }
            for sql in &sqlite.verbatim {
                let _ = writeln!(out, "    s.execute({});", rust_sql(sql));
            }
            out.push('\n');
            return;
        }
        let key = table.primary_key();
        let sole = key.len() == 1;
        let mut columns: Vec<DumpColumn> = table
            .columns
            .iter()
            .map(|c| lower_column(c, pg, sole, enums))
            .collect();
        for column in &mut columns {
            // A range literal names its types by path.
            if let (DumpType::Pg(_), Some(DumpDefault::Literal(v))) =
                (&column.ty, &mut column.default)
            {
                *v = v.replace("loco_orm::", &format!("{}::", self.crate_path));
            }
        }
        let text = self.table_text(table, sqlite);
        let call = if self.force_cascade {
            "create_table_force_cascade"
        } else {
            "create_table"
        };
        let _ = writeln!(out, "    s.{call}({}, |t| {{", rust_str(&table.name));
        if let Some(c) = table.comment.as_deref().filter(|c| !c.trim().is_empty()) {
            let _ = writeln!(out, "        t.comment({});", rust_str(c));
        }
        // `create_table` writes no parentheses around nothing, which PostgreSQL wants.
        let options = table.options.as_deref();
        let options = match (columns.is_empty(), table.checks.iter().any(|c| c.validated)) {
            (true, false) => Some(format!("() {}", options.unwrap_or_default())),
            (true, true) => Some(options.unwrap_or_default().to_owned()),
            (false, _) => options.map(str::to_owned),
        };
        if let Some(o) = options {
            let _ = writeln!(out, "        t.options({});", rust_str(o.trim_end()));
        }
        for column in &columns {
            let line = column.render(
                sole,
                self.datetime_type == super::DatetimeType::Timestamptz,
                &text,
            );
            if !line.is_empty() {
                let _ = writeln!(out, "        {line}");
            }
        }
        if key.len() > 1 {
            let keys: Vec<String> = key.iter().map(|k| (*k).to_owned()).collect();
            let _ = writeln!(out, "        t.primary_key({});", list_array(&keys));
        }
        let mut indexes: Vec<(&str, String)> = table
            .indexes
            .iter()
            .map(|i| (i.name.as_str(), render_index(i)))
            .collect();
        indexes.extend(text.unique_indexes.iter().map(|(name, columns)| {
            let call = format!(
                "t.index({}).name({}).unique();",
                list(columns),
                rust_str(name)
            );
            (name.as_str(), call)
        }));
        // Of two equal indexes PostgreSQL attaches the older one.
        indexes.sort_by_key(|(name, _)| (!self.attached.contains(*name), *name));
        for (_, index) in &indexes {
            let _ = writeln!(out, "        {index}");
        }
        for (i, check) in table
            .checks
            .iter()
            .enumerate()
            .filter(|(i, c)| c.validated && !text.inline_checks.contains(i))
        {
            let _ = writeln!(
                out,
                "        t.check_constraint({}, {});",
                rust_str(&check_name(i, check)),
                rust_str(&check.expression)
            );
        }
        out.push_str("    });\n");
        render_after_table(table, &columns, &text, out);
        out.push('\n');
    }

    /// What the rendering of `table`'s columns has to know of the rest of it.
    fn table_text<'a>(&self, table: &'a DbTable, sqlite: &'a SqliteTable) -> TableText<'a> {
        let mut text = TableText {
            dialect: self.dialect,
            uniques: HashSet::new(),
            unique_indexes: Vec::new(),
            column_checks: HashMap::new(),
            inline_checks: HashSet::new(),
        };
        let plain = |name: &str| takes_options(table, name);
        for (i, column) in &sqlite.column_checks {
            let Some(check) = table.checks.get(*i).filter(|_| plain(column)) else {
                continue;
            };
            text.inline_checks.insert(*i);
            text.column_checks
                .entry(column)
                .or_default()
                .push(&check.expression);
        }
        for columns in &sqlite.uniques {
            if let [one] = columns.as_slice()
                && plain(one)
            {
                text.uniques.insert(one);
                continue;
            }
            let mut name = format!(
                "index_{}_on_{}",
                unquote(&table.name),
                columns.join("_and_")
            );
            while table.indexes.iter().any(|i| i.name == name)
                || text.unique_indexes.iter().any(|(n, _)| *n == name)
            {
                name.push_str("_unique");
            }
            text.unique_indexes.push((name, columns));
        }
        text
    }
}

/// Whether the column is written with options: `t.id()` takes none.
fn takes_options(table: &DbTable, name: &str) -> bool {
    let one_key = table.primary_key().len() == 1;
    table
        .columns
        .iter()
        .any(|c| c.name == name && !(c.primary_key && c.identity && one_key))
}

/// One thing the dump creates, by its place in the list it is in.
#[derive(Clone, Copy)]
enum Node {
    Object(usize),
    Table(usize),
    View(usize),
}

/// What a column's line says beyond the column itself.
struct TableText<'a> {
    dialect: Dialect,
    /// Columns with a `UNIQUE` of their own.
    uniques: HashSet<&'a String>,
    /// The other `UNIQUE` constraints, as unique indexes.
    unique_indexes: Vec<(String, &'a Vec<String>)>,
    column_checks: HashMap<&'a str, Vec<&'a str>>,
    /// The checks in `column_checks`, by index.
    inline_checks: HashSet<usize>,
}

impl TableText<'_> {
    /// The column is written after the table, as an `ALTER TABLE .. ADD COLUMN`. PostgreSQL has
    /// none: `t.composite` names any of its types, which keeps the column in its place.
    fn added_later(&self, column: &DumpColumn) -> bool {
        matches!(column.ty, DumpType::Other(_)) && self.dialect != Dialect::Postgres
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
fn render_after_table(
    table: &DbTable,
    columns: &[DumpColumn],
    text: &TableText<'_>,
    out: &mut String,
) {
    let name = quote_table(&table.name);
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
    for column in columns.iter().filter(|c| text.added_later(c)) {
        if let DumpType::Other(ty) = &column.ty {
            let mut sql = format!("ALTER TABLE {name} ADD COLUMN {} {ty}", ident(&column.name));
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
        let sql = format!(
            "ALTER TABLE {name} ADD CONSTRAINT {} UNIQUE{} ({}){}",
            ident(&u.name),
            if u.nulls_not_distinct {
                " NULLS NOT DISTINCT"
            } else {
                ""
            },
            crate::render::quote::ident_list(&u.columns),
            deferral(u.deferrable, u.initially_deferred)
        );
        let _ = writeln!(out, "    s.execute({});", rust_str(&sql));
    }
    for e in &table.exclusions {
        let mut sql = format!(
            "ALTER TABLE {name} ADD CONSTRAINT {} EXCLUDE USING {} ({})",
            ident(&e.name),
            e.using,
            e.expression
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
