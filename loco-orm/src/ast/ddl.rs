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
    EnumText(Vec<String>),
    EnumInt(Vec<i16>),
    /// A PostgreSQL enum type; on SQLite the values (filled in from the replayed
    /// `create_enum`) become a `CHECK`.
    EnumNative {
        type_name: String,
        values: Vec<String>,
    },
    Array(Box<Self>),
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
    /// Fractional-second digits (temporal types only).
    pub precision: Precision,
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
            precision: Precision::Default,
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
    /// Columns sorted `DESC` in the index (the rest are `ASC`).
    pub desc: Vec<String>,
    /// Per-column prefix lengths. Recorded only: MySQL is the one database that
    /// uses them, and Rails ignores them on PostgreSQL and SQLite (D76.4).
    pub lengths: Vec<(String, u32)>,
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
}

impl TableDef {
    pub fn column(&self, name: &str) -> Option<&ColumnDef> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// One schema operation, resolved and ready to render.
#[derive(Clone, Debug, PartialEq)]
pub enum DdlOp {
    CreateTable {
        def: TableDef,
        indexes: Vec<IndexDef>,
    },
    DropTable {
        name: String,
    },
    RenameTable {
        from: String,
        to: String,
    },
    AddColumn {
        table: String,
        column: ColumnDef,
    },
    RemoveColumn {
        table: String,
        name: String,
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
    AddIndex(IndexDef),
    RemoveIndex(IndexDef),
    /// An index whose derived name follows a renamed column or table. Made by
    /// `Catalog::resolve`, never recorded. PostgreSQL `ALTER INDEX … RENAME TO`;
    /// SQLite drops `from` and creates `to`.
    RenameIndex {
        from: String,
        to: IndexDef,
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
    },
    AddEnumValue {
        name: String,
        value: String,
    },
    CreateView {
        name: String,
        sql: String,
    },
    DropView {
        name: String,
    },
    Execute(String),
    /// SQLite: create `<table>__new`, copy, drop, rename, recreate indexes.
    Rebuild {
        def: TableDef,
        indexes: Vec<IndexDef>,
        /// Columns copied by name from the old table.
        copy: Vec<String>,
    },
}
