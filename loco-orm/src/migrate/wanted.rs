//! What a column, index, foreign key or check must be: the options of Rails' `column_exists?`,
//! `index_exists?`, `foreign_key_exists?` and `check_constraint_exists?`. What is not given is
//! not asked about.

use super::reflect::{DbCheck, DbColumn, DbColumnType, DbForeignKey, DbIndex};
use super::schema::Columns;

/// Whether what was asked for, if anything, is what is held.
fn is<T: PartialEq>(wanted: Option<&T>, held: &T) -> bool {
    wanted.is_none_or(|wanted| wanted == held)
}

/// A column to look for with [`SchemaReader::has_column`](super::reflect::SchemaReader::has_column)
/// (Rails `column_exists?(table, :price, :decimal, precision: 8, null: false)`).
#[derive(Clone, Debug)]
#[allow(
    clippy::option_option,
    reason = "not asked, asked for none, asked for this value"
)]
pub struct ColumnMatch {
    name: String,
    ty: Option<DbColumnType>,
    sql_type: Option<String>,
    limit: Option<Option<u32>>,
    precision: Option<Option<u32>>,
    scale: Option<Option<u32>>,
    null: Option<bool>,
    default: Option<Option<String>>,
    comment: Option<Option<String>>,
}

impl ColumnMatch {
    /// The column of this name.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ty: None,
            sql_type: None,
            limit: None,
            precision: None,
            scale: None,
            null: None,
            default: None,
            comment: None,
        }
    }

    /// Of this type family.
    #[must_use]
    pub const fn ty(mut self, ty: DbColumnType) -> Self {
        self.ty = Some(ty);
        self
    }

    /// Of this declared type, as the database prints it.
    #[must_use]
    pub fn sql_type(mut self, sql_type: &str) -> Self {
        self.sql_type = Some(sql_type.to_owned());
        self
    }

    /// With this limit; `None` for a column without one.
    #[must_use]
    pub fn limit(mut self, limit: impl Into<Option<u32>>) -> Self {
        self.limit = Some(limit.into());
        self
    }

    /// With this precision; `None` for a column without one.
    #[must_use]
    pub fn precision(mut self, precision: impl Into<Option<u32>>) -> Self {
        self.precision = Some(precision.into());
        self
    }

    /// With this scale; `None` for a column without one.
    #[must_use]
    pub fn scale(mut self, scale: impl Into<Option<u32>>) -> Self {
        self.scale = Some(scale.into());
        self
    }

    /// Accepting `NULL`, or not.
    #[must_use]
    pub const fn null(mut self, null: bool) -> Self {
        self.null = Some(null);
        self
    }

    /// With this literal default, as text ([`DbColumn::default_text`]); `None` for a column
    /// without one.
    #[must_use]
    pub fn default<'a>(mut self, text: impl Into<Option<&'a str>>) -> Self {
        self.default = Some(text.into().map(str::to_owned));
        self
    }

    /// With this comment; `None` for a column without one.
    #[must_use]
    pub fn comment<'a>(mut self, text: impl Into<Option<&'a str>>) -> Self {
        self.comment = Some(text.into().map(str::to_owned));
        self
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn matches(&self, held: &DbColumn) -> bool {
        held.name == self.name
            && is(self.ty.as_ref(), &held.ty)
            && is(self.sql_type.as_ref(), &held.sql_type)
            && is(self.limit.as_ref(), &held.limit)
            && is(self.precision.as_ref(), &held.precision)
            && is(self.scale.as_ref(), &held.scale)
            && is(self.null.as_ref(), &held.null)
            && self
                .default
                .as_ref()
                .is_none_or(|wanted| wanted.as_deref() == held.default_text())
            && is(self.comment.as_ref(), &held.comment)
    }
}

/// An index to look for with [`SchemaReader::has_index`](super::reflect::SchemaReader::has_index)
/// or [`TableBuilder::has_index`](super::TableBuilder::has_index) (Rails
/// `index_exists?(table, :email, unique: true)`).
#[derive(Clone, Debug)]
pub struct IndexMatch {
    columns: Option<Vec<String>>,
    name: Option<String>,
    unique: Option<bool>,
    include: Option<Vec<String>>,
    nulls_not_distinct: Option<bool>,
    valid: Option<bool>,
}

impl IndexMatch {
    const ANY: Self = Self {
        columns: None,
        name: None,
        unique: None,
        include: None,
        nulls_not_distinct: None,
        valid: None,
    };

    /// An index on exactly these columns, in this order.
    #[must_use]
    pub fn on(columns: impl Columns) -> Self {
        Self {
            columns: Some(columns.__columns()),
            ..Self::ANY
        }
    }

    /// The index of this name, whatever it is on.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self::ANY.name(name)
    }

    /// Of this name.
    #[must_use]
    pub fn name(mut self, name: &str) -> Self {
        self.name = Some(name.to_owned());
        self
    }

    /// Unique, or not.
    #[must_use]
    pub const fn unique(mut self, unique: bool) -> Self {
        self.unique = Some(unique);
        self
    }

    /// With exactly these `INCLUDE` columns (PostgreSQL).
    #[must_use]
    pub fn include(mut self, columns: impl Columns) -> Self {
        self.include = Some(columns.__columns());
        self
    }

    /// `NULLS NOT DISTINCT`, or not (PostgreSQL 15+).
    #[must_use]
    pub const fn nulls_not_distinct(mut self, on: bool) -> Self {
        self.nulls_not_distinct = Some(on);
        self
    }

    /// Valid, or left invalid by a failed `CREATE INDEX CONCURRENTLY` (PostgreSQL).
    #[must_use]
    pub const fn valid(mut self, valid: bool) -> Self {
        self.valid = Some(valid);
        self
    }

    pub(super) fn matches(&self, held: &DbIndex) -> bool {
        // An index with an expression in its key is on more than its columns.
        let columns = |wanted: &Vec<String>| held.expressions.is_empty() && *wanted == held.columns;
        self.columns.as_ref().is_none_or(columns)
            && is(self.name.as_ref(), &held.name)
            && is(self.unique.as_ref(), &held.unique)
            && is(self.include.as_ref(), &held.include)
            && is(self.nulls_not_distinct.as_ref(), &held.nulls_not_distinct)
            && is(self.valid.as_ref(), &held.valid)
    }
}

/// A foreign key to look for with
/// [`SchemaReader::has_foreign_key`](super::reflect::SchemaReader::has_foreign_key) (Rails
/// `foreign_key_exists?(table, :authors, column: :writer_id)`).
#[derive(Clone, Debug)]
pub struct ForeignKeyMatch {
    to_table: Option<String>,
    columns: Option<Vec<String>>,
    primary_keys: Option<Vec<String>>,
    name: Option<String>,
    validated: Option<bool>,
}

impl ForeignKeyMatch {
    const ANY: Self = Self {
        to_table: None,
        columns: None,
        primary_keys: None,
        name: None,
        validated: None,
    };

    /// A key to this table.
    #[must_use]
    pub fn to(table: &str) -> Self {
        Self {
            to_table: Some(table.to_owned()),
            ..Self::ANY
        }
    }

    /// A key on exactly these columns, whatever it points at.
    #[must_use]
    pub fn on(columns: impl Columns) -> Self {
        Self::ANY.column(columns)
    }

    /// The key of this name. SQLite may have none for it, as [`DbForeignKey::name`] says.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self::ANY.name(name)
    }

    /// On exactly these columns.
    #[must_use]
    pub fn column(mut self, columns: impl Columns) -> Self {
        self.columns = Some(columns.__columns());
        self
    }

    /// Referencing exactly these columns.
    #[must_use]
    pub fn primary_key(mut self, columns: impl Columns) -> Self {
        self.primary_keys = Some(columns.__columns());
        self
    }

    /// Of this name.
    #[must_use]
    pub fn name(mut self, name: &str) -> Self {
        self.name = Some(name.to_owned());
        self
    }

    /// Validated, or added `NOT VALID` (PostgreSQL).
    #[must_use]
    pub const fn validated(mut self, validated: bool) -> Self {
        self.validated = Some(validated);
        self
    }

    pub(super) fn matches(&self, held: &DbForeignKey) -> bool {
        is(self.to_table.as_ref(), &held.to_table)
            && is(self.columns.as_ref(), &held.columns)
            && is(self.primary_keys.as_ref(), &held.primary_keys)
            && (self.name.is_none() || self.name == held.name)
            && is(self.validated.as_ref(), &held.validated)
    }
}

/// A check constraint to look for with [`SchemaReader::has_check`](super::reflect::SchemaReader::has_check)
/// (Rails `check_constraint_exists?(table, name: "price_ok", validate: true)`).
#[derive(Clone, Debug)]
pub struct CheckMatch {
    name: String,
    validated: Option<bool>,
}

impl CheckMatch {
    /// The check of this name.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            validated: None,
        }
    }

    /// Validated, or added `NOT VALID` (PostgreSQL).
    #[must_use]
    pub const fn validated(mut self, validated: bool) -> Self {
        self.validated = Some(validated);
        self
    }

    pub(super) fn matches(&self, held: &DbCheck) -> bool {
        held.name.as_deref() == Some(self.name.as_str())
            && is(self.validated.as_ref(), &held.validated)
    }
}
