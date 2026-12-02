//! The schema DSL (SPEC §10.1–§10.3). `Schema` records operations; nothing here
//! touches a database. Table and column names are strings on purpose: a migration is a
//! frozen record of a past schema (§10.1, D72.1).

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DdlOp, DefaultDef, FkAction, ForeignKeyDef,
    IndexDef, TableDef,
};
use crate::error::Dialect;
use crate::render::ddl::short_name;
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
    Restrict,
    Cascade,
    SetNull,
    NoAction,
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

/// A column collation (D25).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Collation {
    /// PostgreSQL `"C"`, SQLite `BINARY`.
    Binary,
    /// SQLite `NOCASE`; PostgreSQL `Unsupported`.
    NoCase,
    /// Passed through, quoted.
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

/// One recorded operation and how to invert it (§10.2).
#[derive(Clone, Debug)]
pub struct Op {
    pub verb: &'static str,
    pub target: String,
    pub steps: Vec<DdlOp>,
    pub inverse: Option<(&'static str, Vec<DdlOp>)>,
    /// The inverse of an operation that has none: running it fails before any
    /// statement with `Error::Irreversible`.
    pub irreversible: bool,
    /// Only on this dialect (`Schema::on`).
    pub only: Option<Dialect>,
}

impl Op {
    fn new(
        verb: &'static str,
        target: impl Into<String>,
        steps: Vec<DdlOp>,
        inverse: Option<(&'static str, Vec<DdlOp>)>,
    ) -> Self {
        Self {
            verb,
            target: target.into(),
            steps,
            inverse,
            irreversible: false,
            only: None,
        }
    }

    pub fn description(&self) -> String {
        format!("{} {}", self.verb, self.target)
    }

    fn invert(&self) -> Self {
        match &self.inverse {
            Some((verb, steps)) if !self.irreversible => Self {
                verb,
                target: self.target.clone(),
                steps: steps.clone(),
                inverse: Some((self.verb, self.steps.clone())),
                irreversible: false,
                only: self.only,
            },
            _ => Self {
                verb: self.verb,
                target: self.target.clone(),
                steps: Vec::new(),
                inverse: None,
                irreversible: true,
                only: self.only,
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

fn join_names(columns: &[String]) -> String {
    columns.join("_")
}

fn default_index_name(table: &str, def: &IndexDef) -> String {
    let prefix = if def.unique { "uq" } else { "idx" };
    let body = match &def.expression {
        Some(expression) if def.columns.is_empty() => expression
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .split('_')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("_"),
        _ => join_names(&def.columns),
    };
    short_name(&format!("{prefix}_{table}_{body}"))
}

fn check_name(table: &str, name: &str) -> String {
    short_name(&format!("ck_{table}_{name}"))
}

fn fk_name(table: &str, columns: &[String]) -> String {
    short_name(&format!("fk_{table}_{}", join_names(columns)))
}

/// A naive English singular, for `create_join_table` column names.
fn singular(word: &str) -> String {
    if let Some(stem) = word.strip_suffix("ies") {
        format!("{stem}y")
    } else if word.ends_with("sses") || word.ends_with("xes") || word.ends_with("ches") {
        word[..word.len() - 2].to_owned()
    } else if word.ends_with('s') && !word.ends_with("ss") {
        word[..word.len() - 1].to_owned()
    } else {
        word.to_owned()
    }
}

// ---------------------------------------------------------------------------
// Column builder

/// A column's type and modifiers. Columns are `NOT NULL` unless `null()` is called.
#[derive(Clone, Debug)]
pub struct ColumnBuilder {
    pub(crate) def: ColumnDef,
    index: bool,
    typed: bool,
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
    big_integer => ColType::BigInt;
    /// `real` (`f32`).
    float => ColType::Float;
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
    /// A timestamp without time zone (`NaiveDateTime`).
    datetime => ColType::DateTime;
    /// `uuid` / `char(36)`.
    uuid => ColType::Uuid;
    /// `jsonb` / `json`.
    json => ColType::Json;
}

impl ColumnBuilder {
    fn new(name: &str, ty: ColType) -> Self {
        Self {
            def: ColumnDef::new(name, ty),
            index: false,
            typed: true,
            errors: Vec::new(),
        }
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

    /// A PostgreSQL array of the element type set in `element`.
    pub fn array(&mut self, element: impl FnOnce(&mut Self)) -> &mut Self {
        let mut inner = Self::untyped("element");
        element(&mut inner);
        self.errors.extend(inner.errors);
        self.set_type(ColType::Array(Box::new(inner.def.ty)))
    }

    /// Accept NULL (columns are NOT NULL by default).
    pub const fn null(&mut self) -> &mut Self {
        self.def.null = true;
        self
    }

    /// A default value.
    pub fn default(&mut self, value: impl Into<DefaultValue>) -> &mut Self {
        self.def.default = value.into().0;
        self
    }

    /// A default computed by SQL.
    pub fn default_sql(&mut self, expr: impl Into<String>) -> &mut Self {
        self.def.default = Some(DefaultDef::Sql(expr.into()));
        self
    }

    /// The length of a `string` or `char` column.
    pub fn limit(&mut self, length: u32) -> &mut Self {
        match self.def.ty {
            ColType::String(_) => self.def.ty = ColType::String(Some(length)),
            ColType::Char(_) => self.def.ty = ColType::Char(length),
            _ => self.errors.push(format!(
                "column {}: limit() applies to string and char columns",
                self.def.name
            )),
        }
        self
    }

    /// `UNIQUE`.
    pub const fn unique(&mut self) -> &mut Self {
        self.def.unique = true;
        self
    }

    /// An index on this column (`idx_<table>_<column>`).
    pub const fn index(&mut self) -> &mut Self {
        self.index = true;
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

    /// A column `CHECK`.
    pub fn check(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.check = Some(sql.into());
        self
    }

    /// A column comment (PostgreSQL; ignored on SQLite).
    pub fn comment(&mut self, text: impl Into<String>) -> &mut Self {
        self.def.comment = Some(text.into());
        self
    }

    /// A stored generated column.
    pub fn generated(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.generated = Some(sql.into());
        self
    }

    fn finish(&self, table: &str, errors: &mut Vec<String>) -> (ColumnDef, Option<IndexDef>) {
        errors.extend(self.errors.iter().cloned());
        if !self.typed {
            errors.push(format!("column {table}.{}: no type given", self.def.name));
        }
        let index = self.index.then(|| {
            let mut def = IndexDef {
                name: String::new(),
                table: table.to_owned(),
                columns: vec![self.def.name.clone()],
                expression: None,
                unique: false,
                where_: None,
                nulls_not_distinct: false,
                concurrently: false,
                using: None,
            };
            def.name = default_index_name(table, &def);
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
}

impl IndexBuilder {
    fn new(table: &str, columns: Vec<String>) -> Self {
        Self {
            def: IndexDef {
                name: String::new(),
                table: table.to_owned(),
                columns,
                expression: None,
                unique: false,
                where_: None,
                nulls_not_distinct: false,
                concurrently: false,
                using: None,
            },
            named: false,
        }
    }

    /// A unique index (`uq_<table>_<cols>`).
    pub const fn unique(&mut self) -> &mut Self {
        self.def.unique = true;
        self
    }

    /// The index name instead of the default.
    pub fn name(&mut self, name: &str) -> &mut Self {
        name.clone_into(&mut self.def.name);
        self.named = true;
        self
    }

    /// A partial index.
    pub fn where_(&mut self, sql: impl Into<String>) -> &mut Self {
        self.def.where_ = Some(sql.into());
        self
    }

    /// An expression index, for example `lower(email)`; replaces the columns.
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

    /// The index method (PostgreSQL), for example `gin`.
    pub fn using(&mut self, method: &str) -> &mut Self {
        self.def.using = Some(method.to_owned());
        self
    }

    fn finish(&self) -> IndexDef {
        let mut def = self.def.clone();
        if !self.named {
            def.name = default_index_name(&def.table, &def);
        }
        def
    }
}

/// A foreign key: `on_delete`, `on_update`, `deferrable`, `name`.
#[derive(Clone, Debug)]
pub struct ForeignKeyBuilder {
    def: ForeignKeyDef,
    named: bool,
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
            },
            named: false,
        }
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

    /// `DEFERRABLE INITIALLY DEFERRED` (PostgreSQL).
    pub const fn deferrable(&mut self) -> &mut Self {
        self.def.deferrable = true;
        self
    }

    /// The constraint name instead of `fk_<table>_<cols>`.
    pub fn name(&mut self, name: &str) -> &mut Self {
        name.clone_into(&mut self.def.name);
        self.named = true;
        self
    }

    fn finish(&self) -> ForeignKeyDef {
        let mut def = self.def.clone();
        if !self.named {
            def.name = fk_name(&def.table, &def.columns);
        }
        def
    }
}

/// A reference column (`bigint`, NOT NULL), its index and its foreign key to
/// `<table>(id)`.
#[derive(Clone, Debug)]
pub struct ReferenceBuilder {
    column: ColumnBuilder,
    fk: ForeignKeyBuilder,
    index: bool,
}

impl ReferenceBuilder {
    fn new(table: &str, name: &str, ref_table: &str) -> Self {
        Self {
            column: ColumnBuilder::new(name, ColType::BigInt),
            fk: ForeignKeyBuilder::new(
                table,
                vec![name.to_owned()],
                ref_table,
                vec!["id".to_owned()],
            ),
            index: true,
        }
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

    /// `DEFERRABLE INITIALLY DEFERRED` (PostgreSQL).
    pub const fn deferrable(&mut self) -> &mut Self {
        self.fk.deferrable();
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

    /// A `uuid` reference, for a table keyed by `uuid_id()`.
    pub fn uuid(&mut self) -> &mut Self {
        self.column.uuid();
        self
    }

    fn finish(&self, errors: &mut Vec<String>) -> (ColumnDef, Option<IndexDef>, ForeignKeyDef) {
        let fk = self.fk.finish();
        let (column, _) = self.column.finish(&fk.table, errors);
        let index = self
            .index
            .then(|| IndexBuilder::new(&fk.table, vec![column.name.clone()]).finish());
        (column, index, fk)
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
    Check(String, String),
    Remove(String),
    Rename(String, String),
}

/// The block of `create_table`, `create_join_table`, `drop_table_with` and
/// `change_table` (`t`).
#[derive(Clone, Debug)]
pub struct TableBuilder {
    name: String,
    change: bool,
    columns: Vec<ColumnBuilder>,
    references: Vec<ReferenceBuilder>,
    indexes: Vec<IndexBuilder>,
    foreign_keys: Vec<ForeignKeyBuilder>,
    primary_key: Vec<String>,
    items: Vec<TableItem>,
    errors: Vec<String>,
}

impl TableBuilder {
    fn new(name: &str, change: bool) -> Self {
        Self {
            name: name.to_owned(),
            change,
            columns: Vec::new(),
            references: Vec::new(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            primary_key: Vec::new(),
            items: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn push_column(&mut self, name: &str, ty: ColType) -> &mut ColumnBuilder {
        let at = self.columns.len();
        self.columns.push(ColumnBuilder::new(name, ty));
        self.items.push(TableItem::Column(at));
        &mut self.columns[at]
    }

    fn push_index(&mut self, columns: Vec<String>, remove: bool) -> &mut IndexBuilder {
        let at = self.indexes.len();
        self.indexes.push(IndexBuilder::new(&self.name, columns));
        self.items.push(if remove {
            TableItem::RemoveIndex(at)
        } else {
            TableItem::Index(at)
        });
        &mut self.indexes[at]
    }

    /// `id bigint` identity primary key.
    pub fn id(&mut self) -> &mut ColumnBuilder {
        let column = self.push_column("id", ColType::BigInt);
        column.def.primary_key = true;
        column.def.identity = true;
        column
    }

    /// `id uuid` primary key; the application supplies the value.
    pub fn uuid_id(&mut self) -> &mut ColumnBuilder {
        self.push_column("id", ColType::Uuid).primary_key()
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

    /// `created_at` and `updated_at`, timestamps with time zone, NOT NULL.
    pub fn timestamps(&mut self) {
        self.push_column("created_at", ColType::Timestamp);
        self.push_column("updated_at", ColType::Timestamp);
    }

    /// `deleted_at`, a nullable timestamp (§6.7).
    pub fn soft_delete(&mut self) -> &mut ColumnBuilder {
        self.push_column("deleted_at", ColType::Timestamp).null()
    }

    /// `lock_version integer NOT NULL DEFAULT 0` (§6.4).
    pub fn lock_version(&mut self) -> &mut ColumnBuilder {
        self.push_column("lock_version", ColType::Integer)
            .default(0)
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

    /// A column of the PostgreSQL enum type `type_name` (`create_enum`).
    pub fn enum_native(&mut self, name: &str, type_name: &str) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Text).enum_native(type_name)
    }

    /// A PostgreSQL array: `t.array("tags", |e| { e.text(); })`.
    pub fn array(
        &mut self,
        name: &str,
        element: impl FnOnce(&mut ColumnBuilder),
    ) -> &mut ColumnBuilder {
        self.push_column(name, ColType::Text).array(element)
    }

    /// A reference column `name` to `table(id)`, with an index and a foreign key.
    pub fn references(&mut self, name: &str, table: &str) -> &mut ReferenceBuilder {
        let at = self.references.len();
        self.references
            .push(ReferenceBuilder::new(&self.name, name, table));
        self.items.push(TableItem::Reference(at));
        &mut self.references[at]
    }

    /// A polymorphic reference: `<name>_type`, `<name>_id` and an index on both.
    pub fn morph(&mut self, name: &str) {
        let kind = format!("{name}_type");
        let id = format!("{name}_id");
        self.push_column(&kind, ColType::String(None));
        self.push_column(&id, ColType::BigInt);
        self.push_index(vec![kind, id], false);
    }

    /// An index on `columns`.
    pub fn index(&mut self, columns: impl Columns) -> &mut IndexBuilder {
        self.push_index(columns.__columns(), false)
    }

    /// A unique index on `columns`.
    pub fn unique(&mut self, columns: impl Columns) -> &mut IndexBuilder {
        self.push_index(columns.__columns(), false).unique()
    }

    /// A named table check (`ck_<table>_<name>`).
    pub fn check(&mut self, name: &str, sql: impl Into<String>) {
        self.items
            .push(TableItem::Check(name.to_owned(), sql.into()));
    }

    /// A foreign key from `columns` to `ref_table(ref_columns)`.
    pub fn foreign_key(
        &mut self,
        columns: impl Columns,
        ref_table: &str,
        ref_columns: impl Columns,
    ) -> &mut ForeignKeyBuilder {
        let at = self.foreign_keys.len();
        self.foreign_keys.push(ForeignKeyBuilder::new(
            &self.name,
            columns.__columns(),
            ref_table,
            ref_columns.__columns(),
        ));
        self.items.push(TableItem::ForeignKey(at));
        &mut self.foreign_keys[at]
    }

    /// `change_table` only: remove a column (irreversible).
    pub fn remove(&mut self, name: &str) {
        self.items.push(TableItem::Remove(name.to_owned()));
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

    fn definition(&self, errors: &mut Vec<String>) -> (TableDef, Vec<IndexDef>) {
        errors.extend(self.errors.iter().cloned());
        let mut def = TableDef {
            name: self.name.clone(),
            columns: Vec::new(),
            primary_key: self.primary_key.clone(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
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
                    def.foreign_keys.push(fk);
                }
                TableItem::Index(i) => indexes.push(self.indexes[*i].finish()),
                TableItem::ForeignKey(i) => def.foreign_keys.push(self.foreign_keys[*i].finish()),
                TableItem::Check(name, sql) => def.checks.push(CheckDef {
                    name: check_name(&self.name, name),
                    sql: sql.clone(),
                }),
                TableItem::RemoveIndex(_) | TableItem::Remove(_) | TableItem::Rename(..) => {
                    errors.push(format!(
                        "create_table {}: remove, rename and remove_index are for change_table",
                        self.name
                    ));
                }
            }
        }
        (def, indexes)
    }

    fn change_ops(&self, errors: &mut Vec<String>) -> Vec<Op> {
        errors.extend(self.errors.iter().cloned());
        let table = self.name.as_str();
        let mut ops = Vec::new();
        for item in &self.items {
            ops.push(match item {
                TableItem::Column(i) => {
                    let (column, index) = self.columns[*i].finish(table, errors);
                    add_column_op(table, column, index)
                }
                TableItem::Reference(i) => {
                    let (column, index, fk) = self.references[*i].finish(errors);
                    reference_op(table, column, index, fk, true)
                }
                TableItem::Index(i) => index_op(self.indexes[*i].finish(), true),
                TableItem::RemoveIndex(i) => index_op(self.indexes[*i].finish(), false),
                TableItem::ForeignKey(i) => fk_op(self.foreign_keys[*i].finish(), true),
                TableItem::Check(name, sql) => check_op(table, name, sql, true),
                TableItem::Remove(name) => Op::new(
                    "remove_column",
                    format!("{table}.{name}"),
                    vec![DdlOp::RemoveColumn {
                        table: table.to_owned(),
                        name: name.clone(),
                    }],
                    None,
                ),
                TableItem::Rename(from, to) => rename_column_op(table, from, to),
            });
        }
        ops
    }
}

fn add_column_op(table: &str, column: ColumnDef, index: Option<IndexDef>) -> Op {
    let target = format!("{table}.{}", column.name);
    let name = column.name.clone();
    let mut steps = vec![DdlOp::AddColumn {
        table: table.to_owned(),
        column,
    }];
    let mut inverse = Vec::new();
    if let Some(index) = index {
        steps.push(DdlOp::AddIndex(index.clone()));
        inverse.push(DdlOp::RemoveIndex(index));
    }
    inverse.push(DdlOp::RemoveColumn {
        table: table.to_owned(),
        name,
    });
    Op::new(
        "add_column",
        target,
        steps,
        Some(("remove_column", inverse)),
    )
}

fn reference_op(
    table: &str,
    column: ColumnDef,
    index: Option<IndexDef>,
    fk: ForeignKeyDef,
    add: bool,
) -> Op {
    let target = format!("{table}.{}", column.name);
    let name = column.name.clone();
    let mut up = vec![DdlOp::AddColumn {
        table: table.to_owned(),
        column,
    }];
    let mut down = vec![DdlOp::RemoveForeignKey(fk.clone())];
    if let Some(index) = index {
        up.push(DdlOp::AddIndex(index.clone()));
        down.push(DdlOp::RemoveIndex(index));
    }
    up.push(DdlOp::AddForeignKey(fk));
    down.push(DdlOp::RemoveColumn {
        table: table.to_owned(),
        name,
    });
    if add {
        Op::new(
            "add_reference",
            target,
            up,
            Some(("remove_reference", down)),
        )
    } else {
        Op::new(
            "remove_reference",
            target,
            down,
            Some(("add_reference", up)),
        )
    }
}

fn index_op(def: IndexDef, add: bool) -> Op {
    let target = format!("{}.{}", def.table, def.name);
    if add {
        Op::new(
            "add_index",
            target,
            vec![DdlOp::AddIndex(def.clone())],
            Some(("remove_index", vec![DdlOp::RemoveIndex(def)])),
        )
    } else {
        Op::new(
            "remove_index",
            target,
            vec![DdlOp::RemoveIndex(def.clone())],
            Some(("add_index", vec![DdlOp::AddIndex(def)])),
        )
    }
}

fn fk_op(def: ForeignKeyDef, add: bool) -> Op {
    let target = format!("{}.{}", def.table, def.name);
    if add {
        Op::new(
            "add_foreign_key",
            target,
            vec![DdlOp::AddForeignKey(def.clone())],
            Some(("remove_foreign_key", vec![DdlOp::RemoveForeignKey(def)])),
        )
    } else {
        Op::new(
            "remove_foreign_key",
            target,
            vec![DdlOp::RemoveForeignKey(def.clone())],
            Some(("add_foreign_key", vec![DdlOp::AddForeignKey(def)])),
        )
    }
}

fn check_op(table: &str, name: &str, sql: &str, add: bool) -> Op {
    let check = CheckDef {
        name: check_name(table, name),
        sql: sql.to_owned(),
    };
    let target = format!("{table}.{}", check.name);
    let added = DdlOp::AddCheck {
        table: table.to_owned(),
        check: check.clone(),
    };
    let removed = DdlOp::RemoveCheck {
        table: table.to_owned(),
        check,
    };
    if add {
        Op::new(
            "add_check",
            target,
            vec![added],
            Some(("remove_check", vec![removed])),
        )
    } else {
        Op::new(
            "remove_check",
            target,
            vec![removed],
            Some(("add_check", vec![added])),
        )
    }
}

fn rename_column_op(table: &str, from: &str, to: &str) -> Op {
    Op::new(
        "rename_column",
        format!("{table}.{from}"),
        vec![DdlOp::RenameColumn {
            table: table.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
        }],
        Some((
            "rename_column",
            vec![DdlOp::RenameColumn {
                table: table.to_owned(),
                from: to.to_owned(),
                to: from.to_owned(),
            }],
        )),
    )
}

// ---------------------------------------------------------------------------
// change_column / change_null

/// `change_column`'s result: `.from(|c| …)` gives the old definition and makes it
/// reversible.
#[derive(Clone, Debug)]
pub struct ChangeColumnBuilder {
    table: String,
    to: ColumnBuilder,
    from: Option<ColumnBuilder>,
}

impl ChangeColumnBuilder {
    /// The column as it was before, so the change can be reverted.
    pub fn from(&mut self, f: impl FnOnce(&mut ColumnBuilder)) -> &mut Self {
        let mut old = ColumnBuilder::untyped(&self.to.def.name);
        f(&mut old);
        self.from = Some(old);
        self
    }

    fn op(&self, errors: &mut Vec<String>) -> Op {
        let (to, _) = self.to.finish(&self.table, errors);
        let target = format!("{}.{}", self.table, to.name);
        let inverse = self.from.as_ref().map(|from| {
            let (from, _) = from.finish(&self.table, errors);
            (
                "change_column",
                vec![DdlOp::ChangeColumn {
                    table: self.table.clone(),
                    column: from,
                }],
            )
        });
        Op::new(
            "change_column",
            target,
            vec![DdlOp::ChangeColumn {
                table: self.table.clone(),
                column: to,
            }],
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
    /// Replace NULLs with `value` before the column becomes NOT NULL.
    #[allow(clippy::needless_pass_by_value)]
    pub fn backfill(&mut self, value: impl SqlType) -> &mut Self {
        self.backfill = Some(value.to_bind());
        self
    }

    fn op(&self) -> Op {
        let step = |null| DdlOp::ChangeNull {
            table: self.table.clone(),
            column: self.column.clone(),
            null,
        };
        let mut steps = Vec::new();
        if let (Some(value), false) = (&self.backfill, self.null) {
            steps.push(DdlOp::Backfill {
                table: self.table.clone(),
                column: self.column.clone(),
                value: value.clone(),
            });
        }
        steps.push(step(self.null));
        Op::new(
            "change_null",
            format!("{}.{}", self.table, self.column),
            steps,
            Some(("change_null", vec![step(!self.null)])),
        )
    }
}

// ---------------------------------------------------------------------------
// Schema

#[derive(Clone, Debug)]
enum Item {
    Op(Op),
    Index(usize, bool),
    ForeignKey(usize, bool),
    Reference(usize, bool),
    Change(usize),
    Null(usize),
}

/// What a migration's `change` / `up` / `down` writes into. It records operations;
/// nothing touches the database while a migration body runs (§10.1).
#[derive(Clone, Debug, Default)]
pub struct Schema {
    items: Vec<Item>,
    indexes: Vec<IndexBuilder>,
    foreign_keys: Vec<ForeignKeyBuilder>,
    references: Vec<ReferenceBuilder>,
    changes: Vec<ChangeColumnBuilder>,
    nulls: Vec<ChangeNullBuilder>,
    errors: Vec<String>,
}

impl Schema {
    /// An empty recording.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, op: Op) {
        self.items.push(Item::Op(op));
    }

    /// `create_table(name, |t| …)`; inverse `drop_table`.
    pub fn create_table(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        let mut t = TableBuilder::new(name, false);
        f(&mut t);
        let (def, indexes) = t.definition(&mut self.errors);
        self.push(Op::new(
            "create_table",
            name,
            vec![DdlOp::CreateTable { def, indexes }],
            Some((
                "drop_table",
                vec![DdlOp::DropTable {
                    name: name.to_owned(),
                }],
            )),
        ));
    }

    /// `<a>_<b>` (names sorted) with `<a singular>_id` and `<b singular>_id`, no `id`.
    pub fn create_join_table(&mut self, a: &str, b: &str, f: impl FnOnce(&mut TableBuilder)) {
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        let name = format!("{first}_{second}");
        self.create_table(&name, |t| {
            t.big_integer(&format!("{}_id", singular(first)));
            t.big_integer(&format!("{}_id", singular(second)));
            f(t);
        });
    }

    /// Drop a table. Irreversible; `drop_table_with` is reversible.
    pub fn drop_table(&mut self, name: &str) {
        self.push(Op::new(
            "drop_table",
            name,
            vec![DdlOp::DropTable {
                name: name.to_owned(),
            }],
            None,
        ));
    }

    /// Drop a table whose definition is given, so the drop can be reverted.
    pub fn drop_table_with(&mut self, name: &str, f: impl FnOnce(&mut TableBuilder)) {
        let mut t = TableBuilder::new(name, false);
        f(&mut t);
        let (def, indexes) = t.definition(&mut self.errors);
        self.push(Op::new(
            "drop_table",
            name,
            vec![DdlOp::DropTable {
                name: name.to_owned(),
            }],
            Some(("create_table", vec![DdlOp::CreateTable { def, indexes }])),
        ));
    }

    /// Rename a table; inverse swapped.
    pub fn rename_table(&mut self, from: &str, to: &str) {
        self.push(Op::new(
            "rename_table",
            from,
            vec![DdlOp::RenameTable {
                from: from.to_owned(),
                to: to.to_owned(),
            }],
            Some((
                "rename_table",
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
        f(&mut t);
        for op in t.change_ops(&mut self.errors) {
            self.push(op);
        }
    }

    /// `add_column(table, name, |c| { c.integer().default(0); })`; inverse
    /// `remove_column`.
    pub fn add_column(&mut self, table: &str, name: &str, f: impl FnOnce(&mut ColumnBuilder)) {
        let mut c = ColumnBuilder::untyped(name);
        f(&mut c);
        let (column, index) = c.finish(table, &mut self.errors);
        self.push(add_column_op(table, column, index));
    }

    /// Remove a column. Irreversible; `remove_column_with` is reversible.
    pub fn remove_column(&mut self, table: &str, name: &str) {
        self.push(Op::new(
            "remove_column",
            format!("{table}.{name}"),
            vec![DdlOp::RemoveColumn {
                table: table.to_owned(),
                name: name.to_owned(),
            }],
            None,
        ));
    }

    /// Remove a column whose definition is given, so the removal can be reverted.
    pub fn remove_column_with(
        &mut self,
        table: &str,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) {
        let mut c = ColumnBuilder::untyped(name);
        f(&mut c);
        let (column, index) = c.finish(table, &mut self.errors);
        let mut op = add_column_op(table, column, index);
        op = op.invert();
        self.push(op);
    }

    /// Rename a column; inverse swapped.
    pub fn rename_column(&mut self, table: &str, from: &str, to: &str) {
        self.push(rename_column_op(table, from, to));
    }

    /// Change a column's type and options. Irreversible unless `.from(|c| …)` is given.
    pub fn change_column(
        &mut self,
        table: &str,
        name: &str,
        f: impl FnOnce(&mut ColumnBuilder),
    ) -> &mut ChangeColumnBuilder {
        let mut to = ColumnBuilder::untyped(name);
        f(&mut to);
        let at = self.changes.len();
        self.changes.push(ChangeColumnBuilder {
            table: table.to_owned(),
            to,
            from: None,
        });
        self.items.push(Item::Change(at));
        &mut self.changes[at]
    }

    /// Make a column nullable (`true`) or NOT NULL (`false`); inverse the opposite.
    pub fn change_null(
        &mut self,
        table: &str,
        name: &str,
        nullable: bool,
    ) -> &mut ChangeNullBuilder {
        let at = self.nulls.len();
        self.nulls.push(ChangeNullBuilder {
            table: table.to_owned(),
            column: name.to_owned(),
            null: nullable,
            backfill: None,
        });
        self.items.push(Item::Null(at));
        &mut self.nulls[at]
    }

    /// Change a column's default from `from` to `to`; inverse swapped.
    pub fn change_default(
        &mut self,
        table: &str,
        name: &str,
        from: impl Into<DefaultValue>,
        to: impl Into<DefaultValue>,
    ) {
        let step = |to: Option<DefaultDef>| DdlOp::ChangeDefault {
            table: table.to_owned(),
            column: name.to_owned(),
            to,
        };
        self.push(Op::new(
            "change_default",
            format!("{table}.{name}"),
            vec![step(to.into().0)],
            Some(("change_default", vec![step(from.into().0)])),
        ));
    }

    /// An index on `columns`; inverse `remove_index`.
    pub fn add_index(&mut self, table: &str, columns: impl Columns) -> &mut IndexBuilder {
        self.index_item(table, columns, true)
    }

    /// Remove the index on `columns` (give the same definition); inverse `add_index`.
    pub fn remove_index(&mut self, table: &str, columns: impl Columns) -> &mut IndexBuilder {
        self.index_item(table, columns, false)
    }

    fn index_item(&mut self, table: &str, columns: impl Columns, add: bool) -> &mut IndexBuilder {
        let at = self.indexes.len();
        self.indexes
            .push(IndexBuilder::new(table, columns.__columns()));
        self.items.push(Item::Index(at, add));
        &mut self.indexes[at]
    }

    /// A foreign key; inverse `remove_foreign_key`.
    pub fn add_foreign_key(
        &mut self,
        table: &str,
        columns: impl Columns,
        ref_table: &str,
        ref_columns: impl Columns,
    ) -> &mut ForeignKeyBuilder {
        self.fk_item(table, columns, ref_table, ref_columns, true)
    }

    /// Remove a foreign key (give the same definition); inverse `add_foreign_key`.
    pub fn remove_foreign_key(
        &mut self,
        table: &str,
        columns: impl Columns,
        ref_table: &str,
        ref_columns: impl Columns,
    ) -> &mut ForeignKeyBuilder {
        self.fk_item(table, columns, ref_table, ref_columns, false)
    }

    fn fk_item(
        &mut self,
        table: &str,
        columns: impl Columns,
        ref_table: &str,
        ref_columns: impl Columns,
        add: bool,
    ) -> &mut ForeignKeyBuilder {
        let at = self.foreign_keys.len();
        self.foreign_keys.push(ForeignKeyBuilder::new(
            table,
            columns.__columns(),
            ref_table,
            ref_columns.__columns(),
        ));
        self.items.push(Item::ForeignKey(at, add));
        &mut self.foreign_keys[at]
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

    /// Foreign key + index + column (give the same definition); inverse
    /// `add_reference`.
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
            .push(ReferenceBuilder::new(table, name, ref_table));
        self.items.push(Item::Reference(at, add));
        &mut self.references[at]
    }

    /// A named check (`ck_<table>_<name>`); inverse `remove_check`.
    pub fn add_check(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, true));
    }

    /// Remove a named check (give its SQL); inverse `add_check`.
    pub fn remove_check(&mut self, table: &str, name: &str, sql: &str) {
        self.push(check_op(table, name, sql, false));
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

    /// Add a value to an enum type. Irreversible (PostgreSQL cannot remove one).
    pub fn add_enum_value(&mut self, name: &str, value: &str) {
        self.push(Op::new(
            "add_enum_value",
            format!("{name}.{value}"),
            vec![DdlOp::AddEnumValue {
                name: name.to_owned(),
                value: value.to_owned(),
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

    /// Raw SQL. Irreversible; `execute_with_down` is reversible.
    pub fn execute(&mut self, sql: &str) {
        self.push(Op::new(
            "execute",
            sql,
            vec![DdlOp::Execute(sql.to_owned())],
            None,
        ));
    }

    /// Raw SQL with the SQL that undoes it.
    pub fn execute_with_down(&mut self, up_sql: &str, down_sql: &str) {
        self.push(Op::new(
            "execute",
            up_sql,
            vec![DdlOp::Execute(up_sql.to_owned())],
            Some(("execute", vec![DdlOp::Execute(down_sql.to_owned())])),
        ));
    }

    /// Operations that run on one dialect only.
    pub fn on(&mut self, dialect: Dialect, f: impl FnOnce(&mut Self)) {
        let mut inner = Self::new();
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
        let mut inner = Self::new();
        f(&mut inner);
        let (ops, errors) = inner.finish();
        self.errors.extend(errors);
        for op in ops.iter().rev() {
            self.push(op.invert());
        }
    }

    /// The recorded operations, one line each (`add_column posts.title`), in order.
    #[must_use]
    pub fn operations(&self) -> Vec<String> {
        self.finish().0.iter().map(Op::description).collect()
    }

    /// What the default `Change::change` records: nothing to run, and no inverse, so
    /// a migration that defines only `up` fails `down` with `Error::Irreversible`.
    pub(crate) fn no_change(&mut self) {
        self.push(Op::new("change", "(only up is defined)", Vec::new(), None));
    }

    pub(crate) fn finish(&self) -> (Vec<Op>, Vec<String>) {
        let mut errors = self.errors.clone();
        let mut ops = Vec::with_capacity(self.items.len());
        for item in &self.items {
            ops.push(match item {
                Item::Op(op) => op.clone(),
                Item::Index(i, add) => index_op(self.indexes[*i].finish(), *add),
                Item::ForeignKey(i, add) => fk_op(self.foreign_keys[*i].finish(), *add),
                Item::Reference(i, add) => {
                    let (column, index, fk) = self.references[*i].finish(&mut errors);
                    reference_op(&fk.table.clone(), column, index, fk, *add)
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
                validate(step, &mut errors);
            }
        }
        (ops, errors)
    }
}

fn enum_op(name: &str, values: Vec<String>, create: bool) -> Op {
    let created = DdlOp::CreateEnum {
        name: name.to_owned(),
        values,
    };
    let dropped = DdlOp::DropEnum {
        name: name.to_owned(),
    };
    if create {
        Op::new(
            "create_enum",
            name,
            vec![created],
            Some(("drop_enum", vec![dropped])),
        )
    } else {
        Op::new(
            "drop_enum",
            name,
            vec![dropped],
            Some(("create_enum", vec![created])),
        )
    }
}

fn view_op(name: &str, sql: &str, create: bool) -> Op {
    let created = DdlOp::CreateView {
        name: name.to_owned(),
        sql: sql.to_owned(),
    };
    let dropped = DdlOp::DropView {
        name: name.to_owned(),
    };
    if create {
        Op::new(
            "create_view",
            name,
            vec![created],
            Some(("drop_view", vec![dropped])),
        )
    } else {
        Op::new(
            "drop_view",
            name,
            vec![dropped],
            Some(("create_view", vec![created])),
        )
    }
}

fn check_ident(name: &str, errors: &mut Vec<String>) {
    if name.is_empty() {
        errors.push("an empty name".to_owned());
    } else if name.len() > 63 {
        errors.push(format!("`{name}` is longer than 63 bytes"));
    } else if name.contains('"') || name.contains('\0') {
        errors.push(format!("`{name}` contains a double quote or NUL"));
    }
}

fn check_table(def: &TableDef, errors: &mut Vec<String>) {
    check_ident(&def.name, errors);
    for column in &def.columns {
        check_ident(&column.name, errors);
    }
    if def.columns.is_empty() {
        errors.push(format!("create_table {}: no columns", def.name));
    }
}

fn validate(step: &DdlOp, errors: &mut Vec<String>) {
    match step {
        DdlOp::CreateTable { def, indexes } | DdlOp::Rebuild { def, indexes, .. } => {
            check_table(def, errors);
            for index in indexes {
                check_ident(&index.name, errors);
            }
        }
        DdlOp::DropTable { name }
        | DdlOp::CreateEnum { name, .. }
        | DdlOp::DropEnum { name }
        | DdlOp::AddEnumValue { name, .. }
        | DdlOp::CreateView { name, .. }
        | DdlOp::DropView { name } => check_ident(name, errors),
        DdlOp::RenameTable { from, to } => {
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::AddColumn { table, column } | DdlOp::ChangeColumn { table, column } => {
            check_ident(table, errors);
            check_ident(&column.name, errors);
        }
        DdlOp::RemoveColumn { table, name } => {
            check_ident(table, errors);
            check_ident(name, errors);
        }
        DdlOp::RenameColumn { table, from, to } => {
            check_ident(table, errors);
            check_ident(from, errors);
            check_ident(to, errors);
        }
        DdlOp::ChangeNull { table, column, .. }
        | DdlOp::ChangeDefault { table, column, .. }
        | DdlOp::Backfill { table, column, .. } => {
            check_ident(table, errors);
            check_ident(column, errors);
        }
        DdlOp::AddIndex(index) | DdlOp::RemoveIndex(index) => {
            check_ident(&index.name, errors);
            check_ident(&index.table, errors);
            if index.columns.is_empty() && index.expression.is_none() {
                errors.push(format!("index {}: no columns", index.name));
            }
        }
        DdlOp::AddForeignKey(fk) | DdlOp::RemoveForeignKey(fk) => {
            check_ident(&fk.name, errors);
            check_ident(&fk.table, errors);
            check_ident(&fk.ref_table, errors);
        }
        DdlOp::AddCheck { table, check } | DdlOp::RemoveCheck { table, check } => {
            check_ident(table, errors);
            check_ident(&check.name, errors);
        }
        DdlOp::Execute(_) => {}
    }
}
