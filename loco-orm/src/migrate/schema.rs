//! The schema DSL. `Schema` records operations; nothing here
//! touches a database. Table and column names are strings on purpose: a migration is a
//! frozen record of a past schema.

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DdlOp, DefaultDef, Deferral, ExclusionDef,
    FkAction, ForeignKeyDef, ForeignKeyGiven, IndexDef, Precision, Presence, TableDef, UniqueDef,
};
use crate::error::Dialect;
use crate::exec::Connection;
use std::fmt::Write as _;

use super::data::{DataFuture, DataStep, Work};

use super::catalog::{index_name, MAX_IDENTIFIER};
use super::probe::Probe;

use super::recorded::{
    ColumnSpec, ExclusionSpec, ForeignKeySpec, IndexSpec, RecordedOp, ReferenceSpec, TableSpec,
    UniqueSpec,
};
use crate::pg_value::PgKind;
use crate::types::{Bind, SqlType};

/// A column default: a value (`0`, `"draft"`, `true`, …), SQL (`DefaultValue::sql`), or
/// none (`DefaultValue::none`).
#[derive(Clone, Debug, PartialEq)]
pub struct DefaultValue(pub(crate) Option<DefaultDef>);

impl DefaultValue {
    /// No default.
    #[must_use]
    pub const fn none() -> Self {
        Self(None)
    }

    /// A default computed by SQL, for example `now()` or `CURRENT_TIMESTAMP`.
    pub fn sql(expr: impl Into<String>) -> Self {
        Self(Some(DefaultDef::Sql(expr.into())))
    }
}

impl<T: SqlType> From<T> for DefaultValue {
    fn from(value: T) -> Self {
        Self(Some(DefaultDef::Value(value.to_bind())))
    }
}

impl From<&str> for DefaultValue {
    fn from(value: &str) -> Self {
        Self(Some(DefaultDef::Value(Bind::Text(value.to_owned()))))
    }
}

/// A referential action for `on_delete` / `on_update`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDelete {
    /// `ON DELETE RESTRICT` (Rails `:restrict`).
    Restrict,
    /// `ON DELETE CASCADE` (Rails `:cascade`).
    Cascade,
    /// `ON DELETE SET NULL` (Rails `:nullify`).
    SetNull,
    /// `NO ACTION`, the database default.
    NoAction,
    /// `SET DEFAULT`: the column falls back to its default.
    SetDefault,
}

impl OnDelete {
    const fn action(self) -> FkAction {
        match self {
            Self::Restrict => FkAction::Restrict,
            Self::Cascade => FkAction::Cascade,
            Self::SetNull => FkAction::SetNull,
            Self::NoAction => FkAction::NoAction,
            Self::SetDefault => FkAction::SetDefault,
        }
    }
}

/// A column collation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Collation {
    /// PostgreSQL `"C"`, SQLite `BINARY`.
    Binary,
    /// SQLite `NOCASE`; PostgreSQL `Unsupported`.
    NoCase,
    /// Passed through, quoted: `de_DE`, or `app."german"` with its schema.
    Named(String),
}

/// One or more column names: `"a"`, `["a", "b"]`, a `Vec`.
pub trait Columns {
    #[doc(hidden)]
    fn __columns(self) -> Vec<String>;
}

impl Columns for &str {
    fn __columns(self) -> Vec<String> {
        vec![self.to_owned()]
    }
}
impl Columns for String {
    fn __columns(self) -> Vec<String> {
        vec![self]
    }
}
impl<const N: usize> Columns for [&str; N] {
    fn __columns(self) -> Vec<String> {
        self.iter().map(|c| (*c).to_owned()).collect()
    }
}
impl Columns for &[&str] {
    fn __columns(self) -> Vec<String> {
        self.iter().map(|c| (*c).to_owned()).collect()
    }
}
impl Columns for Vec<&str> {
    fn __columns(self) -> Vec<String> {
        self.into_iter().map(str::to_owned).collect()
    }
}
impl Columns for Vec<String> {
    fn __columns(self) -> Vec<String> {
        self
    }
}

/// What undoes `set_schema_search_path`.
const DEFAULT_SEARCH_PATH: &str = "SET search_path TO DEFAULT";

/// One recorded operation and how to invert it.
#[derive(Clone, Debug)]
pub struct Op {
    /// The operation with its arguments; its verb starts the description.
    pub recorded: RecordedOp,
    pub target: String,
    pub steps: Vec<DdlOp>,
    pub inverse: Option<(RecordedOp, Vec<DdlOp>)>,
    /// The inverse of an operation that has none: running it fails before any
    /// statement with `Error::Irreversible`.
    pub irreversible: bool,
    /// `Migration[7.0]` and older: the table name is not held to the identifier limit
    /// (`_uses_legacy_table_name`); the database truncates or accepts it.
    pub long_names: bool,
    /// Only on this dialect (`Schema::on`).
    pub only: Option<Dialect>,
    /// The Rust closures the `DdlOp::Data` steps of `steps` and of `inverse` name.
    pub data: Vec<DataStep>,
}

impl Op {
    fn new(
        recorded: RecordedOp,
        target: impl Into<String>,
        steps: Vec<DdlOp>,
        inverse: Option<(RecordedOp, Vec<DdlOp>)>,
    ) -> Self {
        Self {
            recorded,
            target: target.into(),
            steps,
            inverse,
            irreversible: false,
            long_names: false,
            only: None,
            data: Vec::new(),
        }
    }

    pub fn description(&self) -> String {
        format!("{} {}", self.recorded.verb(), self.target)
    }

    /// Whether this is `set_schema_search_path`.
    fn sets_search_path(&self) -> bool {
        matches!(&self.recorded, RecordedOp::Execute { sql, down: Some(down) }
            if down == DEFAULT_SEARCH_PATH && sql.starts_with("SET search_path TO "))
    }

    fn invert(&self) -> Self {
        match &self.inverse {
            Some((recorded, steps)) if !self.irreversible => Self {
                recorded: recorded.clone(),
                target: self.target.clone(),
                steps: steps.clone(),
                inverse: Some((self.recorded.clone(), self.steps.clone())),
                irreversible: false,
                long_names: self.long_names,
                only: self.only,
                data: self.data.clone(),
            },
            _ => Self {
                recorded: match &self.recorded {
                    RecordedOp::Irreversible(op) => RecordedOp::Irreversible(op.clone()),
                    other => RecordedOp::Irreversible(Box::new(other.clone())),
                },
                target: self.target.clone(),
                steps: Vec::new(),
                inverse: None,
                irreversible: true,
                long_names: self.long_names,
                only: self.only,
                data: self.data.clone(),
            },
        }
    }

    /// True when a step must run outside a transaction (`concurrently()`).
    pub fn concurrently(&self) -> bool {
        self.steps
            .iter()
            .any(|s| matches!(s, DdlOp::AddIndex(i) | DdlOp::RemoveIndex(i) if i.concurrently))
    }
}

/// Rails' index name: `index_<table>_on_<a>_and_<b>` (`catalog::index_name`).
pub(super) fn default_index_name(table: &str, def: &IndexDef) -> String {
    index_name(table, &def.columns, def.expression.as_deref())
}

/// The first ten hex digits of the SHA-256 of `identifier` (Rails `OpenSSL::Digest::SHA256.hexdigest(identifier).first(10)`).
fn rails_hash(identifier: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(identifier.as_bytes());
    let mut out = String::with_capacity(10);
    for byte in digest.iter().take(5) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// A check constraint's name: the one given, verbatim (Rails `check_constraint_name`,
/// abstract/schema_statements.rb:1855-1863, `options.fetch(:name)`), else `chk_rails_<hash of
/// "<table>_<expression>_chk">`. An empty `name` is "none given".
fn check_name(table: &str, name: &str, sql: Option<&str>) -> String {
    match sql {
        Some(sql) if name.is_empty() => {
            format!("chk_rails_{}", rails_hash(&format!("{table}_{sql}_chk")))
        }
        _ => name.to_owned(),
    }
}

/// A foreign key's default name (Rails `foreign_key_name`, abstract/schema_statements.rb:1810-1818):
/// `fk_rails_<hash of "<table>_<columns joined by _and_>_fk">`.
pub(super) fn fk_name(table: &str, columns: &[String]) -> String {
    format!(
        "fk_rails_{}",
        rails_hash(&format!("{table}_{}_fk", columns.join("_and_")))
    )
}

// ---------------------------------------------------------------------------
// Column builder

/// A column's type and modifiers. Columns are `NOT NULL` unless `null()` is called.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct ColumnBuilder {
    pub(crate) def: ColumnDef,
    index: bool,
    typed: bool,
    /// `null()` or `not_null()` was called (a `change_column` leaves nullability alone otherwise).
    null_given: bool,
    default_given: bool,
    /// `datetime()` named the type (not a zoned `timestamp()`): `Migration[6.1]` makes it a `timestamp`.
    datetime_alias: bool,
    /// `Migration[7.0]` and older: its index is not given a shortened name.
    legacy_index: bool,
    errors: Vec<String>,
}

macro_rules! column_types {
    ($($(#[$doc:meta])* $method:ident => $ty:expr;)+) => {
        impl ColumnBuilder {
            $(
                $(#[$doc])*
                pub fn $method(&mut self) -> &mut Self {
                    self.set_type($ty)
                }
            )+
        }
        impl TableBuilder {
            $(
                $(#[$doc])*
                pub fn $method(&mut self, name: &str) -> &mut ColumnBuilder {
                    self.push_column(name, $ty)
                }
            )+
        }
    };
}

column_types! {
    /// `boolean`.
    boolean => ColType::Boolean;
    /// `smallint` (`i16`).
    small_integer => ColType::SmallInt;
    /// `integer` (`i32`).
    integer => ColType::Integer;
    /// `bigint` (`i64`).
    bigint => ColType::BigInt;
    /// `double precision` on PostgreSQL, as in Rails; an `f32` or `f64` field reads it. As the
    /// element of an array it is `real` (`Vec<f32>`).
    float => ColType::Float;
    /// `real` (`f32`).
    real => ColType::Real;
    /// `double precision` (`f64`).
    double => ColType::Double;
    /// `varchar`; `limit(n)` bounds it.
    string => ColType::String(None);
    /// `text`.
    text => ColType::Text;
    /// `bytea` / `blob`.
    binary => ColType::Binary;
    /// `date`.
    date => ColType::Date;
    /// `time`.
    time => ColType::Time;
    /// A timestamp with time zone (`Timestamp`).
    timestamp => ColType::Timestamp;
    /// `numeric` with no precision or scale (Rails `t.decimal :x`): any number of
    /// digits on PostgreSQL.
    decimal_unbounded => ColType::Decimal(None);
    /// `uuid` / `char(36)`.
    uuid => ColType::Uuid;
    /// `jsonb` / `json`.
    json => ColType::Json;
    /// `jsonb` (PostgreSQL's binary JSON).
    jsonb => ColType::Jsonb;
    /// PostgreSQL `xml` (`Error::Unsupported` on SQLite).
    xml => ColType::Xml;
    /// PostgreSQL `int4range` (`PgRange<i32>`).
    int4range => ColType::Pg(PgKind::Int4Range);
    /// PostgreSQL `int8range` (`PgRange<i64>`).
    int8range => ColType::Pg(PgKind::Int8Range);
    /// PostgreSQL `numrange` (`PgRange<Decimal>`).
    numrange => ColType::Pg(PgKind::NumRange);
    /// PostgreSQL `daterange`.
    daterange => ColType::Pg(PgKind::DateRange);
    /// PostgreSQL `tsrange`.
    tsrange => ColType::Pg(PgKind::TsRange);
    /// PostgreSQL `tstzrange`.
    tstzrange => ColType::Pg(PgKind::TstzRange);
    /// PostgreSQL `int4multirange` (`PgMultirange<i32>`).
    int4multirange => ColType::Pg(PgKind::Int4Multirange);
    /// PostgreSQL `int8multirange`.
    int8multirange => ColType::Pg(PgKind::Int8Multirange);
    /// PostgreSQL `nummultirange`.
    nummultirange => ColType::Pg(PgKind::NumMultirange);
    /// PostgreSQL `datemultirange`.
    datemultirange => ColType::Pg(PgKind::DateMultirange);
    /// PostgreSQL `tsmultirange`.
    tsmultirange => ColType::Pg(PgKind::TsMultirange);
    /// PostgreSQL `tstzmultirange`.
    tstzmultirange => ColType::Pg(PgKind::TstzMultirange);
    /// PostgreSQL `hstore` (needs the extension).
    hstore => ColType::Pg(PgKind::Hstore);
    /// PostgreSQL `hstore[]` (`HstoreArray`).
    hstore_array => ColType::Pg(PgKind::HstoreArray);
    /// PostgreSQL `citext`, case-insensitive text (needs the extension).
    citext => ColType::Pg(PgKind::Citext);
    /// PostgreSQL `ltree`, a label path (needs the extension; Rails `t.ltree`).
    ltree => ColType::Pg(PgKind::Ltree);
    /// PostgreSQL `serial` (`integer` drawing from its own `<table>_<column>_seq`; Rails
    /// `t.serial`, `NOT NULL` unless `.null()`). `Error::Unsupported` on SQLite.
    serial => ColType::Raw("serial".to_owned());
    /// PostgreSQL `bigserial` (Rails `t.bigserial`). `Error::Unsupported` on SQLite.
    bigserial => ColType::Raw("bigserial".to_owned());
    /// PostgreSQL `smallserial`. `Error::Unsupported` on SQLite.
    smallserial => ColType::Raw("smallserial".to_owned());
    /// PostgreSQL `tsvector`, a full-text search document.
    tsvector => ColType::Pg(PgKind::Tsvector);
    /// PostgreSQL `tsquery`, a full-text search query.
    tsquery => ColType::Pg(PgKind::Tsquery);
    /// PostgreSQL `bit` with no length (one bit).
    bit_unsized => ColType::Bits { varying: false, length: None };
    /// PostgreSQL `bit varying` with no length limit.
    bit_varying_unsized => ColType::Bits { varying: true, length: None };
    /// PostgreSQL `point`.
    point => ColType::Pg(PgKind::Point);
    /// PostgreSQL `line`.
    line => ColType::Pg(PgKind::Line);
    /// PostgreSQL `lseg`.
    lseg => ColType::Pg(PgKind::LSeg);
    /// PostgreSQL `box`.
    box_ => ColType::Pg(PgKind::Box);
    /// PostgreSQL `path`.
    path => ColType::Pg(PgKind::Path);
    /// PostgreSQL `polygon`.
    polygon => ColType::Pg(PgKind::Polygon);
    /// PostgreSQL `circle`.
    circle => ColType::Pg(PgKind::Circle);
    /// PostgreSQL `money`.
    money => ColType::Pg(PgKind::Money);
    /// PostgreSQL `interval`.
    interval => ColType::Pg(PgKind::Interval);
    /// PostgreSQL `oid`.
    oid => ColType::Pg(PgKind::Oid);
    /// PostgreSQL `inet`.
    inet => ColType::Pg(PgKind::Inet);
    /// PostgreSQL `cidr`.
    cidr => ColType::Pg(PgKind::Cidr);
    /// PostgreSQL `macaddr`.
    macaddr => ColType::Pg(PgKind::MacAddr);
}

impl ColumnBuilder {
    pub(super) fn new(name: &str, ty: ColType) -> Self {
        Self {
            def: ColumnDef::new(name, ty),
            index: false,
            typed: true,
            null_given: false,
            default_given: false,
            datetime_alias: false,
            legacy_index: false,
            errors: Vec::new(),
        }
    }

    /// The same definition for a column called `name`.
    pub(super) fn named(&self, name: &str) -> Self {
        let mut column = self.clone();
        name.clone_into(&mut column.def.name);
        column
    }

    fn untyped(name: &str) -> Self {
        let mut column = Self::new(name, ColType::Text);
        column.typed = false;
        column
    }

    fn set_type(&mut self, ty: ColType) -> &mut Self {
        self.def.ty = ty;
        self.typed = true;
        self
    }

    /// `numeric(precision, scale)`.
    pub fn decimal(&mut self, precision: u32, scale: u32) -> &mut Self {
        self.set_type(ColType::Decimal(Some((precision, scale))))
    }

    /// `char(n)`.
    pub fn char(&mut self, length: u32) -> &mut Self {
        self.set_type(ColType::Char(length))
    }

    /// `varchar` with `CHECK (col IN (…))`.
    pub fn enum_text<I>(&mut self, values: I) -> &mut Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.set_type(ColType::EnumText(
            values.into_iter().map(Into::into).collect(),
        ))
    }

    /// `smallint` with `CHECK (col IN (…))`.
    pub fn enum_int(&mut self, values: impl IntoIterator<Item = i16>) -> &mut Self {
        self.set_type(ColType::EnumInt(values.into_iter().collect()))
    }

    /// A PostgreSQL enum type made by `create_enum`; on SQLite `varchar` + `CHECK`.
    pub fn enum_native(&mut self, type_name: &str) -> &mut Self {
        self.set_type(ColType::EnumNative {
            type_name: type_name.to_owned(),
            values: Vec::new(),
        })
    }

    /// A column of the PostgreSQL composite, domain or range type `type_name`. The name is
    /// quoted, as `create_type` quotes it: write it as the database holds it (`order`,
    /// `MyType`, `app.mood`, `zip[]`), not as SQL.
    pub fn composite(&mut self, type_name: &'static str) -> &mut Self {
        self.set_type(ColType::Pg(PgKind::Composite(type_name)))
    }

    /// A PostgreSQL array of the element type set in `element`, with its length or digits:
    /// `c.array(|e| { e.string().limit(10); })` is `varchar(10)[]`. The column's own options
    /// (`null()`, `default(..)`, `collation(..)`) follow the call; given to the element they are
    /// refused.
    pub fn array(&mut self, element: impl FnOnce(&mut Self)) -> &mut Self {
        let mut inner = Self::untyped("element");
        element(&mut inner);
        let mut bare = ColumnDef::new(&inner.def.name, inner.def.ty.clone());
        (bare.precision, bare.limit) = (inner.def.precision, inner.def.limit);
        if inner.def != bare || inner.null_given || inner.default_given || inner.index {
            self.errors.push(format!(
                "column {}: an array's element takes a type, a length and a precision; the column's other options come after `array(..)`",
                self.def.name
            ));
        }
        self.errors.extend(inner.errors);
        if inner.def.precision != Precision::Default {
            self.def.precision = inner.def.precision;
        }
        self.def.limit = inner.def.limit;
        self.datetime_alias = inner.datetime_alias;
        self.set_type(ColType::Array(Box::new(inner.def.ty)))
    }

    /// Accept NULL (columns are NOT NULL by default).
    pub const fn null(&mut self) -> &mut Self {
        self.def.null = true;
        self.null_given = true;
        self
    }

    /// Refuse NULL (Rails `null: false`): the default of `create_table` and `add_column`, and what
    /// `change_column` needs to set it (without it a `change_column` keeps the column's nullability).
    pub const fn not_null(&mut self) -> &mut Self {
        self.def.null = false;
        self.null_given = true;
        self
    }

    /// A default value.
    pub fn default(&mut self, value: impl Into<DefaultValue>) -> &mut Self {
        self.def.default = value.into().0;
        self.default_given = true;
        self
    }

    /// Rails' `default: nil`: no default, whatever the compatibility level would add.
    pub fn no_default(&mut self) -> &mut Self {
        self.def.default = None;
        self.default_given = true;
        self
    }

    /// A default computed by SQL.
    pub fn default_sql(&mut self, expr: impl Into<String>) -> &mut Self {
        self.def.default = Some(DefaultDef::Sql(expr.into()));
        self.default_given = true;
        self
    }

    /// The length of a `string` or `char` column. A `binary` column takes a limit but has
    /// none (`bytea` is limitless). PostgreSQL refuses one past 1 GB - 1 byte when the table is
    /// rendered, as Rails' adapter does; SQLite ignores it.
    pub fn limit(&mut self, length: u32) -> &mut Self {
        match self.def.ty {
            ColType::String(_) => self.def.ty = ColType::String(Some(length)),
            ColType::Char(_) => self.def.ty = ColType::Char(length),
            ColType::Text | ColType::Binary => self.def.limit = Some(length),
            _ => self.errors.push(format!(
                "column {}: limit() applies to string, char, text and binary columns",
                self.def.name
            )),
        }
        self
    }

    /// Fractional-second digits of a `timestamp`, `datetime` or `time` column:
    /// `precision(3)`, or `precision(None)` for a type with none (Rails
    /// `precision: nil`; `datetime().precision(None)` is Rails' `:timestamp`,
    /// PostgreSQL `timestamp without time zone`). Timestamps default to six.
    pub fn precision(&mut self, digits: impl Into<Option<u32>>) -> &mut Self {
        self.def.precision = digits.into().map_or(Precision::Unset, Precision::Digits);
        self
    }

    /// `UNIQUE`.
    pub const fn unique(&mut self) -> &mut Self {
        self.def.unique = true;
        self
    }

    /// An index on this column (`index_<table>_on_<column>`).
    pub const fn index(&mut self) -> &mut Self {
        self.index = true;
        self
    }

    /// `GENERATED BY DEFAULT AS IDENTITY`: the database fills the column. PostgreSQL only; on a
    /// non-key column SQLite has no equivalent and the migration errors. On a key it replaces the
    /// `bigserial` of [`TableBuilder::id`] (Rails' default `id`).
    pub const fn identity(&mut self) -> &mut Self {
        self.def.identity = true;
        self.def.serial = false;
        self
    }

    /// `PRIMARY KEY`.
    pub const fn primary_key(&mut self) -> &mut Self {
        self.def.primary_key = true;
        self
    }

    /// The column's collation.
    pub fn collation(&mut self, collation: Collation) -> &mut Self {
        self.def.collation = Some(match collation {
            Collation::Binary => CollationDef::Binary,
            Collation::NoCase => CollationDef::NoCase,
            Collation::Named(name) => CollationDef::Named(name),
        });
        self
    }

    /// A column `CHECK`; `sql` is written as given.
    pub fn check(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.check = Some(sql.into());
        self
    }

    /// No comment: in `change_column`, remove the one the column has (Rails
    /// `comment: nil`). A blank comment is no comment.
    pub fn no_comment(&mut self) -> &mut Self {
        self.def.comment = Some(String::new());
        self
    }

    /// A column comment (PostgreSQL; ignored on SQLite).
    pub fn comment(&mut self, text: impl Into<String>) -> &mut Self {
        self.def.comment = Some(text.into());
        self
    }

    /// A stored generated column (`GENERATED ALWAYS AS (sql) STORED`).
    pub fn generated(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.generated = Some(sql.into());
        self.def.generated_virtual = false;
        self
    }

    /// A virtual generated column, computed when read (Rails `t.virtual .., as: sql`;
    /// `stored: false`). SQLite and PostgreSQL 18 or later.
    pub fn virtual_as(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.generated = Some(sql.into());
        self.def.generated_virtual = true;
        self
    }

    fn finish(&self, table: &str, errors: &mut Vec<String>) -> (ColumnDef, Option<IndexDef>) {
        errors.extend(self.errors.iter().cloned());
        if !self.typed {
            errors.push(format!("column {table}.{}: no type given", self.def.name));
        }
        if self.def.precision != Precision::Default
            && !matches!(
                self.def.ty.element(),
                ColType::Timestamp
                    | ColType::DateTime
                    | ColType::Time
                    | ColType::Pg(PgKind::Interval)
            )
        {
            errors.push(format!(
                "column {table}.{}: precision() applies to timestamp, datetime, time and interval columns",
                self.def.name
            ));
        }
        let index = self.index.then(|| {
            let mut def = IndexDef {
                name: String::new(),
                table: table.to_owned(),
                columns: vec![self.def.name.clone()],
                ..Default::default()
            };
            def.name = if self.legacy_index {
                super::catalog::legacy_index_name(table, &def.columns, None)
            } else {
                default_index_name(table, &def)
            };
            def
        });
        (self.def.clone(), index)
    }
}

// ---------------------------------------------------------------------------
// Index, foreign key and reference builders

/// An index: `unique`, `name`, `where_`, `expression`, `nulls_not_distinct`,
/// `concurrently`, `using`.
#[derive(Clone, Debug)]
pub struct IndexBuilder {
    def: IndexDef,
    named: bool,
    /// `Migration[7.0]` and older: the default name is not shortened (`legacy_index_name`).
    legacy_name: bool,
    default_name: Option<String>,
    /// Removing: only an index of the default name is meant.
    default_only: bool,
}

impl IndexBuilder {
    fn new(table: &str, columns: Vec<String>) -> Self {
        Self {
            def: IndexDef {
                name: String::new(),
                table: table.to_owned(),
                columns,
                ..Default::default()
            },
            named: false,
            legacy_name: false,
            default_name: None,
            default_only: false,
        }
    }

    /// `add_index`: nothing when the migrations already gave the table an index of
    /// this name (Rails `if_not_exists: true`).
    pub const fn if_not_exists(&mut self) -> &mut Self {
        self.def.if_exists = true;
        self
    }

    /// `remove_index`: nothing when the table has no such index (Rails
    /// `if_exists: true`); without it that is `Error::Configuration`.
    pub const fn if_exists(&mut self) -> &mut Self {
        self.def.if_exists = true;
        self
    }

    /// A unique index (named like any other, `index_<table>_on_<cols>`).
    pub const fn unique(&mut self) -> &mut Self {
        self.def.unique = true;
        self
    }

    /// The index of a reference: `options` as they were given, on its table and columns.
    pub(super) fn with_options(options: Option<&Self>, table: &str, columns: Vec<String>) -> Self {
        let mut index = options
            .cloned()
            .unwrap_or_else(|| Self::new("", Vec::new()));
        table.clone_into(&mut index.def.table);
        index.def.columns = columns;
        index
    }

    /// The name the index gets when none is given, where it is not the one its columns make.
    pub(super) fn default_name(&mut self, name: String) {
        self.default_name = Some(name);
    }

    /// The index name instead of the default.
    pub fn name(&mut self, name: &str) -> &mut Self {
        name.clone_into(&mut self.def.name);
        self.named = true;
        self
    }

    /// A partial index; `sql` is written as given.
    pub fn where_(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.where_ = Some(sql.into());
        self
    }

    /// An expression index, for example `lower(email)`. It replaces the columns, so write those
    /// it also has in it: `account_id, lower(name)`. A column given and not written there is an
    /// error.
    pub fn expression(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.expression = Some(sql.into());
        self
    }

    /// `NULLS NOT DISTINCT` (PostgreSQL 15; SQLite `Unsupported`).
    pub const fn nulls_not_distinct(&mut self) -> &mut Self {
        self.def.nulls_not_distinct = true;
        self
    }

    /// `CONCURRENTLY` (PostgreSQL): the migration runs outside a transaction.
    pub const fn concurrently(&mut self) -> &mut Self {
        self.def.concurrently = true;
        self
    }

    /// `INCLUDE (..)`: columns stored in the index without being part of its key (Rails
    /// `include:`; PostgreSQL, `Error::Unsupported` on SQLite).
    pub fn include(&mut self, columns: impl Columns) -> &mut Self {
        self.def.include = columns.__columns();
        self
    }

    /// The index method (PostgreSQL), for example `gin`. PostgreSQL reads
    /// capitals as small letters unless you quote the name: `"\"MyName\""`.
    pub fn using(&mut self, method: &str) -> &mut Self {
        self.def.using = Some(method.to_owned());
        self
    }

    /// Sort `column` descending in the index (Rails `order: { column: :desc }`); the
    /// other columns stay ascending. Both dialects.
    pub fn desc(&mut self, column: &str) -> &mut Self {
        if !self.def.desc.iter().any(|c| c == column) {
            self.def.desc.push(column.to_owned());
        }
        self
    }

    /// `column`'s order written out (Rails `order: { column: "DESC NULLS LAST" }`, or `:asc` for `ASC`); PostgreSQL.
    pub fn order(&mut self, column: &str, text: &str) -> &mut Self {
        self.def.order_text.retain(|(c, _)| c != column);
        self.def
            .order_text
            .push((column.to_owned(), text.to_owned()));
        self
    }

    /// The same order text for every column (Rails `order: "NULLS FIRST"`); PostgreSQL.
    pub fn order_all(&mut self, text: &str) -> &mut Self {
        self.def.order_all = Some(text.to_owned());
        self
    }

    /// An operator class for `column` (Rails `opclass: { column: :text_pattern_ops }`; PostgreSQL).
    /// PostgreSQL reads capitals as small letters unless you quote the name: `"\"MyOps\""`.
    pub fn opclass(&mut self, column: &str, class: &str) -> &mut Self {
        self.def.opclass.retain(|(c, _)| c != column);
        self.def.opclass.push((column.to_owned(), class.to_owned()));
        self
    }

    /// A prefix length for `column` (Rails `length: { column: n }`). MySQL is the
    /// only database that uses one; Rails ignores it on PostgreSQL and SQLite, and so
    /// does Loco: it is recorded (`Schema::recorded()`) but not rendered.
    pub fn length(&mut self, column: &str, length: u32) -> &mut Self {
        self.def.lengths.retain(|(c, _)| c != column);
        self.def.lengths.push((column.to_owned(), length));
        self
    }

    /// `COMMENT ON INDEX` (Rails `comment:`; PostgreSQL, ignored on SQLite).
    pub fn comment(&mut self, text: impl Into<String>) -> &mut Self {
        self.def.comment = Some(text.into());
        self
    }

    fn finish(&self, errors: &mut Vec<String>) -> IndexDef {
        let mut def = self.def.clone();
        if let Some(sql) = &def.expression {
            let sql = sql.to_lowercase();
            let lost = |c: &&String| !sql.contains(&c.to_lowercase());
            if let Some(column) = def.columns.iter().find(lost) {
                errors.push(format!(
                    "index on {}: `.expression(..)` replaces the columns, and `{column}` is not in \
                     it; write them all there: `.expression(\"{column}, lower(name)\")`",
                    def.table
                ));
            }
        }
        for column in def.desc.iter().chain(def.lengths.iter().map(|(c, _)| c)) {
            if !def.columns.contains(column) {
                errors.push(format!(
                    "index on {}: desc/length names `{column}`, which is not one of its columns",
                    def.table
                ));
            }
        }
        def.named = self.named || self.default_only;
        if !self.named {
            def.name = if let Some(name) = &self.default_name {
                name.clone()
            } else if self.legacy_name {
                super::catalog::legacy_index_name(
                    &def.table,
                    &def.columns,
                    def.expression.as_deref(),
                )
            } else {
                default_index_name(&def.table, &def)
            };
        } else if let (Some(index_schema), Some(table_schema)) = (
            crate::render::ddl::split_table_name(&def.name).0,
            crate::render::ddl::split_table_name(&def.table).0,
        ) && index_schema != table_schema
        {
            // Rails' PostgreSQL `remove_index` raises `ArgumentError` for an index named in
            // another schema than its table.
            errors.push(format!(
                "Index schema '{index_schema}' does not match table schema '{table_schema}'"
            ));
        }
        def
    }
}

/// A foreign key: `on_delete`, `on_update`, `deferrable`, `deferrable_immediate`,
/// `validate`, `if_not_exists` / `if_exists`, `name`, `column` and `primary_key`.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct ForeignKeyBuilder {
    def: ForeignKeyDef,
    named: bool,
    /// No columns given: `<referenced table, singular>_<key column>` for each.
    inferred: bool,
    /// `Migration[7.0]` and older: `deferrable: true` is `:immediate`, not `:deferred`.
    legacy_deferrable: bool,
    /// `Migration[8.0]` `t.remove_foreign_key(to_table)` with no `column`: the key to the table,
    /// whatever its column.
    skip_column_match: bool,
}

impl ForeignKeyBuilder {
    fn new(table: &str, columns: Vec<String>, ref_table: &str, ref_columns: Vec<String>) -> Self {
        Self {
            def: ForeignKeyDef {
                name: String::new(),
                table: table.to_owned(),
                columns,
                ref_table: ref_table.to_owned(),
                ref_columns,
                on_delete: None,
                on_update: None,
                deferrable: false,
                immediate: false,
                validate: true,
                if_exists: false,
                undo: false,
                any_column: false,
                given: ForeignKeyGiven::default(),
            },
            named: false,
            inferred: false,
            legacy_deferrable: false,
            skip_column_match: false,
        }
    }

    /// To `ref_table(id)` from the column Rails infers, `<ref_table, singular>_id`.
    fn inferred(table: &str, ref_table: &str) -> Self {
        let mut fk = Self::new(table, Vec::new(), ref_table, vec!["id".to_owned()]);
        fk.inferred = true;
        fk
    }

    /// The key of this name, whatever its columns and table.
    fn by_name(table: &str, name: &str) -> Self {
        let mut fk = Self::new(table, Vec::new(), "", Vec::new());
        fk.name(name);
        fk
    }

    /// The key on these columns, whatever its name and table.
    fn by_columns(table: &str, columns: impl Columns) -> Self {
        let columns = columns.__columns();
        let referenced = vec!["id".to_owned(); columns.len()];
        Self::new(table, columns, "", referenced)
    }

    /// The referencing column(s) instead of the inferred ones (Rails `column:`).
    pub fn column(&mut self, columns: impl Columns) -> &mut Self {
        self.def.columns = columns.__columns();
        self.inferred = false;
        self
    }

    /// The referenced column(s) instead of `id` (Rails `primary_key:`). With no `column`, one key
    /// is referenced from `<ref_table, singular>_id` whatever its own name; several are each
    /// referenced from `<ref_table, singular>_<key column>`.
    pub fn primary_key(&mut self, columns: impl Columns) -> &mut Self {
        self.def.ref_columns = columns.__columns();
        self.def.given.primary_key = true;
        self
    }

    /// `DEFERRABLE INITIALLY IMMEDIATE`: checked per statement unless the transaction
    /// runs `SET CONSTRAINTS … DEFERRED` (Rails `deferrable: :immediate`).
    pub const fn deferrable_immediate(&mut self) -> &mut Self {
        self.def.deferrable = true;
        self.def.immediate = true;
        self
    }

    /// `validate(false)` adds the key `NOT VALID` on PostgreSQL: existing rows are
    /// not checked. SQLite has no such state and ignores it, as Rails does.
    pub const fn validate(&mut self, validate: bool) -> &mut Self {
        self.def.validate = validate;
        self.def.given.validate = true;
        self
    }

    /// `add_foreign_key`: nothing when the migrations already gave the table a
    /// foreign key on these columns to this table.
    pub const fn if_not_exists(&mut self) -> &mut Self {
        self.def.if_exists = true;
        self
    }

    /// `remove_foreign_key`: nothing when the table has no such foreign key; without
    /// it that is `Error::Configuration`.
    pub const fn if_exists(&mut self) -> &mut Self {
        self.def.if_exists = true;
        self
    }

    /// `ON DELETE`.
    pub const fn on_delete(&mut self, action: OnDelete) -> &mut Self {
        self.def.on_delete = Some(action.action());
        self
    }

    /// `ON UPDATE`.
    pub const fn on_update(&mut self, action: OnDelete) -> &mut Self {
        self.def.on_update = Some(action.action());
        self
    }

    /// `DEFERRABLE INITIALLY DEFERRED`: checked at commit. Both dialects; on SQLite
    /// adding one to an existing table rebuilds the table, like any foreign key.
    pub const fn deferrable(&mut self) -> &mut Self {
        self.def.deferrable = true;
        self.def.immediate = self.legacy_deferrable;
        self
    }

    /// The constraint name instead of `fk_rails_<hash>`.
    pub fn name(&mut self, name: &str) -> &mut Self {
        name.clone_into(&mut self.def.name);
        self.named = true;
        self
    }

    fn finish(&self, errors: &mut Vec<String>) -> ForeignKeyDef {
        let mut def = self.def.clone();
        def.any_column = self.inferred;
        def.given.name = self.named;
        def.given.table_alone = self.skip_column_match && self.inferred;
        if self.inferred {
            // PostgreSQL's `foreign_key_column_for` names the column after the table part
            // alone (`Utils.extract_schema_qualified_name(..).identifier`).
            let stem = loco_inflector::singularize(
                &crate::render::ddl::split_table_name(&def.ref_table).1,
            );
            def.columns = match &def.ref_columns[..] {
                [_] => vec![format!("{stem}_id")],
                keys => keys.iter().map(|key| format!("{stem}_{key}")).collect(),
            };
        }
        // A key found by its name or its column alone names no referenced table.
        if !def.ref_table.is_empty() && def.columns.len() != def.ref_columns.len() {
            errors.push(format!(
                "For composite primary keys, specify :column and :primary_key, where :column must \
                 reference all the :primary_key columns from {:?} (table '{}': ({}) for ({}))",
                def.ref_table,
                def.table,
                def.columns.join(", "),
                def.ref_columns.join(", ")
            ));
        }
        if !self.named {
            def.name = fk_name(&def.table, &def.columns);
        }
        def
    }
}

/// Rails' default name of a unique constraint (PostgreSQL): `uniq_rails_` and the first
/// ten hex digits of the SHA-256 of `<table>_<columns joined by _and_>_unique` (the
/// index name stands in for the columns with `using_index`).
#[must_use]
pub fn unique_constraint_name(table: &str, columns: &[String]) -> String {
    hashed_name(
        "uniq_rails_",
        &format!("{table}_{}_unique", columns.join("_and_")),
    )
}

/// Rails' default name of an exclusion constraint: `excl_rails_` and the first ten hex
/// digits of the SHA-256 of `<table>_<expression>_excl`.
#[must_use]
pub fn exclusion_constraint_name(table: &str, expression: &str) -> String {
    hashed_name("excl_rails_", &format!("{table}_{expression}_excl"))
}

fn hashed_name(prefix: &str, identifier: &str) -> String {
    let digest = super::catalog::sha256(identifier.as_bytes());
    let hex = format!("{:08x}{:08x}", digest[0], digest[1]);
    format!("{prefix}{}", &hex[..10])
}

/// A `UNIQUE` table constraint (PostgreSQL), added or removed: `name(..)`,
/// `deferrable()`, `deferrable_immediate()`, `nulls_not_distinct()`. Rails
/// `add_unique_constraint` / `remove_unique_constraint`.
#[derive(Clone, Debug)]
pub struct UniqueBuilder {
    table: String,
    columns: Vec<String>,
    using_index: Option<String>,
    name: Option<String>,
    deferrable: Option<Deferral>,
    nulls_not_distinct: bool,
}

impl UniqueBuilder {
    fn new(table: &str, columns: Vec<String>, using_index: Option<String>) -> Self {
        Self {
            table: table.to_owned(),
            columns,
            using_index,
            name: None,
            deferrable: None,
            nulls_not_distinct: false,
        }
    }

    /// The constraint's name instead of `uniq_rails_<hash>`.
    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name = Some(name.to_owned());
        self
    }

    /// `DEFERRABLE INITIALLY DEFERRED` (Rails `deferrable: :deferred`).
    pub const fn deferrable(&mut self) -> &mut Self {
        self.deferrable = Some(Deferral::Deferred);
        self
    }

    /// `DEFERRABLE INITIALLY IMMEDIATE` (Rails `deferrable: :immediate`).
    pub const fn deferrable_immediate(&mut self) -> &mut Self {
        self.deferrable = Some(Deferral::Immediate);
        self
    }

    /// `NULLS NOT DISTINCT`: a null equals another null (PostgreSQL 15).
    pub const fn nulls_not_distinct(&mut self) -> &mut Self {
        self.nulls_not_distinct = true;
        self
    }

    /// The definition and what Rails' recorder would show. `named` is whether the name was given.
    fn finish(&self) -> (UniqueDef, bool) {
        let by_index = self.using_index.iter().cloned().collect::<Vec<_>>();
        let key = if self.using_index.is_some() {
            &by_index
        } else {
            &self.columns
        };
        let name = self
            .name
            .clone()
            .unwrap_or_else(|| unique_constraint_name(&self.table, key));
        (
            UniqueDef {
                table: self.table.clone(),
                name,
                columns: self.columns.clone(),
                using_index: self.using_index.clone(),
                nulls_not_distinct: self.nulls_not_distinct,
                deferrable: self.deferrable,
            },
            self.name.is_some(),
        )
    }
}

/// An exclusion constraint (PostgreSQL), added or removed: `using(..)`, `where_(..)`,
/// `name(..)`, `deferrable()`, `deferrable_immediate()`. Rails `add_exclusion_constraint`.
#[derive(Clone, Debug)]
pub struct ExclusionBuilder {
    table: String,
    expression: String,
    using: Option<String>,
    where_: Option<String>,
    name: Option<String>,
    deferrable: Option<Deferral>,
}

impl ExclusionBuilder {
    fn new(table: &str, expression: &str) -> Self {
        Self {
            table: table.to_owned(),
            expression: expression.to_owned(),
            using: None,
            where_: None,
            name: None,
            deferrable: None,
        }
    }

    /// The index method (`gist`). PostgreSQL reads
    /// capitals as small letters unless you quote the name: `"\"MyName\""`.
    pub fn using(&mut self, method: &str) -> &mut Self {
        self.using = Some(method.to_owned());
        self
    }

    /// A partial constraint: only the rows this predicate selects are checked.
    pub fn where_(&mut self, sql: impl Into<String>) -> &mut Self {
        self.where_ = Some(sql.into());
        self
    }

    /// The constraint's name instead of `excl_rails_<hash>`.
    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name = Some(name.to_owned());
        self
    }

    /// `DEFERRABLE INITIALLY DEFERRED`.
    pub const fn deferrable(&mut self) -> &mut Self {
        self.deferrable = Some(Deferral::Deferred);
        self
    }

    /// `DEFERRABLE INITIALLY IMMEDIATE`.
    pub const fn deferrable_immediate(&mut self) -> &mut Self {
        self.deferrable = Some(Deferral::Immediate);
        self
    }

    fn finish(&self) -> (ExclusionDef, bool) {
        let name = self
            .name
            .clone()
            .unwrap_or_else(|| exclusion_constraint_name(&self.table, &self.expression));
        (
            ExclusionDef {
                table: self.table.clone(),
                name,
                expression: self.expression.clone(),
                using: self.using.clone(),
                where_: self.where_.clone(),
                deferrable: self.deferrable,
            },
            self.name.is_some(),
        )
    }
}

/// The operation of a unique constraint. `by_name` is a removal that names the
/// constraint and nothing else: no inverse.
fn unique_op(b: &UniqueBuilder, add: bool, by_name: bool) -> Op {
    let (def, named) = b.finish();
    let spec = UniqueSpec {
        table: def.table.clone(),
        name: def.name.clone(),
        name_given: named,
        columns: def.columns.clone(),
        using_index: def.using_index.clone(),
        nulls_not_distinct: def.nulls_not_distinct,
        deferrable: def.deferrable,
    };
    let target = format!("{}.{}", def.table, def.name);
    // A removal by columns (no name given) finds the constraint on those columns.
    let removal = UniqueDef {
        name: if named {
            def.name.clone()
        } else {
            String::new()
        },
        ..def.clone()
    };
    if add {
        // `using_index` promotes an index the removal would not bring back.
        let inverse = def.using_index.is_none().then(|| {
            (
                RecordedOp::RemoveUniqueConstraint(spec.clone()),
                vec![DdlOp::RemoveUnique(removal)],
            )
        });
        Op::new(
            RecordedOp::AddUniqueConstraint(spec),
            target,
            vec![DdlOp::AddUnique(def)],
            inverse,
        )
    } else {
        let inverse = (!by_name).then(|| {
            (
                RecordedOp::AddUniqueConstraint(spec.clone()),
                vec![DdlOp::AddUnique(def)],
            )
        });
        let removal = if by_name {
            UniqueDef {
                columns: Vec::new(),
                ..removal
            }
        } else {
            removal
        };
        Op::new(
            RecordedOp::RemoveUniqueConstraint(spec),
            target,
            vec![DdlOp::RemoveUnique(removal)],
            inverse,
        )
    }
}

fn exclusion_op(b: &ExclusionBuilder, add: bool, by_name: bool) -> Op {
    let (def, named) = b.finish();
    let spec = ExclusionSpec {
        table: def.table.clone(),
        name: def.name.clone(),
        name_given: named,
        expression: def.expression.clone(),
        using: def.using.clone(),
        where_: def.where_.clone(),
        deferrable: def.deferrable,
    };
    let target = format!("{}.{}", def.table, def.name);
    let removal = ExclusionDef {
        name: if named {
            def.name.clone()
        } else {
            String::new()
        },
        ..def.clone()
    };
    if add {
        Op::new(
            RecordedOp::AddExclusionConstraint(spec.clone()),
            target,
            vec![DdlOp::AddExclusion(def)],
            Some((
                RecordedOp::RemoveExclusionConstraint(spec),
                vec![DdlOp::RemoveExclusion(removal)],
            )),
        )
    } else {
        let inverse = (!by_name).then(|| {
            (
                RecordedOp::AddExclusionConstraint(spec.clone()),
                vec![DdlOp::AddExclusion(def)],
            )
        });
        let removal = if by_name {
            ExclusionDef {
                expression: String::new(),
                ..removal
            }
        } else {
            removal
        };
        Op::new(
            RecordedOp::RemoveExclusionConstraint(spec),
            target,
            vec![DdlOp::RemoveExclusion(removal)],
            inverse,
        )
    }
}

/// A reference column (`bigint`, NOT NULL) and its index; `foreign_key(true)` adds the
/// foreign key to `<table>(id)` (Rails' default is none).
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct ReferenceBuilder {
    column: ColumnBuilder,
    fk: ForeignKeyBuilder,
    ref_table: String,
    index: bool,
    /// What [`index_with`](Self::index_with) said of the index.
    index_options: Option<Box<IndexBuilder>>,
    foreign_key: bool,
    if_exists: bool,
    /// In `create_table` of `Migration[7.0]` and older: the index is not given a shortened name.
    legacy_index: bool,
}

impl ReferenceBuilder {
    fn new(table: &str, name: &str, ref_table: &str) -> Self {
        Self {
            column: ColumnBuilder::new(name, ColType::JoinKey),
            fk: ForeignKeyBuilder::new(
                table,
                vec![name.to_owned()],
                ref_table,
                vec!["id".to_owned()],
            ),
            ref_table: ref_table.to_owned(),
            index: true,
            index_options: None,
            foreign_key: false,
            if_exists: false,
            legacy_index: false,
        }
    }

    /// What `Migration[compat]` makes of a reference: 5.0 and older an integer column, 4.2 no index.
    fn at(mut self, compat: Compat) -> Self {
        if compat <= Compat::V4_2 {
            self.index = false;
        }
        if compat <= Compat::V5_0 {
            self.column.def.ty = ColType::Integer;
        }
        self
    }

    /// `add_reference(.., if_not_exists: true)`: every part (column, index, key) is
    /// skipped when it is already there.
    pub const fn if_not_exists(&mut self) -> &mut Self {
        self.if_exists = true;
        self
    }

    /// `remove_reference(.., if_exists: true)`: every part is skipped when it is not there.
    pub const fn if_exists(&mut self) -> &mut Self {
        self.if_exists = true;
        self
    }

    /// `ON DELETE`.
    pub const fn on_delete(&mut self, action: OnDelete) -> &mut Self {
        self.fk.on_delete(action);
        self
    }

    /// `ON UPDATE`.
    pub const fn on_update(&mut self, action: OnDelete) -> &mut Self {
        self.fk.on_update(action);
        self
    }

    /// `DEFERRABLE INITIALLY DEFERRED`.
    pub const fn deferrable(&mut self) -> &mut Self {
        self.fk.deferrable();
        self
    }

    /// `DEFERRABLE INITIALLY IMMEDIATE`.
    pub const fn deferrable_immediate(&mut self) -> &mut Self {
        self.fk.deferrable_immediate();
        self
    }

    /// The foreign key's name.
    pub fn name(&mut self, name: &str) -> &mut Self {
        self.fk.name(name);
        self
    }

    /// Accept NULL.
    pub const fn null(&mut self) -> &mut Self {
        self.column.null();
        self
    }

    /// Whether the column gets an index (default `true`).
    pub const fn index(&mut self, index: bool) -> &mut Self {
        self.index = index;
        self
    }

    /// The index with options (Rails `index: { name: "by_author", unique: true }`):
    /// `t.references("author_id", "authors").index_with(|i| { i.name("by_author").unique(); })`.
    pub fn index_with(&mut self, f: impl FnOnce(&mut IndexBuilder)) -> &mut Self {
        self.index = true;
        f(self
            .index_options
            .get_or_insert_with(|| Box::new(IndexBuilder::new("", Vec::new()))));
        self
    }

    /// Whether the column gets a foreign key constraint (default `false`, as Rails'
    /// `ReferenceDefinition`: `foreign_key: false`). `foreign_key(true)` adds the
    /// constraint to `<ref_table>(id)` after the column and its index.
    pub const fn foreign_key(&mut self, foreign_key: bool) -> &mut Self {
        self.foreign_key = foreign_key;
        self
    }

    /// The referenced column instead of `id` (Rails `foreign_key: { primary_key: :code }`), for
    /// the key `foreign_key(true)` adds.
    pub fn primary_key(&mut self, column: &str) -> &mut Self {
        self.fk.primary_key(column);
        self
    }

    /// A `uuid` reference, for a table keyed by `uuid_id()`.
    pub fn uuid(&mut self) -> &mut Self {
        self.column.uuid();
        self
    }

    /// The type and options of the reference column (Rails `type:`, `limit:`):
    /// `add_reference(..).key(|c| { c.string(); })`.
    pub fn key(&mut self, f: impl FnOnce(&mut ColumnBuilder)) -> &mut Self {
        f(&mut self.column);
        self
    }

    fn finish(
        &self,
        errors: &mut Vec<String>,
    ) -> (ColumnDef, Option<IndexDef>, Option<ForeignKeyDef>) {
        let table = &self.fk.def.table;
        let (column, _) = self.column.finish(table, errors);
        let index = self.index.then(|| {
            let mut index = IndexBuilder::with_options(
                self.index_options.as_deref(),
                table,
                vec![column.name.clone()],
            );
            index.legacy_name = self.legacy_index;
            index.finish(errors)
        });
        let fk = self.foreign_key.then(|| self.fk.finish(errors));
        (column, index, fk)
    }
}

/// `timestamps()`: `created_at` and `updated_at`, `datetime` columns ([`set_datetime_type`]), NOT
/// NULL, six fractional digits. `null()` and `precision(..)` change both.
#[derive(Clone, Debug)]
pub struct TimestampsBuilder {
    created: ColumnBuilder,
    updated: ColumnBuilder,
}

impl TimestampsBuilder {
    /// What `t.timestamps` makes: nullable at `Migration[4.2]`, no precision at 5.2 and older, and in
    /// a `create_table` of 6.1 and older a `timestamp` whatever `datetime_type` says.
    fn of(t: &TableBuilder) -> Self {
        let ty = if !t.change && t.compat <= Compat::V6_1 {
            ColType::DateTime
        } else {
            datetime_col_for(t.datetime_type)
        };
        let column = |name| {
            let mut column = ColumnBuilder::new(name, ty.clone());
            column.legacy_index = !t.change && t.compat <= Compat::V7_0;
            column
        };
        let mut stamps = Self {
            created: column("created_at"),
            updated: column("updated_at"),
        };
        if t.compat <= Compat::V4_2 {
            stamps.null();
        }
        if t.compat <= Compat::V5_2 {
            stamps.precision(None);
        }
        stamps
    }

    /// Accept NULL in both columns (Rails `t.timestamps null: true`).
    pub const fn null(&mut self) -> &mut Self {
        self.created.null();
        self.updated.null();
        self
    }

    /// Fractional-second digits of both columns; `precision(None)` for none.
    pub fn precision(&mut self, digits: impl Into<Option<u32>>) -> &mut Self {
        let digits = digits.into();
        self.created.precision(digits);
        self.updated.precision(digits);
        self
    }

    /// The default of both columns (Rails `t.timestamps default: Time.now`): what the rows of an existing table get.
    pub fn default(&mut self, value: impl Into<DefaultValue> + Clone) -> &mut Self {
        self.created.default(value.clone());
        self.updated.default(value);
        self
    }

    /// A default of both columns computed by SQL (Rails
    /// `t.timestamps default: -> { "CURRENT_TIMESTAMP" }`).
    pub fn default_sql(&mut self, expr: &str) -> &mut Self {
        self.created.default_sql(expr);
        self.updated.default_sql(expr);
        self
    }

    /// An index on each of the two columns (Rails `t.timestamps index: true`), named
    /// `index_<table>_on_created_at` and `index_<table>_on_updated_at`.
    pub const fn index(&mut self) -> &mut Self {
        self.created.index();
        self.updated.index();
        self
    }

    /// `created_at`, then `updated_at`, each with the index the builder asked for.
    pub(super) fn columns(
        &self,
        table: &str,
        errors: &mut Vec<String>,
    ) -> [(ColumnDef, Option<IndexDef>); 2] {
        [
            self.created.finish(table, errors),
            self.updated.finish(table, errors),
        ]
    }
}

/// A polymorphic reference (Rails `t.references :x, polymorphic: true`):
/// `<name>_type varchar`, `<name>_id bigint`, both NOT NULL, and an index on
/// `(<name>_type, <name>_id)` named `index_<table>_on_<name>`, as Rails names it.
#[derive(Clone, Debug)]
pub struct MorphBuilder {
    table: String,
    name: String,
    kind: ColumnBuilder,
    id: ColumnBuilder,
    index: bool,
    /// What [`index_with`](Self::index_with) said of the index.
    index_options: Option<Box<IndexBuilder>>,
    /// `Migration[6.0]` and older: the index is named after its columns.
    legacy_name: bool,
}

/// What a polymorphic reference of `Migration[compat]` starts as: the type of its `_id`, whether
/// it has an index, and whether that index is named after its columns (6.0 and older).
pub(super) fn morph_defaults(compat: Compat) -> (ColType, bool, bool) {
    let key = if compat <= Compat::V5_0 {
        ColType::Integer
    } else {
        ColType::JoinKey
    };
    (key, compat > Compat::V4_2, compat <= Compat::V6_0)
}

/// `index_<table>_on_<name>`: the index of a polymorphic reference (Rails
/// `polymorphic_index_name`).
pub(super) fn morph_index_name(table: &str, name: &str) -> String {
    index_name(table, &[name.to_owned()], None)
}

impl MorphBuilder {
    pub(super) fn new(table: &str, name: &str, compat: Compat) -> Self {
        let (key, index, legacy_name) = morph_defaults(compat);
        Self {
            table: table.to_owned(),
            name: name.to_owned(),
            kind: ColumnBuilder::new(&format!("{name}_type"), ColType::String(None)),
            id: ColumnBuilder::new(&format!("{name}_id"), key),
            index,
            index_options: None,
            legacy_name,
        }
    }

    /// Accept NULL in both columns.
    pub const fn null(&mut self) -> &mut Self {
        self.kind.null();
        self.id.null();
        self
    }

    /// A default for `<name>_type` (Rails `polymorphic: { default: "Photo" }`).
    pub fn default(&mut self, value: impl Into<DefaultValue>) -> &mut Self {
        self.kind.default(value);
        self
    }

    /// The type and options of `<name>_id` (Rails `type:`):
    /// `t.morph("subject").key(|c| { c.string(); })`.
    pub fn key(&mut self, f: impl FnOnce(&mut ColumnBuilder)) -> &mut Self {
        f(&mut self.id);
        self
    }

    /// A `uuid` `<name>_id`, for tables keyed by `uuid_id()`.
    pub fn uuid(&mut self) -> &mut Self {
        self.id.uuid();
        self
    }

    /// Whether the pair gets its index (default `true`).
    pub const fn index(&mut self, index: bool) -> &mut Self {
        self.index = index;
        self
    }

    /// The index with options (Rails `index: { name: "by_author", unique: true }`):
    /// `t.morph("subject").index_with(|i| { i.name("by_subject"); })`.
    pub fn index_with(&mut self, f: impl FnOnce(&mut IndexBuilder)) -> &mut Self {
        self.index = true;
        f(self
            .index_options
            .get_or_insert_with(|| Box::new(IndexBuilder::new("", Vec::new()))));
        self
    }

    /// `<name>_type`, `<name>_id` and the index on both.
    pub(super) fn finish(
        &self,
        errors: &mut Vec<String>,
    ) -> (ColumnDef, ColumnDef, Option<IndexDef>) {
        let (kind, _) = self.kind.finish(&self.table, errors);
        let (id, _) = self.id.finish(&self.table, errors);
        let index = self.index.then(|| {
            let mut index = IndexBuilder::with_options(
                self.index_options.as_deref(),
                &self.table,
                vec![kind.name.clone(), id.name.clone()],
            );
            if !self.legacy_name {
                index.default_name(morph_index_name(&self.table, &self.name));
            }
            index.finish(errors)
        });
        (kind, id, index)
    }
}

// ---------------------------------------------------------------------------
// Table builder

#[derive(Clone, Debug)]
enum TableItem {
    Column(usize),
    Reference(usize),
    Index(usize),
    RemoveIndex(usize),
    ForeignKey(usize),
    RemoveForeignKey(usize),
    Check(String, String),
    /// A check added `NOT VALID` (`validate: false`).
    CheckNotValid(String, String),
    ValidateCheck(String),
    ValidateConstraint(String),
    RemoveCheck(String, String),
    Unique(usize, bool, bool),
    Exclusion(usize, bool, bool),
    Timestamps(usize),
    Morph(usize),
    RemoveMorph(usize),
    RemoveReference(usize),
    RemoveTimestamps(usize),
    Remove(String),
    /// `t.remove :a, :b, ..`: an index in `removed`.
    RemoveColumns(usize),
    Rename(String, String),
    RenameIndex(String, String),
    Change(usize),
    Null(usize),
    Default(String, Option<DefaultValue>, DefaultValue),
}

/// What `datetime` means on PostgreSQL (Rails `PostgreSQLAdapter.datetime_type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DatetimeType {
    /// `timestamp` (without time zone), the default.
    #[default]
    Timestamp,
    /// `timestamptz`.
    Timestamptz,
    /// A named PostgreSQL type (a native-database-types entry such as an enum).
    Named(&'static str),
}

static DATETIME_TYPE: std::sync::Mutex<DatetimeType> =
    std::sync::Mutex::new(DatetimeType::Timestamp);

/// Rails `PostgreSQLAdapter.datetime_type = :timestamptz`: what `datetime` columns become.
pub fn set_datetime_type(ty: DatetimeType) {
    if let Ok(mut t) = DATETIME_TYPE.lock() {
        *t = ty;
    }
}

/// The `datetime_type` setting.
#[must_use]
pub fn datetime_type() -> DatetimeType {
    DATETIME_TYPE.lock().map(|t| *t).unwrap_or_default()
}

fn datetime_col() -> ColType {
    datetime_col_for(None)
}

/// What `datetime` makes with `datetime_type` set for this migration (`None`: the process-wide setting).
fn datetime_col_for(setting: Option<DatetimeType>) -> ColType {
    match setting.unwrap_or_else(datetime_type) {
        DatetimeType::Timestamp => ColType::DateTime,
        DatetimeType::Timestamptz => ColType::Timestamp,
        DatetimeType::Named(name) => ColType::Pg(PgKind::Composite(name)),
    }
}

impl ColumnBuilder {
    /// `Migration[6.1]` and older: a datetime column that names no precision has none (Rails'
    /// `options[:precision] ||= nil`, `compatibility.rb`); later releases give it six digits.
    pub(super) fn legacy_precision(&mut self, compat: Compat, setting: Option<DatetimeType>) {
        // `Migration[5.0]` and older: `add_column :id, :primary_key` is `serial`, not `bigserial`.
        if compat <= Compat::V5_0 && matches!(&self.def.ty, ColType::Raw(t) if t == "bigserial") {
            self.def.ty = ColType::Raw("serial".to_owned());
        }
        // `Migration[6.1]` and older on PostgreSQL: `:datetime` was `:timestamp`, whatever
        // `datetime_type` says (`PostgreSQLCompat.compatible_timestamp_type`).
        let ty = self.def.ty.element_mut();
        if self.datetime_alias {
            *ty = if compat <= Compat::V6_1 {
                ColType::DateTime
            } else {
                datetime_col_for(setting)
            };
        }
        if compat <= Compat::V6_1
            && matches!(ty, ColType::DateTime | ColType::Timestamp)
            && self.def.precision == Precision::Default
        {
            self.def.precision = Precision::Unset;
        }
    }
}

impl ColumnBuilder {
    /// `timestamp` without time zone whatever [`set_datetime_type`] says (Rails `:timestamp`).
    pub fn timestamp_naive(&mut self) -> &mut Self {
        self.set_type(ColType::DateTime)
    }

    /// A timestamp without time zone (`NaiveDateTime`); see [`set_datetime_type`].
    pub fn datetime(&mut self) -> &mut Self {
        self.datetime_alias = true;
        self.set_type(datetime_col())
    }
}

impl TableBuilder {
    /// The table this block changes or creates (Rails `t.name` inside `change_table`).
    #[must_use]
    pub fn table_name(&self) -> &str {
        &self.name
    }

    /// `timestamp` without time zone whatever [`set_datetime_type`] says (Rails `:timestamp`).
    pub fn timestamp_naive(&mut self, name: &str) -> &mut ColumnBuilder {
        self.push_column(name, ColType::DateTime)
    }

    /// A timestamp without time zone (`NaiveDateTime`); see [`set_datetime_type`].
    pub fn datetime(&mut self, name: &str) -> &mut ColumnBuilder {
        let (compat, setting) = (self.compat, self.datetime_type);
        let column = self.push_column(name, datetime_col_for(setting));
        column.datetime_alias = true;
        column.legacy_precision(compat, setting);
        column
    }
}

static CREATE_UNLOGGED_TABLES: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Rails `PostgreSQLAdapter.create_unlogged_tables = true`: every `create_table` that is
/// not temporary writes `CREATE UNLOGGED TABLE` on PostgreSQL. `change_table` is not
/// affected. Process-wide, like the Rails class attribute.
pub fn set_create_unlogged_tables(on: bool) {
    CREATE_UNLOGGED_TABLES.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The `create_unlogged_tables` setting.
#[must_use]
pub fn create_unlogged_tables() -> bool {
    CREATE_UNLOGGED_TABLES.load(std::sync::atomic::Ordering::Relaxed)
}

/// The block of `create_table`, `create_join_table`, `drop_table_with` and `change_table` (`t`).
#[derive(Clone, Debug)]
pub struct TableBuilder {
    name: String,
    change: bool,
    columns: Vec<ColumnBuilder>,
    references: Vec<ReferenceBuilder>,
    indexes: Vec<IndexBuilder>,
    foreign_keys: Vec<ForeignKeyBuilder>,
    uniques: Vec<UniqueBuilder>,
    exclusions: Vec<ExclusionBuilder>,
    changes: Vec<ChangeColumnBuilder>,
    nulls: Vec<ChangeNullBuilder>,
    timestamps: Vec<TimestampsBuilder>,
    morphs: Vec<MorphBuilder>,
    /// The columns of each `remove_columns`, and its operation.
    removed: Vec<(Vec<String>, std::result::Result<Op, String>)>,
    primary_key: Vec<String>,
    comment: Option<String>,
    temporary: bool,
    unlogged: bool,
    options: Option<String>,
    items: Vec<TableItem>,
    errors: Vec<String>,
    key_prefix: PrimaryKeyPrefix,
    compat: Compat,
    datetime_type: Option<DatetimeType>,
    probe: Probe,
    /// What the migration recorded before this block (probes see its effects).
    prior: Vec<Op>,
}

impl TableBuilder {
    /// `change_table` only: Rails `t.column_exists?(column)`. The live schema read before
    /// the migration runs, as this block has changed it so far: columns added,
    /// removed or renamed above this call count, as they do in Rails where each runs at
    /// once; so do `timestamps`, `references` and `morph` (and their removals).
    #[must_use]
    pub fn column_exists(&self, column: &str) -> bool {
        self.probe.ask(&self.name, &format!("column {column}"), || {
            self.now().columns.contains(column)
        })
    }

    /// The columns and indexes of the table with what this block did so far; an unknown table
    /// starts empty.
    fn now(&self) -> super::probe::TableState {
        let base = self.base().unwrap_or_default();
        let ops = self.change_ops(&mut Vec::new());
        super::probe::effect(&self.name, |_| Some(base.clone()), &ops).unwrap_or(base)
    }

    /// The table as the live schema has it, after the operations recorded before this block.
    fn base(&self) -> Option<super::probe::TableState> {
        let probe = &self.probe;
        super::probe::effect(&self.name, |t| probe.state(t), &self.prior)
    }

    /// `change_table` only: Rails `t.index_exists?(columns)`; see
    /// [`TableBuilder::column_exists`]. Indexes added or removed above this call count.
    #[must_use]
    pub fn index_exists(&self, columns: impl Columns) -> bool {
        self.index_exists_with(columns, |_| true)
    }

    /// `change_table` only: Rails `t.index_exists?(columns, unique: true, ..)`, an index on exactly
    /// these columns that `with` says yes to: `t.index_exists_with("email", |i| i.unique)`.
    #[must_use]
    pub fn index_exists_with(
        &self,
        columns: impl Columns,
        with: impl Fn(&super::reflect::DbIndex) -> bool,
    ) -> bool {
        let columns = columns.__columns();
        let what = format!("an index on {}", columns.join(", "));
        self.probe
            .ask(&self.name, &what, || self.now().index_on(&columns, with))
    }

    /// `change_table` only: Rails `t.foreign_key_exists?(to_table)`; see
    /// [`TableBuilder::column_exists`]. Foreign keys added or removed above this call count.
    #[must_use]
    pub fn foreign_key_exists(&self, to_table: &str) -> bool {
        let what = format!("a foreign key to {to_table}");
        self.probe.ask(&self.name, &what, || {
            self.foreign_keys_now()
                .iter()
                .any(|k| self.is_table(&k.ref_table, to_table))
        })
    }

    /// `change_table` only: Rails `t.foreign_key_exists?(column: ..)`, a key on exactly
    /// this one column.
    #[must_use]
    pub fn foreign_key_exists_on(&self, column: &str) -> bool {
        let what = format!("a foreign key on {column}");
        self.probe.ask(&self.name, &what, || {
            self.foreign_keys_now()
                .iter()
                .any(|k| k.columns.len() == 1 && k.columns[0] == column)
        })
    }

    /// `change_table` only: Rails `t.foreign_key_exists?(name: ..)`.
    #[must_use]
    pub fn foreign_key_name_exists(&self, name: &str) -> bool {
        let what = format!("foreign key {name}");
        self.probe.ask(&self.name, &what, || {
            self.foreign_keys_now().iter().any(|k| k.name == name)
        })
    }

    /// `change_table` only: Rails `t.check_constraint_exists?(name: ..)`; `name` is the
    /// one given to `t.check_constraint(..)`, verbatim (an unnamed check is `chk_rails_<hash>`).
    #[must_use]
    pub fn check_constraint_exists(&self, name: &str) -> bool {
        self.probe.ask(&self.name, &format!("check {name}"), || {
            self.has_check(name)
        })
    }

    fn has_check(&self, name: &str) -> bool {
        let wanted = check_name(&self.name, name, None);
        let mut list = self.base().map(|b| b.checks).unwrap_or_default();
        for item in &self.items {
            match item {
                TableItem::Check(n, sql) | TableItem::CheckNotValid(n, sql) => {
                    list.push(check_name(&self.name, n, Some(sql)));
                }
                TableItem::RemoveCheck(n, sql) => {
                    let gone = check_name(&self.name, n, Some(sql));
                    list.retain(|c| *c != gone);
                }
                _ => {}
            }
        }
        list.contains(&wanted)
    }

    fn is_table(&self, stored: &str, asked: &str) -> bool {
        stored == asked || *stored == self.probe.real(asked)
    }

    fn foreign_keys_now(&self) -> Vec<ForeignKeyDef> {
        let mut list = self.base().map(|b| b.foreign_keys).unwrap_or_default();
        let mut errors = Vec::new();
        for item in &self.items {
            match item {
                TableItem::ForeignKey(i) => {
                    list.push(self.foreign_keys[*i].finish(&mut errors));
                }
                TableItem::Reference(i) => {
                    let (_, _, fk) = self.references[*i].finish(&mut errors);
                    list.extend(fk);
                }
                TableItem::RemoveForeignKey(i) => {
                    let gone = self.foreign_keys[*i].finish(&mut errors);
                    // The database has the table under its affixed name.
                    let real = ForeignKeyDef {
                        ref_table: self.probe.real(&gone.ref_table),
                        ..gone.clone()
                    };
                    let find = |k| super::catalog::find_foreign_key(&list, k);
                    if let Some(at) = find(&gone).or_else(|| find(&real)) {
                        list.remove(at);
                    }
                }
                TableItem::RemoveReference(i) => {
                    let gone = &self.references[*i].column.def.name;
                    list.retain(|k| !k.columns.contains(gone));
                }
                TableItem::Remove(gone) => list.retain(|k| !k.columns.contains(gone)),
                TableItem::RemoveColumns(i) => {
                    let gone = &self.removed[*i].0;
                    list.retain(|k| !k.columns.iter().any(|c| gone.contains(c)));
                }
                _ => {}
            }
        }
        list
    }

    /// `create_table(.., temporary: true)`: `CREATE TEMPORARY TABLE`. Temporary wins over
    /// unlogged (PostgreSQL has no `CREATE TEMPORARY UNLOGGED TABLE`).
    pub const fn temporary(&mut self) -> &mut Self {
        self.temporary = true;
        self
    }

    /// `create_table(.., options: "UNLOGGED")`: `CREATE UNLOGGED TABLE` on PostgreSQL
    /// (ignored elsewhere). [`set_create_unlogged_tables`] makes it the default.
    pub const fn unlogged(&mut self) -> &mut Self {
        self.unlogged = true;
        self
    }

    /// `create_table(.., options: "PARTITION BY LIST (kind)")` / `"INHERITS (parent)"`: text written after the
    /// closing parenthesis, as SQL and as given (PostgreSQL; the schema dump reads it back).
    pub fn options(&mut self, options: &str) -> &mut Self {
        self.options = Some(options.to_owned());
        self
    }

    fn new(name: &str, change: bool) -> Self {
        Self {
            key_prefix: PrimaryKeyPrefix::Id,
            compat: Compat::Current,
            datetime_type: None,
            name: name.to_owned(),
            change,
            columns: Vec::new(),
            references: Vec::new(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            uniques: Vec::new(),
            exclusions: Vec::new(),
            changes: Vec::new(),
            nulls: Vec::new(),
            timestamps: Vec::new(),
            morphs: Vec::new(),
            removed: Vec::new(),
            primary_key: Vec::new(),
            comment: None,
            temporary: false,
            unlogged: false,
            options: None,
            items: Vec::new(),
            errors: Vec::new(),
            probe: Probe::default(),
            prior: Vec::new(),
        }
    }

    fn push_column(&mut self, name: &str, ty: ColType) -> &mut ColumnBuilder {
        let at = self.columns.len();
        let mut column = ColumnBuilder::new(name, ty);
        column.legacy_precision(self.compat, self.datetime_type);
        column.legacy_index = self.compat <= Compat::V7_0;
        self.columns.push(column);
        self.items.push(TableItem::Column(at));
        &mut self.columns[at]
    }

    fn push_index(&mut self, columns: Vec<String>, remove: bool) -> &mut IndexBuilder {
        let at = self.indexes.len();
        let mut index = IndexBuilder::new(&self.name, columns);
        index.legacy_name = !remove && self.compat <= Compat::V7_0;
        self.indexes.push(index);
        self.items.push(if remove {
            TableItem::RemoveIndex(at)
        } else {
            TableItem::Index(at)
        });
        &mut self.indexes[at]
    }

    /// `id bigserial` primary key (PostgreSQL; `INTEGER PRIMARY KEY AUTOINCREMENT` on SQLite). Call
    /// `.identity()` on it for `GENERATED BY DEFAULT AS IDENTITY`.
    pub fn id(&mut self) -> &mut ColumnBuilder {
        let key = self.key_prefix.column(&self.name);
        // `Migration[5.0]` and older: `serial` / `integer`, not `bigserial` / `bigint`.
        let ty = if self.compat <= Compat::V5_0 {
            ColType::Integer
        } else {
            ColType::BigInt
        };
        let column = self.push_column(&key, ty);
        column.def.primary_key = true;
        column.def.identity = true;
        column.def.serial = true;
        column
    }

    /// `id uuid` primary key; the application supplies the value.
    ///
    /// `Migration[5.0]` and older: Rails' `create_table id: :uuid` defaults to `uuid_generate_v4()`; `.no_default()`
    /// is `default: nil`.
    pub fn uuid_id(&mut self) -> &mut ColumnBuilder {
        let legacy = self.compat <= Compat::V5_0;
        let column = self.push_column("id", ColType::Uuid).primary_key();
        if legacy {
            column.default_sql("uuid_generate_v4()");
        }
        column
    }

    /// A composite primary key.
    pub fn primary_key(&mut self, columns: impl Columns) {
        if self.change {
            self.errors.push(format!(
                "change_table {}: primary_key() is only for create_table",
                self.name
            ));
        }
        self.primary_key = columns.__columns();
    }

    /// `created_at` and `updated_at`, `datetime` columns, NOT NULL;
    /// `t.timestamps().null().precision(3)` changes both.
    pub fn timestamps(&mut self) -> &mut TimestampsBuilder {
        let at = self.timestamps.len();
        self.timestamps.push(TimestampsBuilder::of(self));
        self.items.push(TableItem::Timestamps(at));
        &mut self.timestamps[at]
    }

    /// `deleted_at`, a nullable timestamp.
    pub fn soft_delete(&mut self) -> &mut ColumnBuilder {
        self.datetime("deleted_at").null()
    }

    /// `lock_version integer NOT NULL DEFAULT 0`.
    pub fn lock_version(&mut self) -> &mut ColumnBuilder {
        self.push_column("lock_version", ColType::Integer)
            .default(0)
    }

    /// PostgreSQL `bit(length)`.
    pub fn bit(&mut self, name: &str, length: u32) -> &mut ColumnBuilder {
        self.push_column(
            name,
            ColType::Bits {
                varying: false,
                length: Some(length),
            },
        )
    }

    /// PostgreSQL `bit varying(length)`.
    pub fn bit_varying(&mut self, name: &str, length: u32) -> &mut ColumnBuilder {
        self.push_column(
            name,
            ColType::Bits {
                varying: true,
                length: Some(length),
            },
        )
    }

    /// `numeric(precision, scale)`.
    pub fn decimal(&mut self, name: &str, precision: u32, scale: u32) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Decimal(Some((precision, scale))))
    }

    /// `char(n)`.
    pub fn char(&mut self, name: &str, length: u32) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Char(length))
    }

    /// `varchar` with `CHECK (col IN (…))`.
    pub fn enum_text<I>(&mut self, name: &str, values: I) -> &mut ColumnBuilder
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.push_column(name, ColType::Text).enum_text(values)
    }

    /// `smallint` with `CHECK (col IN (…))`.
    pub fn enum_int(
        &mut self,
        name: &str,
        values: impl IntoIterator<Item = i16>,
    ) -> &mut ColumnBuilder {
        self.push_column(name, ColType::SmallInt).enum_int(values)
    }

    /// A column of the PostgreSQL composite, domain or range type `type_name`. The name is
    /// quoted, as `create_type` quotes it: write it as the database holds it (`order`,
    /// `MyType`, `app.mood`, `zip[]`), not as SQL.
    pub fn composite(&mut self, name: &str, type_name: &'static str) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Pg(PgKind::Composite(type_name)))
    }

    /// A column of the PostgreSQL enum type `type_name` (`create_enum`).
    pub fn enum_native(&mut self, name: &str, type_name: &str) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Text).enum_native(type_name)
    }

    /// A PostgreSQL array: `t.array("tags", |e| { e.text(); })`; see [`ColumnBuilder::array`].
    pub fn array(
        &mut self,
        name: &str,
        element: impl FnOnce(&mut ColumnBuilder),
    ) -> &mut ColumnBuilder {
        let (compat, setting) = (self.compat, self.datetime_type);
        let column = self.push_column(name, ColType::Text);
        column.array(element);
        column.legacy_precision(compat, setting);
        column
    }

    /// A reference column `name` to `table(id)`, with an index; `foreign_key(true)` adds the constraint.
    pub fn references(&mut self, name: &str, table: &str) -> &mut ReferenceBuilder {
        let at = self.references.len();
        let mut reference = ReferenceBuilder::new(&self.name, name, table).at(self.compat);
        reference.legacy_index = !self.change && self.compat <= Compat::V7_0;
        self.references.push(reference);
        self.items.push(TableItem::Reference(at));
        &mut self.references[at]
    }

    /// `change_table` only: Rails `t.remove_references` / `t.remove_belongs_to`. Removes the
    /// foreign key (with `foreign_key(true)`) and the column with every index on it. Give the same
    /// definition: the inverse adds the reference back. `if_exists(true)` skips what is not there.
    pub fn remove_reference(&mut self, name: &str, table: &str) -> &mut ReferenceBuilder {
        let at = self.references.len();
        self.references
            .push(ReferenceBuilder::new(&self.name, name, table).at(self.compat));
        self.items.push(TableItem::RemoveReference(at));
        &mut self.references[at]
    }

    /// `change_table` only: Rails `t.remove_timestamps`. Removes `updated_at` then
    /// `created_at` (give the options they were added with; the inverse adds them back).
    pub fn remove_timestamps(&mut self) -> &mut TimestampsBuilder {
        let at = self.timestamps.len();
        self.timestamps.push(TimestampsBuilder::of(self));
        self.items.push(TableItem::RemoveTimestamps(at));
        &mut self.timestamps[at]
    }

    /// A polymorphic reference: `<name>_type`, `<name>_id` and an index on both.
    /// `null()`, `default(..)`, `key(|c| ..)`, `uuid()` and `index(false)` adjust it.
    pub fn morph(&mut self, name: &str) -> &mut MorphBuilder {
        self.push_morph(name, false)
    }

    /// `change_table` only: remove a polymorphic reference, its index first (give
    /// the same definition; the inverse adds it back).
    pub fn remove_morph(&mut self, name: &str) -> &mut MorphBuilder {
        self.push_morph(name, true)
    }

    fn push_morph(&mut self, name: &str, remove: bool) -> &mut MorphBuilder {
        let at = self.morphs.len();
        self.morphs
            .push(MorphBuilder::new(&self.name, name, self.compat));
        self.items.push(if remove {
            TableItem::RemoveMorph(at)
        } else {
            TableItem::Morph(at)
        });
        &mut self.morphs[at]
    }

    /// An index on `columns`.
    pub fn index(&mut self, columns: impl Columns) -> &mut IndexBuilder {
        self.push_index(columns.__columns(), false)
    }

    /// A unique index on `columns`.
    pub fn unique(&mut self, columns: impl Columns) -> &mut IndexBuilder {
        self.push_index(columns.__columns(), false).unique()
    }

    /// A table check called `name` (Rails `t.check_constraint`); an empty name is `chk_rails_<hash>`.
    pub fn check_constraint(&mut self, name: &str, sql: impl Into<String>) {
        self.items
            .push(TableItem::Check(name.to_owned(), sql.into()));
    }

    /// A foreign key to `ref_table(id)` from `<ref_table, singular>_id` (Rails
    /// `t.foreign_key :authors`); `column(..)` and `primary_key(..)` override.
    pub fn foreign_key(&mut self, ref_table: &str) -> &mut ForeignKeyBuilder {
        let mut fk = ForeignKeyBuilder::inferred(&self.name, ref_table);
        fk.legacy_deferrable = self.compat <= Compat::V7_0;
        self.push_foreign_key(fk, false)
    }

    /// `change_table` only: remove the foreign key to `ref_table`, columns inferred
    /// as in `foreign_key`; `column(..)` names them.
    pub fn remove_foreign_key(&mut self, ref_table: &str) -> &mut ForeignKeyBuilder {
        let mut fk = ForeignKeyBuilder::inferred(&self.name, ref_table);
        fk.legacy_deferrable = self.compat <= Compat::V7_0;
        // `Migration[8.0]`: the first key to the table, whatever its column (`compatibility.rb`
        // V8_0). Which of several is first is up to the database, so several are an error here.
        fk.skip_column_match = self.compat <= Compat::V8_0;
        self.push_foreign_key(fk, true)
    }

    /// `change_table` only: remove the foreign key of this name (Rails `t.remove_foreign_key name:
    /// ".."`), as `Schema::remove_foreign_key_named`; no inverse.
    pub fn remove_foreign_key_named(&mut self, name: &str) -> &mut ForeignKeyBuilder {
        self.push_foreign_key(ForeignKeyBuilder::by_name(&self.name, name), true)
    }

    /// `change_table` only: remove the foreign key on these columns (Rails `t.remove_foreign_key
    /// column: :rocket_id`), as `Schema::remove_foreign_key_on`; no inverse.
    pub fn remove_foreign_key_on(&mut self, columns: impl Columns) -> &mut ForeignKeyBuilder {
        self.push_foreign_key(ForeignKeyBuilder::by_columns(&self.name, columns), true)
    }

    fn push_foreign_key(&mut self, fk: ForeignKeyBuilder, remove: bool) -> &mut ForeignKeyBuilder {
        let at = self.foreign_keys.len();
        self.foreign_keys.push(fk);
        self.items.push(if remove {
            TableItem::RemoveForeignKey(at)
        } else {
            TableItem::ForeignKey(at)
        });
        &mut self.foreign_keys[at]
    }

    /// A table comment (Rails `create_table .., comment: ".."`; PostgreSQL, ignored on
    /// SQLite). `create_table` only; `Schema::change_table_comment` changes one.
    pub fn comment(&mut self, text: impl Into<String>) {
        self.comment = Some(text.into());
    }

    /// `change_table` only: `t.unique_constraint(cols)` (PostgreSQL).
    pub fn unique_constraint(&mut self, columns: impl Columns) -> &mut UniqueBuilder {
        let at = self.uniques.len();
        self.uniques
            .push(UniqueBuilder::new(&self.name, columns.__columns(), None));
        self.items.push(TableItem::Unique(at, true, false));
        &mut self.uniques[at]
    }

    /// `change_table` only: `t.remove_unique_constraint(cols)`; give the definition and
    /// the inverse adds it back.
    pub fn remove_unique_constraint(&mut self, columns: impl Columns) -> &mut UniqueBuilder {
        let at = self.uniques.len();
        self.uniques
            .push(UniqueBuilder::new(&self.name, columns.__columns(), None));
        self.items.push(TableItem::Unique(at, false, false));
        &mut self.uniques[at]
    }

    /// `change_table` only: `t.remove_unique_constraint(name: "..")` (no inverse).
    pub fn remove_unique_constraint_named(&mut self, name: &str) {
        let at = self.uniques.len();
        let mut b = UniqueBuilder::new(&self.name, Vec::new(), None);
        b.name(name);
        self.uniques.push(b);
        self.items.push(TableItem::Unique(at, false, true));
    }

    /// `change_table` only: `t.exclusion_constraint(expression, using: .., where: ..)`
    /// (PostgreSQL).
    pub fn exclusion_constraint(&mut self, expression: &str) -> &mut ExclusionBuilder {
        let at = self.exclusions.len();
        self.exclusions
            .push(ExclusionBuilder::new(&self.name, expression));
        self.items.push(TableItem::Exclusion(at, true, false));
        &mut self.exclusions[at]
    }

    /// `change_table` only: `t.remove_exclusion_constraint(expression)`; give the
    /// definition and the inverse adds it back.
    pub fn remove_exclusion_constraint(&mut self, expression: &str) -> &mut ExclusionBuilder {
        let at = self.exclusions.len();
        self.exclusions
            .push(ExclusionBuilder::new(&self.name, expression));
        self.items.push(TableItem::Exclusion(at, false, false));
        &mut self.exclusions[at]
    }

    /// `change_table` only: `t.remove_exclusion_constraint(name: "..")` (no inverse).
    pub fn remove_exclusion_constraint_named(&mut self, name: &str) {
        let at = self.exclusions.len();
        let mut b = ExclusionBuilder::new(&self.name, "");
        b.name(name);
        self.exclusions.push(b);
        self.items.push(TableItem::Exclusion(at, false, true));
    }

    /// `change_table` only: remove a named check (give its SQL, so the removal can be reverted).
    pub fn remove_check_constraint(&mut self, name: &str, sql: impl Into<String>) {
        self.items
            .push(TableItem::RemoveCheck(name.to_owned(), sql.into()));
    }

    /// `change_table` only: a check added `NOT VALID` (Rails `t.check_constraint .., validate:
    /// false`), as `Schema::add_check_constraint_not_valid`.
    pub fn check_constraint_not_valid(&mut self, name: &str, sql: impl Into<String>) {
        self.items
            .push(TableItem::CheckNotValid(name.to_owned(), sql.into()));
    }

    /// `change_table` only: validate a check added `NOT VALID` (Rails
    /// `t.validate_check_constraint`), as `Schema::validate_check_constraint`.
    pub fn validate_check_constraint(&mut self, name: &str) {
        self.items.push(TableItem::ValidateCheck(name.to_owned()));
    }

    /// `change_table` only: validate a constraint by its name (Rails
    /// `t.validate_constraint`), as `Schema::validate_constraint`.
    pub fn validate_constraint(&mut self, name: &str) {
        self.items
            .push(TableItem::ValidateConstraint(name.to_owned()));
    }

    /// `change_table` only: remove a column (irreversible).
    pub fn remove(&mut self, name: &str) {
        self.items.push(TableItem::Remove(name.to_owned()));
    }

    /// `change_table` only: remove several columns in one `ALTER TABLE` (Rails `t.remove :a, :b`), as
    /// `Schema::remove_columns`; irreversible.
    pub fn remove_columns(&mut self, columns: impl Columns) {
        let names = columns.__columns();
        let ops = names
            .iter()
            .map(|name| remove_column_op(&self.name, name, false))
            .collect();
        self.push_remove_columns(names, None, ops);
    }

    /// `change_table` only: remove several columns of one definition (Rails `t.remove :a, :b,
    /// type: :string, null: false`), as `Schema::remove_columns_with`; the inverse adds them back.
    pub fn remove_columns_with(&mut self, columns: impl Columns, f: impl Fn(&mut ColumnBuilder)) {
        let names = columns.__columns();
        let Some((specs, ops)) = removed_columns(
            &self.name,
            &names,
            (self.compat, self.datetime_type),
            f,
            &mut self.errors,
        ) else {
            self.remove_columns(names);
            return;
        };
        self.push_remove_columns(names, Some(specs), ops);
    }

    fn push_remove_columns(
        &mut self,
        names: Vec<String>,
        columns: Option<Vec<ColumnSpec>>,
        ops: Vec<Op>,
    ) {
        let op = remove_columns_op(&self.name, names.clone(), columns, ops);
        self.items
            .push(TableItem::RemoveColumns(self.removed.len()));
        self.removed.push((names, op));
    }

    /// `change_table` only: rename a column.
    pub fn rename(&mut self, from: &str, to: &str) {
        self.items
            .push(TableItem::Rename(from.to_owned(), to.to_owned()));
    }

    /// `change_table` only: remove an index (give the same definition).
    pub fn remove_index(&mut self, columns: impl Columns) -> &mut IndexBuilder {
        self.push_index(columns.__columns(), true)
    }

    /// `change_table` only: remove the index of this name (Rails `t.remove_index name: ".."`), as
    /// `Schema::remove_index_named`; no inverse.
    pub fn remove_index_named(&mut self, name: &str) -> &mut IndexBuilder {
        self.push_index(Vec::new(), true).name(name)
    }

    /// `change_table` only: rename an index (Rails `t.rename_index`), as `Schema::rename_index`.
    pub fn rename_index(&mut self, from: &str, to: &str) {
        self.items
            .push(TableItem::RenameIndex(from.to_owned(), to.to_owned()));
    }

    /// `change_table` only: change a column's type and options (Rails `t.change`),
    /// as `Schema::change_column`. Irreversible unless `.from(|c| …)` is given.
    pub fn change(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) -> &mut ChangeColumnBuilder {
        let at = self.changes.len();
        self.changes.push(ChangeColumnBuilder::new(
            &self.name,
            name,
            (self.compat, self.datetime_type),
            f,
        ));
        self.items.push(TableItem::Change(at));
        &mut self.changes[at]
    }

    /// `change_table` only: make a column nullable (`true`) or NOT NULL (`false`), as
    /// `Schema::change_column_null`; inverse the opposite.
    pub fn change_null(&mut self, name: &str, nullable: bool) -> &mut ChangeNullBuilder {
        let at = self.nulls.len();
        self.nulls
            .push(ChangeNullBuilder::new(&self.name, name, nullable));
        self.items.push(TableItem::Null(at));
        &mut self.nulls[at]
    }

    /// `change_table` only: change a column's default from `from` to `to`, as
    /// `Schema::change_column_default`; reversible because both are given.
    pub fn change_default(
        &mut self,
        name: &str,
        from: impl Into<DefaultValue>,
        to: impl Into<DefaultValue>,
    ) {
        self.items.push(TableItem::Default(
            name.to_owned(),
            Some(from.into()),
            to.into(),
        ));
    }

    /// `change_table` only: set a column's default without the old one, as
    /// `Schema::change_column_default_to`; irreversible.
    pub fn change_default_to(&mut self, name: &str, to: impl Into<DefaultValue>) {
        self.items
            .push(TableItem::Default(name.to_owned(), None, to.into()));
    }

    fn definition(&self, errors: &mut Vec<String>) -> (TableDef, Vec<IndexDef>) {
        errors.extend(self.errors.iter().cloned());
        let mut def = TableDef {
            name: self.name.clone(),
            columns: Vec::new(),
            primary_key: self.primary_key.clone(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            temporary: self.temporary,
            unlogged: !self.change
                && !self.temporary
                && (self.unlogged || create_unlogged_tables()),
            options: self.options.clone(),
        };
        let mut indexes = Vec::new();
        for item in &self.items {
            match item {
                TableItem::Column(i) => {
                    let (column, index) = self.columns[*i].finish(&self.name, errors);
                    def.columns.push(column);
                    indexes.extend(index);
                }
                TableItem::Reference(i) => {
                    let (column, index, fk) = self.references[*i].finish(errors);
                    def.columns.push(column);
                    indexes.extend(index);
                    def.foreign_keys.extend(fk);
                }
                TableItem::Index(i) => indexes.push(self.indexes[*i].finish(errors)),
                TableItem::ForeignKey(i) => {
                    def.foreign_keys.push(self.foreign_keys[*i].finish(errors));
                }
                TableItem::Check(name, sql) => def.checks.push(CheckDef {
                    name: check_name(&self.name, name, Some(sql)),
                    sql: sql.clone(),
                    if_exists: false,
                    undo: false,
                    validate: true,
                }),
                TableItem::Timestamps(i) => {
                    for (column, index) in self.timestamps[*i].columns(&self.name, errors) {
                        def.columns.push(column);
                        indexes.extend(index);
                    }
                }
                TableItem::Morph(i) => {
                    let (kind, id, index) = self.morphs[*i].finish(errors);
                    def.columns.push(kind);
                    def.columns.push(id);
                    indexes.extend(index);
                }
                TableItem::RemoveIndex(_)
                | TableItem::RemoveForeignKey(_)
                | TableItem::RemoveCheck(..)
                | TableItem::CheckNotValid(..)
                | TableItem::ValidateCheck(_)
                | TableItem::ValidateConstraint(_)
                | TableItem::Unique(..)
                | TableItem::Exclusion(..)
                | TableItem::RemoveMorph(_)
                | TableItem::RemoveReference(_)
                | TableItem::RemoveTimestamps(_)
                | TableItem::Remove(..)
                | TableItem::RemoveColumns(_)
                | TableItem::Rename(..)
                | TableItem::RenameIndex(..)
                | TableItem::Change(_)
                | TableItem::Null(_)
                | TableItem::Default(..) => {
                    errors.push(format!(
                        "create_table {}: remove, rename, remove_index, remove_foreign_key, \
                         remove_check_constraint, remove_morph, remove_reference, remove_timestamps, change, change_null, change_default, \
                         unique_constraint and exclusion_constraint are for change_table",
                        self.name
                    ));
                }
            }
        }
        self.finish_duplicate_columns(&mut def, errors);
        (def, indexes)
    }

    /// The duplicate-column pass of [`Self::definition`]: dedupes for `Migration[5.2]` and older, then
    /// reports every column still defined twice.
    fn finish_duplicate_columns(&self, def: &mut TableDef, errors: &mut Vec<String>) {
        // `Migration[5.2]` and older do not raise for a column defined twice (`raise_on_duplicate_column`
        // is a no-op there): the later definition replaces the earlier one in its place.
        if self.compat <= Compat::V5_2 {
            let mut unique: Vec<ColumnDef> = Vec::new();
            for column in def.columns.drain(..) {
                match unique.iter().position(|c| c.name == column.name) {
                    Some(at) => unique[at] = column,
                    None => unique.push(column),
                }
            }
            def.columns = unique;
        }
        // Rails raises ArgumentError for a column defined twice, before any SQL.
        for (at, column) in def.columns.iter().enumerate() {
            let Some(first) = def.columns[..at].iter().find(|c| c.name == column.name) else {
                continue;
            };
            errors.push(
                if first.primary_key || def.primary_key.contains(&first.name) {
                    format!(
                        "you can't redefine the primary key column '{}' on '{}'. Define the \
                         primary key once: `id()`, `uuid_id()` or one column with \
                         `primary_key()`.",
                        column.name, self.name
                    )
                } else {
                    format!(
                        "you can't define an already defined column '{}' on '{}'.",
                        column.name, self.name
                    )
                },
            );
        }
    }

    /// Rails `raise_on_if_exist_options`: a `change_table` block refuses `if_exists` and
    /// `if_not_exists` on a column, index, reference or foreign key (the migration's own
    /// `add_index`, `add_reference`, `add_column_if_not_exists` and `remove_column_if_exists`
    /// take them); the conditional is the caller's, as `t.column(..) unless t.column_exists?(..)`.
    /// `Migration[7.0]` and older take them in the block too.
    fn refuse_conditionals(&self, errors: &mut Vec<String>) {
        if self.compat <= Compat::V7_0 {
            return;
        }
        for item in &self.items {
            let option = match item {
                TableItem::Reference(i) if self.references[*i].if_exists => "if_not_exists",
                TableItem::RemoveReference(i) if self.references[*i].if_exists => "if_exists",
                TableItem::Index(i) if self.indexes[*i].def.if_exists => "if_not_exists",
                TableItem::RemoveIndex(i) if self.indexes[*i].def.if_exists => "if_exists",
                TableItem::ForeignKey(i) if self.foreign_keys[*i].def.if_exists => "if_not_exists",
                TableItem::RemoveForeignKey(i) if self.foreign_keys[*i].def.if_exists => {
                    "if_exists"
                }
                _ => continue,
            };
            let conditional = if option == "if_exists" {
                "if"
            } else {
                "unless"
            };
            errors.push(format!(
                "change_table {}: Option {option} will be ignored. If you are calling an \
                 expression like `t.column(.., {option}: true)` from inside a change_table \
                 block, try a conditional clause instead, as in `t.column(..) {conditional} \
                 t.column_exists?(..)`",
                self.name
            ));
        }
    }

    fn change_ops(&self, errors: &mut Vec<String>) -> Vec<Op> {
        errors.extend(self.errors.iter().cloned());
        self.refuse_conditionals(errors);
        let table = self.name.as_str();
        let mut ops = Vec::new();
        for item in &self.items {
            if self.push_compound_ops(item, table, &mut ops, errors) {
                continue;
            }
            let op = match self.constraint_op(item, table, errors) {
                Some(op) => Some(op),
                None => self.column_op(item, table, errors),
            };
            ops.extend(op);
        }
        ops
    }

    /// The items of [`Self::change_ops`] that make more than one op (timestamps, morphs, removed
    /// references): pushes them all onto `ops`; `false` when `item` is not one of them.
    fn push_compound_ops(
        &self,
        item: &TableItem,
        table: &str,
        ops: &mut Vec<Op>,
        errors: &mut Vec<String>,
    ) -> bool {
        let op = match item {
            TableItem::RemoveTimestamps(i) => {
                let [(created, created_index), (updated, updated_index)] =
                    self.timestamps[*i].columns(table, errors);
                // Rails: `remove_columns table, :updated_at, :created_at`.
                ops.push(add_column_op(table, updated, updated_index, false).invert());
                add_column_op(table, created, created_index, false).invert()
            }
            TableItem::RemoveReference(i) => {
                let reference = &self.references[*i];
                let (column, index, fk) = reference.finish(errors);
                let skip = reference.if_exists;
                reference_op(table, column, index, fk, &reference.ref_table, false, skip)
            }
            TableItem::Timestamps(i) => {
                let [(created, created_index), (updated, updated_index)] =
                    self.timestamps[*i].columns(table, errors);
                ops.push(add_column_op(table, created, created_index, false));
                add_column_op(table, updated, updated_index, false)
            }
            TableItem::Morph(i) | TableItem::RemoveMorph(i) => {
                let (kind, id, index) = self.morphs[*i].finish(errors);
                let add = matches!(item, TableItem::Morph(_));
                let mut added = vec![
                    add_column_op(table, kind, None, false),
                    add_column_op(table, id, None, false),
                ];
                added.extend(index.map(|index| index_op(index, true)));
                let undo = added.iter_mut().filter_map(|op| op.inverse.as_mut());
                index_goes_with_column(undo.flat_map(|(_, steps)| steps));
                if !add {
                    added = added.iter().rev().map(Op::invert).collect();
                }
                let Some(last) = added.pop() else { return true };
                ops.extend(added);
                last
            }
            _ => return false,
        };
        ops.push(op);
        true
    }

    /// The index, foreign key and constraint items of [`Self::change_ops`]; `None` for any other item.
    fn constraint_op(&self, item: &TableItem, table: &str, errors: &mut Vec<String>) -> Option<Op> {
        Some(match item {
            TableItem::RemoveForeignKey(i) => fk_op(self.foreign_keys[*i].finish(errors), false),
            TableItem::RemoveCheck(name, sql) => check_op(table, name, sql, false, false, true),
            TableItem::Unique(i, add, by_name) => unique_op(&self.uniques[*i], *add, *by_name),
            TableItem::Exclusion(i, add, by_name) => {
                exclusion_op(&self.exclusions[*i], *add, *by_name)
            }
            TableItem::Index(i) => index_op(self.indexes[*i].finish(errors), true),
            TableItem::RemoveIndex(i) => index_op(self.indexes[*i].finish(errors), false),
            TableItem::ForeignKey(i) => fk_op(self.foreign_keys[*i].finish(errors), true),
            TableItem::Check(name, sql) => check_op(table, name, sql, true, false, true),
            TableItem::CheckNotValid(name, sql) => check_op(table, name, sql, true, false, false),
            TableItem::ValidateCheck(name) => validate_check_op(table, name),
            TableItem::ValidateConstraint(name) => validate_constraint_op(table, name),
            _ => return None,
        })
    }

    /// The column, reference and rename items of [`Self::change_ops`]; `None` for any other item.
    fn column_op(&self, item: &TableItem, table: &str, errors: &mut Vec<String>) -> Option<Op> {
        Some(match item {
            TableItem::Column(i) => {
                let (column, index) = self.columns[*i].finish(table, errors);
                add_column_op(table, column, index, false)
            }
            TableItem::Reference(i) => {
                let reference = &self.references[*i];
                let (column, index, fk) = reference.finish(errors);
                reference_op(
                    table,
                    column,
                    index,
                    fk,
                    &reference.ref_table,
                    true,
                    reference.if_exists,
                )
            }
            TableItem::Remove(name) => remove_column_op(table, name, false),
            TableItem::RemoveColumns(i) => {
                let (names, op) = &self.removed[*i];
                match op {
                    Ok(op) => op.clone(),
                    Err(message) => {
                        errors.push(message.clone());
                        remove_column_op(table, &names.join(", "), false)
                    }
                }
            }
            TableItem::Rename(from, to) => rename_column_op(table, from, to),
            TableItem::RenameIndex(from, to) => rename_index_op(table, from, to),
            TableItem::Change(i) => self.changes[*i].op(errors),
            TableItem::Null(i) => self.nulls[*i].op(),
            TableItem::Default(name, from, to) => change_default_op(table, name, from.as_ref(), to),
            _ => return None,
        })
    }
}

fn add_column_op(table: &str, column: ColumnDef, index: Option<IndexDef>, skip: bool) -> Op {
    let target = format!("{table}.{}", column.name);
    let spec = ColumnSpec::of(&column);
    let index_spec = index.as_ref().map(IndexSpec::of);
    let name = column.name.clone();
    let mut steps = vec![DdlOp::AddColumn {
        table: table.to_owned(),
        column,
        cond: Presence { skip, undo: false },
    }];
    let mut inverse = Vec::new();
    if let Some(index) = index {
        let index = IndexDef {
            if_exists: skip,
            ..index
        };
        steps.push(DdlOp::AddIndex(index.clone()));
        inverse.push(DdlOp::RemoveIndex(IndexDef {
            if_exists: false,
            undo: skip,
            made: true,
            with_column: true,
            ..index
        }));
    }
    inverse.push(DdlOp::RemoveColumn {
        table: table.to_owned(),
        name: name.clone(),
        cond: Presence {
            skip: false,
            undo: skip,
        },
    });
    Op::new(
        RecordedOp::AddColumn {
            table: table.to_owned(),
            column: spec.clone(),
            index: index_spec.clone(),
            if_not_exists: skip,
        },
        target,
        steps,
        Some((
            RecordedOp::RemoveColumn {
                table: table.to_owned(),
                name,
                column: Some(spec),
                index: index_spec,
                if_exists: skip,
            },
            inverse,
        )),
    )
}

/// `f`'s definition of each named column, and the operations that remove them; `None` when `f`
/// gives no type, so that the columns cannot be added back.
fn removed_columns(
    table: &str,
    names: &[String],
    (compat, datetime): (Compat, Option<DatetimeType>),
    f: impl Fn(&mut ColumnBuilder),
    errors: &mut Vec<String>,
) -> Option<(Vec<ColumnSpec>, Vec<Op>)> {
    names
        .iter()
        .map(|name| {
            let mut c = ColumnBuilder::untyped(name);
            f(&mut c);
            if !c.typed {
                return None;
            }
            c.legacy_precision(compat, datetime);
            let (column, index) = c.finish(table, errors);
            let spec = ColumnSpec::of(&column);
            Some((spec, add_column_op(table, column, index, false).invert()))
        })
        .collect()
}

/// The removal of several columns as one operation; no name is an error.
fn remove_columns_op(
    table: &str,
    names: Vec<String>,
    columns: Option<Vec<ColumnSpec>>,
    ops: Vec<Op>,
) -> std::result::Result<Op, String> {
    if names.is_empty() {
        return Err(format!(
            "remove_columns {table}: you must specify at least one column name"
        ));
    }
    let bulk = |ops: Vec<DdlOp>| {
        vec![DdlOp::Bulk {
            table: table.to_owned(),
            ops,
        }]
    };
    let target = format!("{table}.{}", names.join(", "));
    let undone: Option<Vec<Vec<DdlOp>>> = ops
        .iter()
        .map(|op| op.inverse.as_ref().map(|(_, steps)| steps.clone()))
        .collect();
    let inverse = columns.clone().zip(undone).map(|(columns, steps)| {
        (
            RecordedOp::AddColumns {
                table: table.to_owned(),
                columns,
            },
            bulk(steps.concat()),
        )
    });
    Ok(Op::new(
        RecordedOp::RemoveColumns {
            table: table.to_owned(),
            names,
            columns,
        },
        target,
        bulk(ops.into_iter().flat_map(|op| op.steps).collect()),
        inverse,
    ))
}

fn remove_column_op(table: &str, name: &str, skip: bool) -> Op {
    Op::new(
        RecordedOp::RemoveColumn {
            table: table.to_owned(),
            name: name.to_owned(),
            column: None,
            index: None,
            if_exists: skip,
        },
        format!("{table}.{name}"),
        vec![DdlOp::RemoveColumn {
            table: table.to_owned(),
            name: name.to_owned(),
            cond: Presence { skip, undo: false },
        }],
        None,
    )
}

/// An operation built as an `if_not_exists` add, run the other way as an `if_exists` removal: what
/// was "skip when there" becomes "undo only what was done", and the other way round.
pub(super) fn modes_swapped(mut op: Op) -> Op {
    fn swap(steps: &mut [DdlOp]) {
        for step in steps {
            match step {
                DdlOp::CreateTable { cond, .. }
                | DdlOp::DropTable { cond, .. }
                | DdlOp::AddColumn { cond, .. }
                | DdlOp::RemoveColumn { cond, .. } => {
                    std::mem::swap(&mut cond.skip, &mut cond.undo);
                }
                DdlOp::AddIndex(i) | DdlOp::RemoveIndex(i) => {
                    std::mem::swap(&mut i.if_exists, &mut i.undo);
                }
                DdlOp::AddForeignKey(f) | DdlOp::RemoveForeignKey(f) => {
                    std::mem::swap(&mut f.if_exists, &mut f.undo);
                }
                _ => {}
            }
        }
    }
    swap(&mut op.steps);
    if let Some((_, inverse)) = &mut op.inverse {
        swap(inverse);
    }
    op
}

/// The indexes `steps` remove are on columns that go too (Rails' `remove_reference` names none).
pub(super) fn index_goes_with_column<'a>(steps: impl IntoIterator<Item = &'a mut DdlOp>) {
    for step in steps {
        if let DdlOp::RemoveIndex(index) = step {
            index.with_column = true;
        }
    }
}

fn reference_op(
    table: &str,
    column: ColumnDef,
    index: Option<IndexDef>,
    fk: Option<ForeignKeyDef>,
    ref_table: &str,
    add: bool,
    skip: bool,
) -> Op {
    let target = format!("{table}.{}", column.name);
    let spec = ReferenceSpec {
        table: table.to_owned(),
        column: ColumnSpec::of(&column),
        ref_table: ref_table.to_owned(),
        index: index.as_ref().map(IndexSpec::of),
        foreign_key: fk.as_ref().map(ForeignKeySpec::of),
        if_exists: skip,
    };
    let name = column.name.clone();
    // Built as an add; every step is conditional, and the inverse undoes only what
    // the add did.
    let mut up = vec![DdlOp::AddColumn {
        table: table.to_owned(),
        column,
        cond: Presence { skip, undo: false },
    }];
    let mut down = Vec::new();
    if let Some(fk) = &fk {
        down.push(DdlOp::RemoveForeignKey(ForeignKeyDef {
            if_exists: false,
            undo: skip,
            ..added_key(fk)
        }));
    }
    if let Some(index) = index {
        let index = IndexDef {
            if_exists: skip,
            undo: false,
            ..index
        };
        up.push(DdlOp::AddIndex(index.clone()));
        down.push(DdlOp::RemoveIndex(IndexDef {
            if_exists: false,
            undo: skip,
            made: true,
            with_column: true,
            ..index
        }));
    }
    if let Some(fk) = fk {
        up.push(DdlOp::AddForeignKey(ForeignKeyDef {
            if_exists: skip,
            undo: false,
            ..fk
        }));
    }
    down.push(DdlOp::RemoveColumn {
        table: table.to_owned(),
        name,
        cond: Presence {
            skip: false,
            undo: skip,
        },
    });
    let added = RecordedOp::AddReference(spec.clone());
    let removed = RecordedOp::RemoveReference(spec);
    let op = Op::new(added, target, up, Some((removed, down)));
    if add {
        op
    } else if skip {
        modes_swapped(op.invert())
    } else {
        op.invert()
    }
}

fn index_op(def: IndexDef, add: bool) -> Op {
    let target = format!("{}.{}", def.table, def.name);
    let removed_by_name = !add && def.columns.is_empty() && def.expression.is_none();
    let spec = IndexSpec::of(&def);
    // The inverse of a conditional operation undoes only what it did (`undo`).
    let undone = IndexDef {
        undo: def.if_exists,
        made: add,
        ..def.clone()
    };
    let (to_add, to_remove) = if add { (def, undone) } else { (undone, def) };
    let added = (
        RecordedOp::AddIndex(spec.clone()),
        vec![DdlOp::AddIndex(to_add)],
    );
    let removed = (
        RecordedOp::RemoveIndex(spec),
        vec![DdlOp::RemoveIndex(to_remove)],
    );
    let mut op = toggled(target, add, added, removed);
    if removed_by_name {
        op.inverse = None;
    }
    op
}

/// The key an `add_foreign_key` made, to remove: on its own columns, and validated since or not
/// (Rails `invert_add_foreign_key` drops `validate`).
fn added_key(def: &ForeignKeyDef) -> ForeignKeyDef {
    let mut key = def.clone();
    key.any_column = false;
    key.given.validate = false;
    key
}

fn fk_op(def: ForeignKeyDef, add: bool) -> Op {
    let target = format!("{}.{}", def.table, def.name);
    let removed_by_name = !add && def.ref_table.is_empty();
    let spec = ForeignKeySpec::of(&def);
    let undone = ForeignKeyDef {
        undo: def.if_exists,
        ..if add { added_key(&def) } else { def.clone() }
    };
    let (to_add, to_remove) = if add { (def, undone) } else { (undone, def) };
    let added = (
        RecordedOp::AddForeignKey(spec.clone()),
        vec![DdlOp::AddForeignKey(to_add)],
    );
    let removed = (
        RecordedOp::RemoveForeignKey(spec),
        vec![DdlOp::RemoveForeignKey(to_remove)],
    );
    let mut op = toggled(target, add, added, removed);
    if removed_by_name {
        op.inverse = None;
    }
    op
}

fn check_op(table: &str, name: &str, sql: &str, add: bool, if_exists: bool, validate: bool) -> Op {
    let check = CheckDef {
        name: check_name(table, name, Some(sql)),
        sql: sql.to_owned(),
        if_exists,
        undo: false,
        validate,
    };
    let target = format!("{table}.{}", check.name);
    let added = (
        RecordedOp::AddCheck {
            table: table.to_owned(),
            name: check.name.clone(),
            sql: sql.to_owned(),
            if_not_exists: if_exists,
        },
        vec![DdlOp::AddCheck {
            table: table.to_owned(),
            check: CheckDef {
                undo: if_exists && !add,
                ..check.clone()
            },
        }],
    );
    let removed = (
        RecordedOp::RemoveCheck {
            table: table.to_owned(),
            name: check.name.clone(),
            sql: sql.to_owned(),
            if_exists,
        },
        vec![DdlOp::RemoveCheck {
            table: table.to_owned(),
            check: CheckDef {
                undo: if_exists && add,
                ..check
            },
        }],
    );
    toggled(target, add, added, removed)
}

/// Rails runs `validate_*` as-is while a migration reverts (it is not a recorded command),
/// then the add it follows is undone: so a validate inverts to nothing.
fn validating(op: Op) -> Op {
    let inverse = Some((op.recorded.clone(), Vec::new()));
    Op { inverse, ..op }
}

fn validate_fk_op(def: ForeignKeyDef) -> Op {
    let spec = ForeignKeySpec::of(&def);
    let target = format!("{}.{}", def.table, def.name);
    validating(Op::new(
        RecordedOp::ValidateForeignKey(spec),
        target,
        vec![DdlOp::ValidateForeignKey(def)],
        None,
    ))
}

fn validate_constraint_op(table: &str, name: &str) -> Op {
    validating(Op::new(
        RecordedOp::ValidateConstraint {
            table: table.to_owned(),
            name: name.to_owned(),
        },
        format!("{table}.{name}"),
        vec![DdlOp::ValidateConstraint {
            table: table.to_owned(),
            name: name.to_owned(),
        }],
        None,
    ))
}

fn validate_check_op(table: &str, name: &str) -> Op {
    let name = check_name(table, name, None);
    let target = format!("{table}.{name}");
    validating(Op::new(
        RecordedOp::ValidateCheck {
            table: table.to_owned(),
            name: name.clone(),
        },
        target,
        vec![DdlOp::ValidateCheck {
            table: table.to_owned(),
            name,
        }],
        None,
    ))
}

fn rename_column_op(table: &str, from: &str, to: &str) -> Op {
    let rename = |from: &str, to: &str| {
        (
            RecordedOp::RenameColumn {
                table: table.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            },
            vec![DdlOp::RenameColumn {
                table: table.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            }],
        )
    };
    let (recorded, steps) = rename(from, to);
    Op::new(
        recorded,
        format!("{table}.{from}"),
        steps,
        Some(rename(to, from)),
    )
}

fn extension_op(name: &str, enable: bool, cascade: bool) -> Op {
    let on = (
        RecordedOp::EnableExtension {
            name: name.to_owned(),
        },
        vec![DdlOp::EnableExtension {
            name: name.to_owned(),
            undo: !enable,
        }],
    );
    let off = (
        RecordedOp::DisableExtension {
            name: name.to_owned(),
            cascade,
        },
        vec![DdlOp::DisableExtension {
            name: name.to_owned(),
            cascade,
            undo: enable,
        }],
    );
    if enable {
        Op::new(on.0, name, on.1, Some(off))
    } else {
        Op::new(off.0, name, off.1, Some(on))
    }
}

fn virtual_table_op(name: &str, definition: Option<(String, Vec<String>)>, create: bool) -> Op {
    let made = |(module, values): &(String, Vec<String>)| {
        (
            RecordedOp::CreateVirtualTable {
                name: name.to_owned(),
                module: module.clone(),
                values: values.clone(),
            },
            vec![DdlOp::CreateVirtualTable {
                name: name.to_owned(),
                module: module.clone(),
                args: values.clone(),
            }],
        )
    };
    let dropped = (
        RecordedOp::DropVirtualTable {
            name: name.to_owned(),
            definition: definition.clone(),
        },
        vec![DdlOp::DropVirtualTable {
            name: name.to_owned(),
        }],
    );
    match (create, definition) {
        (true, Some(def)) => {
            let this = made(&def);
            Op::new(this.0, name, this.1, Some(dropped))
        }
        (false, Some(def)) => Op::new(dropped.0, name, dropped.1, Some(made(&def))),
        (_, None) => Op::new(dropped.0, name, dropped.1, None),
    }
}

fn schema_op(name: &str, create: bool) -> Op {
    create_schema_op(name, false, false, create)
}

/// `create_schema`/`drop_schema` with Rails' options: `force` / `if_not_exists` for the
/// create, `if_exists` (carried in `if_not_exists`'s place) for the drop.
fn create_schema_op(name: &str, if_not_exists: bool, force: bool, create: bool) -> Op {
    let made = (
        RecordedOp::CreateSchema {
            name: name.to_owned(),
            if_not_exists,
            force,
        },
        vec![DdlOp::CreateSchema {
            name: name.to_owned(),
            if_not_exists,
            force,
            undo: if_not_exists && !create,
        }],
    );
    let dropped = (
        RecordedOp::DropSchema {
            name: name.to_owned(),
            if_exists: if_not_exists,
        },
        vec![DdlOp::DropSchema {
            name: name.to_owned(),
            if_exists: if_not_exists,
            undo: if_not_exists && create,
        }],
    );
    toggled(name, create, made, dropped)
}

fn rename_schema_op(from: &str, to: &str) -> Op {
    Op::new(
        RecordedOp::RenameSchema {
            from: from.to_owned(),
            to: to.to_owned(),
        },
        from,
        vec![DdlOp::RenameSchema {
            from: from.to_owned(),
            to: to.to_owned(),
        }],
        Some((
            RecordedOp::RenameSchema {
                from: to.to_owned(),
                to: from.to_owned(),
            },
            vec![DdlOp::RenameSchema {
                from: to.to_owned(),
                to: from.to_owned(),
            }],
        )),
    )
}

/// A query a table can be created from (`Schema::create_table_as_query`): a `Query` or a
/// `Select`, rendered with its values inline.
pub trait SelectSource: select_source::Sealed {
    /// The statement's SQL for `dialect`, values written in place.
    ///
    /// # Errors
    /// `Error::Unsupported` for a construct the dialect lacks.
    fn select_sql(&self, dialect: Dialect) -> crate::error::Result<String>;
}

mod select_source {
    pub trait Sealed {}
    impl<M: crate::model::Model, S, L> Sealed for crate::query::Query<M, S, L> {}
    impl<S, T> Sealed for crate::query::Select<S, T> {}
}

impl<M: crate::model::Model, S, L: crate::load::LoadSet<M>> SelectSource
    for crate::query::Query<M, S, L>
{
    fn select_sql(&self, dialect: Dialect) -> crate::error::Result<String> {
        self.to_sql_inline(dialect)
    }
}

impl<S, T> SelectSource for crate::query::Select<S, T> {
    fn select_sql(&self, dialect: Dialect) -> crate::error::Result<String> {
        self.to_sql_inline(dialect)
    }
}

fn table_as_op(name: &str, postgres: Option<String>, sqlite: Option<String>) -> Op {
    // The recorded text: PostgreSQL's, else SQLite's (callers pass at least one).
    let sql = postgres
        .clone()
        .or_else(|| sqlite.clone())
        .unwrap_or_default();
    Op::new(
        RecordedOp::CreateTableAs {
            name: name.to_owned(),
            sql,
        },
        name,
        vec![DdlOp::CreateTableAs {
            name: name.to_owned(),
            postgres,
            sqlite,
        }],
        Some((
            RecordedOp::DropTable {
                name: name.to_owned(),
                definition: None,
                if_exists: false,
            },
            vec![DdlOp::DropTable {
                name: name.to_owned(),
                cond: Presence::default(),
            }],
        )),
    )
}

/// What `create_table` does about a table of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Force {
    No,
    Drop,
    Cascade,
}

impl Force {
    /// The drop that comes first.
    fn drop(self, name: &str) -> Option<DdlOp> {
        match self {
            Self::No => None,
            Self::Drop => Some(DdlOp::DropTable {
                name: name.to_owned(),
                cond: Presence {
                    skip: true,
                    undo: false,
                },
            }),
            Self::Cascade => Some(DdlOp::DropTableCascade {
                name: name.to_owned(),
            }),
        }
    }
}

fn rename_index_op(table: &str, from: &str, to: &str) -> Op {
    let rename = |from: &str, to: &str| {
        (
            RecordedOp::RenameIndex {
                table: table.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            },
            vec![DdlOp::RenameIndexTo {
                table: table.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            }],
        )
    };
    let (recorded, steps) = rename(from, to);
    Op::new(
        recorded,
        format!("{table}.{from}"),
        steps,
        Some(rename(to, from)),
    )
}

fn rename_enum_op(from: &str, to: &str) -> Op {
    let rename = |from: &str, to: &str| {
        (
            RecordedOp::RenameEnum {
                from: from.to_owned(),
                to: to.to_owned(),
            },
            vec![DdlOp::RenameEnum {
                from: from.to_owned(),
                to: to.to_owned(),
            }],
        )
    };
    let (recorded, steps) = rename(from, to);
    Op::new(recorded, from, steps, Some(rename(to, from)))
}

fn rename_enum_value_op(name: &str, from: &str, to: &str) -> Op {
    let rename = |from: &str, to: &str| {
        (
            RecordedOp::RenameEnumValue {
                name: name.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            },
            vec![DdlOp::RenameEnumValue {
                name: name.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            }],
        )
    };
    let (recorded, steps) = rename(from, to);
    Op::new(
        recorded,
        format!("{name}.{from}"),
        steps,
        Some(rename(to, from)),
    )
}

fn change_default_op(
    table: &str,
    name: &str,
    from: Option<&DefaultValue>,
    to: &DefaultValue,
) -> Op {
    let change = |from: Option<&DefaultValue>, to: &DefaultValue| {
        (
            RecordedOp::ChangeDefault {
                table: table.to_owned(),
                column: name.to_owned(),
                from: from.cloned(),
                to: to.clone(),
            },
            vec![DdlOp::ChangeDefault {
                table: table.to_owned(),
                column: name.to_owned(),
                to: to.0.clone(),
            }],
        )
    };
    let (recorded, steps) = change(from, to);
    Op::new(
        recorded,
        format!("{table}.{name}"),
        steps,
        from.map(|from| change(Some(to), from)),
    )
}

// ---------------------------------------------------------------------------
// change_column / change_null

/// `change_column`'s result: `.from(|c| …)` gives the old definition and makes it reversible.
#[derive(Clone, Debug)]
pub struct ChangeColumnBuilder {
    table: String,
    compat: Compat,
    datetime_type: Option<DatetimeType>,
    to: ColumnBuilder,
    from: Option<ColumnBuilder>,
    using: Option<String>,
    using_back: Option<String>,
}

impl ChangeColumnBuilder {
    fn new(
        table: &str,
        name: &str,
        (compat, datetime_type): (Compat, Option<DatetimeType>),
        f: impl FnOnce(&mut ColumnBuilder),
    ) -> Self {
        let mut to = ColumnBuilder::untyped(name);
        f(&mut to);
        to.legacy_precision(compat, datetime_type);
        Self {
            compat,
            datetime_type,
            table: table.to_owned(),
            to,
            from: None,
            using: None,
            using_back: None,
        }
    }

    /// PostgreSQL: the `USING` expression that converts existing values (Rails
    /// `change_column(.., using: ..)`), e.g. `CAST("somedate" AS timestamp)`. Without one
    /// (or [`cast_as`](Self::cast_as)) the statement has no `USING`, as in Rails, and
    /// PostgreSQL refuses a type with no automatic cast. Ignored on SQLite, whose table
    /// rebuild copies values as they are.
    pub fn using(&mut self, expr: &str) -> &mut Self {
        self.using = Some(expr.to_owned());
        self
    }

    /// PostgreSQL: Rails' `change_column(.., cast_as: type)`, `USING CAST("col" AS <new
    /// type>)` (the type the column is changed to, array-ness included).
    pub fn cast_as(&mut self) -> &mut Self {
        self.using = Some(crate::ast::ddl::CAST_AS_USING.to_owned());
        self
    }

    /// `using` for the reverse direction (needs `.from(..)`).
    pub fn using_back(&mut self, expr: &str) -> &mut Self {
        self.using_back = Some(expr.to_owned());
        self
    }

    /// The column as it was before, so the change can be reverted.
    pub fn from(&mut self, f: impl FnOnce(&mut ColumnBuilder)) -> &mut Self {
        let mut old = ColumnBuilder::untyped(&self.to.def.name);
        f(&mut old);
        old.legacy_precision(self.compat, self.datetime_type);
        self.from = Some(old);
        self
    }

    fn op(&self, errors: &mut Vec<String>) -> Op {
        let (mut to, _) = self.to.finish(&self.table, errors);
        to.keep_null = !self.to.null_given;
        to.keep_default = !self.to.default_given;
        let target = format!("{}.{}", self.table, to.name);
        let from = self
            .from
            .as_ref()
            .map(|from| from.finish(&self.table, errors).0);
        let to_spec = ColumnSpec::of(&to);
        let from_spec = from.as_ref().map(ColumnSpec::of);
        let lists_values =
            |c: &ColumnDef| matches!(c.ty, ColType::EnumText(_) | ColType::EnumInt(_));
        let had_list = from.as_ref().is_some_and(lists_values);
        let inverse = from.map(|from| {
            // The old definition is whole: putting it back restores its nullability and default.
            (
                RecordedOp::ChangeColumn {
                    table: self.table.clone(),
                    column: ColumnSpec::of(&from),
                    from: Some(to_spec.clone()),
                },
                vec![DdlOp::ChangeColumn {
                    table: self.table.clone(),
                    column: from,
                    using: self.using_back.clone(),
                    had_list: lists_values(&to),
                }],
            )
        });
        let mut steps = Vec::new();
        // `Migration[5.1]` and older: `change_column(.., null: false, default: x)` changes the
        // type and default, sets the rows that are NULL to the default, then adds NOT NULL
        // (Rails' `change_column_null(.., default)`, `compatibility.rb` V5_1).
        let backfill = match &to.default {
            Some(DefaultDef::Value(value))
                if self.compat <= Compat::V5_1 && !to.null && self.to.null_given =>
            {
                Some(value.clone())
            }
            _ => None,
        };
        if let Some(value) = backfill {
            let (table, column) = (self.table.clone(), to.name.clone());
            let mut first = to;
            first.keep_null = true;
            steps.push(DdlOp::ChangeColumn {
                table: table.clone(),
                column: first,
                using: self.using.clone(),
                had_list,
            });
            steps.push(DdlOp::Backfill {
                table: table.clone(),
                column: column.clone(),
                value,
            });
            steps.push(DdlOp::ChangeNull {
                table,
                column,
                null: false,
            });
        } else {
            steps.push(DdlOp::ChangeColumn {
                table: self.table.clone(),
                column: to,
                using: self.using.clone(),
                had_list,
            });
        }
        Op::new(
            RecordedOp::ChangeColumn {
                table: self.table.clone(),
                column: to_spec,
                from: from_spec,
            },
            target,
            steps,
            inverse,
        )
    }
}

/// `change_null`'s result: `.backfill(value)` fills NULLs before `NOT NULL`.
#[derive(Clone, Debug)]
pub struct ChangeNullBuilder {
    table: String,
    column: String,
    null: bool,
    backfill: Option<Bind>,
}

impl ChangeNullBuilder {
    fn new(table: &str, column: &str, null: bool) -> Self {
        Self {
            table: table.to_owned(),
            column: column.to_owned(),
            null,
            backfill: None,
        }
    }

    /// Replace NULLs with `value` before the column becomes NOT NULL: on the way up
    /// when `nullable` is `false`, on the way down when it is `true` (Rails'
    /// `change_column_null(table, column, null, default)`).
    #[allow(clippy::needless_pass_by_value)]
    pub fn backfill(&mut self, value: impl SqlType) -> &mut Self {
        self.backfill = Some(value.to_bind());
        self
    }

    fn direction(&self, null: bool) -> (RecordedOp, Vec<DdlOp>) {
        let mut steps = Vec::new();
        if let (Some(value), false) = (&self.backfill, null) {
            steps.push(DdlOp::Backfill {
                table: self.table.clone(),
                column: self.column.clone(),
                value: value.clone(),
            });
        }
        steps.push(DdlOp::ChangeNull {
            table: self.table.clone(),
            column: self.column.clone(),
            null,
        });
        (
            RecordedOp::ChangeNull {
                table: self.table.clone(),
                column: self.column.clone(),
                null,
                backfill: self.backfill.as_ref().and_then(Bind::to_value),
            },
            steps,
        )
    }

    fn op(&self) -> Op {
        let (recorded, steps) = self.direction(self.null);
        Op::new(
            recorded,
            format!("{}.{}", self.table, self.column),
            steps,
            Some(self.direction(!self.null)),
        )
    }
}

// ---------------------------------------------------------------------------
// Schema

#[derive(Clone, Debug)]
enum Item {
    Op(Box<Op>),
    Index(usize, bool),
    ForeignKey(usize, bool),
    ValidateForeignKey(usize),
    Unique(usize, bool, bool),
    Exclusion(usize, bool, bool),
    Reference(usize, bool),
    Change(usize),
    Null(usize),
}

/// The Rails release a migration was written for (`ActiveRecord::Migration[x.y]`): the DSL
/// applies that release's defaults so an old migration keeps the meaning it had
/// (`activerecord/lib/active_record/migration/compatibility.rb`). Each level also applies the
/// behaviours of the older ones. [`Compat::Current`] is the release this crate follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Compat {
    /// `Migration[4.2]`: `references` adds no index, `timestamps` are nullable.
    V4_2,
    /// `Migration[5.0]`: integer primary keys and references.
    V5_0,
    /// `Migration[5.1]`.
    V5_1,
    /// `Migration[5.2]`: `timestamps` and datetime columns have no precision.
    V5_2,
    /// `Migration[6.0]`.
    V6_0,
    /// `Migration[6.1]`.
    V6_1,
    /// `Migration[7.0]`.
    V7_0,
    /// `Migration[7.1]`.
    V7_1,
    /// `Migration[7.2]`.
    V7_2,
    /// `Migration[8.0]`.
    V8_0,
    /// `Migration[8.1]`.
    #[default]
    V8_1,
}

impl Compat {
    /// The release this crate follows. A schema dump names the release itself, so it keeps its meaning when this
    /// one moves on.
    #[allow(
        non_upper_case_globals,
        reason = "it is written as the level it stands for"
    )]
    pub const Current: Self = Self::V8_1;

    /// The Rails release this level is: `Compat::V5_2` is `5.2`, [`Compat::Current`] the release loco-orm
    /// follows (Rails' `Migration.current_version`, `VERSION::STRING.to_f`).
    #[must_use]
    pub const fn version(self) -> f64 {
        match self {
            Self::V4_2 => 4.2,
            Self::V5_0 => 5.0,
            Self::V5_1 => 5.1,
            Self::V5_2 => 5.2,
            Self::V6_0 => 6.0,
            Self::V6_1 => 6.1,
            Self::V7_0 => 7.0,
            Self::V7_1 => 7.1,
            Self::V7_2 => 7.2,
            Self::V8_0 => 8.0,
            Self::V8_1 => 8.1,
        }
    }

    /// Rails' `Migration[version]`: `"5.2"` is [`Compat::V5_2`]; an unknown version is the
    /// `ArgumentError` Rails raises ("Unknown migration version "1.0"; expected one of ...").
    ///
    /// # Errors
    /// `Error::Configuration` with the text of Rails' `ArgumentError`.
    pub fn find(version: &str) -> crate::error::Result<Self> {
        const ALL: [(&str, Compat); 11] = [
            ("4.2", Compat::V4_2),
            ("5.0", Compat::V5_0),
            ("5.1", Compat::V5_1),
            ("5.2", Compat::V5_2),
            ("6.0", Compat::V6_0),
            ("6.1", Compat::V6_1),
            ("7.0", Compat::V7_0),
            ("7.1", Compat::V7_1),
            ("7.2", Compat::V7_2),
            ("8.0", Compat::V8_0),
            ("8.1", Compat::V8_1),
        ];
        ALL.iter()
            .find(|(v, _)| *v == version)
            .map(|(_, c)| *c)
            .ok_or_else(|| {
                let mut names: Vec<String> = ALL.iter().map(|(v, _)| format!("{v:?}")).collect();
                names.sort();
                crate::error::Error::Configuration(format!(
                    "Unknown migration version {version:?}; expected one of {}",
                    names.join(", ")
                ))
            })
    }
}

/// Rails' `ActiveRecord::Base.primary_key_prefix_type`: what `t.id()` names the key
/// column of a table made after [`Schema::primary_key_prefix`]. A name is the table's, singular.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrimaryKeyPrefix {
    /// `id`.
    #[default]
    Id,
    /// `<table>id` (`:table_name`): `testingid`.
    TableName,
    /// `<table>_id` (`:table_name_with_underscore`): `testing_id`.
    TableNameWithUnderscore,
}

impl PrimaryKeyPrefix {
    /// The key column of `table`.
    fn column(self, table: &str) -> String {
        self.column_of(|| loco_inflector::singularize(table.rsplit('.').next().unwrap_or(table)))
    }

    /// `singular` is only called for a key that has it in its name: its first call in a
    /// process compiles the inflector's rules.
    fn column_of(self, singular: impl FnOnce() -> String) -> String {
        match self {
            Self::Id => "id".to_owned(),
            Self::TableName => format!("{}id", singular()),
            Self::TableNameWithUnderscore => format!("{}_id", singular()),
        }
    }
}

/// The options of [`Schema::add_enum_value_with`].
#[derive(Clone, Debug, Default)]
pub struct EnumValueBuilder {
    before: Option<String>,
    after: Option<String>,
    if_not_exists: bool,
}

impl EnumValueBuilder {
    /// Put the new value before this one.
    pub fn before(&mut self, value: &str) -> &mut Self {
        self.before = Some(value.to_owned());
        self
    }

    /// Put the new value after this one.
    pub fn after(&mut self, value: &str) -> &mut Self {
        self.after = Some(value.to_owned());
        self
    }

    /// Do nothing when the type already has the value.
    pub const fn if_not_exists(&mut self) -> &mut Self {
        self.if_not_exists = true;
        self
    }
}

/// What a migration's `change` / `up` / `down` writes into. It records operations;
/// nothing touches the database while a migration body runs.
#[derive(Clone, Debug, Default)]
pub struct Schema {
    items: Vec<Item>,
    indexes: Vec<IndexBuilder>,
    foreign_keys: Vec<ForeignKeyBuilder>,
    uniques: Vec<UniqueBuilder>,
    exclusions: Vec<ExclusionBuilder>,
    references: Vec<ReferenceBuilder>,
    changes: Vec<ChangeColumnBuilder>,
    nulls: Vec<ChangeNullBuilder>,
    errors: Vec<String>,
    key_prefix: PrimaryKeyPrefix,
    pub(super) compat: Compat,
    /// `datetime_type` for this migration (`None`: the process-wide setting).
    pub(super) datetime_type: Option<DatetimeType>,
    pub(super) probe: Probe,
    /// In a block's own recording, what the migration recorded before the block (probes see it).
    prior: Vec<Op>,
    /// What [`Schema::versions`] was given.
    pub(super) versions: Option<Vec<i64>>,
}

impl Schema {
    /// A recording whose `column_exists` / `index_exists` answer through `probe`.
    pub(super) fn with_probe(probe: Probe) -> Self {
        Self {
            probe,
            ..Self::default()
        }
    }

    /// An empty recording for a block of this one: the same settings, and probes that see what
    /// was recorded before it.
    pub(super) fn inner(&self) -> Self {
        Self {
            key_prefix: self.key_prefix,
            compat: self.compat,
            datetime_type: self.datetime_type,
            prior: self.so_far(),
            ..Self::with_probe(self.probe.clone())
        }
    }

    /// The operations recorded so far, those before the block this is the recording of included.
    fn so_far(&self) -> Vec<Op> {
        let mut ops = self.prior.clone();
        ops.extend(self.finish().0);
        ops
    }

    /// The migrations a schema dump holds (the version of Rails' `ActiveRecord::Schema.define`):
    /// loading the schema records these as applied, and any other migration stays pending.
    /// `cargo loco db schema` writes the line; in a migration it does nothing.
    pub fn versions(&mut self, versions: impl IntoIterator<Item = i64>) {
        self.versions = Some(versions.into_iter().collect());
    }

    /// Rails `column_exists?(table, column)`: whether the table has the column when the
    /// migration runs. Answers from the live schema read before the body is recorded
    /// again, and from what this migration recorded before the call. Where there is no database
    /// (`plan`, `recorded`) only a table the migration itself creates is known.
    #[must_use]
    pub fn column_exists(&self, table: &str, column: &str) -> bool {
        self.probe.ask(table, &format!("column {column}"), || {
            self.table_state(table)
                .is_some_and(|state| state.columns.contains(column))
        })
    }

    /// Rails `index_exists?(table, columns)`: an index on exactly these columns; see
    /// [`Schema::column_exists`].
    #[must_use]
    pub fn index_exists(&self, table: &str, columns: impl Columns) -> bool {
        self.index_exists_with(table, columns, |_| true)
    }

    /// Rails `index_exists?(table, columns, unique: true, ..)`; see [`TableBuilder::index_exists_with`].
    #[must_use]
    pub fn index_exists_with(
        &self,
        table: &str,
        columns: impl Columns,
        with: impl Fn(&super::reflect::DbIndex) -> bool,
    ) -> bool {
        let columns = columns.__columns();
        let what = format!("an index on {}", columns.join(", "));
        self.probe.ask(table, &what, || {
            self.table_state(table)
                .is_some_and(|state| state.index_on(&columns, with))
        })
    }

    /// The table as the live schema has it, with what this migration recorded so far done to it:
    /// tables made, dropped or renamed, columns and indexes added, removed or renamed.
    fn table_state(&self, table: &str) -> Option<super::probe::TableState> {
        let probe = &self.probe;
        super::probe::effect(table, |t| probe.state(t), &self.so_far())
    }

    /// An empty recording.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn push(&mut self, op: Op) {
        self.items.push(Item::Op(Box::new(op)));
    }

    /// [`push`](Self::push) for an operation `Migration[7.0]` and older do not hold to the
    /// table-name limit (`create_table`, `rename_table`).
    fn push_legacy(&mut self, mut op: Op) {
        op.long_names = self.compat <= Compat::V7_0;
        self.push(op);
    }

    /// The operations `inner` recorded; its errors become this schema's.
    pub(super) fn absorb(&mut self, inner: &Self) -> Vec<Op> {
        let (ops, errors) = inner.finish();
        self.errors.extend(errors);
        ops
    }

    /// A configuration error, reported when the migration is recorded.
    pub(super) fn error(&mut self, message: String) {
        self.errors.push(message);
    }

    /// Name the key `t.id()` makes after the table (Rails `primary_key_prefix_type`), for the
    /// tables this schema creates from here on. A foreign key to such a table names its key
    /// column (`.primary_key("testing_id")`), as the default is `id`.
    pub const fn primary_key_prefix(&mut self, prefix: PrimaryKeyPrefix) {
        self.key_prefix = prefix;
    }

    /// The level this schema is written for ([`compat`](Self::compat); `Compat::Current` by default).
    #[must_use]
    pub const fn compat_level(&self) -> Compat {
        self.compat
    }

    /// Rails' `with_postgresql_datetime_type(setting) { .. }` for this migration only: what
    /// `datetime` means, without touching the process-wide [`set_datetime_type`].
    pub const fn datetime_type(&mut self, setting: DatetimeType) -> &mut Self {
        self.datetime_type = Some(setting);
        self
    }

    /// The Rails release the operations after this call are written for (`Migration[5.2]`):
    /// its defaults apply until the next call. A migration declares it once with
    /// [`Change::compat`](super::Change::compat).
    pub const fn compat(&mut self, compat: Compat) -> &mut Self {
        self.compat = compat;
        self
    }

    /// `create_table(name, |t| …)`; inverse `drop_table`.
    pub fn create_table(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.create_table_cond(name, f, false, Force::No);
    }

    /// `create_table(name, force: true)`: drops the table first when there is one
    /// (`DROP TABLE IF EXISTS`), then creates it; inverse `drop_table`.
    pub fn create_table_force(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.create_table_cond(name, f, false, Force::Drop);
    }

    /// `create_table(name, force: :cascade)`: `DROP TABLE IF EXISTS .. CASCADE`, then create it;
    /// what depends on the old table (another table's foreign key) goes with it. Plain
    /// `create_table_force` fails while a foreign key points at the table (PostgreSQL). SQLite has
    /// no `CASCADE` and drops the table alone; inverse `drop_table`.
    pub fn create_table_force_cascade(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.create_table_cond(name, f, false, Force::Cascade);
    }

    /// `create_table(name, if_not_exists: true)`: does nothing when the table is
    /// there, and so does its inverse then.
    pub fn create_table_if_not_exists(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.create_table_cond(name, f, true, Force::No);
    }

    fn create_table_cond(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut TableBuilder),
        skip: bool,
        force: Force,
    ) {
        let mut t = TableBuilder::new(name, false);
        t.key_prefix = self.key_prefix;
        t.compat = self.compat;
        t.datetime_type = self.datetime_type;
        f(&mut t);
        let (def, indexes) = t.definition(&mut self.errors);
        let mut spec = TableSpec::of(&def, &indexes);
        spec.comment.clone_from(&t.comment);
        let comment = t.comment.clone().map(|text| DdlOp::SetTableComment {
            table: name.to_owned(),
            comment: Some(text),
            alter: false,
        });
        self.push_legacy(Op::new(
            RecordedOp::CreateTable(TableSpec {
                if_not_exists: skip,
                ..spec.clone()
            }),
            name,
            force
                .drop(name)
                .into_iter()
                .chain([DdlOp::CreateTable {
                    def,
                    indexes,
                    cond: Presence { skip, undo: false },
                }])
                .chain(comment)
                .collect(),
            Some((
                RecordedOp::DropTable {
                    name: name.to_owned(),
                    definition: Some(spec),
                    if_exists: false,
                },
                vec![DdlOp::DropTable {
                    name: name.to_owned(),
                    cond: Presence {
                        skip: false,
                        undo: skip,
                    },
                }],
            )),
        ));
    }

    /// `create_table(name, as: sql)`: `CREATE TABLE name AS sql`. `sql` is raw SQL, as in
    /// Rails; use [`Schema::create_table_as_query`] for a typed query. The columns are the
    /// query's, so the replayed catalog knows none of them (a later change of the table
    /// reads the database). The inverse is `drop_table`.
    pub fn create_table_as(&mut self, name: &str, sql: &str) {
        self.push(table_as_op(
            name,
            Some(sql.to_owned()),
            Some(sql.to_owned()),
        ));
    }

    /// `create_table(name, as: relation)`: the table of a typed query's rows, written with
    /// its values inline (DDL takes no bind parameters). A construct one dialect lacks is
    /// `Error::Unsupported` there; any other rendering error is the migration's
    /// `Error::Configuration`. (`create_table_as` takes raw SQL.)
    pub fn create_table_as_query(&mut self, name: &str, query: &impl SelectSource) {
        let mut sql = [None, None];
        for (slot, dialect) in sql.iter_mut().zip([Dialect::Postgres, Dialect::Sqlite]) {
            match query.select_sql(dialect) {
                Ok(text) => *slot = Some(text),
                Err(crate::error::Error::Unsupported { .. }) => {}
                Err(e) => {
                    self.error(format!("create_table_as {name}: {e}"));
                    return;
                }
            }
        }
        let [postgres, sqlite] = sql;
        if postgres.is_none() && sqlite.is_none() {
            self.error(format!(
                "create_table_as {name}: no dialect renders the query"
            ));
            return;
        }
        self.push(table_as_op(name, postgres, sqlite));
    }

    /// Drop a table. Irreversible; `drop_table_with` is reversible.
    pub fn drop_table(&mut self, name: &str) {
        self.drop_table_cond(name, false);
    }

    /// `drop_table(name, if_exists: true)`: does nothing when there is no such table
    /// (`DROP TABLE IF EXISTS`). Irreversible.
    pub fn drop_table_if_exists(&mut self, name: &str) {
        self.drop_table_cond(name, true);
    }

    /// `drop_table(a, b, .., if_exists: true)`: one `drop_table_if_exists` each.
    pub fn drop_tables_if_exists<'n>(&mut self, names: impl IntoIterator<Item = &'n str>) {
        for name in names {
            self.drop_table_cond(name, true);
        }
    }

    fn drop_table_cond(&mut self, name: &str, skip: bool) {
        self.push(Op::new(
            RecordedOp::DropTable {
                name: name.to_owned(),
                definition: None,
                if_exists: skip,
            },
            name,
            vec![DdlOp::DropTable {
                name: name.to_owned(),
                cond: Presence { skip, undo: false },
            }],
            None,
        ));
    }

    /// Drop a table whose definition is given, so the drop can be reverted.
    pub fn drop_table_with(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.drop_table_with_cond(name, f, false);
    }

    /// `drop_table(name, if_exists: true) { … }`: reversible, and `IF EXISTS`.
    pub fn drop_table_with_if_exists(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.drop_table_with_cond(name, f, true);
    }

    fn drop_table_with_cond(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder), skip: bool) {
        let mut t = TableBuilder::new(name, false);
        t.key_prefix = self.key_prefix;
        t.compat = self.compat;
        t.datetime_type = self.datetime_type;
        f(&mut t);
        let (def, indexes) = t.definition(&mut self.errors);
        let spec = TableSpec::of(&def, &indexes);
        self.push(Op::new(
            RecordedOp::DropTable {
                name: name.to_owned(),
                definition: Some(spec.clone()),
                if_exists: skip,
            },
            name,
            vec![DdlOp::DropTable {
                name: name.to_owned(),
                cond: Presence { skip, undo: false },
            }],
            Some((
                RecordedOp::CreateTable(spec),
                vec![DdlOp::CreateTable {
                    def,
                    indexes,
                    cond: Presence {
                        skip: false,
                        undo: skip,
                    },
                }],
            )),
        ));
    }

    /// Rename a table; inverse swapped.
    pub fn rename_table(&mut self, from: &str, to: &str) {
        self.push_legacy(Op::new(
            RecordedOp::RenameTable {
                from: from.to_owned(),
                to: to.to_owned(),
            },
            from,
            vec![DdlOp::RenameTable {
                from: from.to_owned(),
                to: to.to_owned(),
            }],
            Some((
                RecordedOp::RenameTable {
                    from: to.to_owned(),
                    to: from.to_owned(),
                },
                vec![DdlOp::RenameTable {
                    from: to.to_owned(),
                    to: from.to_owned(),
                }],
            )),
        ));
    }

    /// A block of operations on one table (Rails `change_table`): every call in it is
    /// recorded as its own operation.
    pub fn change_table(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        let mut t = TableBuilder::new(name, true);
        t.compat = self.compat;
        t.datetime_type = self.datetime_type;
        t.probe = self.probe.clone();
        t.prior = self.so_far();
        f(&mut t);
        for op in t.change_ops(&mut self.errors) {
            self.push(op);
        }
    }

    /// `change_table(name, bulk: true)`: the calls of the block run as one `ALTER TABLE` on
    /// PostgreSQL where they can (column additions, removals and changes, changes of null and
    /// default); an index, rename or other statement ends the group. SQLite has no bulk alter and
    /// runs them one by one. One operation, whose inverse is the block's inverses in reverse order.
    pub fn change_table_bulk(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        let mut t = TableBuilder::new(name, true);
        t.compat = self.compat;
        t.datetime_type = self.datetime_type;
        t.probe = self.probe.clone();
        t.prior = self.so_far();
        f(&mut t);
        let ops = t.change_ops(&mut self.errors);
        let recorded = RecordedOp::ChangeTable {
            table: name.to_owned(),
            ops: ops.iter().map(|op| op.recorded.clone()).collect(),
        };
        let steps = vec![DdlOp::Bulk {
            table: name.to_owned(),
            ops: ops.iter().flat_map(|op| op.steps.clone()).collect(),
        }];
        let undone: Option<Vec<(RecordedOp, Vec<DdlOp>)>> =
            ops.iter().rev().map(|op| op.inverse.clone()).collect();
        let inverse = undone.map(|undone| {
            (
                RecordedOp::ChangeTable {
                    table: name.to_owned(),
                    ops: undone.iter().map(|(r, _)| r.clone()).collect(),
                },
                vec![DdlOp::Bulk {
                    table: name.to_owned(),
                    ops: undone.into_iter().flat_map(|(_, s)| s).collect(),
                }],
            )
        });
        self.push(Op::new(recorded, name, steps, inverse));
    }

    /// `add_column(table, name, |c| { c.integer().default(0); })`; inverse `remove_column`.
    pub fn add_column(&mut self, table: &str, name: &str, f: impl FnOnce(&mut ColumnBuilder)) {
        let mut c = ColumnBuilder::untyped(name);
        f(&mut c);
        c.legacy_precision(self.compat, self.datetime_type);
        let (column, index) = c.finish(table, &mut self.errors);
        self.push(add_column_op(table, column, index, false));
    }

    /// `add_column(.., if_not_exists: true)`: does nothing when the column is there
    /// (PostgreSQL `ADD COLUMN IF NOT EXISTS`), and so does its inverse then.
    pub fn add_column_if_not_exists(
        &mut self,
        table: &str,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) {
        let mut c = ColumnBuilder::untyped(name);
        f(&mut c);
        c.legacy_precision(self.compat, self.datetime_type);
        let (column, index) = c.finish(table, &mut self.errors);
        self.push(add_column_op(table, column, index, true));
    }

    /// Remove a column. Irreversible; `remove_column_with` is reversible.
    pub fn remove_column(&mut self, table: &str, name: &str) {
        self.push(remove_column_op(table, name, false));
    }

    /// `remove_column(.., if_exists: true)`: does nothing when the column is not
    /// there. Irreversible.
    pub fn remove_column_if_exists(&mut self, table: &str, name: &str) {
        self.push(remove_column_op(table, name, true));
    }

    /// Remove a column whose definition is given, so the removal can be reverted. A definition
    /// with no type cannot be: the removal runs, and its inverse is `Error::Irreversible`.
    pub fn remove_column_with(
        &mut self,
        table: &str,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) {
        let mut c = ColumnBuilder::untyped(name);
        f(&mut c);
        if !c.typed {
            self.remove_column(table, name);
            return;
        }
        c.legacy_precision(self.compat, self.datetime_type);
        let (column, index) = c.finish(table, &mut self.errors);
        self.push(add_column_op(table, column, index, false).invert());
    }

    /// Remove several columns: one `ALTER TABLE` on PostgreSQL. Irreversible;
    /// `remove_columns_with` is reversible.
    pub fn remove_columns(&mut self, table: &str, columns: impl Columns) {
        let names = columns.__columns();
        let ops = names
            .iter()
            .map(|name| remove_column_op(table, name, false))
            .collect();
        self.push_remove_columns(table, names, None, ops);
    }

    /// `remove_columns(table, a, b, type: ..)`: the definition, the same for every column,
    /// makes the removal reversible.
    ///
    /// ```
    /// # use loco_orm::migrate::prelude::*; fn main() {} fn run(s: &mut Schema) {
    /// s.remove_columns_with("posts", ["likes", "shares"], |c| { c.integer().default(0); });
    /// # }
    /// ```
    pub fn remove_columns_with(
        &mut self,
        table: &str,
        columns: impl Columns,
        f: impl Fn(&mut ColumnBuilder),
    ) {
        let names = columns.__columns();
        let Some((specs, ops)) = removed_columns(
            table,
            &names,
            (self.compat, self.datetime_type),
            f,
            &mut self.errors,
        ) else {
            self.remove_columns(table, names);
            return;
        };
        self.push_remove_columns(table, names, Some(specs), ops);
    }

    fn push_remove_columns(
        &mut self,
        table: &str,
        names: Vec<String>,
        columns: Option<Vec<ColumnSpec>>,
        ops: Vec<Op>,
    ) {
        match remove_columns_op(table, names, columns, ops) {
            Ok(op) => self.push(op),
            Err(message) => self.error(message),
        }
    }

    /// Rename a column; inverse swapped.
    pub fn rename_column(&mut self, table: &str, from: &str, to: &str) {
        self.push(rename_column_op(table, from, to));
    }

    /// Rename an index (Rails `rename_index`); the inverse swaps the names. An index the
    /// table does not have, or a name over the dialect's limit, is `Error::Configuration`.
    pub fn rename_index(&mut self, table: &str, from: &str, to: &str) {
        self.push(rename_index_op(table, from, to));
    }

    /// Change a column's type and options. Irreversible unless `.from(|c| …)` is given.
    pub fn change_column(
        &mut self,
        table: &str,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) -> &mut ChangeColumnBuilder {
        let at = self.changes.len();
        self.changes.push(ChangeColumnBuilder::new(
            table,
            name,
            (self.compat, self.datetime_type),
            f,
        ));
        self.items.push(Item::Change(at));
        &mut self.changes[at]
    }

    /// Make a column nullable (`true`) or NOT NULL (`false`); inverse the opposite.
    pub fn change_column_null(
        &mut self,
        table: &str,
        name: &str,
        nullable: bool,
    ) -> &mut ChangeNullBuilder {
        let at = self.nulls.len();
        self.nulls
            .push(ChangeNullBuilder::new(table, name, nullable));
        self.items.push(Item::Null(at));
        &mut self.nulls[at]
    }

    /// Change a column's default from `from` to `to`; inverse swapped.
    pub fn change_column_default(
        &mut self,
        table: &str,
        name: &str,
        from: impl Into<DefaultValue>,
        to: impl Into<DefaultValue>,
    ) {
        self.push(change_default_op(
            table,
            name,
            Some(&from.into()),
            &to.into(),
        ));
    }

    /// Set a column's default without saying what it was (Rails' `change_column_default(table,
    /// column, value)`): irreversible, so reverting it fails with `Error::Irreversible`. Give the
    /// old default to [`change_column_default`](Self::change_column_default) to be able to revert.
    pub fn change_column_default_to(
        &mut self,
        table: &str,
        name: &str,
        to: impl Into<DefaultValue>,
    ) {
        self.push(change_default_op(table, name, None, &to.into()));
    }

    /// An index on `columns`; inverse `remove_index`.
    pub fn add_index(&mut self, table: &str, columns: impl Columns) -> &mut IndexBuilder {
        self.index_item(table, columns, true)
    }

    /// Remove the index on `columns` (give the same definition); inverse `add_index`.
    pub fn remove_index(&mut self, table: &str, columns: impl Columns) -> &mut IndexBuilder {
        self.index_item(table, columns, false)
    }

    /// Remove the index of this name (Rails `remove_index table, name: ".."`): no columns, so no
    /// inverse.
    pub fn remove_index_named(&mut self, table: &str, name: &str) -> &mut IndexBuilder {
        self.index_item(table, Vec::<String>::new(), false)
            .name(name)
    }

    fn index_item(&mut self, table: &str, columns: impl Columns, add: bool) -> &mut IndexBuilder {
        let at = self.indexes.len();
        let mut index = IndexBuilder::new(table, columns.__columns());
        index.legacy_name = add && self.compat <= Compat::V7_0;
        // `Migration[4.2]` removes the index that has the name its columns make, and no other.
        index.default_only = !add && self.compat <= Compat::V4_2;
        self.indexes.push(index);
        self.items.push(Item::Index(at, add));
        &mut self.indexes[at]
    }

    /// A foreign key to `ref_table(id)` from the column Rails infers,
    /// `<ref_table, singular>_id` (`add_foreign_key :articles, :authors`);
    /// `column(..)` and `primary_key(..)` override. Inverse `remove_foreign_key`.
    pub fn add_foreign_key(&mut self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder {
        let mut fk = ForeignKeyBuilder::inferred(table, ref_table);
        fk.legacy_deferrable = self.compat <= Compat::V7_0;
        self.push_foreign_key(fk, true)
    }

    /// Remove the foreign key to `ref_table`, columns inferred as in `add_foreign_key` (or given
    /// with `column(..)`); inverse `add_foreign_key`. When the columns are inferred and the
    /// migrations gave the table no key on them, its first key to `ref_table` is removed (Rails
    /// `remove_foreign_key :astronauts, :rockets`). One the table does not have is
    /// `Error::Configuration` unless `if_exists()`.
    pub fn remove_foreign_key(&mut self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder {
        let mut fk = ForeignKeyBuilder::inferred(table, ref_table);
        fk.legacy_deferrable = self.compat <= Compat::V7_0;
        self.push_foreign_key(fk, false)
    }

    /// Remove the foreign key of this name, whatever it points at (Rails `remove_foreign_key
    /// table, name: ".."`): no referenced table, so no inverse.
    pub fn remove_foreign_key_named(&mut self, table: &str, name: &str) -> &mut ForeignKeyBuilder {
        self.push_foreign_key(ForeignKeyBuilder::by_name(table, name), false)
    }

    /// Remove the foreign key on these columns, whatever it points at (Rails `remove_foreign_key
    /// table, column: ..`): no referenced table, so no inverse.
    pub fn remove_foreign_key_on(
        &mut self,
        table: &str,
        columns: impl Columns,
    ) -> &mut ForeignKeyBuilder {
        self.push_foreign_key(ForeignKeyBuilder::by_columns(table, columns), false)
    }

    /// Remove a constraint of any kind by its name (Rails `remove_constraint table, name`); no
    /// inverse.
    pub fn remove_constraint(&mut self, table: &str, name: &str) {
        self.push(Op::new(
            RecordedOp::RemoveConstraint {
                table: table.to_owned(),
                name: name.to_owned(),
            },
            format!("{table}.{name}"),
            vec![DdlOp::RemoveConstraint {
                table: table.to_owned(),
                name: name.to_owned(),
            }],
            None,
        ));
    }

    fn push_foreign_key(&mut self, fk: ForeignKeyBuilder, add: bool) -> &mut ForeignKeyBuilder {
        let at = self.foreign_keys.len();
        self.foreign_keys.push(fk);
        self.items.push(Item::ForeignKey(at, add));
        &mut self.foreign_keys[at]
    }

    /// `change_table_comment(table, from: .., to: ..)` (PostgreSQL; `Error::Unsupported` on SQLite):
    /// `None` is no comment. Reversible: the inverse swaps `from` and `to`. (Rails'
    /// one-value form has no inverse; it does not exist here.)
    pub fn change_table_comment(&mut self, table: &str, from: Option<&str>, to: Option<&str>) {
        let step = |comment: Option<&str>| {
            vec![DdlOp::SetTableComment {
                table: table.to_owned(),
                comment: comment.map(str::to_owned),
                alter: true,
            }]
        };
        let recorded = |from: Option<&str>, to: Option<&str>| RecordedOp::ChangeTableComment {
            table: table.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        };
        self.push(Op::new(
            recorded(from, to),
            table,
            step(to),
            Some(self.comment_undone(
                (recorded(to, from), step(from)),
                (recorded(from, to), step(to)),
            )),
        ));
    }

    /// What undoes a change of comment: `swapped`, but `Migration[5.2]` and older run the change
    /// again (`same`).
    fn comment_undone<T>(&self, swapped: T, same: T) -> T {
        if self.compat <= Compat::V5_2 {
            same
        } else {
            swapped
        }
    }

    /// `change_column_comment(table, column, from: .., to: ..)`; see `change_table_comment`.
    pub fn change_column_comment(
        &mut self,
        table: &str,
        column: &str,
        from: Option<&str>,
        to: Option<&str>,
    ) {
        let step = |comment: Option<&str>| {
            vec![DdlOp::SetColumnComment {
                table: table.to_owned(),
                column: column.to_owned(),
                comment: comment.map(str::to_owned),
            }]
        };
        let recorded = |from: Option<&str>, to: Option<&str>| RecordedOp::ChangeColumnComment {
            table: table.to_owned(),
            column: column.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        };
        self.push(Op::new(
            recorded(from, to),
            format!("{table}.{column}"),
            step(to),
            Some(self.comment_undone(
                (recorded(to, from), step(from)),
                (recorded(from, to), step(to)),
            )),
        ));
    }

    /// Rails' `validate_foreign_key table, ref_table` (PostgreSQL): validate a key added
    /// with `validate(false)`. Columns are inferred as for `add_foreign_key`;
    /// `.column(..)` and `.name(..)` pick another key. One the table does not have is
    /// `Error::Configuration`. Nothing on SQLite, which has no unvalidated keys.
    pub fn validate_foreign_key(&mut self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder {
        let at = self.foreign_keys.len();
        self.foreign_keys
            .push(ForeignKeyBuilder::inferred(table, ref_table));
        self.items.push(Item::ValidateForeignKey(at));
        &mut self.foreign_keys[at]
    }

    /// `validate_foreign_key table, name: ".."`: the key of that name.
    pub fn validate_foreign_key_named(&mut self, table: &str, name: &str) {
        let at = self.foreign_keys.len();
        let mut fk = ForeignKeyBuilder::by_name(table, name);
        fk.legacy_deferrable = self.compat <= Compat::V7_0;
        self.foreign_keys.push(fk);
        self.items.push(Item::ValidateForeignKey(at));
    }

    /// `validate_foreign_key table, column: ..`: the key on these columns.
    pub fn validate_foreign_key_on(&mut self, table: &str, columns: impl Columns) {
        let at = self.foreign_keys.len();
        self.foreign_keys
            .push(ForeignKeyBuilder::by_columns(table, columns));
        self.items.push(Item::ValidateForeignKey(at));
    }

    /// Rails' `validate_constraint table, name` (PostgreSQL): any named constraint.
    pub fn validate_constraint(&mut self, table: &str, name: &str) {
        self.push(validate_constraint_op(table, name));
    }

    /// `add_unique_constraint(table, [cols])` (PostgreSQL): `ADD CONSTRAINT .. UNIQUE
    /// (cols)`; inverse `remove_unique_constraint`.
    pub fn add_unique_constraint(
        &mut self,
        table: &str,
        columns: impl Columns,
    ) -> &mut UniqueBuilder {
        self.push_unique(
            UniqueBuilder::new(table, columns.__columns(), None),
            true,
            false,
        )
    }

    /// `add_unique_constraint(table, using_index: "idx")`: promote an existing unique
    /// index to a constraint (so it can be deferrable). No inverse: removing the
    /// constraint does not give the index back.
    pub fn add_unique_constraint_using_index(
        &mut self,
        table: &str,
        index: &str,
    ) -> &mut UniqueBuilder {
        self.push_unique(
            UniqueBuilder::new(table, Vec::new(), Some(index.to_owned())),
            true,
            false,
        )
    }

    /// `remove_unique_constraint(table, [cols])`: the constraint on these columns, or
    /// the one `.name(..)` names. Give the definition (`deferrable()`, `name(..)`) and
    /// the inverse adds it back.
    pub fn remove_unique_constraint(
        &mut self,
        table: &str,
        columns: impl Columns,
    ) -> &mut UniqueBuilder {
        self.push_unique(
            UniqueBuilder::new(table, columns.__columns(), None),
            false,
            false,
        )
    }

    /// `remove_unique_constraint(table, name: "..")`: no columns, so no inverse.
    pub fn remove_unique_constraint_named(&mut self, table: &str, name: &str) {
        let at = self.uniques.len();
        let mut b = UniqueBuilder::new(table, Vec::new(), None);
        b.name(name);
        self.uniques.push(b);
        self.items.push(Item::Unique(at, false, true));
    }

    fn push_unique(&mut self, b: UniqueBuilder, add: bool, by_name: bool) -> &mut UniqueBuilder {
        let at = self.uniques.len();
        self.uniques.push(b);
        self.items.push(Item::Unique(at, add, by_name));
        &mut self.uniques[at]
    }

    /// `add_exclusion_constraint(table, expression, using: :gist, ..)` (PostgreSQL);
    /// inverse `remove_exclusion_constraint`. The expression is SQL, written as given.
    pub fn add_exclusion_constraint(
        &mut self,
        table: &str,
        expression: &str,
    ) -> &mut ExclusionBuilder {
        self.push_exclusion(ExclusionBuilder::new(table, expression), true, false)
    }

    /// `remove_exclusion_constraint(table, expression)`: give the definition and the
    /// inverse adds it back.
    pub fn remove_exclusion_constraint(
        &mut self,
        table: &str,
        expression: &str,
    ) -> &mut ExclusionBuilder {
        self.push_exclusion(ExclusionBuilder::new(table, expression), false, false)
    }

    /// `remove_exclusion_constraint(table, name: "..")`: no expression, so no inverse.
    pub fn remove_exclusion_constraint_named(&mut self, table: &str, name: &str) {
        let at = self.exclusions.len();
        let mut b = ExclusionBuilder::new(table, "");
        b.name(name);
        self.exclusions.push(b);
        self.items.push(Item::Exclusion(at, false, true));
    }

    fn push_exclusion(
        &mut self,
        b: ExclusionBuilder,
        add: bool,
        by_name: bool,
    ) -> &mut ExclusionBuilder {
        let at = self.exclusions.len();
        self.exclusions.push(b);
        self.items.push(Item::Exclusion(at, add, by_name));
        &mut self.exclusions[at]
    }

    /// Column + index + foreign key; inverse `remove_reference`.
    pub fn add_reference(
        &mut self,
        table: &str,
        name: &str,
        ref_table: &str,
    ) -> &mut ReferenceBuilder {
        self.reference_item(table, name, ref_table, true)
    }

    /// The foreign key, if `foreign_key(true)` asks, and the column with every index on it, whatever
    /// its name; inverse `add_reference`, with the index and the options given here.
    pub fn remove_reference(
        &mut self,
        table: &str,
        name: &str,
        ref_table: &str,
    ) -> &mut ReferenceBuilder {
        self.reference_item(table, name, ref_table, false)
    }

    fn reference_item(
        &mut self,
        table: &str,
        name: &str,
        ref_table: &str,
        add: bool,
    ) -> &mut ReferenceBuilder {
        let at = self.references.len();
        self.references
            .push(ReferenceBuilder::new(table, name, ref_table).at(self.compat));
        self.items.push(Item::Reference(at, add));
        &mut self.references[at]
    }

    /// A check called `name`; an empty name is `chk_rails_<hash>`. Inverse `remove_check_constraint`.
    pub fn add_check_constraint(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, true, false, true));
    }

    /// `add_check_constraint` with `validate: false`: PostgreSQL adds it `NOT VALID`
    /// (existing rows are not checked until `validate_check_constraint`); SQLite has no
    /// such thing and adds it validated. Inverse `remove_check_constraint`.
    pub fn add_check_constraint_not_valid(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, true, false, false));
    }

    /// Rails' `validate_check_constraint`: validate a check added `NOT VALID` (PostgreSQL). A check
    /// the table does not have is `Error::Configuration`; it has no inverse.
    pub fn validate_check_constraint(&mut self, table: &str, name: &str) {
        self.push(validate_check_op(table, name));
    }

    /// `add_check_constraint`, or nothing when the table already has the check (Rails
    /// `if_not_exists: true`); its inverse removes it only when this added it.
    pub fn add_check_constraint_if_not_exists(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, true, true, true));
    }

    /// Remove a named check (give its SQL); inverse `add_check_constraint`. One the
    /// table does not have is `Error::Configuration`.
    pub fn remove_check_constraint(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, false, false, true));
    }

    /// `remove_check_constraint`, or nothing when the table has no such check (Rails
    /// `if_exists: true`).
    pub fn remove_check_constraint_if_exists(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, false, true, true));
    }

    /// A PostgreSQL enum type (nothing on SQLite); inverse `drop_enum`.
    pub fn create_enum<I>(&mut self, name: &str, values: I)
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.push(enum_op(name, values, true));
    }

    /// Drop an enum type (give its values); inverse `create_enum`.
    pub fn drop_enum<I>(&mut self, name: &str, values: I)
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.push(enum_op(name, values, false));
    }

    /// A PostgreSQL composite type, `CREATE TYPE name AS (field type, ..)` (`Error::Unsupported` on
    /// SQLite); inverse `drop_type`. Use it as a column with `t.composite(col, name)`.
    pub fn create_type<'a, I>(&mut self, name: &str, fields: I)
    where
        I: IntoIterator<Item = (&'a str, ColType)>,
    {
        let fields = fields.into_iter().map(|(n, t)| (n.to_owned(), t)).collect();
        self.push(type_op(name, fields, true));
    }

    /// A PostgreSQL range over a subtype, `CREATE TYPE name AS RANGE (subtype = ..)`
    /// (`Error::Unsupported` on SQLite); inverse `drop_range_type`. `subtype_diff` names the
    /// difference function `GiST` indexes use; `collation` the one a text subtype compares
    /// under. Use it as a column with `t.composite(col, name)` and a
    /// [`CustomRange`](crate::pg::CustomRange) field.
    pub fn create_range_type(
        &mut self,
        name: &str,
        subtype: ColType,
        subtype_diff: Option<&str>,
        collation: Option<&str>,
    ) {
        self.push(range_type_op(name, subtype, subtype_diff, collation, true));
    }

    /// Drop a range type (give how it was created); inverse `create_range_type`.
    pub fn drop_range_type(
        &mut self,
        name: &str,
        subtype: ColType,
        subtype_diff: Option<&str>,
        collation: Option<&str>,
    ) {
        self.push(range_type_op(name, subtype, subtype_diff, collation, false));
    }

    /// Drop a composite type (give its fields); inverse `create_type`.
    pub fn drop_type<'a, I>(&mut self, name: &str, fields: I)
    where
        I: IntoIterator<Item = (&'a str, ColType)>,
    {
        let fields = fields.into_iter().map(|(n, t)| (n.to_owned(), t)).collect();
        self.push(type_op(name, fields, false));
    }

    /// `DROP TYPE IF EXISTS` (Rails `drop_enum name, if_exists: true`): nothing happens when
    /// the type is not there. Inverse `create_enum`.
    pub fn drop_enum_if_exists<I>(&mut self, name: &str, values: I)
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.push(enum_op_with(name, values, false, true));
    }

    /// A PostgreSQL domain, `CREATE DOMAIN name AS base` (`Error::Unsupported` on SQLite);
    /// inverse `drop_domain`. Use it as a column with `t.composite(col, name)`, which names
    /// any PostgreSQL type; the model field takes the base type's Rust type.
    pub fn create_domain(&mut self, name: &str, base: ColType) {
        self.push(domain_op(name, base, true));
    }

    /// Drop a domain (give its base type); inverse `create_domain`.
    pub fn drop_domain(&mut self, name: &str, base: ColType) {
        self.push(domain_op(name, base, false));
    }

    /// `CREATE EXTENSION IF NOT EXISTS` (PostgreSQL; `Error::Unsupported` on SQLite); the
    /// inverse is `disable_extension`. `"app.hstore"` puts the extension `hstore` in the schema `app`.
    pub fn enable_extension(&mut self, name: &str) {
        self.push(extension_op(name, true, self.compat <= Compat::V7_0));
    }

    /// `DROP EXTENSION IF EXISTS` (PostgreSQL); the inverse is `enable_extension`. An extension a
    /// column or function depends on is an error; see [`Schema::disable_extension_cascade`]. In a
    /// `Migration[7.0]` and older it cascades, as there.
    pub fn disable_extension(&mut self, name: &str) {
        self.push(extension_op(name, false, self.compat <= Compat::V7_0));
    }

    /// `DROP EXTENSION IF EXISTS .. CASCADE` (Rails `force: :cascade`); the inverse is
    /// `enable_extension`.
    pub fn disable_extension_cascade(&mut self, name: &str) {
        self.push(extension_op(name, false, true));
    }

    /// `CREATE SCHEMA` (PostgreSQL); the inverse is `drop_schema`. A table in it is
    /// named `schema.table`.
    pub fn create_schema(&mut self, name: &str) {
        self.push(schema_op(name, true));
    }

    /// `CREATE SCHEMA IF NOT EXISTS` (PostgreSQL); the inverse is `drop_schema`.
    pub fn create_schema_if_not_exists(&mut self, name: &str) {
        self.push(create_schema_op(name, true, false, true));
    }

    /// `DROP SCHEMA IF EXISTS .. CASCADE`, then `CREATE SCHEMA` (Rails `force: true`).
    pub fn create_schema_force(&mut self, name: &str) {
        self.push(create_schema_op(name, false, true, true));
    }

    /// `create_schema` with both Rails options. `force` and `if_not_exists` are exclusive: both set
    /// is a validation error when the migration is applied (Rails raises `ArgumentError`).
    pub fn create_schema_with(&mut self, name: &str, force: bool, if_not_exists: bool) {
        self.push(create_schema_op(name, if_not_exists, force, true));
    }

    /// `ALTER SCHEMA from RENAME TO to` (PostgreSQL); the inverse swaps the names. Tables
    /// in the schema move with it.
    pub fn rename_schema(&mut self, from: &str, to: &str) {
        self.push(rename_schema_op(from, to));
    }

    /// `DROP SCHEMA .. CASCADE` (PostgreSQL); the inverse is `create_schema`.
    pub fn drop_schema(&mut self, name: &str) {
        self.push(schema_op(name, false));
    }

    /// `DROP SCHEMA IF EXISTS .. CASCADE` (PostgreSQL); the inverse is `create_schema`.
    pub fn drop_schema_if_exists(&mut self, name: &str) {
        self.push(create_schema_op(name, true, false, false));
    }

    /// `CREATE VIRTUAL TABLE name USING module(values)` (SQLite, e.g. `fts5`; the module and the
    /// values are raw SQL text, as in Rails; `Error::Unsupported` on PostgreSQL). `values` are the
    /// module's arguments as SQLite reads them (`"content"`, `"meta UNINDEXED"`, `"tokenize='porter
    /// ascii'"`). The inverse is `drop_virtual_table_with` of the same definition.
    pub fn create_virtual_table<I>(&mut self, name: &str, module: &str, values: I)
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.push(virtual_table_op(
            name,
            Some((module.to_owned(), values)),
            true,
        ));
    }

    /// Drop a virtual table. Without its definition it cannot be reversed (Rails'
    /// `drop_virtual_table :t` raises `IrreversibleMigration`); give it with
    /// [`Schema::drop_virtual_table_with`].
    pub fn drop_virtual_table(&mut self, name: &str) {
        self.push(virtual_table_op(name, None, false));
    }

    /// Drop a virtual table, giving the definition `create_virtual_table` took; the inverse creates
    /// it again. Rails' module-without-values form has no counterpart: both are required.
    pub fn drop_virtual_table_with<I>(&mut self, name: &str, module: &str, values: I)
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.push(virtual_table_op(
            name,
            Some((module.to_owned(), values)),
            false,
        ));
    }

    /// Rename an enum type (PostgreSQL `ALTER TYPE .. RENAME TO`; nothing on SQLite); the
    /// inverse swaps the names.
    pub fn rename_enum(&mut self, from: &str, to: &str) {
        self.push(rename_enum_op(from, to));
    }

    /// Rename a value of an enum type (PostgreSQL `ALTER TYPE .. RENAME VALUE`; nothing on
    /// SQLite); the inverse swaps `from` and `to`. Rails' `from:` and `to:` are positional
    /// and required, so Rails' "without from" / "without to" errors do not compile.
    pub fn rename_enum_value(&mut self, name: &str, from: &str, to: &str) {
        self.push(rename_enum_value_op(name, from, to));
    }

    /// Add a value to an enum type, after the others. Irreversible (PostgreSQL cannot remove
    /// one). [`add_enum_value_with`](Self::add_enum_value_with) says where it goes.
    pub fn add_enum_value(&mut self, name: &str, value: &str) {
        self.add_enum_value_with(name, value, |_| {});
    }

    /// [`add_enum_value`](Self::add_enum_value) with Rails' `before:`, `after:` and
    /// `if_not_exists:`:
    ///
    /// ```
    /// # use loco_orm::migrate::prelude::*; fn main() {} fn run(s: &mut Schema) {
    /// s.add_enum_value_with("status", "review", |v| { v.before("published").if_not_exists(); });
    /// # }
    /// ```
    ///
    /// Giving both `before` and `after` is `Error::Configuration`.
    pub fn add_enum_value_with(
        &mut self,
        name: &str,
        value: &str,
        f: impl FnOnce(&mut EnumValueBuilder),
    ) {
        let mut options = EnumValueBuilder::default();
        f(&mut options);
        let EnumValueBuilder {
            before,
            after,
            if_not_exists,
        } = options;
        self.push(Op::new(
            RecordedOp::AddEnumValue {
                name: name.to_owned(),
                value: value.to_owned(),
                before: before.clone(),
                after: after.clone(),
                if_not_exists,
            },
            format!("{name}.{value}"),
            vec![DdlOp::AddEnumValue {
                name: name.to_owned(),
                value: value.to_owned(),
                before,
                after,
                if_not_exists,
            }],
            None,
        ));
    }

    /// `CREATE VIEW name AS sql`; inverse `drop_view`.
    pub fn create_view(&mut self, name: &str, sql: &str) {
        self.push(view_op(name, sql, true));
    }

    /// Drop a view (give its SQL); inverse `create_view`.
    pub fn drop_view(&mut self, name: &str, sql: &str) {
        self.push(view_op(name, sql, false));
    }

    /// `CREATE MATERIALIZED VIEW name AS sql` (PostgreSQL only: SQLite has none, so the operation
    /// is left out there; write a plain `create_view` in an `s.on(Dialect::Sqlite, ..)` branch when
    /// both databases need the name). Inverse `drop_materialized_view`. The view holds the rows of
    /// the moment it was created; `Db::refresh_materialized_view::<Model>(..)` brings it up to date.
    pub fn create_materialized_view(&mut self, name: &str, sql: &str) {
        let name = crate::render::quote::ident(name);
        self.on(Dialect::Postgres, |s| {
            s.execute_with_down(
                &format!("CREATE MATERIALIZED VIEW {name} AS {sql}"),
                &format!("DROP MATERIALIZED VIEW {name}"),
            );
        });
    }

    /// Drop a materialized view (give its SQL); inverse `create_materialized_view`. PostgreSQL only.
    pub fn drop_materialized_view(&mut self, name: &str, sql: &str) {
        let name = crate::render::quote::ident(name);
        self.on(Dialect::Postgres, |s| {
            s.execute_with_down(
                &format!("DROP MATERIALIZED VIEW {name}"),
                &format!("CREATE MATERIALIZED VIEW {name} AS {sql}"),
            );
        });
    }

    /// `SET search_path TO ..` (PostgreSQL) for the connection the migration runs on, the
    /// names quoted. Rails' `schema_search_path=`. An empty list is ignored. It holds for the
    /// operations after it in this migration, which a rollback undoes under the same path; the
    /// next migration starts from the connection's own. Leave the schema that holds
    /// `schema_migrations` on it.
    pub fn set_schema_search_path(&mut self, schemas: &[&str]) {
        if schemas.is_empty() {
            return;
        }
        let list = schemas
            .iter()
            .map(|s| crate::render::ddl::quote(s))
            .collect::<Vec<_>>()
            .join(", ");
        self.execute_with_down(&format!("SET search_path TO {list}"), DEFAULT_SEARCH_PATH);
    }

    /// Raw SQL. Irreversible; `execute_with_down` is reversible.
    pub fn execute(&mut self, sql: &str) {
        self.push(Op::new(
            RecordedOp::Execute {
                sql: sql.to_owned(),
                down: None,
            },
            sql,
            vec![DdlOp::Execute(sql.to_owned())],
            None,
        ));
    }

    /// A data step in Rust, run on the migration's own connection and inside its
    /// transaction: backfill rows through your models, the typed way. Rails'
    /// `reversible`-less data migration; going down it fails with `Error::Irreversible`
    /// before anything runs, as `execute` does. `run_with_down` is reversible.
    ///
    /// ```
    /// # use loco_orm::{migrate::prelude::*, prelude::*}; #[model] struct Post { id: Id<Post>, title: String } fn main() {} fn run(s: &mut Schema) {
    /// s.run(|db| Box::pin(async move {
    ///     for post in Post::all().on(db).await? { post.change().set(Post::title, post.title.trim()).update().on(db).await?; }
    ///     Ok(())
    /// }));
    /// # }
    /// ```
    pub fn run<F>(&mut self, up: F)
    where
        F: for<'a> Fn(&'a Connection) -> DataFuture<'a> + Send + Sync + 'static,
    {
        let up = DataStep::new(std::any::type_name::<F>(), up);
        self.push(Op {
            recorded: RecordedOp::Data {
                label: up.label.clone(),
                down: None,
            },
            target: up.label.clone(),
            steps: vec![DdlOp::Data { id: up.id }],
            inverse: None,
            irreversible: false,
            long_names: false,
            only: None,
            data: vec![up],
        });
    }

    /// Write a message with the migration's progress (`-- message`), when the migration gets
    /// there. `cargo loco db` prints it; [`Event::Message`](super::Event::Message) carries it.
    /// It is written going down too.
    pub fn say(&mut self, message: &str) {
        self.say_op(message, false);
    }

    /// `say(message, :subitem)`: written as `   -> message`.
    pub fn say_subitem(&mut self, message: &str) {
        self.say_op(message, true);
    }

    fn say_op(&mut self, message: &str, subitem: bool) {
        let work = Work::Say {
            message: message.to_owned(),
            subitem,
        };
        let recorded = RecordedOp::Say {
            message: message.to_owned(),
            subitem,
        };
        self.push(message_op(
            message,
            (recorded.clone(), work.clone()),
            (recorded, work),
        ));
    }

    /// `say(message)`, then the operations of the block, then how long they took
    /// (`   -> 0.0123s`).
    ///
    /// ```
    /// # use loco_orm::migrate::prelude::*; fn main() {} fn run(s: &mut Schema) {
    /// s.say_with_time("Backfilling slugs", |s| {
    ///     s.execute("UPDATE posts SET slug = lower(title)");
    /// });
    /// # }
    /// ```
    ///
    /// The block records and does not return what its statements did, so Rails' `-> 12 rows`
    /// line is not written.
    pub fn say_with_time(&mut self, message: &str, f: impl FnOnce(&mut Self)) {
        let side = |end: bool| {
            let work = if end {
                Work::Finish
            } else {
                Work::Start(message.to_owned())
            };
            let recorded = RecordedOp::SayWithTime {
                message: message.to_owned(),
                end,
            };
            (recorded, work)
        };
        self.push(message_op(message, side(false), side(true)));
        f(self);
        self.push(message_op(message, side(true), side(false)));
    }

    /// Run the operations of the block without the messages `say`, `say_subitem` and
    /// `say_with_time` write in it.
    pub fn suppress_messages(&mut self, f: impl FnOnce(&mut Self)) {
        let from = self.items.len();
        f(self);
        for item in &mut self.items[from..] {
            if let Item::Op(op) = item {
                op.data.iter_mut().for_each(DataStep::suppress);
            }
        }
    }

    /// `run` with the step that undoes it, run when the migration goes down (and the
    /// other way round when the migration is reverted).
    pub fn run_with_down<U, D>(&mut self, up: U, down: D)
    where
        U: for<'a> Fn(&'a Connection) -> DataFuture<'a> + Send + Sync + 'static,
        D: for<'a> Fn(&'a Connection) -> DataFuture<'a> + Send + Sync + 'static,
    {
        let up = DataStep::new(std::any::type_name::<U>(), up);
        let down = DataStep::new(std::any::type_name::<D>(), down);
        self.push(Op {
            recorded: RecordedOp::Data {
                label: up.label.clone(),
                down: Some(down.label.clone()),
            },
            target: up.label.clone(),
            steps: vec![DdlOp::Data { id: up.id }],
            inverse: Some((
                RecordedOp::Data {
                    label: down.label.clone(),
                    down: Some(up.label.clone()),
                },
                vec![DdlOp::Data { id: down.id }],
            )),
            irreversible: false,
            long_names: false,
            only: None,
            data: vec![up, down],
        });
    }

    /// Raw SQL with the SQL that undoes it.
    pub fn execute_with_down(&mut self, up_sql: &str, down_sql: &str) {
        self.push(Op::new(
            RecordedOp::Execute {
                sql: up_sql.to_owned(),
                down: Some(down_sql.to_owned()),
            },
            up_sql,
            vec![DdlOp::Execute(up_sql.to_owned())],
            Some((
                RecordedOp::Execute {
                    sql: down_sql.to_owned(),
                    down: Some(up_sql.to_owned()),
                },
                vec![DdlOp::Execute(down_sql.to_owned())],
            )),
        ));
    }

    /// Operations that run on one dialect only.
    pub fn on(&mut self, dialect: Dialect, f: impl FnOnce(&mut Self)) {
        let mut inner = self.inner();
        f(&mut inner);
        let (ops, errors) = inner.finish();
        self.errors.extend(errors);
        for mut op in ops {
            op.only = Some(dialect);
            self.push(op);
        }
    }

    /// Record the inverse of the block, in reverse order. An operation with no inverse
    /// becomes a step that fails with `Error::Irreversible` before any statement runs.
    pub fn revert(&mut self, f: impl FnOnce(&mut Self)) {
        let mut inner = self.inner();
        self.probe.revert(true);
        f(&mut inner);
        self.probe.revert(false);
        let (ops, errors) = inner.finish();
        self.errors.extend(errors);
        // Each operation is undone under the search path it ran under: the last one first, and
        // in the place of each `SET` the path before it.
        let mut paths: Vec<&Op> = ops.iter().filter(|op| op.sets_search_path()).collect();
        if let Some(last) = paths.pop() {
            self.push(last.clone());
        }
        for op in ops.iter().rev() {
            let before = op.sets_search_path().then(|| paths.pop()).flatten();
            self.push(before.map_or_else(|| op.invert(), Op::clone));
        }
    }

    /// The recorded operations, one line each (`add_column posts.title`), in order.
    #[must_use]
    pub fn operations(&self) -> Vec<String> {
        self.finish().0.iter().map(Op::description).collect()
    }

    /// The recorded operations with their arguments, in order: the same list
    /// as `operations()`, typed. Inside `revert` each operation is recorded as its
    /// inverse (`rename_table(a, b)` as `RenameTable { from: b, to: a }`).
    #[must_use]
    pub fn recorded(&self) -> Vec<RecordedOp> {
        self.finish().0.into_iter().map(|op| op.recorded).collect()
    }

    /// What the default `Change::change` records: nothing to run, and no inverse, so
    /// a migration that defines only `up` fails `down` with `Error::Irreversible`.
    pub(crate) fn no_change(&mut self) {
        self.push(Op::new(
            RecordedOp::UpOnly,
            "(only up is defined)",
            Vec::new(),
            None,
        ));
    }

    pub(crate) fn finish(&self) -> (Vec<Op>, Vec<String>) {
        let mut errors = self.errors.clone();
        let mut ops = Vec::with_capacity(self.items.len());
        for item in &self.items {
            ops.push(match item {
                Item::Op(op) => (**op).clone(),
                Item::Index(i, add) => index_op(self.indexes[*i].finish(&mut errors), *add),
                Item::ForeignKey(i, add) => fk_op(self.foreign_keys[*i].finish(&mut errors), *add),
                Item::ValidateForeignKey(i) => {
                    validate_fk_op(self.foreign_keys[*i].finish(&mut errors))
                }
                Item::Unique(i, add, by_name) => unique_op(&self.uniques[*i], *add, *by_name),
                Item::Exclusion(i, add, by_name) => {
                    exclusion_op(&self.exclusions[*i], *add, *by_name)
                }
                Item::Reference(i, add) => {
                    let reference = &self.references[*i];
                    let (column, index, fk) = reference.finish(&mut errors);
                    reference_op(
                        &reference.fk.def.table,
                        column,
                        index,
                        fk,
                        &reference.ref_table,
                        *add,
                        reference.if_exists,
                    )
                }
                Item::Change(i) => self.changes[*i].op(&mut errors),
                Item::Null(i) => self.nulls[*i].op(),
            });
        }
        for op in &ops {
            for step in op
                .steps
                .iter()
                .chain(op.inverse.iter().flat_map(|(_, s)| s))
            {
                let tables = if op.long_names {
                    usize::MAX
                } else {
                    MAX_IDENTIFIER
                };
                validate_with(step, MAX_IDENTIFIER, tables, &mut errors);
            }
        }
        // An operation and its inverse have the same names: one error each.
        let mut seen = std::collections::HashSet::new();
        errors.retain(|error| seen.insert(error.clone()));
        (ops, errors)
    }
}

/// An operation that only writes a message, up and down.
fn message_op(message: &str, up: (RecordedOp, Work), down: (RecordedOp, Work)) -> Op {
    let (does, undoes) = (DataStep::of(message, up.1), DataStep::of(message, down.1));
    let mut op = Op::new(
        up.0,
        message,
        vec![DdlOp::Data { id: does.id }],
        Some((down.0, vec![DdlOp::Data { id: undoes.id }])),
    );
    op.data = vec![does, undoes];
    op
}

/// The operation that does `on`'s side of a pair, with the other side as its inverse.
fn toggled(
    target: impl Into<String>,
    on: bool,
    made: (RecordedOp, Vec<DdlOp>),
    unmade: (RecordedOp, Vec<DdlOp>),
) -> Op {
    if on {
        Op::new(made.0, target, made.1, Some(unmade))
    } else {
        Op::new(unmade.0, target, unmade.1, Some(made))
    }
}

fn enum_op(name: &str, values: Vec<String>, create: bool) -> Op {
    enum_op_with(name, values, create, false)
}

fn enum_op_with(name: &str, values: Vec<String>, create: bool, if_exists: bool) -> Op {
    let recorded_create = RecordedOp::CreateEnum {
        name: name.to_owned(),
        values: values.clone(),
    };
    let recorded_drop = RecordedOp::DropEnum {
        name: name.to_owned(),
        values: values.clone(),
    };
    let created = DdlOp::CreateEnum {
        name: name.to_owned(),
        values,
        undo: if_exists && !create,
    };
    let dropped = DdlOp::DropEnum {
        name: name.to_owned(),
        if_exists,
        undo: create,
    };
    toggled(
        name,
        create,
        (recorded_create, vec![created]),
        (recorded_drop, vec![dropped]),
    )
}

fn type_op(name: &str, fields: Vec<(String, ColType)>, create: bool) -> Op {
    let recorded_create = RecordedOp::CreateType {
        name: name.to_owned(),
        fields: fields.clone(),
    };
    let recorded_drop = RecordedOp::DropType {
        name: name.to_owned(),
        fields: fields.clone(),
    };
    let created = DdlOp::CreateType {
        name: name.to_owned(),
        fields,
    };
    let dropped = DdlOp::DropType {
        name: name.to_owned(),
    };
    toggled(
        name,
        create,
        (recorded_create, vec![created]),
        (recorded_drop, vec![dropped]),
    )
}

fn domain_op(name: &str, base: ColType, create: bool) -> Op {
    let recorded_create = RecordedOp::CreateDomain {
        name: name.to_owned(),
        base: base.clone(),
    };
    let recorded_drop = RecordedOp::DropDomain {
        name: name.to_owned(),
        base: base.clone(),
    };
    let created = DdlOp::CreateDomain {
        name: name.to_owned(),
        base,
    };
    let dropped = DdlOp::DropDomain {
        name: name.to_owned(),
    };
    toggled(
        name,
        create,
        (recorded_create, vec![created]),
        (recorded_drop, vec![dropped]),
    )
}

fn range_type_op(
    name: &str,
    subtype: ColType,
    subtype_diff: Option<&str>,
    collation: Option<&str>,
    create: bool,
) -> Op {
    let (diff, coll) = (
        subtype_diff.map(str::to_owned),
        collation.map(str::to_owned),
    );
    let recorded_create = RecordedOp::CreateRangeType {
        name: name.to_owned(),
        subtype: subtype.clone(),
        subtype_diff: diff.clone(),
        collation: coll.clone(),
    };
    let recorded_drop = RecordedOp::DropRangeType {
        name: name.to_owned(),
        subtype: subtype.clone(),
        subtype_diff: diff.clone(),
        collation: coll.clone(),
    };
    let created = DdlOp::CreateRangeType {
        name: name.to_owned(),
        subtype,
        subtype_diff: diff,
        collation: coll,
    };
    let dropped = DdlOp::DropType {
        name: name.to_owned(),
    };
    toggled(
        name,
        create,
        (recorded_create, vec![created]),
        (recorded_drop, vec![dropped]),
    )
}

fn view_op(name: &str, sql: &str, create: bool) -> Op {
    let recorded_create = RecordedOp::CreateView {
        name: name.to_owned(),
        sql: sql.to_owned(),
    };
    let recorded_drop = RecordedOp::DropView {
        name: name.to_owned(),
        sql: sql.to_owned(),
    };
    let created = DdlOp::CreateView {
        name: name.to_owned(),
        sql: sql.to_owned(),
    };
    let dropped = DdlOp::DropView {
        name: name.to_owned(),
    };
    toggled(
        name,
        create,
        (recorded_create, vec![created]),
        (recorded_drop, vec![dropped]),
    )
}

/// A table name written with quoted parts (`schema."things.table"`): every quote
/// opens or closes a whole part, so the parts are plain identifiers.
fn quoted_parts(name: &str) -> Option<Vec<String>> {
    if !name.contains('"') || name.contains('\0') || name.contains("\"\"") {
        return None;
    }
    let mut parts = Vec::new();
    let mut rest = name;
    loop {
        if let Some(inner) = rest.strip_prefix('"') {
            let end = inner.find('"')?;
            parts.push(inner[..end].to_owned());
            rest = &inner[end + 1..];
        } else {
            let end = rest.find('.').unwrap_or(rest.len());
            if rest[..end].contains('"') {
                return None;
            }
            parts.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        match rest.strip_prefix('.') {
            Some(more) => rest = more,
            None if rest.is_empty() => return Some(parts),
            None => return None,
        }
    }
}

fn check_ident(name: &str, limit: usize, errors: &mut Vec<String>) {
    check_named(name, limit, errors, |name| format!("`{name}`"));
}

/// [`check_ident`]; `what` says which name it is when it is too long.
fn check_named(
    name: &str,
    limit: usize,
    errors: &mut Vec<String>,
    what: impl Fn(&str) -> String + Copy,
) {
    if let Some(parts) = quoted_parts(name) {
        for part in parts {
            check_named(&part, limit, errors, what);
        }
        return;
    }
    if name.is_empty() {
        errors.push("an empty name".to_owned());
    } else if name.len() > limit {
        // The databases count bytes, which are Rails' characters in an ASCII name.
        let unit = if name.is_ascii() {
            "characters"
        } else {
            "bytes"
        };
        errors.push(format!(
            "{} is too long ({} {unit}); the limit is {limit} {unit}",
            what(name),
            name.len()
        ));
    } else if name.contains('\0') {
        errors.push(format!("`{name}` contains a NUL"));
    }
}

/// A table name: `schema.t` is two identifiers, each against the limit.
fn check_table_name(name: &str, limit: usize, errors: &mut Vec<String>) {
    // A part quoted by the caller (`"my.schema".posts`) is one identifier, dots and all.
    let (schema, table) = crate::render::ddl::split_table_name(name);
    for part in schema.iter().chain(std::iter::once(&table)) {
        check_named(part, limit, errors, |name| format!("Table name '{name}'"));
    }
}

/// The name of an index of `table`.
fn check_index_name(name: &str, table: &str, limit: usize, errors: &mut Vec<String>) {
    check_named(name, limit, errors, |name| {
        format!("Index name '{name}' on table '{table}'")
    });
}

fn check_table(def: &TableDef, limit: usize, table_limit: usize, errors: &mut Vec<String>) {
    check_table_name(&def.name, table_limit, errors);
    for column in &def.columns {
        check_ident(&column.name, limit, errors);
    }
    if def.columns.is_empty() && def.options.is_none() {
        errors.push(format!("create_table {}: no columns", def.name));
    }
}

/// The names of one step, against `limit` bytes: `MAX_IDENTIFIER` while recording,
/// the dialect's own (`catalog::identifier_limit`) when the step is resolved.
pub(super) fn validate(step: &DdlOp, limit: usize, errors: &mut Vec<String>) {
    validate_with(step, limit, limit, errors);
}

/// [`validate`], the table names held to `table_limit` (`usize::MAX` for an operation of
/// `Migration[7.0]` and older, whose table names are not checked).
pub(super) fn validate_with(
    step: &DdlOp,
    limit: usize,
    table_limit: usize,
    errors: &mut Vec<String>,
) {
    if validate_table_step(step, limit, table_limit, errors)
        || validate_column_step(step, limit, table_limit, errors)
    {
        return;
    }
    validate_constraint_step(step, limit, errors);
}

/// The table, index, constraint, schema, extension, enum, type and view steps of [`validate_with`];
/// `false` for any other step.
fn validate_table_step(
    step: &DdlOp,
    limit: usize,
    table_limit: usize,
    errors: &mut Vec<String>,
) -> bool {
    let check_ident = |name: &str, errors: &mut Vec<String>| check_ident(name, limit, errors);
    let check_name =
        |name: &str, errors: &mut Vec<String>| check_table_name(name, table_limit, errors);
    match step {
        DdlOp::CreateTable { def, indexes, .. } | DdlOp::Rebuild { def, indexes, .. } => {
            check_table(def, limit, table_limit, errors);
            for index in indexes {
                check_index_name(&index.name, &def.name, limit, errors);
            }
        }
        DdlOp::RenameIndex { from, to } => {
            check_ident(from, errors);
            check_index_name(&to.name, &to.table, limit, errors);
        }
        DdlOp::RenameIndexTo { table, from, to } => {
            check_name(table, errors);
            check_ident(from, errors);
            check_index_name(to, table, limit, errors);
        }
        DdlOp::RenameConstraint { table, from, to } => {
            check_name(table, errors);
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::CreateVirtualTable { name, .. } | DdlOp::DropVirtualTable { name } => {
            check_name(name, errors);
        }
        DdlOp::EnableExtension { name, .. }
        | DdlOp::DisableExtension { name, .. }
        | DdlOp::DropSchema { name, .. }
        | DdlOp::CreateEnum { name, .. }
        | DdlOp::DropEnum { name, .. }
        | DdlOp::CreateType { name, .. }
        | DdlOp::CreateRangeType { name, .. }
        | DdlOp::DropType { name }
        | DdlOp::CreateDomain { name, .. }
        | DdlOp::DropDomain { name }
        | DdlOp::CreateView { name, .. }
        | DdlOp::DropView { name } => check_ident(name, errors),
        DdlOp::CreateSchema {
            name,
            if_not_exists,
            force,
            ..
        } => {
            check_ident(name, errors);
            if *force && *if_not_exists {
                errors.push(
                    "options `force` and `if_not_exists` cannot be used simultaneously".to_owned(),
                );
            }
        }
        DdlOp::RenameSchema { from, to } | DdlOp::RenameEnum { from, to } => {
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::AddEnumValue {
            name,
            before,
            after,
            ..
        } => {
            check_ident(name, errors);
            if before.is_some() && after.is_some() {
                errors.push("Cannot have both :before and :after at the same time".to_owned());
            }
        }
        DdlOp::RenameEnumValue { name, from, to } => {
            check_ident(name, errors);
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::DropTable { name, .. }
        | DdlOp::DropTableCascade { name }
        | DdlOp::CreateTableAs { name, .. } => check_name(name, errors),
        DdlOp::RenameTable { from, to } => {
            check_name(from, errors);
            check_name(to, errors);
        }
        _ => return false,
    }
    true
}

/// The column and index steps of [`validate_with`]; `false` for any other step.
fn validate_column_step(
    step: &DdlOp,
    limit: usize,
    table_limit: usize,
    errors: &mut Vec<String>,
) -> bool {
    let check_ident = |name: &str, errors: &mut Vec<String>| check_ident(name, limit, errors);
    let check_name =
        |name: &str, errors: &mut Vec<String>| check_table_name(name, table_limit, errors);
    match step {
        DdlOp::AddColumn { table, column, .. } | DdlOp::ChangeColumn { table, column, .. } => {
            check_name(table, errors);
            check_ident(&column.name, errors);
        }
        DdlOp::RenameColumn { table, from, to } => {
            check_ident(table, errors);
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::RemoveColumn {
            table,
            name: column,
            ..
        }
        | DdlOp::ChangeNull { table, column, .. }
        | DdlOp::ChangeDefault { table, column, .. }
        | DdlOp::Backfill { table, column, .. } => {
            check_ident(table, errors);
            check_ident(column, errors);
        }
        DdlOp::AddIndex(index) | DdlOp::RemoveIndex(index) => {
            check_index_name(&index.name, &index.table, limit, errors);
            check_ident(&index.table, errors);
            let by_name = matches!(step, DdlOp::RemoveIndex(_)) && index.named;
            if index.columns.is_empty() && index.expression.is_none() && !by_name {
                errors.push(format!("index {}: no columns", index.name));
            }
        }
        _ => return false,
    }
    true
}

/// The foreign key, constraint, comment and bulk steps of [`validate_with`] (the rest of them).
fn validate_constraint_step(step: &DdlOp, limit: usize, errors: &mut Vec<String>) {
    let check_ident = |name: &str, errors: &mut Vec<String>| check_ident(name, limit, errors);
    match step {
        DdlOp::AddForeignKey(fk) | DdlOp::RemoveForeignKey(fk) => {
            check_ident(&fk.name, errors);
            check_ident(&fk.table, errors);
            // A key removed by its name or columns says no table.
            if !matches!(step, DdlOp::RemoveForeignKey(_)) || !fk.ref_table.is_empty() {
                check_ident(&fk.ref_table, errors);
            }
        }
        DdlOp::AddCheck { table, check } | DdlOp::RemoveCheck { table, check } => {
            check_ident(table, errors);
            check_ident(&check.name, errors);
        }
        DdlOp::ValidateCheck { table, name }
        | DdlOp::ValidateConstraint { table, name }
        | DdlOp::RemoveConstraint { table, name } => {
            check_ident(table, errors);
            check_ident(name, errors);
        }
        DdlOp::ValidateForeignKey(fk) => {
            check_ident(&fk.table, errors);
        }
        DdlOp::AddUnique(u) => {
            check_ident(&u.table, errors);
            check_ident(&u.name, errors);
        }
        DdlOp::RemoveUnique(u) => {
            // An empty name means "the constraint on these columns".
            check_ident(&u.table, errors);
            if !u.name.is_empty() {
                check_ident(&u.name, errors);
            }
        }
        DdlOp::AddExclusion(e) => {
            check_ident(&e.table, errors);
            check_ident(&e.name, errors);
        }
        DdlOp::RemoveExclusion(e) => {
            check_ident(&e.table, errors);
            if !e.name.is_empty() {
                check_ident(&e.name, errors);
            }
        }
        DdlOp::SetTableComment { table, .. } | DdlOp::SetColumnComment { table, .. } => {
            check_ident(table, errors);
        }
        DdlOp::Bulk { table, ops } => {
            check_ident(table, errors);
            for op in ops {
                validate(op, limit, errors);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::PrimaryKeyPrefix;

    #[test]
    fn a_plain_id_needs_no_inflector() {
        let key = PrimaryKeyPrefix::Id.column_of(|| unreachable!("the key is just `id`"));
        assert_eq!(key, "id");
        let key = PrimaryKeyPrefix::TableNameWithUnderscore.column("app.people");
        assert_eq!(key, "person_id");
    }
}
