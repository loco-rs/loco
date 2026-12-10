//! Loco's own schema representation: what `migrate` records and `render::ddl` turns
//! into DDL (SPEC §10). Nothing here names sea-query or sqlx (§1.3).

use crate::types::Bind;

/// A column's logical type, as the migration DSL names it (§10.3, §2.4).
#[derive(Clone, Debug, PartialEq)]
pub enum ColType {
    Boolean,
    SmallInt,
    Integer,
    BigInt,
    /// A join table's key (`create_join_table`): `bigint`, which SQLite spells `integer` as
    /// Rails does (D441).
    JoinKey,
    Float,
    Double,
    /// `numeric(p, s)`; `None` is unconstrained.
    Decimal(Option<(u32, u32)>),
    /// `varchar(n)`; `None` is unbounded.
    String(Option<u32>),
    Char(u32),
    Text,
    Binary,
    Date,
    Time,
    /// With time zone.
    Timestamp,
    /// Without time zone.
    DateTime,
    Uuid,
    Json,
    /// PostgreSQL `xml` (`Error::Unsupported` on SQLite).
    Xml,
    EnumText(Vec<String>),
    EnumInt(Vec<i16>),
    /// A PostgreSQL enum type; on SQLite the values (filled in from the replayed
    /// `create_enum`) become a `CHECK`.
    EnumNative {
        type_name: String,
        values: Vec<String>,
    },
    Array(Box<Self>),
    /// A PostgreSQL value type (range, geometric, money, network, hstore); `Error::Unsupported`
    /// on SQLite.
    Pg(crate::pg_value::PgKind),
    /// PostgreSQL `bit(n)` / `bit varying(n)`; `Error::Unsupported` on SQLite.
    Bits {
        varying: bool,
        length: Option<u32>,
    },
    /// A declared type kept as the database spelled it. A table no migration created
    /// is read from the live database for a SQLite rebuild (§10.6), and a column
    /// keeps its own type text and none of the checks Loco derives from a type.
    Raw(String),
}

/// Fractional-second digits of a `timestamp` / `datetime` / `time` column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Precision {
    /// Six digits for timestamps (Rails' default); the database's own for `time`.
    #[default]
    Default,
    /// No precision in the type (Rails `precision: nil`).
    Unset,
    Digits(u32),
}

/// A column default.
#[derive(Clone, Debug, PartialEq)]
pub enum DefaultDef {
    Value(Bind),
    Sql(String),
}

/// A referential action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FkAction {
    Restrict,
    Cascade,
    SetNull,
    NoAction,
    SetDefault,
}

/// A column collation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollationDef {
    Binary,
    NoCase,
    Named(String),
}

/// One column.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ColumnDef {
    pub name: String,
    pub ty: ColType,
    pub null: bool,
    pub default: Option<DefaultDef>,
    pub primary_key: bool,
    /// `bigint` identity (PostgreSQL) / `INTEGER PRIMARY KEY AUTOINCREMENT` (SQLite).
    pub identity: bool,
    pub unique: bool,
    pub collation: Option<CollationDef>,
    pub check: Option<String>,
    pub comment: Option<String>,
    /// A stored generated column's expression.
    pub generated: Option<String>,
    /// The generated column is computed on read (`VIRTUAL`), not stored.
    pub generated_virtual: bool,
    /// Fractional-second digits (temporal types only).
    pub precision: Precision,
    /// A byte limit given to a `text` or `binary` column (PostgreSQL ignores it up to 1 GB, D788).
    pub limit: Option<u32>,
    /// `change_column` without `null:`: the column keeps the nullability it has (Rails changes
    /// it only when the option is given).
    pub keep_null: bool,
    /// `change_column` only: no default was given (Rails `default:`), so the column keeps its own.
    pub keep_default: bool,
}

impl ColumnDef {
    pub fn new(name: &str, ty: ColType) -> Self {
        Self {
            name: name.to_owned(),
            ty,
            null: false,
            default: None,
            primary_key: false,
            identity: false,
            unique: false,
            collation: None,
            check: None,
            comment: None,
            generated: None,
            generated_virtual: false,
            precision: Precision::Default,
            limit: None,
            keep_null: false,
            keep_default: false,
        }
    }
}

/// An index.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct IndexDef {
    pub name: String,
    pub table: String,
    pub columns: Vec<String>,
    pub expression: Option<String>,
    pub unique: bool,
    pub where_: Option<String>,
    pub nulls_not_distinct: bool,
    pub concurrently: bool,
    pub using: Option<String>,
    /// `INCLUDE (..)`: columns stored in the index but not part of its key (PostgreSQL).
    pub include: Vec<String>,
    /// Columns sorted `DESC` in the index (the rest are `ASC`).
    pub desc: Vec<String>,
    /// Per-column operator classes (`text_pattern_ops`; PostgreSQL).
    pub opclass: Vec<(String, String)>,
    /// Per-column prefix lengths. Recorded only: MySQL is the one database that
    /// uses them, and Rails ignores them on PostgreSQL and SQLite (D76.4).
    pub lengths: Vec<(String, u32)>,
    /// `COMMENT ON INDEX` (PostgreSQL; ignored on SQLite).
    pub comment: Option<String>,
    /// Removing: skip when the table has no such index.
    pub if_exists: bool,
    /// Set on the inverse of a conditional operation: it does nothing when the
    /// operation it reverses did nothing.
    pub undo: bool,
}

/// A foreign key.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ForeignKeyDef {
    pub name: String,
    pub table: String,
    pub columns: Vec<String>,
    pub ref_table: String,
    pub ref_columns: Vec<String>,
    pub on_delete: Option<FkAction>,
    pub on_update: Option<FkAction>,
    /// `DEFERRABLE`; `INITIALLY DEFERRED` unless `immediate`.
    pub deferrable: bool,
    /// With `deferrable`: `INITIALLY IMMEDIATE`.
    pub immediate: bool,
    /// `false` is PostgreSQL's `NOT VALID` (Rails `validate: false`).
    pub validate: bool,
    /// Adding: skip when the table already has a foreign key on these columns to
    /// this table. Removing: skip when it has none.
    pub if_exists: bool,
    /// Set on the inverse of a conditional operation: it does nothing when the
    /// operation it reverses did nothing.
    pub undo: bool,
    /// Removing: the columns were inferred, so when no key has them, the table's
    /// first key to `ref_table` is the one meant (Rails `remove_foreign_key :a, :b`).
    pub any_column: bool,
}

/// A named table check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckDef {
    pub name: String,
    pub sql: String,
    /// Removing: skip when the table has no such check.
    pub if_exists: bool,
    /// Set on the inverse of a conditional operation: it does nothing when the
    /// operation it reverses did nothing.
    pub undo: bool,
    /// `false` is PostgreSQL's `NOT VALID` (Rails `validate: false`); SQLite has no
    /// unvalidated constraints and ignores it.
    pub validate: bool,
}

/// A table definition.
#[derive(Clone, Debug, PartialEq)]
pub struct TableDef {
    pub name: String,
    pub columns: Vec<ColumnDef>,
    /// A composite primary key; empty when a column carries `primary_key`.
    pub primary_key: Vec<String>,
    pub foreign_keys: Vec<ForeignKeyDef>,
    pub checks: Vec<CheckDef>,
    /// `create_table(.., temporary: true)`: `CREATE TEMPORARY TABLE`.
    pub temporary: bool,
    /// `create_table(.., options: "UNLOGGED")` or the `create_unlogged_tables` setting:
    /// `CREATE UNLOGGED TABLE` on PostgreSQL; a temporary table is never also unlogged.
    pub unlogged: bool,
}

impl TableDef {
    pub fn column(&self, name: &str) -> Option<&ColumnDef> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// Rails' `if_exists:` / `if_not_exists:` on a table or column operation (D229).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    /// Creating or adding: skip when the object is already there. Dropping or
    /// removing: skip when it is not.
    pub skip: bool,
    /// Set on the inverse of a conditional operation: it does nothing when the
    /// operation it reverses did nothing.
    pub undo: bool,
}

/// `DEFERRABLE INITIALLY IMMEDIATE` or `DEFERRABLE INITIALLY DEFERRED` (Rails `deferrable:
/// :immediate` / `:deferred`); no value is `NOT DEFERRABLE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deferral {
    Immediate,
    Deferred,
}

/// A `UNIQUE` table constraint (PostgreSQL; D229).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UniqueDef {
    pub table: String,
    pub name: String,
    pub columns: Vec<String>,
    /// `UNIQUE USING INDEX <index>`: promote an existing unique index.
    pub using_index: Option<String>,
    pub nulls_not_distinct: bool,
    pub deferrable: Option<Deferral>,
}

/// An exclusion constraint, `EXCLUDE USING <using> (<expression>) [WHERE (<where_>)]`
/// (PostgreSQL; D229).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExclusionDef {
    pub table: String,
    pub name: String,
    /// `daterange(start_date, end_date) WITH &&`.
    pub expression: String,
    pub using: Option<String>,
    pub where_: Option<String>,
    pub deferrable: Option<Deferral>,
}

/// One schema operation, resolved and ready to render.
#[derive(Clone, Debug, PartialEq)]
pub enum DdlOp {
    CreateTable {
        def: TableDef,
        indexes: Vec<IndexDef>,
        cond: Presence,
    },
    DropTable {
        name: String,
        cond: Presence,
    },
    /// `DROP TABLE IF EXISTS name CASCADE`: also drops what depends on the table, the
    /// foreign keys of other tables included (PostgreSQL; SQLite has no `CASCADE` and
    /// drops the table alone, as Rails' SQLite adapter does).
    DropTableCascade {
        name: String,
    },
    /// `CREATE TABLE name AS <select>`; the text per dialect, `None` where the query
    /// has no rendering (`Error::Unsupported`).
    CreateTableAs {
        name: String,
        postgres: Option<String>,
        sqlite: Option<String>,
    },
    RenameTable {
        from: String,
        to: String,
    },
    AddColumn {
        table: String,
        column: ColumnDef,
        cond: Presence,
    },
    RemoveColumn {
        table: String,
        name: String,
        cond: Presence,
    },
    RenameColumn {
        table: String,
        from: String,
        to: String,
    },
    /// PostgreSQL only; SQLite rebuilds.
    ChangeColumn {
        table: String,
        column: ColumnDef,
        /// PostgreSQL `USING <expr>`; `None` casts the column to its new type.
        using: Option<String>,
    },
    /// PostgreSQL only; SQLite rebuilds.
    ChangeNull {
        table: String,
        column: String,
        null: bool,
    },
    /// PostgreSQL only; SQLite rebuilds.
    ChangeDefault {
        table: String,
        column: String,
        to: Option<DefaultDef>,
    },
    /// `UPDATE t SET c = v WHERE c IS NULL`.
    Backfill {
        table: String,
        column: String,
        value: Bind,
    },
    /// PostgreSQL only.
    AddUnique(UniqueDef),
    /// PostgreSQL only.
    RemoveUnique(UniqueDef),
    /// PostgreSQL only.
    AddExclusion(ExclusionDef),
    /// PostgreSQL only.
    RemoveExclusion(ExclusionDef),
    /// `change_table(.., bulk: true)` (D229): the steps of one table block. PostgreSQL joins
    /// the neighbouring `ALTER TABLE` actions into one statement; SQLite runs them one by one
    /// (it has no bulk alter).
    Bulk {
        table: String,
        ops: Vec<DdlOp>,
    },
    /// `COMMENT ON TABLE .. IS ..`; `None` is `IS NULL`. PostgreSQL. SQLite has no comments:
    /// the comment of a `create_table` is left out there, and `change_table_comment`
    /// (`alter`) raises as Rails' `NotImplementedError` does.
    SetTableComment {
        table: String,
        comment: Option<String>,
        alter: bool,
    },
    /// `COMMENT ON COLUMN .. IS ..`; `None` is `IS NULL` (PostgreSQL; SQLite has no
    /// comments, and `change_column_comment` raises there as in Rails).
    SetColumnComment {
        table: String,
        column: String,
        comment: Option<String>,
    },
    AddIndex(IndexDef),
    RemoveIndex(IndexDef),
    /// An index whose derived name follows a renamed column or table. Made by
    /// `Catalog::resolve`, never recorded. PostgreSQL `ALTER INDEX … RENAME TO`;
    /// SQLite drops `from` and creates `to`.
    RenameIndex {
        from: String,
        to: IndexDef,
    },
    /// `Catalog::resolve`, never recorded: a derived check or foreign key name follows a
    /// renamed table or column. PostgreSQL `RENAME CONSTRAINT`; SQLite rebuilds instead.
    RenameConstraint {
        table: String,
        from: String,
        to: String,
    },
    /// `rename_index(table, from, to)` as recorded; `Catalog::resolve` turns it into
    /// [`DdlOp::RenameIndex`] with the index definition the table has (D239).
    RenameIndexTo {
        table: String,
        from: String,
        to: String,
    },
    /// `ALTER TABLE .. VALIDATE CONSTRAINT` of a foreign key added `NOT VALID`; resolved
    /// to the key the table has. Nothing on SQLite, which has no unvalidated keys (D229).
    ValidateForeignKey(ForeignKeyDef),
    /// `ALTER TABLE .. VALIDATE CONSTRAINT <name>` (PostgreSQL; nothing on SQLite).
    ValidateConstraint {
        table: String,
        name: String,
    },
    /// PostgreSQL only; SQLite rebuilds.
    AddForeignKey(ForeignKeyDef),
    /// PostgreSQL only; SQLite rebuilds.
    RemoveForeignKey(ForeignKeyDef),
    /// PostgreSQL only; SQLite rebuilds.
    AddCheck {
        table: String,
        check: CheckDef,
    },
    /// PostgreSQL only; SQLite rebuilds.
    RemoveCheck {
        table: String,
        check: CheckDef,
    },
    /// `VALIDATE CONSTRAINT` of a check added `NOT VALID`; PostgreSQL only.
    ValidateCheck {
        table: String,
        name: String,
    },
    CreateEnum {
        name: String,
        values: Vec<String>,
    },
    DropEnum {
        name: String,
        /// `DROP TYPE IF EXISTS`.
        if_exists: bool,
    },
    /// `CREATE TYPE .. AS (field type, ..)`, a composite type (PostgreSQL only).
    CreateType {
        name: String,
        fields: Vec<(String, ColType)>,
    },
    DropType {
        name: String,
    },
    /// `CREATE TYPE .. AS RANGE (subtype = ..)`, a range over a user-chosen subtype
    /// (PostgreSQL only). Dropped with `DropType`.
    CreateRangeType {
        name: String,
        subtype: ColType,
        /// The `subtype_diff` function, which lets GiST indexes split the range well.
        subtype_diff: Option<String>,
        /// The `collation` a text subtype compares under.
        collation: Option<String>,
    },
    /// `CREATE DOMAIN name AS base`, a constrained alias of a base type (PostgreSQL only).
    CreateDomain {
        name: String,
        base: ColType,
    },
    DropDomain {
        name: String,
    },
    AddEnumValue {
        name: String,
        value: String,
    },
    /// `CREATE EXTENSION IF NOT EXISTS` (PostgreSQL only).
    EnableExtension {
        name: String,
    },
    /// `DROP EXTENSION IF EXISTS`, with `CASCADE` when `cascade` (PostgreSQL only).
    DisableExtension {
        name: String,
        cascade: bool,
    },
    /// `CREATE SCHEMA [IF NOT EXISTS]` (PostgreSQL only); `force` first drops it
    /// (`DROP SCHEMA IF EXISTS .. CASCADE`). `force` and `if_not_exists` are exclusive.
    CreateSchema {
        name: String,
        if_not_exists: bool,
        force: bool,
    },
    /// `DROP SCHEMA [IF EXISTS] .. CASCADE` (PostgreSQL only).
    DropSchema {
        name: String,
        if_exists: bool,
    },
    /// `ALTER SCHEMA .. RENAME TO ..` (PostgreSQL only).
    RenameSchema {
        from: String,
        to: String,
    },
    /// `CREATE VIRTUAL TABLE name USING module(args)` (SQLite only).
    CreateVirtualTable {
        name: String,
        module: String,
        args: Vec<String>,
    },
    /// `DROP TABLE name` of a virtual table (SQLite only).
    DropVirtualTable {
        name: String,
    },
    /// `ALTER TYPE .. RENAME TO ..` (PostgreSQL; nothing on SQLite).
    RenameEnum {
        from: String,
        to: String,
    },
    /// `ALTER TYPE .. RENAME VALUE .. TO ..` (PostgreSQL; nothing on SQLite).
    RenameEnumValue {
        name: String,
        from: String,
        to: String,
    },
    CreateView {
        name: String,
        sql: String,
    },
    DropView {
        name: String,
    },
    Execute(String),
    /// A Rust data step (`Schema::run`); `id` names it in the owning `Op`. It renders no SQL.
    Data {
        id: u64,
    },
    /// SQLite: create `<table>__new`, copy, drop, rename, recreate indexes.
    Rebuild {
        def: TableDef,
        indexes: Vec<IndexDef>,
        /// Columns copied by name from the old table.
        copy: Vec<String>,
    },
}

// Typed `CREATE DATABASE` options (D1368): Rails' `create_database(name, options)` keys
// as a builder instead of a raw option string.

/// The `LOCALE_PROVIDER` of a new PostgreSQL database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleProvider {
    /// `libc`.
    Libc,
    /// `icu`.
    Icu,
    /// `builtin` (PostgreSQL 17).
    Builtin,
}

impl LocaleProvider {
    pub(crate) const fn sql(self) -> &'static str {
        match self {
            Self::Libc => "libc",
            Self::Icu => "icu",
            Self::Builtin => "builtin",
        }
    }
}

/// Options for [`Db::create_database_with`](crate::Db::create_database_with). SQLite has
/// nothing to configure and ignores them. The default encoding is `utf8`, as in Rails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateDatabase {
    pub(crate) owner: Option<String>,
    pub(crate) template: Option<String>,
    pub(crate) encoding: String,
    pub(crate) locale_provider: Option<LocaleProvider>,
    pub(crate) locale: Option<String>,
    pub(crate) collation: Option<String>,
    pub(crate) ctype: Option<String>,
    pub(crate) tablespace: Option<String>,
    pub(crate) connection_limit: Option<i32>,
}

impl Default for CreateDatabase {
    fn default() -> Self {
        Self {
            owner: None,
            template: None,
            encoding: "utf8".to_owned(),
            locale_provider: None,
            locale: None,
            collation: None,
            ctype: None,
            tablespace: None,
            connection_limit: None,
        }
    }
}

impl CreateDatabase {
    /// The defaults: `ENCODING = 'utf8'` and nothing else.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `OWNER = "role"`.
    #[must_use]
    pub fn owner(mut self, role: impl Into<String>) -> Self {
        self.owner = Some(role.into());
        self
    }

    /// `TEMPLATE = "name"`.
    #[must_use]
    pub fn template(mut self, name: impl Into<String>) -> Self {
        self.template = Some(name.into());
        self
    }

    /// `ENCODING = '..'`.
    #[must_use]
    pub fn encoding(mut self, encoding: impl Into<String>) -> Self {
        self.encoding = encoding.into();
        self
    }

    /// `LOCALE_PROVIDER = '..'`.
    #[must_use]
    pub const fn locale_provider(mut self, provider: LocaleProvider) -> Self {
        self.locale_provider = Some(provider);
        self
    }

    /// `LOCALE = '..'`.
    #[must_use]
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// `LC_COLLATE = '..'`.
    #[must_use]
    pub fn collation(mut self, collation: impl Into<String>) -> Self {
        self.collation = Some(collation.into());
        self
    }

    /// `LC_CTYPE = '..'`.
    #[must_use]
    pub fn ctype(mut self, ctype: impl Into<String>) -> Self {
        self.ctype = Some(ctype.into());
        self
    }

    /// `TABLESPACE = "name"`.
    #[must_use]
    pub fn tablespace(mut self, name: impl Into<String>) -> Self {
        self.tablespace = Some(name.into());
        self
    }

    /// `CONNECTION LIMIT = n`.
    #[must_use]
    pub const fn connection_limit(mut self, limit: i32) -> Self {
        self.connection_limit = Some(limit);
        self
    }
}
