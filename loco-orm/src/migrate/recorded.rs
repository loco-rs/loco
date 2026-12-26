//! Recorded operations with their arguments: what
//! `Schema::recorded()` returns, so a test can assert that an operation — or its
//! inverse — maps to a specific schema operation with specific arguments.

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, FkAction, ForeignKeyDef, IndexDef, TableDef,
};
use crate::pg::PgKind;
use crate::types::Value;

use super::schema::{Collation, DefaultValue, OnDelete};

/// A column's logical type as the migration named it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnType {
    /// `boolean` (Rails `t.boolean`).
    Boolean,
    /// `smallint`, a Rust `i16` (Rails `t.integer limit: 2`).
    SmallInteger,
    /// `integer`, a Rust `i32` (Rails `t.integer`).
    Integer,
    /// `bigint`, a Rust `i64` (Rails `t.bigint`); also a join table's key columns.
    BigInteger,
    /// Rails `t.float`: `double precision` on PostgreSQL, `float` on SQLite.
    Float,
    /// `real` (4 bytes), a Rust `f32` column.
    Real,
    /// `double precision` on PostgreSQL, `double` on SQLite.
    Double,
    /// `numeric(precision, scale)`; `None` is unconstrained.
    Decimal(Option<(u32, u32)>),
    /// `varchar(limit)` (Rails `:string`, `t.string`); `None` is unbounded. Named
    /// `Varchar`, not `String`: a public `String` variant would make rustc spell
    /// `std::string::String` in full in every diagnostic of the crate.
    Varchar(Option<u32>),
    /// `char(n)`: fixed length `n`.
    Char(u32),
    /// `text` (Rails `t.text`).
    Text,
    /// `bytea` on PostgreSQL, `blob` on SQLite (Rails `t.binary`).
    Binary,
    /// `date` (Rails `t.date`).
    Date,
    /// `time` of day (Rails `t.time`).
    Time,
    /// A timestamp with time zone: `timestamp with time zone` on PostgreSQL, `datetime(6)` on SQLite.
    Timestamp,
    /// A timestamp without time zone (Rails `t.datetime`): `timestamp(6)` / SQLite `datetime(6)`.
    DateTime,
    /// `uuid` on PostgreSQL, `char(36)` on SQLite.
    Uuid,
    /// `json` (Rails `t.json`).
    Json,
    /// `jsonb` on PostgreSQL (Rails `t.jsonb`), `json` on SQLite.
    Jsonb,
    /// PostgreSQL `xml` (Rails `t.xml`); unsupported on SQLite.
    Xml,
    /// `varchar` limited to these values by `CHECK (col IN (..))`.
    EnumText(Vec<String>),
    /// `smallint` limited to these values by `CHECK (col IN (..))`.
    EnumInt(Vec<i16>),
    /// A PostgreSQL enum type made by `create_enum`, by type name; `varchar` + `CHECK` on SQLite.
    EnumNative(String),
    /// A PostgreSQL array of the element type (Rails `array: true`); unsupported on SQLite.
    Array(Box<Self>),
    /// A PostgreSQL value type, by its SQL name.
    Pg(&'static str),
    /// `bit(n)` / `bit varying(n)`.
    Bits {
        /// `true` is `bit varying(n)`, `false` the fixed-length `bit(n)`.
        varying: bool,
        /// The bit count `n`; `None` writes the type without a length.
        length: Option<u32>,
    },
}

impl ColumnType {
    fn of(ty: &ColType) -> Self {
        match ty {
            ColType::Boolean
            | ColType::SmallInt
            | ColType::Integer
            | ColType::BigInt
            | ColType::JoinKey
            | ColType::Float
            | ColType::Real
            | ColType::Double
            | ColType::Decimal(_) => Self::of_number(ty),
            ColType::String(_)
            | ColType::Char(_)
            | ColType::Text
            | ColType::Binary
            | ColType::Date
            | ColType::Time
            | ColType::Timestamp
            | ColType::DateTime
            | ColType::Uuid
            | ColType::Xml
            | ColType::Json
            | ColType::Jsonb => Self::of_text(ty),
            ColType::EnumText(v) => Self::EnumText(v.clone()),
            ColType::EnumInt(v) => Self::EnumInt(v.clone()),
            ColType::EnumNative { type_name, .. } => Self::EnumNative(type_name.clone()),
            ColType::Array(e) => Self::Array(Box::new(Self::of(e))),
            // The name as it was given, not as SQL.
            ColType::Pg(
                PgKind::Composite(name)
                | PgKind::CustomRange(name)
                | PgKind::CustomMultirange(name),
            ) => Self::Pg(name),
            ColType::Pg(kind) => Self::Pg(kind.cast()),
            ColType::Bits { varying, length } => Self::Bits {
                varying: *varying,
                length: *length,
            },
            // Only a live-reflected SQLite table has one; no migration records it.
            ColType::Raw(_) => Self::Text,
        }
    }

    /// `of` for the boolean and numeric types.
    const fn of_number(ty: &ColType) -> Self {
        match ty {
            ColType::Boolean => Self::Boolean,
            ColType::SmallInt => Self::SmallInteger,
            ColType::Integer => Self::Integer,
            ColType::BigInt | ColType::JoinKey => Self::BigInteger,
            ColType::Float => Self::Float,
            ColType::Real => Self::Real,
            ColType::Double => Self::Double,
            ColType::Decimal(p) => Self::Decimal(*p),
            // reason: `of` routes only the types above here.
            _ => Self::Text,
        }
    }

    /// `of` for the string, binary, time and document types.
    const fn of_text(ty: &ColType) -> Self {
        match ty {
            ColType::String(n) => Self::Varchar(*n),
            ColType::Char(n) => Self::Char(*n),
            ColType::Binary => Self::Binary,
            ColType::Date => Self::Date,
            ColType::Time => Self::Time,
            ColType::Timestamp => Self::Timestamp,
            ColType::DateTime => Self::DateTime,
            ColType::Uuid => Self::Uuid,
            ColType::Xml => Self::Xml,
            ColType::Json => Self::Json,
            ColType::Jsonb => Self::Jsonb,
            // reason: `of` routes only the types above here.
            _ => Self::Text,
        }
    }
}

/// A column and its options.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)]
pub struct ColumnSpec {
    /// The column name, as `t.column` / `add_column` gave it.
    pub name: String,
    /// The column's logical type, as the migration named it.
    pub ty: ColumnType,
    /// `true` accepts NULL (Rails `null: true`); Loco columns are NOT NULL unless `null()` is given.
    pub null: bool,
    /// The column default (Rails `default:`): a value, SQL, or none.
    pub default: DefaultValue,
    /// `PRIMARY KEY` on this column (Rails `primary_key: true`).
    pub primary_key: bool,
    /// A column `UNIQUE` constraint (`unique()`).
    pub unique: bool,
    /// The column collation (Rails `collation:`); `None` is the database's default.
    pub collation: Option<Collation>,
    /// The column's own `CHECK` SQL (`check(..)`); enum checks derived from the type are not here.
    pub check: Option<String>,
    /// The column comment (Rails `comment:`; PostgreSQL); `Some("")` removes one in `change_column`.
    pub comment: Option<String>,
    /// A generated column's SQL expression (Rails `t.virtual as:`); `None` is an ordinary column.
    pub generated: Option<String>,
    /// With `generated`: computed on read (`VIRTUAL`, Rails `stored: false`) rather than `STORED`.
    pub generated_virtual: bool,
}

impl ColumnSpec {
    pub(crate) fn of(def: &ColumnDef) -> Self {
        Self {
            name: def.name.clone(),
            ty: ColumnType::of(&def.ty),
            null: def.null,
            default: DefaultValue(def.default.clone()),
            primary_key: def.primary_key,
            unique: def.unique,
            collation: def.collation.as_ref().map(|c| match c {
                CollationDef::Binary => Collation::Binary,
                CollationDef::NoCase => Collation::NoCase,
                CollationDef::Named(n) => Collation::Named(n.clone()),
            }),
            check: def.check.clone(),
            comment: def.comment.clone(),
            generated: def.generated.clone(),
            generated_virtual: def.generated_virtual,
        }
    }
}

/// An index and its options.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)]
pub struct IndexSpec {
    /// The indexed table (Rails `add_index` first argument).
    pub table: String,
    /// The index name: `index_<table>_on_<columns>` unless `name(..)` gave one.
    pub name: String,
    /// The indexed columns, in key order (Rails `add_index` column list).
    pub columns: Vec<String>,
    /// An expression index's SQL (e.g. `lower(email)`), indexed in place of `columns`.
    pub expression: Option<String>,
    /// A `UNIQUE` index (Rails `unique: true`).
    pub unique: bool,
    /// A partial index's `WHERE` predicate (Rails `where:`); `None` indexes every row.
    pub where_: Option<String>,
    /// `NULLS NOT DISTINCT` (Rails `nulls_not_distinct: true`; PostgreSQL 15+).
    pub nulls_not_distinct: bool,
    /// `CREATE INDEX CONCURRENTLY` (Rails `algorithm: :concurrently`; PostgreSQL).
    pub concurrently: bool,
    /// The index method (Rails `using:`, e.g. `gin`; PostgreSQL); `None` is the database's default.
    pub using: Option<String>,
    /// `INCLUDE (..)` columns.
    pub include: Vec<String>,
    /// Columns sorted `DESC`.
    pub desc: Vec<String>,
    /// Per-column prefix lengths (recorded; MySQL-only, so not rendered).
    pub lengths: Vec<(String, u32)>,
    /// `remove_index(..).if_exists()`: skipped when the table has no such index.
    pub if_exists: bool,
    /// `comment(..)`.
    pub comment: Option<String>,
}

impl IndexSpec {
    pub(crate) fn of(def: &IndexDef) -> Self {
        Self {
            table: def.table.clone(),
            name: def.name.clone(),
            columns: def.columns.clone(),
            expression: def.expression.clone(),
            unique: def.unique,
            where_: def.where_.clone(),
            nulls_not_distinct: def.nulls_not_distinct,
            concurrently: def.concurrently,
            using: def.using.clone(),
            include: def.include.clone(),
            desc: def.desc.clone(),
            lengths: def.lengths.clone(),
            if_exists: def.if_exists,
            comment: def.comment.clone(),
        }
    }
}

const fn on_delete(action: FkAction) -> OnDelete {
    match action {
        FkAction::Restrict => OnDelete::Restrict,
        FkAction::Cascade => OnDelete::Cascade,
        FkAction::SetNull => OnDelete::SetNull,
        FkAction::NoAction => OnDelete::NoAction,
        FkAction::SetDefault => OnDelete::SetDefault,
    }
}

/// A foreign key and its options.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)]
pub struct ForeignKeySpec {
    /// The table holding the referencing columns (Rails `from_table`).
    pub table: String,
    /// The constraint name: `fk_rails_<hash>` unless one was given (Rails `name:`).
    pub name: String,
    /// The referencing columns (Rails `column:`).
    pub columns: Vec<String>,
    /// The referenced table (Rails `to_table`).
    pub ref_table: String,
    /// The referenced columns (Rails `primary_key:`).
    pub ref_columns: Vec<String>,
    /// The `ON DELETE` action (Rails `on_delete:`); `None` writes no clause.
    pub on_delete: Option<OnDelete>,
    /// The `ON UPDATE` action (Rails `on_update:`); `None` writes no clause.
    pub on_update: Option<OnDelete>,
    /// `DEFERRABLE`, `INITIALLY DEFERRED` unless `initially_immediate`.
    pub deferrable: bool,
    /// With `deferrable`: `INITIALLY IMMEDIATE` (Rails `deferrable: :immediate`).
    pub initially_immediate: bool,
    /// `false` is PostgreSQL's `NOT VALID` (Rails `validate: false`).
    pub validate: bool,
    /// `if_not_exists()` adding, `if_exists()` removing: skipped when there is
    /// already one (adding) or none (removing).
    pub if_exists: bool,
}

impl ForeignKeySpec {
    pub(crate) fn of(def: &ForeignKeyDef) -> Self {
        Self {
            table: def.table.clone(),
            name: def.name.clone(),
            columns: def.columns.clone(),
            ref_table: def.ref_table.clone(),
            ref_columns: def.ref_columns.clone(),
            on_delete: def.on_delete.map(on_delete),
            on_update: def.on_update.map(on_delete),
            deferrable: def.deferrable,
            initially_immediate: def.deferrable && def.immediate,
            validate: def.validate,
            if_exists: def.if_exists,
        }
    }
}

/// A named table check.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CheckSpec {
    /// The constraint name (Rails `check_constraint .., name:`).
    pub name: String,
    /// The check's SQL expression.
    pub sql: String,
}

pub use crate::ast::ddl::Deferral;

/// A `UNIQUE` constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UniqueSpec {
    /// The constrained table (Rails `add_unique_constraint` first argument).
    pub table: String,
    /// Rails' `uniq_rails_<hash>` unless `name(..)` was given.
    pub name: String,
    /// `true` when `name(..)` set the name; `false` when it is the derived `uniq_rails_` one.
    pub name_given: bool,
    /// The constrained columns, in key order.
    pub columns: Vec<String>,
    /// `UNIQUE USING INDEX`: an existing unique index promoted to the constraint (Rails `using_index:`).
    pub using_index: Option<String>,
    /// `NULLS NOT DISTINCT` (Rails `nulls_not_distinct: true`; PostgreSQL 15+).
    pub nulls_not_distinct: bool,
    /// `DEFERRABLE INITIALLY IMMEDIATE` / `DEFERRED` (Rails `deferrable:`); `None` is not deferrable.
    pub deferrable: Option<Deferral>,
}

/// An exclusion constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExclusionSpec {
    /// The constrained table (Rails `add_exclusion_constraint` first argument).
    pub table: String,
    /// Rails' `excl_rails_<hash>` unless `name(..)` was given.
    pub name: String,
    /// `true` when `name(..)` set the name; `false` when it is the derived `excl_rails_` one.
    pub name_given: bool,
    /// The `EXCLUDE` element list, e.g. `daterange(start_date, end_date) WITH &&`.
    pub expression: String,
    /// The index method after `EXCLUDE USING` (Rails `using:`, e.g. `gist`); `None` writes none.
    pub using: Option<String>,
    /// The `WHERE` predicate limiting the constraint (Rails `where:`).
    pub where_: Option<String>,
    /// `DEFERRABLE INITIALLY IMMEDIATE` / `DEFERRED` (Rails `deferrable:`); `None` is not deferrable.
    pub deferrable: Option<Deferral>,
}

/// A table: columns, composite key, foreign keys, checks and indexes.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TableSpec {
    /// The table name, as `create_table` gave it.
    pub name: String,
    /// The table's columns, in the order defined.
    pub columns: Vec<ColumnSpec>,
    /// A composite primary key (Rails `primary_key: [..]`); empty when a column carries `primary_key`.
    pub primary_key: Vec<String>,
    /// The foreign keys created with the table (`t.foreign_key`, references).
    pub foreign_keys: Vec<ForeignKeySpec>,
    /// The named table checks (Rails `t.check_constraint`).
    pub checks: Vec<CheckSpec>,
    /// The indexes created with the table (`t.index`, a column's `index()`, references).
    pub indexes: Vec<IndexSpec>,
    /// `create_table(.., if_not_exists: true)`.
    pub if_not_exists: bool,
    /// `create_table(.., comment: "..")`.
    pub comment: Option<String>,
}

impl TableSpec {
    pub(crate) fn of(def: &TableDef, indexes: &[IndexDef]) -> Self {
        Self {
            name: def.name.clone(),
            columns: def.columns.iter().map(ColumnSpec::of).collect(),
            primary_key: def.primary_key.clone(),
            foreign_keys: def.foreign_keys.iter().map(ForeignKeySpec::of).collect(),
            checks: def
                .checks
                .iter()
                .map(|c: &CheckDef| CheckSpec {
                    name: c.name.clone(),
                    sql: c.sql.clone(),
                })
                .collect(),
            indexes: indexes.iter().map(IndexSpec::of).collect(),
            if_not_exists: false,
            comment: None,
        }
    }

    /// The column called `name`.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<&ColumnSpec> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// A reference: its column, index (unless `index(false)`) and foreign key (unless
/// `foreign_key(false)`).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ReferenceSpec {
    /// The table that gets the `<name>_id` column.
    pub table: String,
    /// The reference column, `<name>_id`.
    pub column: ColumnSpec,
    /// The referenced table (its `id` is what `<name>_id` points at).
    pub ref_table: String,
    /// The column's index; `None` with `index(false)`.
    pub index: Option<IndexSpec>,
    /// The foreign key; `None` with `foreign_key(false)`.
    pub foreign_key: Option<ForeignKeySpec>,
    /// `if_not_exists: true` adding, `if_exists: true` removing.
    pub if_exists: bool,
}

/// A join table: the two tables as given, the `table_name(..)` override, and the
/// table it creates (its two reference columns first).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct JoinTableSpec {
    /// The two tables as passed to `create_join_table`.
    pub tables: [String; 2],
    /// The `table_name(..)` override (Rails `table_name:`); `None` uses the derived name.
    pub table_name: Option<String>,
    /// The table it creates, its two reference columns first.
    pub table: TableSpec,
}

/// `created_at` and `updated_at` added to (or removed from) an existing table.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TimestampsSpec {
    /// The table `add_timestamps` / `remove_timestamps` changes.
    pub table: String,
    /// The `created_at` column.
    pub created_at: ColumnSpec,
    /// The `updated_at` column.
    pub updated_at: ColumnSpec,
}

/// A polymorphic reference: `<name>_type`, `<name>_id` and (unless `index(false)`)
/// an index on both.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct MorphSpec {
    /// The table that gets the `<name>_type` and `<name>_id` columns.
    pub table: String,
    /// The polymorphic name: the prefix of `<name>_type` and `<name>_id`.
    pub name: String,
    /// The `<name>_type` column.
    pub type_column: ColumnSpec,
    /// The `<name>_id` column.
    pub id_column: ColumnSpec,
    /// The index on `<name>_type` and `<name>_id`; `None` with `index(false)`.
    pub index: Option<IndexSpec>,
}

/// One recorded operation with its arguments. An inverted operation is recorded as
/// the operation it becomes (`rename_table(a, b)` inverts to `RenameTable { from: b,
/// to: a }`); an operation with no inverse becomes `Irreversible`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RecordedOp {
    /// `create_table`: the table with its columns, keys, checks and indexes.
    CreateTable(TableSpec),
    /// `definition` is given by `drop_table_with`.
    DropTable {
        /// The dropped table's name.
        name: String,
        /// The table's definition (`drop_table_with`, or an inverted `create_table`); `None` otherwise.
        definition: Option<TableSpec>,
        /// `drop_table(.., if_exists: true)`.
        if_exists: bool,
    },
    /// `create_table(name, as: query)`; `sql` is the query as PostgreSQL reads it (SQLite's
    /// text when only SQLite has one).
    CreateTableAs {
        /// The created table's name.
        name: String,
        /// The `AS` query's SQL.
        sql: String,
    },
    /// `rename_table(from, to)`; the inverse swaps the names.
    RenameTable {
        /// The table's current name.
        from: String,
        /// The table's new name.
        to: String,
    },
    /// `add_column`, with the index the column's `index()` asks for.
    AddColumn {
        /// The table the column is added to (Rails `add_column` first argument).
        table: String,
        /// The added column with its options (type, `null`, `default`, ..).
        column: ColumnSpec,
        /// The column's index (`index()`); `None` without one.
        index: Option<IndexSpec>,
        /// `add_column(.., if_not_exists: true)`.
        if_not_exists: bool,
    },
    /// `column` is given by `remove_column_with` (or by inverting `add_column`).
    RemoveColumn {
        /// The table the column is removed from (Rails `remove_column` first argument).
        table: String,
        /// The removed column's name.
        name: String,
        /// The column's definition (`remove_column_with`, or an inverted `add_column`); `None` otherwise.
        column: Option<ColumnSpec>,
        /// The column's own index, removed before it; `None` when none was declared.
        index: Option<IndexSpec>,
        /// `remove_column(.., if_exists: true)`.
        if_exists: bool,
    },
    /// `remove_columns`: the inverse, `AddColumns`, needs the definition.
    RemoveColumns {
        /// The table the columns are taken from.
        table: String,
        /// The columns' names, in the order given.
        names: Vec<String>,
        /// The columns as they were, for the inverse; `None` when none was given.
        columns: Option<Vec<ColumnSpec>>,
    },
    /// The inverse of `remove_columns` with a definition.
    AddColumns {
        /// The table the columns are added to.
        table: String,
        /// The columns added.
        columns: Vec<ColumnSpec>,
    },
    /// `rename_column(table, from, to)`; the inverse swaps the names.
    RenameColumn {
        /// The table holding the column (Rails `rename_column` first argument).
        table: String,
        /// The column's current name.
        from: String,
        /// The column's new name.
        to: String,
    },
    /// `rename_index`; the inverse swaps the names.
    RenameIndex {
        /// The table holding the index (Rails `rename_index` first argument).
        table: String,
        /// The index's current name.
        from: String,
        /// The index's new name.
        to: String,
    },
    /// `from` is the previous definition, when given.
    ChangeColumn {
        /// The table holding the changed column (Rails `change_column` first argument).
        table: String,
        /// The column's new definition (type and options) that `change_column` applies.
        column: ColumnSpec,
        /// The definition before the change, from `.from(|c| …)`; `None` leaves the change irreversible.
        from: Option<ColumnSpec>,
    },
    /// `change_column_null`: add or drop `NOT NULL`; the inverse flips `null`.
    ChangeNull {
        /// The table that holds the column.
        table: String,
        /// The column whose `NOT NULL` changes.
        column: String,
        /// `true` allows NULL (drops `NOT NULL`); `false` adds `NOT NULL`.
        null: bool,
        /// From `.backfill(value)`: what NULL rows are set to before `NOT NULL` is added.
        backfill: Option<Value>,
    },
    /// `from` is the previous default, when given (`change_column_default_to` does not).
    ChangeDefault {
        /// The table that holds the column.
        table: String,
        /// The column whose default changes.
        column: String,
        /// The default before the change; `None` (from `change_column_default_to`) makes it irreversible.
        from: Option<DefaultValue>,
        /// The default after the change.
        to: DefaultValue,
    },
    /// `add_index`: the definition of the index it creates.
    AddIndex(IndexSpec),
    /// `remove_index`: the definition of the index it drops.
    RemoveIndex(IndexSpec),
    /// `add_foreign_key`: the foreign key constraint it adds.
    AddForeignKey(ForeignKeySpec),
    /// `remove_foreign_key`: the foreign key constraint it drops.
    RemoveForeignKey(ForeignKeySpec),
    /// `validate_foreign_key`: no inverse.
    ValidateForeignKey(ForeignKeySpec),
    /// `validate_constraint`: no inverse.
    ValidateConstraint {
        /// The table that holds the constraint.
        table: String,
        /// The constraint's name, as given to `validate_constraint`.
        name: String,
    },
    /// `remove_constraint`: a constraint of any kind by its name; no inverse.
    RemoveConstraint {
        /// The table that holds the constraint.
        table: String,
        /// The constraint's name.
        name: String,
    },
    /// `add_reference`: the reference column (`t.references`) with its index and foreign key options.
    AddReference(ReferenceSpec),
    /// `remove_reference`: the definition of the reference column it drops.
    RemoveReference(ReferenceSpec),
    /// `create_join_table`: the two-key table behind a `has_and_belongs_to_many` association.
    CreateJoinTable(JoinTableSpec),
    /// `drop_join_table`: the join table it drops, by the same definition.
    DropJoinTable(JoinTableSpec),
    /// `add_timestamps`: the `created_at` / `updated_at` columns added to an existing table.
    AddTimestamps(TimestampsSpec),
    /// `remove_timestamps`: drops the `created_at` / `updated_at` columns.
    RemoveTimestamps(TimestampsSpec),
    /// `add_morph`: a polymorphic reference, `<name>_type` and `<name>_id` plus their index.
    AddMorph(MorphSpec),
    /// `remove_morph`: drops a polymorphic reference's `<name>_type`, `<name>_id` and index.
    RemoveMorph(MorphSpec),
    /// `change_table(table, bulk: true) { .. }`: the operations of the block, which run as
    /// one statement where the database allows.
    ChangeTable {
        /// The table the block changes.
        table: String,
        /// The operations recorded inside the block, in order.
        ops: Vec<Self>,
    },
    /// `change_table_comment`: `from` and `to` (`None` is no comment).
    ChangeTableComment {
        /// The table whose comment changes.
        table: String,
        /// The comment before the change; `None` is no comment.
        from: Option<String>,
        /// The comment after the change; `None` removes it.
        to: Option<String>,
    },
    /// `change_column_comment`.
    ChangeColumnComment {
        /// The table that holds the column.
        table: String,
        /// The column whose comment changes.
        column: String,
        /// The comment before the change; `None` is no comment.
        from: Option<String>,
        /// The comment after the change; `None` removes it.
        to: Option<String>,
    },
    /// `add_unique_constraint` (PostgreSQL): a named `UNIQUE` constraint rather than an index.
    AddUniqueConstraint(UniqueSpec),
    /// `remove_unique_constraint`: the unique constraint it drops.
    RemoveUniqueConstraint(UniqueSpec),
    /// `add_exclusion_constraint` (PostgreSQL): an `EXCLUDE USING ..` constraint.
    AddExclusionConstraint(ExclusionSpec),
    /// `remove_exclusion_constraint`: the exclusion constraint it drops.
    RemoveExclusionConstraint(ExclusionSpec),
    /// `add_check_constraint`: a named `CHECK`; the inverse is `remove_check_constraint`.
    AddCheck {
        /// The table the check is on.
        table: String,
        /// The check's name, as passed to `add_check_constraint`.
        name: String,
        /// The check's boolean SQL expression.
        sql: String,
        /// `add_check_constraint(.., if_not_exists: true)`.
        if_not_exists: bool,
    },
    /// `remove_check_constraint`; the inverse is `add_check_constraint`.
    RemoveCheck {
        /// The table the check is on.
        table: String,
        /// The check's name, as passed to `remove_check_constraint`.
        name: String,
        /// The check's SQL expression, given so the inverse can add it back.
        sql: String,
        /// `remove_check_constraint(.., if_exists: true)`.
        if_exists: bool,
    },
    /// `validate_check_constraint`: no inverse.
    ValidateCheck {
        /// The table the check is on.
        table: String,
        /// The name of the check that was added `NOT VALID`.
        name: String,
    },
    /// `create_enum` (PostgreSQL `CREATE TYPE .. AS ENUM`; nothing on SQLite); inverse `drop_enum`.
    CreateEnum {
        /// The enum type's name.
        name: String,
        /// The enum's values, in order.
        values: Vec<String>,
    },
    /// `drop_enum`; the values are given so the inverse can create it again.
    DropEnum {
        /// The enum type's name.
        name: String,
        /// The enum's values, for the inverse `create_enum`.
        values: Vec<String>,
    },
    /// `create_type` (PostgreSQL composite, `CREATE TYPE .. AS (..)`); inverse `drop_type`.
    CreateType {
        /// The composite type's name.
        name: String,
        /// The composite's fields: name and column type, in order.
        fields: Vec<(String, ColType)>,
    },
    /// `drop_type`; the fields are given so the inverse can create it again.
    DropType {
        /// The composite type's name.
        name: String,
        /// The composite's fields, for the inverse `create_type`.
        fields: Vec<(String, ColType)>,
    },
    /// `create_range_type` (PostgreSQL `CREATE TYPE .. AS RANGE`); inverse `drop_range_type`.
    CreateRangeType {
        /// The range type's name.
        name: String,
        /// The element type the range is over (`subtype = ..`).
        subtype: ColType,
        /// `subtype_diff = ..`: the difference function `GiST` indexes use; `None` leaves it out.
        subtype_diff: Option<String>,
        /// `collation = ..` for a text subtype; `None` leaves it out.
        collation: Option<String>,
    },
    /// `drop_range_type`; the definition is given so the inverse can create it again.
    DropRangeType {
        /// The range type's name.
        name: String,
        /// The element type the range is over.
        subtype: ColType,
        /// The `subtype_diff` function it was created with, if any.
        subtype_diff: Option<String>,
        /// The collation it was created with, if any.
        collation: Option<String>,
    },
    /// `create_domain` (PostgreSQL `CREATE DOMAIN name AS base`); inverse `drop_domain`.
    CreateDomain {
        /// The domain's name.
        name: String,
        /// The domain's base type.
        base: ColType,
    },
    /// `drop_domain`; the base type is given so the inverse can create it again.
    DropDomain {
        /// The domain's name.
        name: String,
        /// The domain's base type, for the inverse `create_domain`.
        base: ColType,
    },
    /// `add_enum_value` (PostgreSQL `ALTER TYPE .. ADD VALUE`): irreversible.
    AddEnumValue {
        /// The enum type's name.
        name: String,
        /// The value added.
        value: String,
        /// The value it is put before (`before:`).
        before: Option<String>,
        /// The value it is put after (`after:`).
        after: Option<String>,
        /// Do nothing when the type has the value (`if_not_exists: true`).
        if_not_exists: bool,
    },
    /// `enable_extension`; the inverse is `disable_extension`.
    EnableExtension {
        /// The extension's name (`CREATE EXTENSION IF NOT EXISTS name`).
        name: String,
    },
    /// `disable_extension` (`cascade` is Rails' `force: :cascade`); the inverse is
    /// `enable_extension`.
    DisableExtension {
        /// The extension's name.
        name: String,
        /// `DROP EXTENSION .. CASCADE` (Rails `force: :cascade`): also drops objects that depend on it.
        cascade: bool,
    },
    /// `create_schema`; the inverse is `drop_schema`.
    CreateSchema {
        /// The schema's name.
        name: String,
        /// `CREATE SCHEMA IF NOT EXISTS` (Rails `if_not_exists: true`).
        if_not_exists: bool,
        /// Rails `force: true`: `DROP SCHEMA IF EXISTS .. CASCADE` first; exclusive with `if_not_exists`.
        force: bool,
    },
    /// `drop_schema`; the inverse is `create_schema`.
    DropSchema {
        /// The schema's name.
        name: String,
        /// `DROP SCHEMA IF EXISTS` (Rails `if_exists: true`).
        if_exists: bool,
    },
    /// `rename_schema`; the inverse renames back.
    RenameSchema {
        /// The schema's current name.
        from: String,
        /// The schema's new name.
        to: String,
    },
    /// `create_virtual_table`; the inverse is `drop_virtual_table` with the definition.
    CreateVirtualTable {
        /// The virtual table's name.
        name: String,
        /// The SQLite module, as raw SQL text (e.g. `fts5`).
        module: String,
        /// The module's arguments as SQLite reads them (`"content"`, `"meta UNINDEXED"`).
        values: Vec<String>,
    },
    /// `drop_virtual_table`; `definition` (module and values) is given by
    /// `drop_virtual_table_with`, and without it there is no inverse.
    DropVirtualTable {
        /// The virtual table's name.
        name: String,
        /// The module and its arguments, from `drop_virtual_table_with`; `None` has no inverse.
        definition: Option<(String, Vec<String>)>,
    },
    /// `rename_enum`; the inverse swaps the names.
    RenameEnum {
        /// The enum type's current name.
        from: String,
        /// The enum type's new name.
        to: String,
    },
    /// `rename_enum_value`; the inverse swaps `from` and `to`.
    RenameEnumValue {
        /// The enum type that holds the value.
        name: String,
        /// The value's current name.
        from: String,
        /// The value's new name.
        to: String,
    },
    /// `create_view` (`CREATE VIEW name AS sql`); inverse `drop_view`.
    CreateView {
        /// The view's name.
        name: String,
        /// The view's `SELECT` query.
        sql: String,
    },
    /// `drop_view`; the SQL is given so the inverse can create it again.
    DropView {
        /// The view's name.
        name: String,
        /// The view's query, for the inverse `create_view`.
        sql: String,
    },
    /// `down` is given by `execute_with_down`.
    Execute {
        /// The raw SQL run going up.
        sql: String,
        /// The SQL that undoes it, from `execute_with_down`; `None` (plain `execute`) is irreversible.
        down: Option<String>,
    },
    /// `run(|db| ..)` / `run_with_down(up, down)`: a Rust data step. `label` names the up
    /// closure; `down` names the down closure when there is one.
    Data {
        /// The up closure's name (its Rust type name).
        label: String,
        /// The down closure's name, from `run_with_down`; `None` (plain `run`) is irreversible.
        down: Option<String>,
    },
    /// The inverse of an operation that has none; running it fails with
    /// `Error::Irreversible` before any statement.
    Irreversible(Box<Self>),
    /// `say`: writes a message; its inverse is itself.
    Say {
        /// The text written.
        message: String,
        /// Written as `   -> message` instead of `-- message`.
        subitem: bool,
    },
    /// One end of a `say_with_time` block: the message, or the time the block took. Each is
    /// the inverse of the other.
    SayWithTime {
        /// The text written.
        message: String,
        /// The end of the block.
        end: bool,
    },
    /// What the default `Change::change` records: a migration that defines only `up`.
    UpOnly,
    /// `reversible(|dir| …)`: the operations `dir.up` recorded run up, those
    /// `dir.down` recorded run down; reverted, the two lists swap. Also what
    /// `revert_migration` records for a migration whose `down` has an operation with
    /// no inverse (`up` is that migration's `down`, `down` its `up`).
    Reversible {
        /// The operations run going up (recorded by `dir.up`).
        up: Vec<Self>,
        /// The operations run going down (recorded by `dir.down`).
        down: Vec<Self>,
    },
    /// `up_only(|s| …)`: runs going up and records nothing to run going down. Its
    /// inverse is `Reversible` with an empty `up`.
    UpOnlyBlock(Vec<Self>),
}

impl RecordedOp {
    /// The Rails-style verb: `create_table`, `add_index`, … (an `Irreversible`
    /// operation keeps its own verb; `UpOnly` is `change`).
    #[must_use]
    pub fn verb(&self) -> &'static str {
        match self {
            Self::CreateTable(_)
            | Self::DropTable { .. }
            | Self::CreateTableAs { .. }
            | Self::RenameTable { .. }
            | Self::CreateJoinTable(_)
            | Self::DropJoinTable(_)
            | Self::ChangeTable { .. }
            | Self::ChangeTableComment { .. }
            | Self::CreateVirtualTable { .. }
            | Self::DropVirtualTable { .. }
            | Self::CreateView { .. }
            | Self::DropView { .. } => self.verb_table(),
            Self::AddColumn { .. }
            | Self::RemoveColumn { .. }
            | Self::RemoveColumns { .. }
            | Self::AddColumns { .. }
            | Self::RenameColumn { .. }
            | Self::ChangeColumn { .. }
            | Self::ChangeNull { .. }
            | Self::ChangeDefault { .. }
            | Self::AddReference(_)
            | Self::RemoveReference(_)
            | Self::AddTimestamps(_)
            | Self::RemoveTimestamps(_)
            | Self::AddMorph(_)
            | Self::RemoveMorph(_)
            | Self::ChangeColumnComment { .. } => self.verb_column(),
            Self::RenameIndex { .. }
            | Self::AddIndex(_)
            | Self::RemoveIndex(_)
            | Self::AddForeignKey(_)
            | Self::RemoveForeignKey(_)
            | Self::ValidateForeignKey(_)
            | Self::ValidateConstraint { .. }
            | Self::RemoveConstraint { .. }
            | Self::AddUniqueConstraint(_)
            | Self::RemoveUniqueConstraint(_)
            | Self::AddExclusionConstraint(_)
            | Self::RemoveExclusionConstraint(_)
            | Self::AddCheck { .. }
            | Self::RemoveCheck { .. }
            | Self::ValidateCheck { .. } => self.verb_constraint(),
            Self::CreateEnum { .. }
            | Self::DropEnum { .. }
            | Self::CreateType { .. }
            | Self::DropType { .. }
            | Self::CreateRangeType { .. }
            | Self::DropRangeType { .. }
            | Self::CreateDomain { .. }
            | Self::DropDomain { .. }
            | Self::AddEnumValue { .. }
            | Self::RenameEnum { .. }
            | Self::RenameEnumValue { .. } => self.verb_type(),
            Self::EnableExtension { .. }
            | Self::DisableExtension { .. }
            | Self::CreateSchema { .. }
            | Self::DropSchema { .. }
            | Self::RenameSchema { .. } => self.verb_schema(),
            Self::Execute { .. } => "execute",
            Self::Data { .. } => "run",
            Self::Irreversible(op) => op.verb(),
            Self::Say { .. } => "say",
            Self::SayWithTime { .. } => "say_with_time",
            Self::UpOnly => "change",
            Self::Reversible { .. } => "reversible",
            Self::UpOnlyBlock(_) => "up_only",
        }
    }

    /// `verb` for the operations on whole tables and views.
    const fn verb_table(&self) -> &'static str {
        match self {
            Self::DropTable { .. } => "drop_table",
            Self::CreateTable(_) | Self::CreateTableAs { .. } => "create_table",
            Self::RenameTable { .. } => "rename_table",
            Self::CreateJoinTable(_) => "create_join_table",
            Self::DropJoinTable(_) => "drop_join_table",
            Self::ChangeTable { .. } => "change_table",
            Self::ChangeTableComment { .. } => "change_table_comment",
            Self::CreateVirtualTable { .. } => "create_virtual_table",
            Self::DropVirtualTable { .. } => "drop_virtual_table",
            Self::CreateView { .. } => "create_view",
            Self::DropView { .. } => "drop_view",
            // reason: `verb` routes only the variants above here.
            _ => "",
        }
    }

    /// `verb` for the operations on columns and the column sets Rails adds together.
    const fn verb_column(&self) -> &'static str {
        match self {
            Self::AddColumn { .. } => "add_column",
            Self::RemoveColumn { .. } => "remove_column",
            Self::RemoveColumns { .. } => "remove_columns",
            Self::AddColumns { .. } => "add_columns",
            Self::RenameColumn { .. } => "rename_column",
            Self::ChangeColumn { .. } => "change_column",
            Self::ChangeNull { .. } => "change_column_null",
            Self::ChangeDefault { .. } => "change_column_default",
            Self::AddReference(_) => "add_reference",
            Self::RemoveReference(_) => "remove_reference",
            Self::AddTimestamps(_) => "add_timestamps",
            Self::RemoveTimestamps(_) => "remove_timestamps",
            Self::AddMorph(_) => "add_morph",
            Self::RemoveMorph(_) => "remove_morph",
            Self::ChangeColumnComment { .. } => "change_column_comment",
            // reason: `verb` routes only the variants above here.
            _ => "",
        }
    }

    /// `verb` for the operations on indexes, foreign keys and constraints.
    const fn verb_constraint(&self) -> &'static str {
        match self {
            Self::RenameIndex { .. } => "rename_index",
            Self::AddIndex(_) => "add_index",
            Self::RemoveIndex(_) => "remove_index",
            Self::AddForeignKey(_) => "add_foreign_key",
            Self::RemoveForeignKey(_) => "remove_foreign_key",
            Self::ValidateForeignKey(_) => "validate_foreign_key",
            Self::ValidateConstraint { .. } => "validate_constraint",
            Self::RemoveConstraint { .. } => "remove_constraint",
            Self::AddUniqueConstraint(_) => "add_unique_constraint",
            Self::RemoveUniqueConstraint(_) => "remove_unique_constraint",
            Self::AddExclusionConstraint(_) => "add_exclusion_constraint",
            Self::RemoveExclusionConstraint(_) => "remove_exclusion_constraint",
            Self::AddCheck { .. } => "add_check_constraint",
            Self::RemoveCheck { .. } => "remove_check_constraint",
            Self::ValidateCheck { .. } => "validate_check_constraint",
            // reason: `verb` routes only the variants above here.
            _ => "",
        }
    }

    /// `verb` for the operations on enum, composite, range and domain types.
    const fn verb_type(&self) -> &'static str {
        match self {
            Self::CreateEnum { .. } => "create_enum",
            Self::DropEnum { .. } => "drop_enum",
            Self::CreateType { .. } => "create_type",
            Self::DropType { .. } => "drop_type",
            Self::CreateRangeType { .. } => "create_range_type",
            Self::DropRangeType { .. } => "drop_range_type",
            Self::CreateDomain { .. } => "create_domain",
            Self::DropDomain { .. } => "drop_domain",
            Self::AddEnumValue { .. } => "add_enum_value",
            Self::RenameEnum { .. } => "rename_enum",
            Self::RenameEnumValue { .. } => "rename_enum_value",
            // reason: `verb` routes only the variants above here.
            _ => "",
        }
    }

    /// `verb` for the operations on extensions and schemas.
    const fn verb_schema(&self) -> &'static str {
        match self {
            Self::EnableExtension { .. } => "enable_extension",
            Self::DisableExtension { .. } => "disable_extension",
            Self::CreateSchema { .. } => "create_schema",
            Self::DropSchema { .. } => "drop_schema",
            Self::RenameSchema { .. } => "rename_schema",
            // reason: `verb` routes only the variants above here.
            _ => "",
        }
    }

    /// What gives an operation without an inverse one (the text of Rails'
    /// `IrreversibleMigration`); `None` when nothing does.
    pub(super) const fn irreversible_reason(&self) -> Option<&'static str> {
        Some(match self {
            Self::Irreversible(op) => return op.irreversible_reason(),
            Self::DropTable { .. } => {
                "To avoid mistakes, drop_table is only reversible if given the table's definition \
                 (can be empty): use drop_table_with"
            }
            Self::RemoveColumn { .. } => {
                "remove_column is only reversible if given a type: use remove_column_with"
            }
            Self::RemoveColumns { .. } => {
                "remove_columns is only reversible if given a type: use remove_columns_with"
            }
            Self::ChangeColumn { .. } => {
                "change_column is only reversible if given the definition before it: use .from(..)"
            }
            Self::ChangeDefault { .. } => {
                "change_column_default is only reversible if given the value before it: use \
                 change_column_default, not change_column_default_to"
            }
            Self::RemoveUniqueConstraint(_) => {
                "remove_unique_constraint is only reversible if given the columns"
            }
            Self::RemoveExclusionConstraint(_) => {
                "remove_exclusion_constraint is only reversible if given an expression"
            }
            Self::DropVirtualTable { .. } => {
                "drop_virtual_table is only reversible if given the definition: use \
                 drop_virtual_table_with"
            }
            Self::Execute { .. } => {
                "execute is only reversible if given the SQL that undoes it: use execute_with_down"
            }
            Self::Data { .. } => {
                "run is only reversible if given the step that undoes it: use run_with_down"
            }
            _ => return None,
        })
    }

    /// True for the inverse of an operation that has none.
    #[must_use]
    pub const fn is_irreversible(&self) -> bool {
        matches!(self, Self::Irreversible(_) | Self::UpOnly)
    }
}
