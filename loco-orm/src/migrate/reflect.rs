//! Runtime schema reflection: what the database says a table looks like,
//! as typed values. `db.schema().columns("posts")` is Rails' `connection.columns`.
//!
//! This is for migrations, tests and tooling that look at a table the program did not
//! declare. It is never the source of a model's structure (that is the `#[model]`
//! struct); table and column names are therefore plain strings here, the one place
//! they are. The catalog SQL lives in `render::reflect`, the rows come back through
//! the executor like any other statement. The schema dump (`migrate::dump`) reads through
//! the same statements and the same types.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use loco_orm_macros::boxed;

use crate::ast::Statement;
use crate::driver::Row;
use crate::error::{Dialect, Error, Result};
use crate::exec::{Erased, Executor};
use crate::model::{Column, Model};
use crate::raw::quoting::QualifiedName;
use crate::render::reflect::{statement, Reflect as Read};
use crate::types::{Bind, LogicalType};

/// A primary key's column and the sequence behind it, if it has one (Rails' `pk_and_sequence_for`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PkSequence {
    /// The key column.
    pub column: String,
    /// The sequence, with its schema; `None` for a key the database fills with a UUID.
    pub sequence: Option<QualifiedName>,
}

/// A column's type, as the database reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DbColumnType {
    /// `smallint` / `int2` (Rails `:integer, limit: 2`).
    SmallInt,
    /// `integer` / `int4` (Rails `:integer`).
    Integer,
    /// `bigint` / `int8` (Rails `:bigint`).
    BigInt,
    /// `real` / `float4` (Rails `:float`).
    Real,
    /// `double precision` / `float8` (Rails `:float`).
    Double,
    /// `numeric` / `decimal`; `precision` and `scale` carry its digits (Rails `:decimal`).
    Numeric,
    /// `varchar(n)` / `character varying`.
    Varchar,
    /// `text` / `clob` (Rails `:text`).
    LongText,
    /// `boolean` (Rails `:boolean`).
    Boolean,
    /// `date` (Rails `:date`).
    Day,
    /// `time` without a zone (Rails `:time`); `precision` carries its fractional digits.
    TimeOfDay,
    /// `timestamp` / `datetime`, without a zone.
    Moment,
    /// `timestamptz`.
    MomentTz,
    /// `bytea` / `blob` (Rails `:binary`).
    Blob,
    /// `uuid` (Rails `:uuid`).
    Guid,
    /// `json` (Rails `:json`).
    JsonPlain,
    /// `jsonb` (Rails `:jsonb`).
    JsonBinary,
    /// Anything else; `DbColumn::sql_type` has the declared text.
    Other,
}

/// A PostgreSQL-only column type the typed API has a value type for: what
/// [`DbColumn::pg_kind`] reports for a column whose [`DbColumnType`] is `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PgKind {
    /// `point`.
    Point,
    /// `line`.
    Line,
    /// `lseg` (a line segment).
    LSeg,
    /// `box`.
    Box,
    /// `path`.
    Path,
    /// `polygon`.
    Polygon,
    /// `circle`.
    Circle,
    /// `money` (fixed-point, scale 2).
    Money,
    /// `interval`.
    Interval,
    /// `inet` (a host address with an optional netmask).
    Inet,
    /// `cidr` (a network address).
    Cidr,
    /// `macaddr`.
    MacAddr,
    /// `hstore` (the `hstore` extension's key-value type).
    Hstore,
    /// `citext` (the `citext` extension's case-insensitive text).
    Citext,
    /// `bit(n)`.
    Bit,
    /// `bit varying(n)`.
    VarBit,
    /// `int4range`.
    Int4Range,
    /// `int8range`.
    Int8Range,
    /// `numrange`.
    NumRange,
    /// `tsrange` (timestamps without a zone).
    TsRange,
    /// `tstzrange` (timestamps with a zone).
    TsTzRange,
    /// `daterange`.
    DateRange,
}

impl PgKind {
    /// The kind a declared type text names (`int4range`, `character varying` is none).
    #[must_use]
    pub fn parse(sql_type: &str) -> Option<Self> {
        let lower = sql_type.trim().to_ascii_lowercase();
        let base = lower.trim_end_matches("[]");
        let head = base.split('(').next().unwrap_or(base).trim();
        let head = head.rsplit('.').next().unwrap_or(head).trim_matches('"');
        Self::parse_geometric(head)
            .or_else(|| Self::parse_scalar(head))
            .or_else(|| Self::parse_range(head))
    }

    /// The geometric kind a bare type name names.
    fn parse_geometric(head: &str) -> Option<Self> {
        Some(match head {
            "point" => Self::Point,
            "line" => Self::Line,
            "lseg" => Self::LSeg,
            "box" => Self::Box,
            "path" => Self::Path,
            "polygon" => Self::Polygon,
            "circle" => Self::Circle,
            _ => return None,
        })
    }

    /// The money, interval, network, text-extension or bit kind a bare type name names.
    fn parse_scalar(head: &str) -> Option<Self> {
        Some(match head {
            "money" => Self::Money,
            "interval" => Self::Interval,
            "inet" => Self::Inet,
            "cidr" => Self::Cidr,
            "macaddr" => Self::MacAddr,
            "hstore" => Self::Hstore,
            "citext" => Self::Citext,
            "bit" => Self::Bit,
            "bit varying" | "varbit" => Self::VarBit,
            _ => return None,
        })
    }

    /// The range kind a bare type name names.
    fn parse_range(head: &str) -> Option<Self> {
        Some(match head {
            "int4range" => Self::Int4Range,
            "int8range" => Self::Int8Range,
            "numrange" => Self::NumRange,
            "tsrange" => Self::TsRange,
            "tstzrange" => Self::TsTzRange,
            "daterange" => Self::DateRange,
            _ => return None,
        })
    }
}

/// A column default: a literal, or an expression the database evaluates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbDefault {
    /// `'hello'`, `0`, `true`: the value without quotes or a cast.
    Literal(String),
    /// `now()`, `CURRENT_TIMESTAMP`, `nextval(..)`.
    Expression(String),
}

/// One column of a table or view, in table order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct DbColumn {
    /// The column name.
    pub name: String,
    /// The declared type text, as the database prints it (`character varying(255)`).
    pub sql_type: String,
    /// The type family the declared text was mapped to (Rails' column `type`).
    pub ty: DbColumnType,
    /// `integer[]` and friends (PostgreSQL).
    pub array: bool,
    /// The column accepts NULL; `false` is Rails `null: false`.
    pub null: bool,
    /// The column's database default (Rails `default:`); `None` when it has none.
    pub default: Option<DbDefault>,
    /// Rails' `column.limit`: the `n` of `varchar(n)` or `bit(n)`. On PostgreSQL also the width of a number:
    /// 2, 4 and 8 (bytes) for `smallint`, `integer` and `bigint`, 24 (bits) for `real`. `None` when the type has none.
    pub limit: Option<u32>,
    /// A decimal's total digits, or a timestamp's fractional digits.
    pub precision: Option<u32>,
    /// A decimal's digits after the point (Rails `scale:`); `None` when the type has none.
    pub scale: Option<u32>,
    /// Part of the primary key.
    pub primary_key: bool,
    /// An identity / serial / rowid-alias column.
    pub auto_increment: bool,
    /// The column comment (Rails `comment:`); `None` when it has none.
    pub comment: Option<String>,
    /// The column's collation when it is not the type's default (`"C"`, `NOCASE`, `en_US`).
    pub collation: Option<String>,
    /// A generated column's expression (PostgreSQL). SQLite's pragmas do not report it,
    /// so a generated SQLite column is `Some("")`.
    pub generated: Option<String>,
    /// The generated column is `VIRTUAL` (computed on read), not stored.
    pub generated_virtual: bool,
    /// The database fills the column: PostgreSQL identity or `serial`, SQLite `AUTOINCREMENT`.
    /// The dump writes `t.id()` for it. Not `auto_increment`, which is Rails' flag and also
    /// true for a SQLite `INTEGER PRIMARY KEY` that is only a rowid alias.
    pub identity: bool,
    /// A `serial`/`bigserial` column: its default is `nextval(..)`. An `IDENTITY` column is
    /// `identity` but not `serial`.
    pub serial: bool,
    /// The catalog's own text of the default, before it is read into `default`.
    pub default_sql: Option<String>,
    /// The base type of a domain (PostgreSQL); `sql_type` is then the domain's name. `None` for every other type.
    pub domain_base: Option<String>,
}

impl DbColumn {
    /// Rails `column.sql_type`: the declared type without the array suffix
    /// (`character varying(255)` for a `varchar(255)[]`; [`array`](Self::array) says it is one).
    #[must_use]
    pub fn rails_sql_type(&self) -> &str {
        self.sql_type.strip_suffix("[]").unwrap_or(&self.sql_type)
    }

    /// Rails' `column.type`: the symbol the adapter's type map gives the declared type (`:string`, `:interval`, `:oid`,
    /// `:binary`, ..); a type the map does not know is its own name (`:mood` for an enum is `:enum` when
    /// `DbColumn::enum_type` says so, which this method cannot tell: it returns the type's name).
    #[must_use]
    pub fn rails_type(&self) -> String {
        rails_type_of(self.rails_sql_type())
    }

    /// Which PostgreSQL-only type this column is (`point`, `inet`, `int4range`, `hstore`, ..),
    /// `None` for every other type; [`array`](Self::array) says whether it is an array of it.
    #[must_use]
    pub fn pg_kind(&self) -> Option<PgKind> {
        PgKind::parse(&self.sql_type)
    }

    /// The default as Rails' `column.default`: the literal's text, `None` for no default
    /// or for an expression.
    #[must_use]
    pub fn default_text(&self) -> Option<&str> {
        match &self.default {
            Some(DbDefault::Literal(s)) => Some(s),
            _ => None,
        }
    }

    /// The default expression's text, when it is one (`now()`).
    #[must_use]
    pub fn default_expression(&self) -> Option<&str> {
        match &self.default {
            Some(DbDefault::Expression(s)) => Some(s),
            _ => None,
        }
    }

    /// [`default_text`](Self::default_text) for a new record: bytes, which text cannot hold, are a NUL and their hex.
    pub(crate) fn default_value(&self) -> Option<String> {
        let raw = peel_casts(self.default_sql.as_deref()?.trim());
        let hex = hex_literal(raw, matches!(self.ty, DbColumnType::Blob));
        match hex {
            Some(hex) => Some(format!("\0{hex}")),
            None => self.default_text().map(str::to_owned),
        }
    }

    /// Rails' `column.default_function` (PostgreSQL): the catalog's default text when the column has no literal default
    /// and the text looks like a function call, a `(..)::type` cast, `CURRENT_DATE` or `CURRENT_TIMESTAMP`
    /// (`%r{\w+\(.*\)|\(.*\)::\w+|CURRENT_DATE|CURRENT_TIMESTAMP}`). Any other expression
    /// (`(4 + 4) * 2 / 4`) is neither a default nor a default function.
    #[must_use]
    pub fn default_function(&self) -> Option<&str> {
        let text = self.default_sql.as_deref()?;
        if self.default_text().is_some() {
            return None;
        }
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let call = text.char_indices().any(|(i, c)| {
            c == '(' && text[..i].chars().next_back().is_some_and(word) && text[i..].contains(')')
        });
        let cast = text.char_indices().any(|(i, c)| {
            c == '('
                && text[i..]
                    .match_indices(")::")
                    .any(|(j, _)| text[i + j + 3..].chars().next().is_some_and(word))
        });
        (call || cast || text.contains("CURRENT_DATE") || text.contains("CURRENT_TIMESTAMP"))
            .then_some(text)
    }

    /// A boolean column's literal default.
    #[must_use]
    pub fn default_bool(&self) -> Option<bool> {
        self.default_text()
            .map(|d| matches!(d.to_ascii_lowercase().as_str(), "1" | "t" | "true"))
    }
}

/// One index (the primary key's is not listed), columns in key order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbIndex {
    /// The index name.
    pub name: String,
    /// The table the index is on.
    pub table: String,
    /// Plain columns; an expression key is listed in `expressions` instead.
    pub columns: Vec<String>,
    /// Expression keys, as the database prints them.
    pub expressions: Vec<String>,
    /// A unique index (Rails `unique: true`).
    pub unique: bool,
    /// The predicate of a partial index.
    pub where_clause: Option<String>,
    /// The index comment (Rails `comment:`); `None` when it has none.
    pub comment: Option<String>,
    /// The access method when it is not `btree` (PostgreSQL).
    pub using: Option<String>,
    /// The plain columns that sort descending.
    pub desc: Vec<String>,
    /// Columns whose order carries a non-default `NULLS` placement, as Rails writes it
    /// (`order: { name: "NULLS FIRST" }`, `"DESC NULLS LAST"`); such a column is not in `desc`.
    pub order: Vec<(String, String)>,
    /// Non-default operator classes by column (PostgreSQL).
    pub opclass: Vec<(String, String)>,
    /// `UNIQUE NULLS NOT DISTINCT` (PostgreSQL 15+).
    pub nulls_not_distinct: bool,
    /// `INCLUDE (..)` columns, stored without being part of the key (PostgreSQL 11+).
    pub include: Vec<String>,
    /// `pg_index.indisvalid`: false for the leftover of a failed `CREATE INDEX CONCURRENTLY`.
    /// Always true on SQLite.
    pub valid: bool,
}

/// A SQLite virtual table: `CREATE VIRTUAL TABLE name USING module(values)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbVirtualTable {
    /// The virtual table's name.
    pub name: String,
    /// The module after `USING` (`fts5`, `rtree`).
    pub module: String,
    /// The module's arguments, as written.
    pub values: Vec<String>,
}

impl DbVirtualTable {
    /// The table a `CREATE VIRTUAL TABLE name USING module(args)` statement defines (SQLite's
    /// `VIRTUAL_TABLE_REGEX`); `module(` with nothing inside has no values.
    #[must_use]
    pub fn parse(name: &str, sql: &str) -> Option<Self> {
        parse_virtual_table(name, sql)
    }
}

/// A view read back: the name and the `SELECT` it is defined by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbView {
    /// The view's name.
    pub name: String,
    /// The defining query, without a trailing `;`.
    pub sql: String,
    /// A PostgreSQL materialized view (`CREATE MATERIALIZED VIEW`).
    pub materialized: bool,
}

/// The query of a SQLite view, whose `CREATE VIEW "name" [(a, b)] AS SELECT ..` is kept as written.
/// A column list names the query's columns, so it becomes a `WITH "name" (a, b) AS (..)` around it.
fn view_select(sql: &str) -> String {
    let sql = strip_comments(sql);
    let sql = sql.trim().trim_end_matches(';').trim_end();
    // `CREATE [TEMP] VIEW [IF NOT EXISTS] [main.]name`
    let mut rest = sql;
    loop {
        let (word, after) = first_word(rest);
        if word.is_empty() {
            return sql.to_owned();
        }
        rest = after;
        if word.eq_ignore_ascii_case("view") {
            break;
        }
    }
    if let Some(after) = ["if", "not", "exists"].iter().try_fold(rest, |rest, word| {
        let (first, after) = first_word(rest);
        first.eq_ignore_ascii_case(word).then_some(after)
    }) {
        rest = after;
    }
    // The name ends at `AS` or at a column list.
    let (name, columns, query) = loop {
        let (word, after) = view_name_part(rest);
        if word.is_empty() {
            return sql.to_owned();
        }
        let after = after.trim_start();
        if let Some(next) = after.strip_prefix('.') {
            rest = next;
            continue;
        }
        let (columns, after) = match balanced_group(after) {
            Some((columns, after)) => (Some(columns), after),
            None => (None, after),
        };
        let (keyword, query) = first_word(after);
        if keyword.eq_ignore_ascii_case("as") {
            break (word, columns, query.trim().to_owned());
        }
        // `AS(SELECT ..)`, without a space.
        break (
            word,
            columns,
            after
                .trim_start()
                .get(2..)
                .unwrap_or_default()
                .trim()
                .to_owned(),
        );
    };
    match columns {
        Some(columns) => format!("WITH {name} ({columns}) AS ({query}) SELECT * FROM {name}"),
        None => query,
    }
}

/// One part of a view's name (`main`, `"my view"`) and what follows it.
fn view_name_part(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    if text.starts_with(['"', '`', '[']) {
        return first_word(text);
    }
    let end = text
        .find(|c: char| c.is_whitespace() || matches!(c, '(' | '.'))
        .unwrap_or(text.len());
    text.split_at(end)
}

/// `sql` without its comments (`-- ..` and `/* .. */`), a space in their place.
pub(super) fn strip_comments(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut quote: Option<char> = None;
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c, chars.peek()) {
            (Some(q), _, _) => {
                if c == q {
                    quote = None;
                }
                out.push(c);
            }
            (None, '-', Some('-')) => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                out.push(' ');
            }
            (None, '/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            (None, _, _) => {
                if matches!(c, '\'' | '"' | '`') {
                    quote = Some(c);
                } else if c == '[' {
                    quote = Some(']');
                }
                out.push(c);
            }
        }
    }
    out
}

/// `CREATE VIRTUAL TABLE "name" USING fts5(a, b UNINDEXED)` read back.
fn parse_virtual_table(name: &str, sql: &str) -> Option<DbVirtualTable> {
    let (_, rest) = sql.split_once(" USING ")?;
    let (module, args) = rest.split_once('(')?;
    let args = args.trim_end().strip_suffix(')')?;
    let (mut values, mut current, mut quote, mut depth) = (Vec::new(), String::new(), None, 0_u32);
    for c in args.chars() {
        match (c, quote) {
            ('\'' | '"', None) => {
                quote = Some(c);
                current.push(c);
            }
            (q, Some(open)) if q == open => {
                quote = None;
                current.push(c);
            }
            ('(', None) => {
                depth += 1;
                current.push(c);
            }
            (')', None) => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            (',', None) if depth == 0 => {
                values.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        values.push(current.trim().to_owned());
    }
    Some(DbVirtualTable {
        name: name.to_owned(),
        module: module.trim().to_owned(),
        values,
    })
}

/// What a foreign key does when the referenced row changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbAction {
    /// `NO ACTION`, the database default; the dump writes no option for it.
    NoAction,
    /// `RESTRICT` (Rails `:restrict`).
    Restrict,
    /// `CASCADE` (Rails `:cascade`).
    Cascade,
    /// `SET NULL` (Rails `:nullify`).
    SetNull,
    /// `SET DEFAULT`.
    SetDefault,
}

/// One foreign key. A composite key has several `columns`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbForeignKey {
    /// `None` on SQLite when the key is anonymous.
    pub name: Option<String>,
    /// The referencing table, the one holding the key's columns.
    pub from_table: String,
    /// The referenced table (Rails `to_table`).
    pub to_table: String,
    /// The referencing columns, in key order (Rails `column:`).
    pub columns: Vec<String>,
    /// The referenced columns, in key order (Rails `primary_key:`).
    pub primary_keys: Vec<String>,
    /// What happens to referencing rows when the referenced row is deleted (Rails `on_delete:`).
    pub on_delete: DbAction,
    /// What happens when the referenced key is updated (Rails `on_update:`).
    pub on_update: DbAction,
    /// `DEFERRABLE` (Rails `deferrable:`).
    pub deferrable: bool,
    /// `INITIALLY DEFERRED` (Rails `deferrable: :deferred`); otherwise checked immediately.
    pub initially_deferred: bool,
    /// `false` for a key added `NOT VALID` (PostgreSQL).
    pub validated: bool,
}

impl DbForeignKey {
    /// The single column of a one-column key.
    #[must_use]
    pub fn column(&self) -> &str {
        self.columns.first().map_or("", String::as_str)
    }
}

/// One `CHECK` constraint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbCheck {
    /// The constraint name; `None` when the database reports none.
    pub name: Option<String>,
    /// The table the constraint is on.
    pub table: String,
    /// The expression without the outer parentheses.
    pub expression: String,
    /// `false` for a check added `NOT VALID` (PostgreSQL; Rails `validate: false`).
    pub validated: bool,
}

/// One `UNIQUE` constraint (PostgreSQL; SQLite's are indexes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbUnique {
    /// The constraint name.
    pub name: String,
    /// The table the constraint is on.
    pub table: String,
    /// The constrained columns, in constraint order.
    pub columns: Vec<String>,
    /// `DEFERRABLE` (Rails `deferrable:`).
    pub deferrable: bool,
    /// `INITIALLY DEFERRED` (Rails `deferrable: :deferred`); otherwise checked immediately.
    pub initially_deferred: bool,
    /// `UNIQUE NULLS NOT DISTINCT` (PostgreSQL 15+): a null is equal to another null.
    pub nulls_not_distinct: bool,
}

/// One exclusion constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbExclusion {
    /// The constraint name.
    pub name: String,
    /// The table the constraint is on.
    pub table: String,
    /// `daterange(a, b) WITH &&`.
    pub expression: String,
    /// The constraint's `WHERE` predicate (Rails `where:`); `None` when it has none.
    pub where_clause: Option<String>,
    /// The access method (`gist`).
    pub using: String,
    /// `DEFERRABLE` (Rails `deferrable:`).
    pub deferrable: bool,
    /// `INITIALLY DEFERRED` (Rails `deferrable: :deferred`); otherwise checked immediately.
    pub initially_deferred: bool,
}

/// A PostgreSQL enum type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbEnum {
    /// The enum type's name.
    pub name: String,
    /// The labels in declaration order.
    pub values: Vec<String>,
}

/// One table with everything the catalog says about it: what `db.schema().table(name)`
/// returns and what the schema dump is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbTable {
    /// The table name.
    pub name: String,
    /// The table comment (Rails `comment:`); `None` when it has none.
    pub comment: Option<String>,
    /// PostgreSQL: `PARTITION BY LIST (kind)` or `INHERITS (a, b)`, as Rails' `table_options` dumps it.
    pub options: Option<String>,
    /// The columns in table order.
    pub columns: Vec<DbColumn>,
    /// The indexes in name order; the primary key's is not listed.
    pub indexes: Vec<DbIndex>,
    /// In constraint order (SQLite: oldest first, as the dump lists them).
    pub foreign_keys: Vec<DbForeignKey>,
    /// `CHECK` constraints (Rails `t.check_constraint`).
    pub checks: Vec<DbCheck>,
    /// `UNIQUE` constraints (PostgreSQL; Rails `t.unique_constraint`).
    pub uniques: Vec<DbUnique>,
    /// Exclusion constraints (PostgreSQL; Rails `t.exclusion_constraint`).
    pub exclusions: Vec<DbExclusion>,
    /// The primary key columns in key order (a composite key need not follow column order).
    pub key_order: Vec<String>,
}

impl DbTable {
    /// The primary key columns, in key order (column order when the key order is unknown).
    #[must_use]
    pub fn primary_key(&self) -> Vec<&str> {
        if !self.key_order.is_empty() {
            return self.key_order.iter().map(String::as_str).collect();
        }
        self.columns
            .iter()
            .filter(|c| c.primary_key)
            .map(|c| c.name.as_str())
            .collect()
    }
}

/// The reader behind `db.schema()`.
pub struct SchemaReader<'e> {
    exec: Erased<'e>,
    /// The reads are the library's own (`Statement::internal`), not the caller's.
    internal: bool,
}

/// `db.schema()` on any executor: a pool, a transaction, a connection.
pub trait Reflect: Executor + Sized {
    /// Read the live schema.
    fn schema(&self) -> SchemaReader<'_> {
        SchemaReader {
            exec: Erased::new(self),
            internal: false,
        }
    }
}

impl<E: Executor> Reflect for E {}

impl<'e> SchemaReader<'e> {
    /// Rails `serialize :attr` over a column the database already types as JSON or an array raises
    /// `ColumnNotSerializableError` when the class is used. A `Coded<C>` field is a text column read through a
    /// coder, so this checks every coded column of `M` against the table: one that is `json`, `jsonb` or an array
    /// there is refused.
    ///
    /// # Errors
    /// `Error::Configuration` naming the column, and any error of reading the schema.
    pub async fn check_coded_columns<M: crate::model::Model>(&self) -> Result<()> {
        for column in M::COLUMNS.iter().filter(|c| c.inspect.is_some()) {
            let Some(db) = self.column(M::TABLE, column.name).await? else {
                continue;
            };
            if matches!(db.ty, DbColumnType::JsonPlain | DbColumnType::JsonBinary) || db.array {
                return Err(Error::Configuration(format!(
                    "ColumnNotSerializableError: Column `{}` of type {} does not support `serialize` feature. Usually it means that you are trying to use `serialize` on a column that already implements serialization natively.",
                    column.name, db.sql_type
                )));
            }
        }
        Ok(())
    }

    /// A reader whose statements are internal: not reported to `on_statement` hooks, as
    /// Rails leaves `SCHEMA` statements out of its query counts (the schema cache read
    /// behind a uniqueness validation). Query logs still comment them, as Rails does.
    pub(crate) const fn internal(exec: Erased<'e>) -> Self {
        Self {
            exec,
            internal: true,
        }
    }
}

/// Rails' SQLite `data_source_sql` for base tables, optionally of the one named `table`.
fn sqlite_table_list(table: Option<&str>) -> String {
    let name = table.map_or_else(String::new, |t| {
        format!(
            " AND name = {}",
            crate::render::quote::text(&sqlite_name(t))
        )
    });
    format!(
        "SELECT name FROM pragma_table_list WHERE schema <> 'temp' AND name NOT IN ('sqlite_sequence', 'sqlite_schema'){name} AND type IN ('table')"
    )
}

/// The table filter of a PostgreSQL catalog statement: `schema."t.u"` as the schema, U+001F and the
/// table, and `"t.u"`, which names no schema, as `t.u`.
fn catalog_name(name: &str) -> String {
    match crate::render::ddl::split_table_name(name) {
        (Some(schema), table) => format!("{schema}\u{1f}{table}"),
        (None, table) => table,
    }
}

/// The name SQLite's catalog has for a table: `"t.u"` without its quotes.
fn sqlite_name(name: &str) -> String {
    if !name.contains('"') {
        return name.to_owned();
    }
    match crate::render::ddl::split_table_name(name) {
        (Some(schema), table) => format!("{schema}.{table}"),
        (None, table) => table,
    }
}

fn text(s: &str) -> Bind {
    Bind::Text(s.to_owned())
}

fn st(r: &Row, i: usize) -> Result<String> {
    Ok(r.get_string(i)?.unwrap_or_default())
}

fn flag(r: &Row, i: usize) -> Result<bool> {
    Ok(r.get_i64(i)?.unwrap_or(0) != 0)
}

/// One PostgreSQL column row of `load_columns`, with the table it belongs to.
fn pg_column(r: &Row, table: String) -> Result<(String, DbColumn)> {
    let identity = st(r, 5)?;
    let default = r.get_string(4)?;
    let draws_sequence = default
        .as_deref()
        .is_some_and(|d| d.starts_with("nextval("));
    let serial = default
        .as_deref()
        .is_some_and(|d| is_serial_default(&table, &st(r, 1).unwrap_or_default(), d));
    let mut c = pg_declared_column(r, default.as_deref())?;
    c.default_sql.clone_from(&default);
    c.auto_increment = !identity.is_empty()
        || c.default_expression()
            .is_some_and(|e| e.starts_with("nextval("));
    c.identity = !identity.is_empty() || draws_sequence;
    c.serial = serial && identity.is_empty();
    let kind = st(r, 6)?;
    if !kind.is_empty() {
        c.generated = Some(default.unwrap_or_default());
        c.generated_virtual = kind == "v";
    }
    if !identity.is_empty() {
        c.default = None;
    }
    Ok((table, c))
}

/// The PostgreSQL column a row declares (type, comment, key, collation), a domain read as its base type.
fn pg_declared_column(r: &Row, default: Option<&str>) -> Result<DbColumn> {
    let mut c = column_of(
        st(r, 1)?,
        &st(r, 2)?,
        r.get_i64(3)?.unwrap_or(0) == 0,
        default,
    );
    c.limit = c.limit.or_else(|| pg_limit(&c.sql_type));
    c.comment = r.get_string(7)?.filter(|s| !s.trim().is_empty());
    c.primary_key = r.get_bool(8)?.unwrap_or(false);
    c.collation = r.get_string(9)?;
    // A domain reads as its base type (`custom_money` is a decimal, Rails
    // `domain_test#test_column`) and keeps its own name as `sql_type`.
    if let Some(base) = r.get_string(10)? {
        let b = column_of(c.name.clone(), &base, c.null, None);
        let limit = b.limit.or_else(|| pg_limit(&base));
        (c.ty, c.limit, c.precision, c.scale) = (b.ty, limit, b.precision, b.scale);
        c.array = b.array;
        c.domain_base = Some(base);
    }
    Ok(c)
}

/// One SQLite column row of `load_columns`; `None` for a hidden column of a virtual table.
fn sqlite_column(r: &Row, table: String) -> Result<Option<(String, DbColumn)>> {
    let hidden = r.get_i64(6)?.unwrap_or(0);
    if hidden == 1 {
        return Ok(None); // a hidden column of a virtual table
    }
    let mut c = column_of(
        st(r, 1)?,
        &st(r, 2)?,
        r.get_i64(3)?.unwrap_or(0) == 0,
        r.get_string(4)?.as_deref(),
    );
    c.default_sql = r.get_string(4)?;
    sqlite_key_and_generated(r, &mut c, hidden)?;
    c.collation = r
        .get_string(8)?
        .and_then(|sql| sqlite_collation(&sql, &c.name));
    Ok(Some((table, c)))
}

/// Sets a SQLite column's key, auto-increment, identity and generated flags from its row.
fn sqlite_key_and_generated(r: &Row, c: &mut DbColumn, hidden: i64) -> Result<()> {
    c.primary_key = r.get_i64(5)?.unwrap_or(0) > 0;
    c.auto_increment = c.primary_key
        && r.get_i64(7)?.unwrap_or(0) == 1
        && c.sql_type.eq_ignore_ascii_case("integer");
    c.identity = c.primary_key
        && r.get_string(8)?
            .is_some_and(|sql| sql.to_ascii_uppercase().contains("AUTOINCREMENT"));
    if hidden >= 2 {
        let sql = r.get_string(8)?.unwrap_or_default();
        c.generated = Some(sqlite_generated_expr(&sql, &c.name).unwrap_or_default());
        c.generated_virtual = hidden == 2;
    }
    Ok(())
}

/// One PostgreSQL index row; `None` when the index was dropped mid-statement (NULL definition).
fn pg_index(r: &Row) -> Result<Option<DbIndex>> {
    let Some(parts) =
        (r.get_array_opt_string(5)?.unwrap_or_default().into_iter()).collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    let flags: Vec<i32> = st(r, 6)?
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let names: Vec<String> = parts.iter().map(|p| unquote(p)).collect();
    // An expression key has `indkey = 0`; the catalog says so, no second read.
    let all_columns = !flag(r, 9)?;
    let key_names = names.clone();
    let mut order: Vec<(String, String)> = Vec::new();
    let (cols, expressions, desc) = if all_columns {
        pg_index_column_keys(names, &flags, &mut order)
    } else {
        (
            Vec::new(),
            pg_index_expression_keys(&parts, &flags),
            Vec::new(),
        )
    };
    let method = st(r, 3)?;
    Ok(Some(DbIndex {
        name: st(r, 1)?,
        table: st(r, 0)?,
        columns: cols,
        expressions,
        unique: flag(r, 2)?,
        where_clause: r.get_string(4)?,
        comment: r.get_string(8)?,
        using: (method != "btree").then_some(method),
        desc,
        order,
        opclass: pg_index_opclass(r, all_columns, &key_names)?,
        nulls_not_distinct: r.get_string(7)?.as_deref() == Some("true"),
        include: (r.get_array_opt_string(10)?.unwrap_or_default().iter())
            .flatten()
            .map(|p| unquote(p))
            .collect(),
        valid: r.get_i64(12)?.unwrap_or(1) != 0,
    }))
}

/// The plain key columns of a PostgreSQL index, with their descending and `NULLS` placements.
fn pg_index_column_keys(
    names: Vec<String>,
    flags: &[i32],
    order: &mut Vec<(String, String)>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let descending = |i: usize| flags.get(i).is_some_and(|f| f & 1 == 1);
    let nulls_first = |i: usize| flags.get(i).is_some_and(|f| f & 2 == 2);
    // `pg_index.indoption`: bit 0 is DESC, bit 1 NULLS FIRST; the defaults are ASC NULLS LAST and
    // DESC NULLS FIRST, so only the other two combinations are written out.
    let mut desc = Vec::new();
    for (i, n) in names.iter().enumerate() {
        match (descending(i), nulls_first(i)) {
            (false, true) => order.push((n.clone(), "NULLS FIRST".to_owned())),
            (true, false) => order.push((n.clone(), "DESC NULLS LAST".to_owned())),
            (true, true) => desc.push(n.clone()),
            (false, false) => {}
        }
    }
    (names, Vec::new(), desc)
}

/// The expression keys of a PostgreSQL index, whitespace-normalized, `DESC` appended.
fn pg_index_expression_keys(parts: &[String], flags: &[i32]) -> Vec<String> {
    let descending = |i: usize| flags.get(i).is_some_and(|f| f & 1 == 1);
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let p = p
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("( ", "(")
                .replace(" )", ")");
            if descending(i) {
                format!("{p} DESC")
            } else {
                p
            }
        })
        .collect()
}

/// The non-default operator classes of a PostgreSQL index row, by key column.
fn pg_index_opclass(
    r: &Row,
    all_columns: bool,
    key_names: &[String],
) -> Result<Vec<(String, String)>> {
    let classes = r.get_array_string(11)?.unwrap_or_default();
    Ok(classes
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_empty())
        .filter_map(|(i, c)| {
            let col = if all_columns { key_names.get(i) } else { None }?;
            Some((col.clone(), unquote(c)))
        })
        .collect())
}

/// A SQLite index being assembled from its per-column rows.
struct Found {
    index: DbIndex,
    partial: bool,
    expression: bool,
    sql: String,
}

/// The SQLite indexes of `load_indexes_with`: one row per key column, grouped by index in key order.
fn sqlite_indexes(rows: &[Row], automatic: bool) -> Result<Vec<DbIndex>> {
    let mut found: Vec<Found> = Vec::new();
    for r in rows {
        sqlite_index_row(&mut found, r, automatic)?;
    }
    let mut out = Vec::new();
    for Found {
        mut index,
        partial,
        expression,
        sql,
    } in found
    {
        // Rails reads the `CREATE INDEX` text: `ON <table> (<key>) [WHERE <predicate>] [/* comment */]`.
        let (inner, rest) = index_text_parts(&sql);
        if partial {
            index.where_clause = rest;
        }
        if expression {
            index.columns.clear();
            index.desc.clear();
            // Rails keeps the key text whole (`"id % 10,\n  max(id, number)"`).
            index.expressions = inner.into_iter().collect();
        }
        out.push(index);
    }
    Ok(out)
}

/// Folds one SQLite index-column row into `found`, opening a new index when the name changes.
fn sqlite_index_row(found: &mut Vec<Found>, r: &Row, automatic: bool) -> Result<()> {
    let (table, name) = (st(r, 0)?, st(r, 1)?);
    if st(r, 4)? == "pk" || (!automatic && name.starts_with("sqlite_autoindex")) {
        return Ok(());
    }
    if found
        .last()
        .is_none_or(|f| f.index.table != table || f.index.name != name)
    {
        found.push(sqlite_found(r, table, name)?);
    }
    let Some(last) = found.last_mut() else {
        return Ok(());
    };
    match r.get_string(5)? {
        Some(c) => {
            if r.get_i64(6)?.unwrap_or(0) == 1 {
                last.index.desc.push(c.clone());
            }
            last.index.columns.push(c);
        }
        None => last.expression = true,
    }
    Ok(())
}

/// A new SQLite index, with no key columns yet, from its first row.
fn sqlite_found(r: &Row, table: String, name: String) -> Result<Found> {
    Ok(Found {
        index: DbIndex {
            name,
            table,
            columns: Vec::new(),
            expressions: Vec::new(),
            unique: flag(r, 2)?,
            where_clause: None,
            comment: None,
            using: None,
            desc: Vec::new(),
            order: Vec::new(),
            opclass: Vec::new(),
            nulls_not_distinct: false,
            include: Vec::new(),
            valid: true,
        },
        partial: flag(r, 3)?,
        expression: false,
        sql: st(r, 7)?,
    })
}

/// One PostgreSQL foreign-key row of `load_foreign_keys`.
fn pg_foreign_key(r: &Row) -> Result<DbForeignKey> {
    Ok(DbForeignKey {
        name: Some(st(r, 1)?),
        from_table: st(r, 0)?,
        to_table: st(r, 2)?,
        columns: r.get_array_string(8)?.unwrap_or_default(),
        primary_keys: r.get_array_string(9)?.unwrap_or_default(),
        on_update: pg_action(&st(r, 3)?),
        on_delete: pg_action(&st(r, 4)?),
        deferrable: flag(r, 5)?,
        initially_deferred: flag(r, 6)?,
        validated: flag(r, 7)?,
    })
}

/// One column of a SQLite foreign key: to table, from column, to column, on update, on delete.
type FkPart = (String, String, String, String, String);

/// The SQLite foreign-key rows grouped by `(table, id)`, and each table's `CREATE TABLE` text.
type FkGroups = (
    BTreeMap<(String, i64), Vec<FkPart>>,
    BTreeMap<String, String>,
);

/// The SQLite foreign keys of `load_foreign_keys`.
fn sqlite_foreign_keys(rows: &[Row]) -> Result<Vec<DbForeignKey>> {
    let mut out = Vec::new();
    let (grouped, table_sql) = sqlite_foreign_key_groups(rows)?;
    let mut texts: BTreeMap<String, SqliteTableText> = BTreeMap::new();
    for ((table, _), key) in grouped {
        if !texts.contains_key(&table) {
            let parsed =
                sqlite_table_text(table_sql.get(&table).map_or("", String::as_str), &table);
            texts.insert(table.clone(), parsed);
        }
        let columns: Vec<String> = key.iter().map(|k| k.1.clone()).collect();
        // The list starts at the table's last key, so of the clauses on these columns this is the
        // last one not taken yet.
        let text = texts.get_mut(&table).and_then(|x| {
            let at = x.foreign.iter().rposition(|f| f.0 == columns)?;
            Some(x.foreign.remove(at))
        });
        let deferrable = text.as_ref().is_some_and(|f| f.2);
        out.push(DbForeignKey {
            // `f.3` is "immediate": deferrable and not `INITIALLY DEFERRED`.
            initially_deferred: deferrable && text.as_ref().is_some_and(|f| !f.3),
            name: text.and_then(|f| f.1),
            from_table: table,
            to_table: key[0].0.clone(),
            primary_keys: key.iter().map(|k| k.2.clone()).collect(),
            on_update: sqlite_action(&key[0].3),
            on_delete: sqlite_action(&key[0].4),
            deferrable,
            validated: true,
            columns,
        });
    }
    Ok(out)
}

/// One key per `(table, id)`, its columns in `seq` order, with each table's SQL text.
fn sqlite_foreign_key_groups(rows: &[Row]) -> Result<FkGroups> {
    let mut grouped: BTreeMap<(String, i64), Vec<FkPart>> = BTreeMap::new();
    let mut table_sql: BTreeMap<String, String> = BTreeMap::new();
    for r in rows {
        table_sql.entry(st(r, 0)?).or_insert(st(r, 8)?);
        grouped
            .entry((st(r, 0)?, r.get_i64(1)?.unwrap_or(0)))
            .or_default()
            .push((
                st(r, 3)?,
                st(r, 4)?,
                r.get_string(5)?.unwrap_or_else(|| "id".to_owned()),
                st(r, 6)?,
                st(r, 7)?,
            ));
    }
    Ok((grouped, table_sql))
}

impl SchemaReader<'_> {
    fn postgres(&self) -> bool {
        self.exec.dialect() == Dialect::Postgres
    }

    /// One literal catalog statement, named `SCHEMA` and sent without binds (the text Rails sends on SQLite).
    #[boxed]
    pub(super) async fn schema_text(&self, sql: String) -> Result<Vec<Row>> {
        self.exec
            .__fetch(Statement {
                skip_cache: true,
                internal: self.internal,
                label: Some(crate::ast::Label::new(
                    "",
                    crate::ast::StatementKind::Schema,
                )),
                ..Statement::new(sql, Vec::new())
            })
            .await
    }

    /// One catalog statement. A `None` bind is SQL `NULL` (no filter).
    async fn rows(&self, read: Read, binds: &[Option<&str>]) -> Result<Vec<Row>> {
        let dialect = self.exec.dialect();
        let Some(text_sql) = statement(dialect, read) else {
            return Err(Error::Unsupported {
                feature: "schema reflection of this kind",
                dialect,
            });
        };
        let first = binds.first().copied().flatten();
        let normalized = first.and_then(|name| match read {
            // These two take the name itself.
            Read::HasTableIn | Read::HasForeignTable => None,
            _ if dialect == Dialect::Postgres => Some(catalog_name(name)),
            _ => Some(sqlite_name(name)),
        });
        self.exec
            .__fetch(Statement {
                skip_cache: true,
                internal: self.internal,
                label: Some(crate::ast::Label::new(
                    "",
                    crate::ast::StatementKind::Schema,
                )),
                ..Statement::new(
                    text_sql,
                    binds
                        .iter()
                        .enumerate()
                        .map(|(i, b)| match (i, &normalized) {
                            (0, Some(n)) => text(n),
                            _ => b.map_or(Bind::Null(LogicalType::Text), text),
                        })
                        .collect(),
                )
            })
            .await
    }

    /// Rails `connection.database_version`: the server's version as one number. PostgreSQL's own `server_version_num`
    /// (`160016` for 16.16); on SQLite `major * 10000 + minor * 100 + patch` (`3.45.1` is `34501`).
    #[boxed]
    pub async fn database_version(&self) -> Result<u32> {
        let postgres = self.postgres();
        let sql = if postgres {
            "SHOW server_version_num"
        } else {
            "SELECT sqlite_version()"
        };
        let rows = self
            .exec
            .__fetch(Statement {
                skip_cache: true,
                internal: self.internal,
                label: Some(crate::ast::Label::new(
                    "",
                    crate::ast::StatementKind::Schema,
                )),
                ..Statement::new(sql, Vec::new())
            })
            .await?;
        let text = rows
            .first()
            .map(|r| st(r, 0))
            .transpose()?
            .unwrap_or_default();
        if postgres {
            return text
                .parse()
                .map_err(|_| Error::Configuration(format!("server_version_num `{text}`")));
        }
        let mut parts = text.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let (a, b, c) = (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        );
        Ok(a * 10_000 + b * 100 + c)
    }

    /// Every table, by name.
    #[boxed]
    pub async fn tables(&self) -> Result<Vec<String>> {
        if !self.postgres() {
            // Rails' SQLite `data_source_sql(type: "BASE TABLE")`: virtual and shadow tables have their own `type`.
            let mut names = self
                .schema_text(sqlite_table_list(None))
                .await?
                .iter()
                .map(|r| st(r, 0))
                .collect::<Result<Vec<_>>>()?;
            names.sort();
            return Ok(names);
        }
        self.rows(Read::Tables, &[None])
            .await?
            .iter()
            .map(|r| st(r, 0))
            .collect()
    }

    /// Every view, by name.
    #[boxed]
    pub async fn views(&self) -> Result<Vec<String>> {
        self.rows(Read::Views, &[])
            .await?
            .iter()
            .map(|r| st(r, 0))
            .collect()
    }

    /// Rails' `table_exists?`.
    #[boxed]
    pub async fn table_exists(&self, table: &str) -> Result<bool> {
        // `schema.table` (PostgreSQL) names the schema instead of the current one.
        if self.postgres() {
            // `schema.table`, `"schema"."table"`, `schema."t.u"`: Rails' `extract_schema_qualified_name`.
            match crate::render::ddl::split_table_name(table) {
                (Some(schema), name) => {
                    return Ok(!self
                        .rows(Read::HasTableIn, &[Some(&schema), Some(&name)])
                        .await?
                        .is_empty());
                }
                // A quoted table whose name holds a dot (`"things.table"`) on the search path: the
                // catalog statements split on the first `.`, so ask the server to resolve it.
                (None, name) if name.contains('.') => {
                    return Ok(crate::raw::query::<(i32,)>(
                        "SELECT 1 FROM pg_class WHERE oid = to_regclass($1::text) AND relkind IN ('r', 'p')",
                    )
                    .bind(crate::render::ddl::quote_table(table))
                    .__in_first(&self.exec)
                    .await?
                    .is_some());
                }
                (None, _) => {}
            }
        }
        if !self.postgres() {
            return Ok(!self
                .schema_text(sqlite_table_list(Some(table)))
                .await?
                .is_empty());
        }
        Ok(!self.rows(Read::HasTable, &[Some(table)]).await?.is_empty())
    }

    /// Rails' `view_exists?`.
    #[boxed]
    pub async fn view_exists(&self, view: &str) -> Result<bool> {
        Ok(!self.rows(Read::HasView, &[Some(view)]).await?.is_empty())
    }

    /// Rails' `foreign_tables` (PostgreSQL; empty elsewhere).
    #[boxed]
    pub async fn foreign_tables(&self) -> Result<Vec<String>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        self.rows(Read::ForeignTables, &[])
            .await?
            .iter()
            .map(|r| st(r, 0))
            .collect()
    }

    /// Rails' `foreign_table_exists?` (PostgreSQL; `false` elsewhere). A table, a view or a
    /// name that does not exist is not one.
    #[boxed]
    pub async fn foreign_table_exists(&self, name: &str) -> Result<bool> {
        if !self.postgres() {
            return Ok(false);
        }
        Ok(!self
            .rows(Read::HasForeignTable, &[Some(name)])
            .await?
            .is_empty())
    }

    /// Rails' `data_source_exists?`: a table, a view or a foreign table.
    #[boxed]
    pub async fn data_source_exists(&self, name: &str) -> Result<bool> {
        Ok(self.table_exists(name).await?
            || self.view_exists(name).await?
            || self.foreign_table_exists(name).await?)
    }

    /// Rails' `data_sources`: tables, then views, then foreign tables.
    #[boxed]
    pub async fn data_sources(&self) -> Result<Vec<String>> {
        let mut all = self.tables().await?;
        all.extend(self.views().await?);
        all.extend(self.foreign_tables().await?);
        Ok(all)
    }

    /// One table with its columns, indexes, keys and constraints; `None` when there is no
    /// such table. The same value the schema dump holds for it.
    #[boxed]
    pub async fn table(&self, name: &str) -> Result<Option<DbTable>> {
        Ok(self.assemble(Some(name)).await?.into_iter().next())
    }

    /// Every table, in name order: one statement per kind of object, not one per table.
    #[boxed]
    pub async fn all_tables(&self) -> Result<Vec<DbTable>> {
        self.assemble(None).await
    }

    /// The enum types (PostgreSQL; empty elsewhere).
    #[boxed]
    pub async fn enums(&self) -> Result<Vec<DbEnum>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        self.rows(Read::Enums, &[])
            .await?
            .iter()
            .map(|r| {
                Ok(DbEnum {
                    name: st(r, 0)?,
                    values: r.get_array_string(1)?.unwrap_or_default(),
                })
            })
            .collect()
    }

    /// Every view with its defining query, by name; PostgreSQL's materialized views are marked.
    #[boxed]
    pub(crate) async fn view_definitions(&self) -> Result<Vec<DbView>> {
        let mut out = Vec::new();
        for r in self.rows(Read::ViewDefs, &[]).await? {
            let (name, sql, kind) = (st(&r, 0)?, st(&r, 1)?, st(&r, 2)?);
            out.push(DbView {
                name,
                sql: if self.postgres() {
                    // Already the query alone (`pg_get_viewdef`).
                    sql.trim().trim_end_matches(';').trim_end().to_owned()
                } else {
                    view_select(&sql)
                },
                materialized: kind == "m",
            });
        }
        Ok(out)
    }

    /// The checks SQLite tables have on a column definition: `(table, index among the table's
    /// checks, column)`.
    #[boxed]
    pub(super) async fn sqlite_column_checks(&self) -> Result<Vec<(String, usize, String)>> {
        let mut out = Vec::new();
        for r in self.rows(Read::Checks, &[None]).await? {
            let table = st(&r, 0)?;
            for (index, column) in sqlite_column_checks_in(&st(&r, 1)?, &table) {
                out.push((table.clone(), index, column));
            }
        }
        Ok(out)
    }

    /// The virtual tables (SQLite; empty elsewhere), by name: Rails' `virtual_tables`.
    #[boxed]
    pub async fn virtual_tables(&self) -> Result<Vec<DbVirtualTable>> {
        if self.postgres() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for r in self.rows(Read::VirtualTables, &[]).await? {
            if let Some(table) = parse_virtual_table(&st(&r, 0)?, &st(&r, 1)?) {
                out.push(table);
            }
        }
        Ok(out)
    }

    /// Every schema except `pg_*` and `information_schema` (PostgreSQL; empty elsewhere),
    /// Rails' `schema_names`.
    #[boxed]
    pub async fn schema_names(&self) -> Result<Vec<String>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        self.rows(Read::Schemas, &[])
            .await?
            .iter()
            .map(|r| st(r, 0))
            .collect()
    }

    /// Rails `serial_sequence(table, column)` (PostgreSQL): `pg_get_serial_sequence`, as `schema.sequence`; `None` when the
    /// column owns no sequence. A table that does not exist is an error (Rails raises `StatementInvalid`).
    #[boxed]
    pub async fn serial_sequence(&self, table: &str, column: &str) -> Result<Option<String>> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature: "sequences",
                dialect: self.exec.dialect(),
            });
        }
        let row = crate::raw::query::<(Option<String>,)>(
            "SELECT pg_get_serial_sequence($1::text, $2::text)",
        )
        .bind(crate::render::ddl::quote_table(table))
        .bind(column.to_owned())
        .__in_first(&self.exec)
        .await?;
        Ok(row.and_then(|(name,)| name))
    }

    /// Rails `default_sequence_name(table, pk)` (PostgreSQL): the serial sequence of the column, as `schema.sequence`;
    /// `table_pk_seq` when the table is not there.
    #[boxed]
    pub async fn default_sequence_name(&self, table: &str, pk: &str) -> Result<Option<String>> {
        match self.serial_sequence(table, pk).await {
            Ok(name) => Ok(name),
            Err(Error::Database(_)) => Ok(Some(format!("{table}_{pk}_seq"))),
            Err(other) => Err(other),
        }
    }

    /// Rails `Model.sequence_name`: the serial sequence of the model's key on PostgreSQL; `None` on SQLite, and for a model with a
    /// composite key (it has no single sequence).
    pub async fn sequence_name<M: crate::model::Model>(&self) -> Result<Option<String>> {
        if !self.postgres() {
            return Ok(None);
        }
        let keys: Vec<&str> = M::COLUMNS
            .iter()
            .filter(|c| c.primary_key)
            .map(|c| c.name)
            .collect();
        match keys.as_slice() {
            [key] => self.default_sequence_name(M::TABLE, key).await,
            _ => Ok(None),
        }
    }

    /// Rails `current_schema` (PostgreSQL): the first schema of the search path that exists.
    #[boxed]
    pub async fn current_schema(&self) -> Result<String> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature: "schemas",
                dialect: self.exec.dialect(),
            });
        }
        crate::raw::query::<(String,)>("SELECT current_schema()::text")
            .__in_first(&self.exec)
            .await?
            .map(|(name,)| name)
            .ok_or_else(|| Error::Configuration("current_schema returned nothing".to_owned()))
    }

    /// Rails `schema_exists?(name)` (PostgreSQL; `false` elsewhere).
    #[boxed]
    pub async fn schema_exists(&self, name: &str) -> Result<bool> {
        if !self.postgres() {
            return Ok(false);
        }
        Ok(
            crate::raw::query::<(i32,)>("SELECT 1 FROM pg_namespace WHERE nspname = $1")
                .bind(name.to_owned())
                .__in_first(&self.exec)
                .await?
                .is_some(),
        )
    }

    /// Rails `current_database` (PostgreSQL).
    #[boxed]
    pub async fn current_database(&self) -> Result<String> {
        self.pg_scalar(Read::CurrentDatabase, "current_database")
            .await
    }

    /// Rails `encoding` (PostgreSQL): the database's encoding, `UTF8`.
    #[boxed]
    pub async fn encoding(&self) -> Result<String> {
        self.pg_scalar(Read::Encoding, "encoding").await
    }

    /// Rails `collation` (PostgreSQL): the database's `datcollate`.
    #[boxed]
    pub async fn collation(&self) -> Result<String> {
        self.pg_database_setting(
            "SELECT datcollate::text FROM pg_database WHERE datname = current_database()",
            "collation",
        )
        .await
    }

    /// Rails `ctype` (PostgreSQL): the database's `datctype`.
    #[boxed]
    pub async fn ctype(&self) -> Result<String> {
        self.pg_database_setting(
            "SELECT datctype::text FROM pg_database WHERE datname = current_database()",
            "ctype",
        )
        .await
    }

    /// Rails `client_min_messages` (PostgreSQL): the connection's `SHOW client_min_messages`.
    #[boxed]
    pub async fn client_min_messages(&self) -> Result<String> {
        self.pg_database_setting("SHOW client_min_messages", "client_min_messages")
            .await
    }

    async fn pg_database_setting(&self, sql: &str, feature: &'static str) -> Result<String> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature,
                dialect: self.exec.dialect(),
            });
        }
        Ok(crate::raw::query::<(String,)>(sql)
            .__in_first(&self.exec)
            .await?
            .map(|r| r.0)
            .unwrap_or_default())
    }

    /// Rails `table_alias_length` / `max_identifier_length` (PostgreSQL): 63 by default.
    #[boxed]
    pub async fn table_alias_length(&self) -> Result<usize> {
        let text = self
            .pg_scalar(Read::MaxIdentifierLength, "table_alias_length")
            .await?;
        text.trim()
            .parse()
            .map_err(|_| Error::Configuration(format!("max_identifier_length is {text:?}")))
    }

    async fn pg_scalar(&self, read: Read, feature: &'static str) -> Result<String> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature,
                dialect: self.exec.dialect(),
            });
        }
        let rows = self.rows(read, &[]).await?;
        rows.first().map_or_else(|| Ok(String::new()), |r| st(r, 0))
    }

    /// The installed extensions other than `plpgsql` (PostgreSQL; empty elsewhere). One that lives
    /// outside the current schema is named `schema.name`.
    #[boxed]
    pub async fn extensions(&self) -> Result<Vec<String>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        self.rows(Read::Extensions, &[])
            .await?
            .iter()
            .map(|r| st(r, 0))
            .collect()
    }

    /// Rails `pk_and_sequence_for(table)` (PostgreSQL): the primary key's column and its sequence: the one
    /// the column owns (a `serial`, a `GENERATED .. AS IDENTITY`), else the one its default draws from
    /// (`nextval(..)`). A key whose default is `gen_random_uuid()` or an `uuid_generate_..()` has a column
    /// and no sequence. `None` when the table has neither key.
    /// `table` may be schema-qualified (`schema.table`).
    #[boxed]
    pub async fn pk_and_sequence_for(&self, table: &str) -> Result<Option<PkSequence>> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature: "sequences",
                dialect: self.exec.dialect(),
            });
        }
        // The default depends on the sequence it draws from, so its name is never read back from text.
        let sql = "SELECT a.attname::text, sn.nspname::text, sc.relname::text \
             FROM pg_index i \
             JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0] \
             LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             LEFT JOIN (pg_depend dep \
                  JOIN pg_class sc ON sc.relkind = 'S' AND sc.oid = CASE dep.classid \
                       WHEN 'pg_class'::regclass THEN dep.objid ELSE dep.refobjid END \
                  JOIN pg_namespace sn ON sn.oid = sc.relnamespace) \
                  ON (dep.classid = 'pg_class'::regclass AND dep.refclassid = 'pg_class'::regclass \
                       AND dep.refobjid = a.attrelid AND dep.refobjsubid = a.attnum) \
                  OR (dep.classid = 'pg_attrdef'::regclass AND dep.objid = d.oid \
                       AND dep.refclassid = 'pg_class'::regclass \
                       AND pg_get_expr(d.adbin, d.adrelid) LIKE '%nextval(%') \
             WHERE i.indrelid = to_regclass($1::text) AND i.indisprimary \
                  AND (sc.oid IS NOT NULL \
                  OR pg_get_expr(d.adbin, d.adrelid) ~* 'uuid_generate|gen_random_uuid') \
             ORDER BY sc.oid IS NULL, dep.classid = 'pg_class'::regclass DESC LIMIT 1";
        Ok(
            crate::raw::query::<(String, Option<String>, Option<String>)>(sql)
                .bind(crate::render::ddl::quote_table(table))
                .__in_first(&self.exec)
                .await?
                .map(|(column, schema, name)| PkSequence {
                    column,
                    sequence: schema
                        .zip(name)
                        .map(|(schema, name)| QualifiedName::held(schema, name)),
                }),
        )
    }

    /// Rails `set_pk_sequence!(table, value)` (PostgreSQL): `setval` the key's sequence, so the
    /// next default key is `value + 1`. Nothing happens for a table with no key sequence.
    #[boxed]
    pub async fn set_pk_sequence(&self, table: &str, value: i64) -> Result<()> {
        let key = self.pk_and_sequence_for(table).await?;
        if let Some(sequence) = key.and_then(|key| key.sequence) {
            crate::raw::query::<(Option<i64>,)>("SELECT setval($1::regclass, $2)")
                .bind(sequence.quoted())
                .bind(value)
                .__in_first(&self.exec)
                .await?;
        }
        Ok(())
    }

    /// Rails `reset_pk_sequence!(table)` (PostgreSQL): `setval` the key's sequence so the next
    /// default key is `MAX(key) + increment`, or the sequence's minimum for an empty table.
    #[boxed]
    pub async fn reset_pk_sequence(&self, table: &str) -> Result<()> {
        if let Some(PkSequence {
            column,
            sequence: Some(sequence),
        }) = self.pk_and_sequence_for(table).await?
        {
            self.reset_sequence(table, &column, &sequence.quoted())
                .await?;
        }
        Ok(())
    }

    /// Rails `reset_pk_sequence!(table, primary_key, sequence)` (PostgreSQL):
    /// [`reset_pk_sequence`](Self::reset_pk_sequence) for a key whose sequence the database does not know to
    /// be its own. `sequence` is its name, `schema.name` outside the search path. SQLite has no sequences
    /// and does nothing.
    #[boxed]
    pub async fn reset_pk_sequence_named(
        &self,
        table: &str,
        primary_key: &str,
        sequence: &str,
    ) -> Result<()> {
        if !self.postgres() {
            return Ok(());
        }
        self.reset_sequence(
            table,
            primary_key,
            &crate::render::ddl::quote_table(sequence),
        )
        .await
    }

    /// `sequence` is a quoted name.
    async fn reset_sequence(&self, table: &str, column: &str, sequence: &str) -> Result<()> {
        let sql = format!(
            "SELECT setval($1::regclass, COALESCE((SELECT MAX({}) FROM {}) + \
                 (SELECT seqincrement FROM pg_sequence WHERE seqrelid = $1::regclass), \
                 (SELECT seqmin FROM pg_sequence WHERE seqrelid = $1::regclass)), false)",
            crate::render::ddl::quote(column),
            crate::render::ddl::quote_table(table),
        );
        crate::raw::query::<(Option<i64>,)>(&sql)
            .bind(sequence.to_owned())
            .__in_first(&self.exec)
            .await?;
        Ok(())
    }

    /// Rails' SQLite `copy_table(from, to, options)`: `to` gets `from`'s columns (generated ones
    /// included), defaults, keys and indexes, and `from`'s rows. PostgreSQL is `Unsupported`.
    #[boxed]
    pub async fn copy_table(&self, from: &str, to: &str, options: &super::CopyTable) -> Result<()> {
        super::copy::copy_table(self.exec, from, to, options).await
    }

    /// Rails' `extension_enabled?` (PostgreSQL; `false` elsewhere). `plpgsql` is always enabled.
    #[boxed]
    pub async fn extension_enabled(&self, name: &str) -> Result<bool> {
        if !self.postgres() {
            return Ok(false);
        }
        // A schema-qualified entry (`other_schema.hstore`) answers to its bare name too.
        Ok(name == "plpgsql"
            || self
                .extensions()
                .await?
                .iter()
                .any(|e| e == name || e.rsplit_once('.').is_some_and(|(_, ext)| ext == name)))
    }

    async fn assemble(&self, filter: Option<&str>) -> Result<Vec<DbTable>> {
        let mut tables = self.empty_tables(filter).await?;
        self.attach_columns_and_keys(&mut tables, filter).await?;
        self.attach_constraints(&mut tables, filter).await?;
        // One read for every table's key order, composite or not, so the statement count
        // does not depend on what else the database holds.
        let mut keys = self.load_primary_keys(filter).await?;
        let mut tables: Vec<DbTable> = tables.into_values().collect();
        for t in &mut tables {
            if t.columns.iter().filter(|c| c.primary_key).count() > 1 {
                t.key_order = keys.remove(&t.name).unwrap_or_default();
            }
        }
        Ok(tables)
    }

    /// The tables `filter` selects, by name, with their comment and options and no parts yet.
    async fn empty_tables(&self, filter: Option<&str>) -> Result<BTreeMap<String, DbTable>> {
        let mut tables: BTreeMap<String, DbTable> = BTreeMap::new();
        for r in self.rows(Read::Tables, &[filter]).await? {
            // What else is read of every table is that of the current schema alone.
            if filter.is_none() && self.postgres() && r.get_i64(3)? != Some(1) {
                continue;
            }
            let name = st(&r, 0)?;
            tables.insert(
                name.clone(),
                DbTable {
                    name,
                    comment: r.get_string(1)?,
                    options: r.get_string(2)?,
                    columns: Vec::new(),
                    indexes: Vec::new(),
                    foreign_keys: Vec::new(),
                    checks: Vec::new(),
                    uniques: Vec::new(),
                    exclusions: Vec::new(),
                    key_order: Vec::new(),
                },
            );
        }
        Ok(tables)
    }

    /// Loads the columns, indexes and foreign keys into the tables they belong to.
    async fn attach_columns_and_keys(
        &self,
        tables: &mut BTreeMap<String, DbTable>,
        filter: Option<&str>,
    ) -> Result<()> {
        for (table, c) in self.load_columns(filter, None).await? {
            if let Some(t) = tables.get_mut(&table) {
                t.columns.push(c);
            }
        }
        for i in self.load_indexes(filter).await? {
            if let Some(t) = tables.get_mut(&i.table) {
                t.indexes.push(i);
            }
        }
        for k in self.load_foreign_keys(filter).await? {
            if let Some(t) = tables.get_mut(&k.from_table) {
                t.foreign_keys.push(k);
            }
        }
        Ok(())
    }

    /// Loads the check, unique and exclusion constraints into the tables they belong to.
    async fn attach_constraints(
        &self,
        tables: &mut BTreeMap<String, DbTable>,
        filter: Option<&str>,
    ) -> Result<()> {
        for c in self.load_checks(filter).await? {
            if let Some(t) = tables.get_mut(&c.table) {
                t.checks.push(c);
            }
        }
        for u in self.load_uniques(filter).await? {
            if let Some(t) = tables.get_mut(&u.table) {
                t.uniques.push(u);
            }
        }
        for e in self.load_exclusions(filter).await? {
            if let Some(t) = tables.get_mut(&e.table) {
                t.exclusions.push(e);
            }
        }
        Ok(())
    }

    /// Rails' `connection.columns(table)`, in table order. A table the connection cannot
    /// see raises (Rails' `StatementInvalid`: PostgreSQL's `relation "t" does not exist`,
    /// SQLite's `Could not find table 't'`).
    #[boxed]
    pub async fn columns(&self, table: &str) -> Result<Vec<DbColumn>> {
        let columns: Vec<DbColumn> = self
            .load_columns(Some(table), None)
            .await?
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        if columns.is_empty()
            && !self.table_exists(table).await?
            && !self.view_exists(table).await?
        {
            let (code, message) = if self.postgres() {
                (
                    Some("42P01".to_owned()),
                    format!("relation \"{table}\" does not exist"),
                )
            } else {
                (None, format!("Could not find table '{table}'"))
            };
            return Err(Error::Database(crate::error::DatabaseError {
                code,
                message,
                dialect: if self.postgres() {
                    Dialect::Postgres
                } else {
                    Dialect::Sqlite
                },
                statement: None,
                connection_pool: None,
                binds: None,
            }));
        }
        Ok(columns)
    }

    /// [`columns`](Self::columns) for a table that may not exist: empty when it does not.
    #[boxed]
    pub(crate) async fn columns_if_exists(&self, table: &str) -> Result<Vec<DbColumn>> {
        Ok(self
            .load_columns(Some(table), None)
            .await?
            .into_iter()
            .map(|(_, c)| c)
            .collect())
    }

    async fn load_columns(
        &self,
        table: Option<&str>,
        column: Option<&str>,
    ) -> Result<Vec<(String, DbColumn)>> {
        let rows = match column {
            Some(c) => self.rows(Read::OneColumn, &[table, Some(c)]).await?,
            None => self.rows(Read::Columns, &[table]).await?,
        };
        let one_table = table.is_some();
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let table = st(r, 0)?;
            if self.postgres() {
                let (table, c) = pg_column(r, table)?;
                // A composite type has no cast type of its own: Rails warns and treats the column
                // as a string (`unknown OID 5653508: failed to recognize type of 'address'`). Not
                // when every table is read: a dump writes the type as it is.
                if let (Some(oid), true) = (r.get_i64(11)?, one_table) {
                    tracing::warn!(
                        "unknown OID {oid}: failed to recognize type of '{}'. It will be treated as String.",
                        c.name
                    );
                }
                out.push((table, c));
            } else if let Some(entry) = sqlite_column(r, table)? {
                out.push(entry);
            }
        }
        Ok(out)
    }

    /// One column of a table (one targeted query).
    #[boxed]
    pub async fn column(&self, table: &str, name: &str) -> Result<Option<DbColumn>> {
        Ok(self
            .load_columns(Some(table), Some(name))
            .await?
            .into_iter()
            .next()
            .map(|(_, c)| c))
    }

    /// Rails' `column_exists?(table, column)`.
    #[boxed]
    pub async fn column_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self.column(table, name).await?.is_some())
    }

    /// Rails' `column_exists?(table, column, :string, limit: 100, null: false)`: the column is there and
    /// `with` says yes to it.
    pub async fn column_exists_with(
        &self,
        table: &str,
        name: &str,
        with: impl Fn(&DbColumn) -> bool + Send,
    ) -> Result<bool> {
        Ok(self.column(table, name).await?.is_some_and(|c| with(&c)))
    }

    /// The primary key's columns in key order; empty for a table or view without one.
    #[boxed]
    pub async fn primary_key(&self, table: &str) -> Result<Vec<String>> {
        // The map is keyed by the bare table name; a PostgreSQL name may be `schema."table"` as Rails takes it.
        let key = if self.postgres() {
            crate::render::ddl::split_table_name(table).1
        } else {
            sqlite_name(table)
        };
        Ok(self
            .load_primary_keys(Some(table))
            .await?
            .remove(&key)
            .unwrap_or_default())
    }

    /// Each table's primary-key columns in key order: one statement for all (or the one named).
    async fn load_primary_keys(
        &self,
        table: Option<&str>,
    ) -> Result<BTreeMap<String, Vec<String>>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for r in self.rows(Read::PrimaryKeys, &[table]).await? {
            let name = st(&r, 0)?;
            if self.postgres() {
                out.entry(name)
                    .or_default()
                    .extend(r.get_array_string(1)?.unwrap_or_default());
            } else {
                out.entry(name).or_default().push(st(&r, 1)?);
            }
        }
        Ok(out)
    }

    /// Rails' `indexes(table)`, in name order.
    #[boxed]
    pub async fn indexes(&self, table: &str) -> Result<Vec<DbIndex>> {
        if !self.postgres() {
            // Rails asks `PRAGMA index_list` first and reads nothing more for a table without indexes.
            let listed = self
                .schema_text(format!(
                    "PRAGMA index_list({})",
                    crate::render::quote::ident(&sqlite_name(table))
                ))
                .await?;
            let mut any = false;
            for r in &listed {
                any |= !st(r, 1)?.starts_with("sqlite_");
            }
            if !any {
                return Ok(Vec::new());
            }
        }
        self.load_indexes(Some(table)).await
    }

    /// The unique indexes an `ON CONFLICT` target can name, SQLite's automatic ones for an
    /// inline `UNIQUE` included (`indexes` leaves them out, as Rails does).
    #[boxed]
    pub(crate) async fn conflict_indexes(&self, table: &str) -> Result<Vec<DbIndex>> {
        let mut all = self.load_indexes_with(Some(table), true).await?;
        all.retain(|index| index.unique);
        // PostgreSQL lists a `UNIQUE` constraint apart from its index; a conflict target may name it.
        for unique in self.load_uniques(Some(table)).await? {
            all.push(DbIndex {
                name: unique.name,
                table: unique.table,
                columns: unique.columns,
                expressions: Vec::new(),
                unique: true,
                where_clause: None,
                comment: None,
                using: None,
                desc: Vec::new(),
                order: Vec::new(),
                opclass: Vec::new(),
                nulls_not_distinct: unique.nulls_not_distinct,
                include: Vec::new(),
                valid: true,
            });
        }
        Ok(all)
    }

    async fn load_indexes(&self, filter: Option<&str>) -> Result<Vec<DbIndex>> {
        self.load_indexes_with(filter, false).await
    }

    async fn load_indexes_with(
        &self,
        filter: Option<&str>,
        automatic: bool,
    ) -> Result<Vec<DbIndex>> {
        let rows = self.rows(Read::Indexes, &[filter]).await?;
        if self.postgres() {
            return rows
                .iter()
                .filter_map(|r| pg_index(r).transpose())
                .collect();
        }
        sqlite_indexes(&rows, automatic)
    }

    /// One index by name.
    #[boxed]
    pub async fn index_named(&self, table: &str, name: &str) -> Result<Option<DbIndex>> {
        Ok(self
            .indexes(table)
            .await?
            .into_iter()
            .find(|i| i.name == name))
    }

    /// Rails' `index_exists?(table, columns)`: an index on exactly these columns.
    #[boxed]
    pub async fn index_exists(&self, table: &str, columns: &[&str]) -> Result<bool> {
        let keys = columns.join(",");
        Ok(!self
            .rows(Read::HasIndexOn, &[Some(table), Some(&keys)])
            .await?
            .is_empty())
    }

    /// Rails' `index_exists?(table, columns, unique: true, ..)`: an index on exactly these columns that
    /// `with` says yes to. With no `columns`, any index of the table (Rails `index_exists?(table, name: ..)`).
    pub async fn index_exists_with(
        &self,
        table: &str,
        columns: &[&str],
        with: impl Fn(&DbIndex) -> bool + Send,
    ) -> Result<bool> {
        Ok(self
            .indexes(table)
            .await?
            .iter()
            .any(|i| (columns.is_empty() || i.columns == columns) && with(i)))
    }

    /// Rails' `index_name_exists?`.
    #[boxed]
    pub async fn index_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(!self
            .rows(Read::HasIndex, &[Some(table), Some(name)])
            .await?
            .is_empty())
    }

    /// Rails' `foreign_keys(table)`: one entry per key, in name order (PostgreSQL) or
    /// newest first (SQLite).
    #[boxed]
    pub async fn foreign_keys(&self, table: &str) -> Result<Vec<DbForeignKey>> {
        let mut keys = self.load_foreign_keys(Some(table)).await?;
        if !self.postgres() {
            keys.reverse();
        }
        Ok(keys)
    }

    async fn load_foreign_keys(&self, filter: Option<&str>) -> Result<Vec<DbForeignKey>> {
        let rows = self.rows(Read::ForeignKeys, &[filter]).await?;
        if self.postgres() {
            let mut out = Vec::new();
            for r in &rows {
                out.push(pg_foreign_key(r)?);
            }
            return Ok(out);
        }
        sqlite_foreign_keys(&rows)
    }

    /// Rails' `foreign_key_exists?(from, to)`: any key from `table` to `to_table`.
    #[boxed]
    pub async fn foreign_key_exists(&self, table: &str, to_table: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.to_table == to_table))
    }

    /// Rails' `foreign_key_exists?(from, column: ..)`.
    #[boxed]
    pub async fn foreign_key_exists_on(&self, table: &str, column: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.columns.len() == 1 && k.column() == column))
    }

    /// Rails' `foreign_key_exists?(from, name: ..)`.
    #[boxed]
    pub async fn foreign_key_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.name.as_deref() == Some(name)))
    }

    /// Rails' `foreign_key_exists?(from, to_table: .., column: .., primary_key: ..)`: a key of `table` that
    /// `with` says yes to.
    pub async fn foreign_key_exists_with(
        &self,
        table: &str,
        with: impl Fn(&DbForeignKey) -> bool + Send,
    ) -> Result<bool> {
        Ok(self.foreign_keys(table).await?.iter().any(with))
    }

    // ---- typed forms: the table is a model, the column a typed column constant ----------
    //
    // The `&str` forms above are for tables only a migration knows; for a table the program
    // declares, name the model and column and the compiler checks the spelling.

    /// `columns(M::TABLE)`.
    pub async fn columns_of<M: Model>(&self) -> Result<Vec<DbColumn>> {
        self.columns(M::TABLE).await
    }

    /// `indexes(M::TABLE)`.
    pub async fn indexes_of<M: Model>(&self) -> Result<Vec<DbIndex>> {
        self.indexes(M::TABLE).await
    }

    /// `foreign_keys(M::TABLE)`.
    pub async fn foreign_keys_of<M: Model>(&self) -> Result<Vec<DbForeignKey>> {
        self.foreign_keys(M::TABLE).await
    }

    /// `check_constraints(M::TABLE)`.
    pub async fn check_constraints_of<M: Model>(&self) -> Result<Vec<DbCheck>> {
        self.check_constraints(M::TABLE).await
    }

    /// `primary_key(M::TABLE)`.
    pub async fn primary_key_of<M: Model>(&self) -> Result<Vec<String>> {
        self.primary_key(M::TABLE).await
    }

    /// `table_exists(M::TABLE)`.
    pub async fn table_exists_of<M: Model>(&self) -> Result<bool> {
        self.table_exists(M::TABLE).await
    }

    /// The live column behind a typed column: `schema.column_of(Post::title)`.
    pub async fn column_of<C: Column>(&self, _column: C) -> Result<Option<DbColumn>> {
        self.column(<C::Model as Model>::TABLE, C::NAME).await
    }

    /// `column_exists?(M.table, col)`.
    pub async fn column_exists_of<C: Column>(&self, column: C) -> Result<bool> {
        Ok(self.column_of(column).await?.is_some())
    }

    /// An index on exactly this one column.
    pub async fn index_exists_of<C: Column>(&self, _column: C) -> Result<bool> {
        self.index_exists(<C::Model as Model>::TABLE, &[C::NAME])
            .await
    }

    /// A foreign key on this one column.
    pub async fn foreign_key_exists_of<C: Column>(&self, _column: C) -> Result<bool> {
        self.foreign_key_exists_on(<C::Model as Model>::TABLE, C::NAME)
            .await
    }

    /// Rails' `check_constraints(table)`.
    #[boxed]
    pub async fn check_constraints(&self, table: &str) -> Result<Vec<DbCheck>> {
        self.load_checks(Some(table)).await
    }

    async fn load_checks(&self, filter: Option<&str>) -> Result<Vec<DbCheck>> {
        let mut out = Vec::new();
        let rows = self.rows(Read::Checks, &[filter]).await?;
        if !self.postgres() {
            for r in &rows {
                out.extend(sqlite_table_text(&st(r, 1)?, &st(r, 0)?).checks);
            }
            return Ok(out);
        }
        for r in rows {
            let def = st(&r, 2)?;
            let body = def.strip_suffix(" NOT VALID").unwrap_or(&def);
            let body = body.strip_suffix(" NO INHERIT").unwrap_or(body);
            out.push(DbCheck {
                name: Some(st(&r, 1)?),
                table: st(&r, 0)?,
                expression: strip_check(body),
                validated: flag(&r, 3)?,
            });
        }
        Ok(out)
    }

    /// Rails' `check_constraint_exists?(table, name:)`.
    #[boxed]
    pub async fn check_constraint_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self
            .check_constraints(table)
            .await?
            .iter()
            .any(|c| c.name.as_deref() == Some(name)))
    }

    /// Rails' `check_constraint_exists?(table, name: .., validate: true)`: a check of `table` that `with`
    /// says yes to.
    pub async fn check_constraint_exists_with(
        &self,
        table: &str,
        with: impl Fn(&DbCheck) -> bool + Send,
    ) -> Result<bool> {
        Ok(self.check_constraints(table).await?.iter().any(with))
    }

    /// Rails' `unique_constraints(table)` (PostgreSQL).
    #[boxed]
    pub async fn unique_constraints(&self, table: &str) -> Result<Vec<DbUnique>> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature: "schema reflection of this kind",
                dialect: self.exec.dialect(),
            });
        }
        self.load_uniques(Some(table)).await
    }

    /// Rails' `exclusion_constraints(table)` (PostgreSQL).
    #[boxed]
    pub async fn exclusion_constraints(&self, table: &str) -> Result<Vec<DbExclusion>> {
        if !self.postgres() {
            return Err(Error::Unsupported {
                feature: "schema reflection of this kind",
                dialect: self.exec.dialect(),
            });
        }
        self.load_exclusions(Some(table)).await
    }

    async fn load_uniques(&self, filter: Option<&str>) -> Result<Vec<DbUnique>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for r in self.rows(Read::Uniques, &[filter]).await? {
            out.push(DbUnique {
                name: st(&r, 1)?,
                table: st(&r, 0)?,
                columns: r.get_array_string(5)?.unwrap_or_default(),
                deferrable: flag(&r, 2)?,
                initially_deferred: flag(&r, 3)?,
                nulls_not_distinct: r.get_string(4)?.as_deref() == Some("true"),
            });
        }
        Ok(out)
    }

    async fn load_exclusions(&self, filter: Option<&str>) -> Result<Vec<DbExclusion>> {
        if !self.postgres() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for r in self.rows(Read::Exclusions, &[filter]).await? {
            let (deferrable, deferred) = (flag(&r, 3)?, flag(&r, 4)?);
            if let Some(e) =
                parse_exclusion(&st(&r, 0)?, &st(&r, 1)?, &st(&r, 2)?, deferrable, deferred)
            {
                out.push(e);
            }
        }
        Ok(out)
    }
}

/// The key group and the `WHERE` predicate of a SQLite `CREATE INDEX` text, as Rails' regexp
/// `\bON\b\s*"?(\w+?)"?\s*\((expressions)\)(?:\s*WHERE\b\s*(where))?(?:\s*/\*.*\*/)?\s*\z` reads it.
pub(super) fn index_text_parts(sql: &str) -> (Option<String>, Option<String>) {
    let bytes = sql.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut on = None;
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i..i + 2].eq_ignore_ascii_case(b"on")
            && (i == 0 || !word(bytes[i - 1]))
            && bytes.get(i + 2).is_none_or(|b| !word(*b))
        {
            on = Some(i + 2);
            break;
        }
    }
    let Some(on) = on else {
        return (None, None);
    };
    let Some(open) = sql[on..].find('(') else {
        return (None, None);
    };
    let Some((inner, rest)) = balanced_group(&sql[on + open..]) else {
        return (None, None);
    };
    let mut rest = rest.trim();
    // A trailing `/* .. */` comment is not part of the predicate.
    let strip_comment = |text: &str| -> String {
        let t = text.trim_end();
        if t.ends_with("*/")
            && let Some(at) = t.rfind("/*")
        {
            return t[..at].trim_end().to_owned();
        }
        t.to_owned()
    };
    let upper = rest.to_ascii_uppercase();
    let predicate =
        if upper.starts_with("WHERE") && rest.as_bytes().get(5).is_none_or(|b| !word(*b)) {
            rest = rest[5..].trim_start();
            Some(strip_comment(rest))
        } else {
            None
        };
    (Some(inner.to_owned()), predicate)
}

/// `name` without its double quotes (`"a b"` is `a b`).
pub(super) fn unquote(name: &str) -> String {
    name.strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .map_or_else(|| name.to_owned(), |n| n.replace("\"\"", "\""))
}

/// A CHECK definition as PostgreSQL prints it, without `CHECK` and the outer parentheses. Its
/// casts stay, as in Rails: `price > 5::numeric / 2` is not `price > 5 / 2`.
fn strip_check(def: &str) -> String {
    let mut text = def.trim();
    if let Some(rest) = text.strip_prefix("CHECK") {
        text = rest.trim();
    }
    while let Some(inner) = unwrap_parens(text) {
        text = inner;
    }
    text.trim().to_owned()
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
    table: &str,
    name: &str,
    def: &str,
    deferrable: bool,
    deferred: bool,
) -> Option<DbExclusion> {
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
    let where_clause = tail.find("WHERE ").map(|at| {
        let clause = &tail[at + 6..];
        let end = clause.find(" DEFERRABLE").unwrap_or(clause.len());
        let mut w = clause[..end].trim();
        while let Some(inner) = unwrap_parens(w) {
            w = inner;
        }
        w.to_owned()
    });
    Some(DbExclusion {
        name: name.to_owned(),
        table: table.to_owned(),
        expression,
        where_clause,
        using: using.to_owned(),
        deferrable,
        initially_deferred: deferrable && deferred,
    })
}

// ---- SQLite: what the pragmas do not say lives in the `CREATE TABLE` text ---------------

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
            quoted_end(text, close).unwrap_or(text.len())
        }
        _ => text.find(char::is_whitespace).unwrap_or(text.len()),
    };
    (&text[..end], &text[end..])
}

/// The length of the quoted name `text` starts with; a doubled `close` is part of the name.
fn quoted_end(text: &str, close: char) -> Option<usize> {
    let mut at = 1;
    loop {
        at += text[at..].find(close)? + 1;
        if close == ']' || !text[at..].starts_with(close) {
            return Some(at);
        }
        at += 1;
    }
}

/// A name out of a SQLite statement, without its quotes.
fn bare(name: &str) -> String {
    for (open, close) in [('"', '"'), ('`', '`'), ('\'', '\''), ('[', ']')] {
        if let Some(inner) = name.strip_prefix(open).and_then(|n| n.strip_suffix(close)) {
            return if open == '[' {
                inner.to_owned()
            } else {
                inner.replace(&format!("{close}{close}"), &close.to_string())
            };
        }
    }
    name.to_owned()
}

/// A balanced `( … )` at the start of `text`: the inside and what follows.
fn balanced_group(text: &str) -> Option<(&str, &str)> {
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
    checks: Vec<DbCheck>,
    /// The unnamed checks written on a column: the index in `checks` and the column.
    on_column: Vec<(usize, String)>,
    /// `(columns, name, deferrable, immediate)` per foreign key clause, by its column list.
    foreign: Vec<(Vec<String>, Option<String>, bool, bool)>,
}

/// The checks of a table's own SQL, without those that only spell a column's type.
pub(super) fn sqlite_checks(sql: &str, table: &str) -> Vec<DbCheck> {
    sqlite_table_text(sql, table).checks
}

/// Those a table's SQL has on a column definition without a name: the index among its checks, and the column.
pub(super) fn sqlite_column_checks_in(sql: &str, table: &str) -> Vec<(usize, String)> {
    sqlite_table_text(sql, table).on_column
}

fn sqlite_table_text(sql: &str, table: &str) -> SqliteTableText {
    let sql = &strip_comments(sql);
    let mut out = SqliteTableText {
        checks: Vec::new(),
        on_column: Vec::new(),
        foreign: Vec::new(),
    };
    let check = |name: Option<String>, expr: &str| DbCheck {
        name,
        table: table.to_owned(),
        expression: expr.to_owned(),
        validated: true,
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
            if let Some((expr, _)) = balanced_group(&body[5..]) {
                out.checks.push(check(name, expr));
            }
        } else if upper_body.starts_with("FOREIGN KEY") {
            if let Some((cols, rest)) = balanced_group(&body[11..]) {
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
            while let Some(at) = find_word(rest, "CHECK", from) {
                let start = at + 5;
                let Some((expr, after)) = balanced_group(&rest[start..]) else {
                    from = start;
                    continue;
                };
                // `CONSTRAINT name CHECK (..)`.
                let name = find_word(&rest[..at], "CONSTRAINT", from)
                    .map(|c| first_word(&rest[c + 10..at]))
                    .filter(|(_, between)| between.trim().is_empty())
                    .map(|(name, _)| bare(name));
                if !is_type_check(expr, &rest[..at]) {
                    if name.is_none() {
                        out.on_column.push((out.checks.len(), bare(col)));
                    }
                    out.checks.push(check(name, expr));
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

/// Where `word` (uppercase) stands outside quotes and parentheses in `text`, from `from` on.
fn find_word(text: &str, word: &str, from: usize) -> Option<usize> {
    let mut depth = 0_i32;
    let mut quote: Option<char> = None;
    let mut before = ' ';
    for (i, c) in text.char_indices().skip_while(|(i, _)| *i < from) {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                '\'' | '"' | '`' => quote = Some(c),
                '[' => quote = Some(']'),
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0
                    && !before.is_alphanumeric()
                    && before != '_'
                    && text
                        .get(i..i + word.len())
                        .is_some_and(|t| t.eq_ignore_ascii_case(word))
                    && !text[i + word.len()..]
                        .starts_with(|c: char| c.is_alphanumeric() || c == '_') =>
                {
                    return Some(i);
                }
                _ => {}
            }
        }
        before = c;
    }
    None
}

/// `length("name") <= 40`, `typeof("n") IN ('integer', 'null')`, `"score" BETWEEN -2147483648 AND 2147483647`: the checks that
/// give a SQLite column the range of its declared type. `declared` is the column definition in
/// front of the check: a length is the type's only when the type says the same number, a range
/// only when it is that of a whole number of bytes. Anything else is a check of the app's own.
fn is_type_check(expr: &str, declared: &str) -> bool {
    let e = expr.trim();
    if let Some(rest) = e.strip_prefix("length(") {
        return rest.split_once(") <= ").is_some_and(|(_, n)| {
            !n.is_empty()
                && n.chars().all(|c| c.is_ascii_digit())
                && declared.contains(&format!("({n})"))
        });
    }
    if let Some(rest) = e.strip_prefix("typeof(") {
        return rest.ends_with(") IN ('integer', 'null')");
    }
    e.split_once(" BETWEEN ").is_some_and(|(col, range)| {
        col.starts_with('"')
            && range
                .split_once(" AND ")
                .and_then(|(lo, hi)| Some((lo.parse::<i128>().ok()?, hi.parse::<i128>().ok()?)))
                .is_some_and(|(lo, hi)| {
                    (1..=8).any(|bytes| hi == (1_i128 << (bytes * 8 - 1)) - 1) && lo == -hi - 1
                })
    })
}

fn balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

fn pg_action(code: &str) -> DbAction {
    match code {
        "r" => DbAction::Restrict,
        "c" => DbAction::Cascade,
        "n" => DbAction::SetNull,
        "d" => DbAction::SetDefault,
        _ => DbAction::NoAction,
    }
}

fn sqlite_action(raw: &str) -> DbAction {
    match raw.to_ascii_uppercase().as_str() {
        "RESTRICT" => DbAction::Restrict,
        "CASCADE" => DbAction::Cascade,
        "SET NULL" => DbAction::SetNull,
        "SET DEFAULT" => DbAction::SetDefault,
        _ => DbAction::NoAction,
    }
}

/// Rails' `serial?`: the default is `nextval('<seq>')` and `<seq>` is exactly the name
/// `serial` would have given it, `<table>_<column>_seq[n]` cut to 63 bytes the way Postgres
/// does. A column that merely draws from some other (or a hand-named) sequence is not serial.
fn is_serial_default(table: &str, column: &str, default: &str) -> bool {
    let Some(rest) = default.strip_prefix("nextval('") else {
        return false;
    };
    let Some(name) = rest.strip_suffix("'::regclass)") else {
        return false;
    };
    let name = name.trim_matches('"');
    let Some(at) = name.rfind("_seq") else {
        return false;
    };
    let suffix = &name[at + 1..];
    if !suffix[3..].bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    #[allow(clippy::items_after_statements, reason = "helper by its single use")]
    const MAX: i64 = 63;
    let len = |s: &str| i64::try_from(s.len()).unwrap_or(i64::MAX);
    let mut over = len(table) + len(column) + len(suffix) + 2 - MAX;
    let mut table = table.to_string();
    let mut column = column.to_string();
    if over > 0 {
        let keep = ((MAX - len(suffix) - 2) / 2).min(len(&column));
        over -= len(&column) - keep;
        let cut = usize::try_from(keep - over.min(0)).unwrap_or(0);
        column.truncate(cut);
    }
    if over > 0 {
        table.truncate(usize::try_from(len(&table) - over).unwrap_or(0));
    }
    name == format!("{table}_{column}_{suffix}")
}

/// A declared type's head (its name, a trailing qualifier kept) and its numeric arguments.
fn type_head_args(base: &str) -> (String, Vec<u32>) {
    match base.find('(') {
        Some(open) => {
            let close = base.rfind(')').unwrap_or(base.len());
            let tail = base[close + 1..].trim();
            let args: Vec<u32> = base[open + 1..close]
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (
                format!(
                    "{}{}",
                    base[..open].trim(),
                    if tail.is_empty() {
                        String::new()
                    } else {
                        format!(" {tail}")
                    }
                ),
                args,
            )
        }
        None => (base.trim().to_owned(), Vec::new()),
    }
}

/// A column's type, limit, precision and scale.
type TypeShape = (DbColumnType, Option<u32>, Option<u32>, Option<u32>);

/// The shape of an integer, floating-point or numeric type head; `None` for every other head.
fn numeric_shape(head: &str, args: &[u32]) -> Option<TypeShape> {
    Some(match head {
        "smallint" | "int2" => (DbColumnType::SmallInt, args.first().copied(), None, None),
        "integer" | "int" | "int4" | "mediumint" => {
            (DbColumnType::Integer, args.first().copied(), None, None)
        }
        "bigint" | "int8" => (DbColumnType::BigInt, args.first().copied(), None, None),
        "real" | "float4" | "float" if args.is_empty() => (DbColumnType::Real, None, None, None),
        "double precision" | "double" | "float8" => (DbColumnType::Double, None, None, None),
        "numeric" | "decimal" => (
            DbColumnType::Numeric,
            None,
            args.first().copied(),
            args.get(1).copied(),
        ),
        _ => return None,
    })
}

/// The shape of a non-numeric type head (`Other` for an unknown one).
fn other_shape(head: &str, args: &[u32]) -> TypeShape {
    match head {
        "character varying" | "varchar" | "character" | "char" | "nvarchar"
        | "varying character" => (DbColumnType::Varchar, args.first().copied(), None, None),
        "text" | "clob" => (DbColumnType::LongText, args.first().copied(), None, None),
        "boolean" | "bool" => (DbColumnType::Boolean, args.first().copied(), None, None),
        "date" => (DbColumnType::Day, None, None, None),
        "time" | "time without time zone" => {
            (DbColumnType::TimeOfDay, None, args.first().copied(), None)
        }
        "datetime" | "timestamp" | "timestamp without time zone" => {
            (DbColumnType::Moment, None, args.first().copied(), None)
        }
        "timestamptz" | "timestamp with time zone" => {
            (DbColumnType::MomentTz, None, args.first().copied(), None)
        }
        "bytea" | "blob" | "binary" | "varbinary" => {
            (DbColumnType::Blob, args.first().copied(), None, None)
        }
        "interval" => (DbColumnType::Other, None, args.first().copied(), None),
        "uuid" => (DbColumnType::Guid, None, None, None),
        // PG `money` is fixed-point with two fractional digits (Rails reports scale 2)
        "money" => (DbColumnType::Other, None, None, Some(2)),
        "json" => (DbColumnType::JsonPlain, None, None, None),
        "jsonb" => (DbColumnType::JsonBinary, None, None, None),
        _ => (DbColumnType::Other, None, None, None),
    }
}

/// The limits Rails' PostgreSQL type map adds to what the declared type spells: the widths of the
/// number types, and the length of a bit string. An array has its element's limit.
fn pg_limit(sql_type: &str) -> Option<u32> {
    let (head, args) = type_head_args(sql_type.trim_end_matches("[]"));
    match head.as_str() {
        "smallint" => Some(2),
        "integer" => Some(4),
        "bigint" => Some(8),
        "real" => Some(24),
        "bit" | "bit varying" => args.first().copied(),
        _ => None,
    }
}

fn column_of(name: String, sql_type: &str, null: bool, default: Option<&str>) -> DbColumn {
    let lower = sql_type.trim().to_ascii_lowercase();
    let array = lower.ends_with("[]");
    let base = lower.trim_end_matches("[]");
    let (head, args) = type_head_args(base);
    let (ty, limit, precision, scale) =
        numeric_shape(&head, &args).unwrap_or_else(|| other_shape(&head, &args));
    DbColumn {
        name,
        sql_type: sql_type.to_owned(),
        ty,
        array,
        null,
        default: default.and_then(|d| parse_default(d, ty == DbColumnType::Blob)),
        limit,
        precision,
        scale,
        primary_key: false,
        auto_increment: false,
        comment: None,
        collation: None,
        generated: None,
        generated_virtual: false,
        identity: false,
        serial: false,
        default_sql: None,
        domain_base: None,
    }
}

/// The `COLLATE` of one column in a SQLite `CREATE TABLE` text (the pragmas do not report
/// it). The column list is split at top-level commas, so `decimal(6, 2)` stays whole.
fn sqlite_collation(create: &str, column: &str) -> Option<String> {
    let open = create.find('(')?;
    let body = &create[open + 1..];
    for part in top_level_parts(body) {
        if let ControlFlow::Break(found) = part_collation(part, column) {
            return found;
        }
    }
    None
}

/// The column-list entries of a `CREATE TABLE` body, split at top-level commas and ended at the
/// closing parenthesis; quoted text is skipped.
fn top_level_parts(body: &str) -> Vec<&str> {
    let (mut depth, mut start, mut quote) = (0i32, 0usize, None::<char>);
    let mut parts = Vec::new();
    for (at, ch) in body.char_indices() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'' | '`') => quote = Some(ch),
            (None, '(') => depth += 1,
            (None, ')') if depth == 0 => {
                parts.push(&body[start..at]);
                break;
            }
            (None, ')') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(&body[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts
}

/// The collation of `column` when `part` defines it (`Break`, `None` for none or an unreadable
/// entry), `Continue` when `part` is another column's.
fn part_collation(part: &str, column: &str) -> ControlFlow<Option<String>> {
    let def = part.trim();
    let Some(name_end) = part_name_end(def) else {
        return ControlFlow::Break(None);
    };
    let name = bare(&def[..name_end]);
    if !name.eq_ignore_ascii_case(column) {
        return ControlFlow::Continue(());
    }
    ControlFlow::Break(collate_word(&def[name_end..]))
}

/// The byte length of the (possibly quoted) column name a column-list entry starts with.
fn part_name_end(def: &str) -> Option<usize> {
    Some(match def.chars().next()? {
        q @ ('"' | '`' | '\'') => quoted_end(def, q)?,
        '[' => def.find(']')? + 1,
        _ => def.find(char::is_whitespace).unwrap_or(def.len()),
    })
}

/// The collation name after `COLLATE` in the rest of a column definition.
fn collate_word(rest: &str) -> Option<String> {
    let upper = rest.to_ascii_uppercase();
    let at = upper.find("COLLATE")? + "COLLATE".len();
    let word: String = rest[at..]
        .trim_start()
        .trim_start_matches(['"', '`', '\''])
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!word.is_empty()).then_some(word)
}

/// The bytes of a hex string, read as text (a binary default is a string in Rails too).
fn hex_text(h: &str) -> Option<String> {
    if h.is_empty() || !h.len().is_multiple_of(2) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16))
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether a default is a number with a fraction that a cast rounds: `(2.7)::integer`.
pub(super) fn is_rounded(default: &str) -> bool {
    let Some((number, cast)) = default.trim().rsplit_once("::") else {
        return false;
    };
    let number = number.trim_matches(|c| matches!(c, '(' | ')' | '\''));
    matches!(cast, "smallint" | "integer" | "bigint")
        && number.parse::<i64>().is_err()
        && number.parse::<f64>().is_ok()
}

/// A default's text with PostgreSQL's wrapping parentheses and casts peeled off. A cast that changes the
/// value (`'abcdef'::character varying(3)`) stays.
fn peel_casts(mut s: &str) -> &str {
    // PostgreSQL wraps a literal in parentheses and casts (`('some text'::pg_catalog.text)::text`): peel both until
    // neither is left.
    loop {
        while let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            if !balanced(inner) {
                break;
            }
            s = inner.trim();
        }
        let Some(at) = s.rfind("::") else { break };
        let head = s[..at].trim();
        let wrapped = head.starts_with('\'') || (head.starts_with('(') && head.ends_with(')'));
        if s[at..].contains(['\'', '(']) || is_rounded(s) || !wrapped && s.contains('(') {
            break;
        }
        s = head;
    }
    s
}

/// The hex digits of a binary literal: SQLite's `x'..'`, and PostgreSQL's `'\x..'` in a `bytea` column.
fn hex_literal(s: &str, bytea: bool) -> Option<&str> {
    s.strip_prefix("x'")
        .or_else(|| s.strip_prefix("X'"))
        .or_else(|| s.strip_prefix("'\\x").filter(|_| bytea))
        .and_then(|x| x.strip_suffix('\''))
        .filter(|h| h.len().is_multiple_of(2) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Rails' `column.default`: the literal without quotes or a cast. A `binary` column's
/// default is printed as hex (`x'..'` on SQLite, `'\x..'::bytea` on PostgreSQL); it reads
/// back as the bytes' text.
fn parse_default(raw: &str, binary: bool) -> Option<DbDefault> {
    let s = peel_casts(raw.trim());
    let s = s.trim();
    if s.eq_ignore_ascii_case("null") {
        return None;
    }
    if let Some(text) = hex_literal(s, true).filter(|_| binary).and_then(hex_text) {
        return Some(DbDefault::Literal(text));
    }
    // One quoted text from end to end; `'a' || 'b'` only starts and ends as one.
    for (quote, doubled) in [('\'', "''"), ('"', "\"\"")] {
        let inner = s
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            .filter(|inner| !inner.replace(doubled, "").contains(quote));
        if let Some(inner) = inner {
            return Some(DbDefault::Literal(
                inner.replace(doubled, &quote.to_string()),
            ));
        }
    }
    // SQLite reads a double-quoted default as a string.
    if let Some(q) = s
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .map(|q| q.replace("\"\"", "\0"))
        .filter(|q| !q.contains('"'))
    {
        return Some(DbDefault::Literal(q.replace('\0', "\"")));
    }
    let literal = s.parse::<f64>().is_ok()
        || s.eq_ignore_ascii_case("true")
        || s.eq_ignore_ascii_case("false");
    Some(if literal {
        DbDefault::Literal(s.to_owned())
    } else {
        DbDefault::Expression(s.to_owned())
    })
}

/// The expression of a generated column, read from the table's `CREATE TABLE` text: the
/// balanced `( .. )` after the column's `AS` (`GENERATED ALWAYS` is optional). SQLite's
/// pragmas do not report it.
fn sqlite_generated_expr(sql: &str, column: &str) -> Option<String> {
    let lower = sql.to_ascii_lowercase();
    let bytes = sql.as_bytes();
    let mut from = 0;
    let at = loop {
        let i = lower[from..].find(&column.to_ascii_lowercase())? + from;
        let before = i.checked_sub(1).map_or(b' ', |p| bytes[p]);
        let after = bytes.get(i + column.len()).copied().unwrap_or(b' ');
        let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if !word(before) && !word(after) {
            break i + column.len();
        }
        from = i + column.len();
    };
    let rest = &lower[at..];
    let a = rest.find(" as ").or_else(|| rest.find(" as("))? + at;
    let open = sql[a..].find('(')? + a;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(sql[open + 1..i].trim().to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod column_of_tests {
    use super::*;

    #[test]
    fn a_type_suffix_after_the_arguments_stays_in_the_type_name() {
        // The text after `)` is the rest of the name, without the `)`.
        let c = column_of("t".into(), "timestamp(3) with time zone", true, None);
        assert_eq!(c.precision, Some(3));
        assert!(matches!(c.ty, DbColumnType::MomentTz), "{:?}", c.ty);
    }
}

/// Rails `connection.type_map.lookup(sql_type).type` for SQLite, whose declared types are looked up by
/// string (PostgreSQL looks up by OID): `"varchar(255)"` is `"string"`, `"NUMBER(2,8)"` is `"decimal"`.
/// `None` when the type map has no entry for the string.
#[must_use]
pub fn sqlite_lookup_type(sql_type: &str) -> Option<&'static str> {
    super::dump::sqlite_type_name(sql_type)
}

/// Rails `connection.type_map.lookup(sql_type).send(:_limit)` for SQLite: `bigint` is an 8-byte integer; every other
/// integer type reports no limit of its own. `None` for a type with no limit.
#[must_use]
pub fn sqlite_lookup_limit(sql_type: &str) -> Option<u32> {
    let lower = sql_type.trim().to_ascii_lowercase();
    (sqlite_lookup_type(sql_type) == Some("integer") && lower.starts_with("bigint")).then_some(8)
}

/// Rails `connection.type_map.lookup(sql_type).cast(value)` for a SQLite `decimal(p, s)` / `numeric(p)` / `number(p, s)`
/// column: the float read as a decimal at the declared scale (`decimal(2)` has scale 0, so `2.1` casts to `2`).
/// `None` when the declared type is not a decimal.
#[must_use]
pub fn sqlite_cast_decimal(sql_type: &str, value: f64) -> Option<crate::types::Decimal> {
    if sqlite_lookup_type(sql_type) != Some("decimal") {
        return None;
    }
    let scale = sql_type
        .split_once('(')
        .and_then(|(_, rest)| rest.split(')').next())
        .and_then(|args| args.split(',').nth(1))
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let exact = crate::types::Decimal::try_from(value).ok()?;
    Some(exact.round_dp(scale))
}

/// Rails' `column.type` symbol for a declared type text (see [`DbColumn::rails_type`]).
#[must_use]
pub(crate) fn rails_type_of(sql_type: &str) -> String {
    let t = sql_type.to_ascii_lowercase();
    let base = t.split('(').next().unwrap_or(&t).trim();
    let base = base.trim_matches('"');
    let word = match base {
        "character varying" | "varchar" | "character" | "char" | "bpchar" | "name" | "nvarchar"
        | "nchar" => "string",
        "text" | "tinytext" | "mediumtext" | "longtext" | "clob" => "text",
        "integer" | "int" | "int4" | "smallint" | "int2" | "bigint" | "int8" | "serial"
        | "bigserial" => "integer",
        "numeric" | "decimal" => "decimal",
        "real" | "double precision" | "float" | "float4" | "float8" | "double" => "float",
        "boolean" | "bool" => "boolean",
        "date" => "date",
        "time" | "time without time zone" | "time with time zone" | "timetz" => "time",
        "timestamp"
        | "timestamp without time zone"
        | "timestamp with time zone"
        | "timestamptz"
        | "datetime" => "datetime",
        "bytea" | "blob" | "binary" | "varbinary" => "binary",
        "bit varying" | "varbit" => "bit_varying",
        "int4range" | "int8range" | "numrange" | "tsrange" | "tstzrange" | "daterange" => base,
        other => other,
    };
    word.to_owned()
}

// ----------------------------------------------------------------------------- PostgreSQL type map

/// What a PostgreSQL type is to the adapter's type map (Rails `type_map.lookup(oid)`): an integer of a size, an array
/// of a subtype, a range of a subtype, or another type the map only names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PgTypeKind {
    /// `int2` / `int4` / `int8`: the byte size of the limit.
    Integer {
        /// The integer's size in bytes: 2, 4 or 8.
        bytes: u32,
    },
    /// `type[]`.
    Array(Box<PgType>),
    /// `int4range`, `daterange`, ..
    Range(Box<PgType>),
    /// Any other type: neither an integer, an array nor a range.
    Other,
}

/// One entry of the PostgreSQL type map, read from `pg_type` / `pg_range`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgType {
    /// The type's `pg_type.oid`.
    pub oid: u32,
    /// The type's `pg_type.typname` (`int4`, `_text` for an array).
    pub name: String,
    /// `pg_type.typdelim`: the separator between an array's elements (`,`, `;` for `box`).
    pub delimiter: char,
    /// What the type is to the type map: integer, array, range or other.
    pub(crate) kind: PgTypeKind,
}

impl PgType {
    /// Rails `OID::Array#delimiter`.
    #[must_use]
    pub const fn delimiter(&self) -> char {
        self.delimiter
    }

    /// Rails `type.serialize(array)` for an array of integers: `{1,2}`; a value past the element type's limit is
    /// `Error::ValueOutOfRange` (Rails `ActiveModel::RangeError`).
    ///
    /// # Errors
    /// An element does not fit the subtype, or the type is not an integer array.
    pub fn serialize_integer_array(&self, values: &[i64]) -> Result<String> {
        let PgTypeKind::Array(sub) = &self.kind else {
            return Err(Error::Configuration(format!(
                "{} is not an array type",
                self.name
            )));
        };
        let parts = values
            .iter()
            .map(|v| sub.serialize_integer(*v))
            .collect::<Result<Vec<_>>>()?;
        Ok(format!("{{{}}}", parts.join(&self.delimiter.to_string())))
    }

    /// Rails `type.serialize(lo..hi)` for an integer range: `[lo,hi]` (`[lo,hi)` when `exclude_end`).
    ///
    /// # Errors
    /// A bound does not fit the subtype, or the type is not an integer range.
    pub fn serialize_integer_range(&self, lo: i64, hi: i64, exclude_end: bool) -> Result<String> {
        let PgTypeKind::Range(sub) = &self.kind else {
            return Err(Error::Configuration(format!(
                "{} is not a range type",
                self.name
            )));
        };
        Ok(format!(
            "[{},{}{}",
            sub.serialize_integer(lo)?,
            sub.serialize_integer(hi)?,
            if exclude_end { ')' } else { ']' }
        ))
    }

    fn serialize_integer(&self, value: i64) -> Result<String> {
        let PgTypeKind::Integer { bytes } = self.kind else {
            return Err(Error::Configuration(format!(
                "{} is not an integer type",
                self.name
            )));
        };
        match crate::types::cast::integer_for_write(&value.to_string(), bytes) {
            Ok(_) => Ok(value.to_string()),
            Err(e) => Err(Error::ValueOutOfRange {
                column: None,
                message: e.to_string(),
            }),
        }
    }
}

impl SchemaReader<'_> {
    /// Rails `connection.send(:type_map).lookup(oid)` (PostgreSQL): the type, with the subtype of an array or range
    /// read from the catalog. `None` when the oid names no type.
    #[must_use = "the catalog is read when the future is awaited"]
    pub fn pg_type<'a>(
        &'a self,
        oid: u32,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<PgType>>> + Send + 'a>>
    {
        Box::pin(async move {
            if !self.postgres() {
                return Err(Error::Unsupported {
                    feature: "type map",
                    dialect: self.exec.dialect(),
                });
            }
            let row = crate::raw::query::<(String, String, i64, String, Option<i64>)>(
                "SELECT t.typname::text, t.typdelim::text, t.typelem::int8, t.typtype::text, \
                        (SELECT rngsubtype::int8 FROM pg_range WHERE rngtypid = t.oid) \
                 FROM pg_type t WHERE t.oid = $1::int8::oid",
            )
            .bind(i64::from(oid))
            .__in_first(&self.exec)
            .await?;
            let Some((name, delim, elem, typtype, range_sub)) = row else {
                return Ok(None);
            };
            let delimiter = delim.chars().next().unwrap_or(',');
            let integer = |n: &str| match n {
                "int2" => Some(2),
                "int4" => Some(4),
                "int8" => Some(8),
                _ => None,
            };
            let kind = if let Some(bytes) = integer(&name) {
                PgTypeKind::Integer { bytes }
            } else if let Some(sub) = range_sub.filter(|_| typtype == "r") {
                match Box::pin(self.pg_type(u32::try_from(sub).unwrap_or(0))).await? {
                    Some(sub) => PgTypeKind::Range(Box::new(sub)),
                    None => PgTypeKind::Other,
                }
            } else if elem != 0 && name.starts_with('_') {
                match Box::pin(self.pg_type(u32::try_from(elem).unwrap_or(0))).await? {
                    Some(sub) => PgTypeKind::Array(Box::new(sub)),
                    None => PgTypeKind::Other,
                }
            } else {
                PgTypeKind::Other
            };
            Ok(Some(PgType {
                oid,
                name,
                delimiter,
                kind,
            }))
        })
    }
}
