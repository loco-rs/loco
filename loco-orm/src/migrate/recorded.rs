//! Recorded operations with their arguments (D66 addendum, D76.1): what
//! `Schema::recorded()` returns, so a test can assert that an operation — or its
//! inverse — maps to a specific schema operation with specific arguments.

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, FkAction, ForeignKeyDef, IndexDef, TableDef,
};
use crate::types::Value;

use super::schema::{Collation, DefaultValue, OnDelete};

/// A column's logical type as the migration named it (§10.3).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnType {
    /// The boolean case.
    Boolean,
    /// The small integer case.
    SmallInteger,
    /// The integer case.
    Integer,
    /// The big integer case.
    BigInteger,
    /// The float case.
    Float,
    /// The real case.
    Real,
    /// The double case.
    Double,
    /// `numeric(precision, scale)`; `None` is unconstrained.
    Decimal(Option<(u32, u32)>),
    /// `varchar(limit)` (Rails `:string`, `t.string`); `None` is unbounded. Named
    /// `Varchar`, not `String`: a public `String` variant would make rustc spell
    /// `std::string::String` in full in every diagnostic of the crate.
    Varchar(Option<u32>),
    /// The char case.
    Char(u32),
    /// The text case.
    Text,
    /// The binary case.
    Binary,
    /// The date case.
    Date,
    /// The time case.
    Time,
    /// The timestamp case.
    Timestamp,
    /// The date time case.
    DateTime,
    /// The uuid case.
    Uuid,
    /// The json case.
    Json,
    /// The jsonb case.
    Jsonb,
    /// The xml case.
    Xml,
    /// The enum text case.
    EnumText(Vec<String>),
    /// The enum int case.
    EnumInt(Vec<i16>),
    /// The enum native case.
    EnumNative(String),
    /// The array case.
    Array(Box<Self>),
    /// A PostgreSQL value type, by its SQL name.
    Pg(&'static str),
    /// `bit(n)` / `bit varying(n)`.
    Bits {
        /// The varying.
        varying: bool,
        /// The length.
        length: Option<u32>,
    },
}

impl ColumnType {
    fn of(ty: &ColType) -> Self {
        match ty {
            ColType::Boolean => Self::Boolean,
            ColType::SmallInt => Self::SmallInteger,
            ColType::Integer => Self::Integer,
            ColType::BigInt | ColType::JoinKey => Self::BigInteger,
            ColType::Float => Self::Float,
            ColType::Real => Self::Real,
            ColType::Double => Self::Double,
            ColType::Decimal(p) => Self::Decimal(*p),
            ColType::String(n) => Self::Varchar(*n),
            ColType::Char(n) => Self::Char(*n),
            ColType::Text => Self::Text,
            ColType::Binary => Self::Binary,
            ColType::Date => Self::Date,
            ColType::Time => Self::Time,
            ColType::Timestamp => Self::Timestamp,
            ColType::DateTime => Self::DateTime,
            ColType::Uuid => Self::Uuid,
            ColType::Xml => Self::Xml,
            ColType::Json => Self::Json,
            ColType::Jsonb => Self::Jsonb,
            ColType::EnumText(v) => Self::EnumText(v.clone()),
            ColType::EnumInt(v) => Self::EnumInt(v.clone()),
            ColType::EnumNative { type_name, .. } => Self::EnumNative(type_name.clone()),
            ColType::Array(e) => Self::Array(Box::new(Self::of(e))),
            ColType::Pg(kind) => Self::Pg(kind.cast()),
            ColType::Bits { varying, length } => Self::Bits {
                varying: *varying,
                length: *length,
            },
            // Only a live-reflected SQLite table has one; no migration records it.
            ColType::Raw(_) => Self::Text,
        }
    }
}

/// A column and its options.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)]
pub struct ColumnSpec {
    /// The name.
    pub name: String,
    /// The ty.
    pub ty: ColumnType,
    /// The null.
    pub null: bool,
    /// The default.
    pub default: DefaultValue,
    /// The primary key.
    pub primary_key: bool,
    /// The unique.
    pub unique: bool,
    /// The collation.
    pub collation: Option<Collation>,
    /// The check.
    pub check: Option<String>,
    /// The comment.
    pub comment: Option<String>,
    /// The generated.
    pub generated: Option<String>,
    /// The generated virtual.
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
    /// The table.
    pub table: String,
    /// The name.
    pub name: String,
    /// The columns.
    pub columns: Vec<String>,
    /// The expression.
    pub expression: Option<String>,
    /// The unique.
    pub unique: bool,
    /// The where.
    pub where_: Option<String>,
    /// The nulls not distinct.
    pub nulls_not_distinct: bool,
    /// The concurrently.
    pub concurrently: bool,
    /// The using.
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
    /// The table.
    pub table: String,
    /// The name.
    pub name: String,
    /// The columns.
    pub columns: Vec<String>,
    /// The ref table.
    pub ref_table: String,
    /// The ref columns.
    pub ref_columns: Vec<String>,
    /// The on delete.
    pub on_delete: Option<OnDelete>,
    /// The on update.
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
    /// The name.
    pub name: String,
    /// The sql.
    pub sql: String,
}

pub use crate::ast::ddl::Deferral;

/// A `UNIQUE` constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UniqueSpec {
    /// The table.
    pub table: String,
    /// Rails' `uniq_rails_<hash>` unless `name(..)` was given.
    pub name: String,
    /// The name given.
    pub name_given: bool,
    /// The columns.
    pub columns: Vec<String>,
    /// The using index.
    pub using_index: Option<String>,
    /// The nulls not distinct.
    pub nulls_not_distinct: bool,
    /// The deferrable.
    pub deferrable: Option<Deferral>,
}

/// An exclusion constraint (PostgreSQL).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExclusionSpec {
    /// The table.
    pub table: String,
    /// Rails' `excl_rails_<hash>` unless `name(..)` was given.
    pub name: String,
    /// The name given.
    pub name_given: bool,
    /// The expression.
    pub expression: String,
    /// The using.
    pub using: Option<String>,
    /// The where.
    pub where_: Option<String>,
    /// The deferrable.
    pub deferrable: Option<Deferral>,
}

/// A table: columns, composite key, foreign keys, checks and indexes.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TableSpec {
    /// The name.
    pub name: String,
    /// The columns.
    pub columns: Vec<ColumnSpec>,
    /// The primary key.
    pub primary_key: Vec<String>,
    /// The foreign keys.
    pub foreign_keys: Vec<ForeignKeySpec>,
    /// The checks.
    pub checks: Vec<CheckSpec>,
    /// The indexes.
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
    /// The table.
    pub table: String,
    /// The column.
    pub column: ColumnSpec,
    /// The ref table.
    pub ref_table: String,
    /// The index.
    pub index: Option<IndexSpec>,
    /// The foreign key.
    pub foreign_key: Option<ForeignKeySpec>,
    /// `if_not_exists: true` adding, `if_exists: true` removing.
    pub if_exists: bool,
}

/// A join table: the two tables as given, the `table_name(..)` override, and the
/// table it creates (its two reference columns first).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct JoinTableSpec {
    /// The tables.
    pub tables: [String; 2],
    /// The table name.
    pub table_name: Option<String>,
    /// The table.
    pub table: TableSpec,
}

/// `created_at` and `updated_at` added to (or removed from) an existing table.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TimestampsSpec {
    /// The table.
    pub table: String,
    /// The created at.
    pub created_at: ColumnSpec,
    /// The updated at.
    pub updated_at: ColumnSpec,
}

/// A polymorphic reference: `<name>_type`, `<name>_id` and (unless `index(false)`)
/// an index on both.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct MorphSpec {
    /// The table.
    pub table: String,
    /// The name.
    pub name: String,
    /// The type column.
    pub type_column: ColumnSpec,
    /// The id column.
    pub id_column: ColumnSpec,
    /// The index.
    pub index: Option<IndexSpec>,
}

/// One recorded operation with its arguments. An inverted operation is recorded as
/// the operation it becomes (`rename_table(a, b)` inverts to `RenameTable { from: b,
/// to: a }`); an operation with no inverse becomes `Irreversible`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RecordedOp {
    /// The create table case.
    CreateTable(TableSpec),
    /// `definition` is given by `drop_table_with`.
    DropTable {
        /// The name.
        name: String,
        /// The definition.
        definition: Option<TableSpec>,
        /// `drop_table(.., if_exists: true)`.
        if_exists: bool,
    },
    /// `create_table(name, as: query)`; `sql` is the query as PostgreSQL reads it (SQLite's
    /// text when only SQLite has one).
    CreateTableAs {
        /// The name.
        name: String,
        /// The sql.
        sql: String,
    },
    /// The rename table case.
    RenameTable {
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// The add column case.
    AddColumn {
        /// The table.
        table: String,
        /// The column.
        column: ColumnSpec,
        /// The index.
        index: Option<IndexSpec>,
        /// `add_column(.., if_not_exists: true)`.
        if_not_exists: bool,
    },
    /// `column` is given by `remove_column_with` (or by inverting `add_column`).
    RemoveColumn {
        /// The table.
        table: String,
        /// The name.
        name: String,
        /// The column.
        column: Option<ColumnSpec>,
        /// The index.
        index: Option<IndexSpec>,
        /// `remove_column(.., if_exists: true)`.
        if_exists: bool,
    },
    /// The rename column case.
    RenameColumn {
        /// The table.
        table: String,
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// `rename_index`; the inverse swaps the names.
    RenameIndex {
        /// The table.
        table: String,
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// `from` is the previous definition, when given.
    ChangeColumn {
        /// The table.
        table: String,
        /// The column.
        column: ColumnSpec,
        /// The from.
        from: Option<ColumnSpec>,
    },
    /// The change null case.
    ChangeNull {
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The null.
        null: bool,
        /// The backfill.
        backfill: Option<Value>,
    },
    /// `from` is the previous default, when given (`change_default_to` does not).
    ChangeDefault {
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The from.
        from: Option<DefaultValue>,
        /// The to.
        to: DefaultValue,
    },
    /// The add index case.
    AddIndex(IndexSpec),
    /// The remove index case.
    RemoveIndex(IndexSpec),
    /// The add foreign key case.
    AddForeignKey(ForeignKeySpec),
    /// The remove foreign key case.
    RemoveForeignKey(ForeignKeySpec),
    /// `validate_foreign_key`: no inverse.
    ValidateForeignKey(ForeignKeySpec),
    /// `validate_constraint`: no inverse.
    ValidateConstraint {
        /// The table.
        table: String,
        /// The name.
        name: String,
    },
    /// The add reference case.
    AddReference(ReferenceSpec),
    /// The remove reference case.
    RemoveReference(ReferenceSpec),
    /// The create join table case.
    CreateJoinTable(JoinTableSpec),
    /// The drop join table case.
    DropJoinTable(JoinTableSpec),
    /// The add timestamps case.
    AddTimestamps(TimestampsSpec),
    /// The remove timestamps case.
    RemoveTimestamps(TimestampsSpec),
    /// The add morph case.
    AddMorph(MorphSpec),
    /// The remove morph case.
    RemoveMorph(MorphSpec),
    /// `change_table(table, bulk: true) { .. }`: the operations of the block, which run as
    /// one statement where the database allows.
    ChangeTable {
        /// The table.
        table: String,
        /// The ops.
        ops: Vec<Self>,
    },
    /// `change_table_comment`: `from` and `to` (`None` is no comment).
    ChangeTableComment {
        /// The table.
        table: String,
        /// The from.
        from: Option<String>,
        /// The to.
        to: Option<String>,
    },
    /// `change_column_comment`.
    ChangeColumnComment {
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The from.
        from: Option<String>,
        /// The to.
        to: Option<String>,
    },
    /// The add unique constraint case.
    AddUniqueConstraint(UniqueSpec),
    /// The remove unique constraint case.
    RemoveUniqueConstraint(UniqueSpec),
    /// The add exclusion constraint case.
    AddExclusionConstraint(ExclusionSpec),
    /// The remove exclusion constraint case.
    RemoveExclusionConstraint(ExclusionSpec),
    /// The add check case.
    AddCheck {
        /// The table.
        table: String,
        /// The name.
        name: String,
        /// The sql.
        sql: String,
        /// `add_check_constraint(.., if_not_exists: true)`.
        if_not_exists: bool,
    },
    /// The remove check case.
    RemoveCheck {
        /// The table.
        table: String,
        /// The name.
        name: String,
        /// The sql.
        sql: String,
        /// `remove_check_constraint(.., if_exists: true)`.
        if_exists: bool,
    },
    /// `validate_check`: no inverse.
    ValidateCheck {
        /// The table.
        table: String,
        /// The name.
        name: String,
    },
    /// The create enum case.
    CreateEnum {
        /// The name.
        name: String,
        /// The values.
        values: Vec<String>,
    },
    /// The drop enum case.
    DropEnum {
        /// The name.
        name: String,
        /// The values.
        values: Vec<String>,
    },
    /// The create type case.
    CreateType {
        /// The name.
        name: String,
        /// The fields.
        fields: Vec<(String, ColType)>,
    },
    /// The drop type case.
    DropType {
        /// The name.
        name: String,
        /// The fields.
        fields: Vec<(String, ColType)>,
    },
    /// The create range type case.
    CreateRangeType {
        /// The name.
        name: String,
        /// The subtype.
        subtype: ColType,
        /// The subtype diff.
        subtype_diff: Option<String>,
        /// The collation.
        collation: Option<String>,
    },
    /// The drop range type case.
    DropRangeType {
        /// The name.
        name: String,
        /// The subtype.
        subtype: ColType,
        /// The subtype diff.
        subtype_diff: Option<String>,
        /// The collation.
        collation: Option<String>,
    },
    /// The create domain case.
    CreateDomain {
        /// The name.
        name: String,
        /// The base.
        base: ColType,
    },
    /// The drop domain case.
    DropDomain {
        /// The name.
        name: String,
        /// The base.
        base: ColType,
    },
    /// The add enum value case.
    AddEnumValue {
        /// The name.
        name: String,
        /// The value.
        value: String,
    },
    /// `enable_extension`; the inverse is `disable_extension`.
    EnableExtension {
        /// The name.
        name: String,
    },
    /// `disable_extension` (`cascade` is Rails' `force: :cascade`); the inverse is
    /// `enable_extension`.
    DisableExtension {
        /// The name.
        name: String,
        /// The cascade.
        cascade: bool,
    },
    /// `create_schema`; the inverse is `drop_schema`.
    CreateSchema {
        /// The name.
        name: String,
        /// The if not exists.
        if_not_exists: bool,
        /// The force.
        force: bool,
    },
    /// `drop_schema`; the inverse is `create_schema`.
    DropSchema {
        /// The name.
        name: String,
        /// The if exists.
        if_exists: bool,
    },
    /// `rename_schema`; the inverse renames back.
    RenameSchema {
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// `create_virtual_table`; the inverse is `drop_virtual_table` with the definition.
    CreateVirtualTable {
        /// The name.
        name: String,
        /// The module.
        module: String,
        /// The values.
        values: Vec<String>,
    },
    /// `drop_virtual_table`; `definition` (module and values) is given by
    /// `drop_virtual_table_with`, and without it there is no inverse.
    DropVirtualTable {
        /// The name.
        name: String,
        /// The definition.
        definition: Option<(String, Vec<String>)>,
    },
    /// `rename_enum`; the inverse swaps the names.
    RenameEnum {
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// `rename_enum_value`; the inverse swaps `from` and `to`.
    RenameEnumValue {
        /// The name.
        name: String,
        /// The from.
        from: String,
        /// The to.
        to: String,
    },
    /// The create view case.
    CreateView {
        /// The name.
        name: String,
        /// The sql.
        sql: String,
    },
    /// The drop view case.
    DropView {
        /// The name.
        name: String,
        /// The sql.
        sql: String,
    },
    /// `down` is given by `execute_with_down`.
    Execute {
        /// The sql.
        sql: String,
        /// The down.
        down: Option<String>,
    },
    /// `run(|db| ..)` / `run_with_down(up, down)`: a Rust data step. `label` names the up
    /// closure; `down` names the down closure when there is one.
    Data {
        /// The label.
        label: String,
        /// The down.
        down: Option<String>,
    },
    /// The inverse of an operation that has none; running it fails with
    /// `Error::Irreversible` before any statement.
    Irreversible(Box<Self>),
    /// What the default `Change::change` records: a migration that defines only `up`.
    UpOnly,
    /// `reversible(|dir| …)`: the operations `dir.up` recorded run up, those
    /// `dir.down` recorded run down; reverted, the two lists swap. Also what
    /// `revert_migration` records for a migration whose `down` has an operation with
    /// no inverse (`up` is that migration's `down`, `down` its `up`).
    Reversible {
        /// The up.
        up: Vec<Self>,
        /// The down.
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
            Self::CreateTable(_) => "create_table",
            Self::DropTable { .. } => "drop_table",
            Self::CreateTableAs { .. } => "create_table",
            Self::RenameTable { .. } => "rename_table",
            Self::AddColumn { .. } => "add_column",
            Self::RemoveColumn { .. } => "remove_column",
            Self::RenameColumn { .. } => "rename_column",
            Self::RenameIndex { .. } => "rename_index",
            Self::ChangeColumn { .. } => "change_column",
            Self::ChangeNull { .. } => "change_null",
            Self::ChangeDefault { .. } => "change_default",
            Self::AddIndex(_) => "add_index",
            Self::RemoveIndex(_) => "remove_index",
            Self::AddForeignKey(_) => "add_foreign_key",
            Self::RemoveForeignKey(_) => "remove_foreign_key",
            Self::ValidateForeignKey(_) => "validate_foreign_key",
            Self::ValidateConstraint { .. } => "validate_constraint",
            Self::AddReference(_) => "add_reference",
            Self::RemoveReference(_) => "remove_reference",
            Self::CreateJoinTable(_) => "create_join_table",
            Self::DropJoinTable(_) => "drop_join_table",
            Self::AddTimestamps(_) => "add_timestamps",
            Self::RemoveTimestamps(_) => "remove_timestamps",
            Self::AddMorph(_) => "add_morph",
            Self::RemoveMorph(_) => "remove_morph",
            Self::ChangeTable { .. } => "change_table",
            Self::ChangeTableComment { .. } => "change_table_comment",
            Self::ChangeColumnComment { .. } => "change_column_comment",
            Self::AddUniqueConstraint(_) => "add_unique_constraint",
            Self::RemoveUniqueConstraint(_) => "remove_unique_constraint",
            Self::AddExclusionConstraint(_) => "add_exclusion_constraint",
            Self::RemoveExclusionConstraint(_) => "remove_exclusion_constraint",
            Self::AddCheck { .. } => "add_check",
            Self::RemoveCheck { .. } => "remove_check",
            Self::ValidateCheck { .. } => "validate_check",
            Self::CreateEnum { .. } => "create_enum",
            Self::DropEnum { .. } => "drop_enum",
            Self::CreateType { .. } => "create_type",
            Self::DropType { .. } => "drop_type",
            Self::CreateRangeType { .. } => "create_range_type",
            Self::DropRangeType { .. } => "drop_range_type",
            Self::CreateDomain { .. } => "create_domain",
            Self::DropDomain { .. } => "drop_domain",
            Self::AddEnumValue { .. } => "add_enum_value",
            Self::EnableExtension { .. } => "enable_extension",
            Self::DisableExtension { .. } => "disable_extension",
            Self::CreateSchema { .. } => "create_schema",
            Self::DropSchema { .. } => "drop_schema",
            Self::RenameSchema { .. } => "rename_schema",
            Self::CreateVirtualTable { .. } => "create_virtual_table",
            Self::DropVirtualTable { .. } => "drop_virtual_table",
            Self::RenameEnum { .. } => "rename_enum",
            Self::RenameEnumValue { .. } => "rename_enum_value",
            Self::CreateView { .. } => "create_view",
            Self::DropView { .. } => "drop_view",
            Self::Execute { .. } => "execute",
            Self::Data { .. } => "run",
            Self::Irreversible(op) => op.verb(),
            Self::UpOnly => "change",
            Self::Reversible { .. } => "reversible",
            Self::UpOnlyBlock(_) => "up_only",
        }
    }

    /// True for the inverse of an operation that has none.
    #[must_use]
    pub const fn is_irreversible(&self) -> bool {
        matches!(self, Self::Irreversible(_) | Self::UpOnly)
    }
}
