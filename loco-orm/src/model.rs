//! The model traits. `#[model]` implements them; nothing here is meant
//! to be implemented by hand.

use std::borrow::Cow;
use std::fmt::Debug;
use std::future::Future;
use std::hash::Hash;

use crate::ast::{BinOp, Node};
use crate::driver::Row;
pub use crate::error::Op;
use crate::error::{Error, Result};
use crate::exec::{Executor, Primary, Suits, WriteKind};
use crate::expr::{Cond, IntoCond};
use crate::load::{LoadSet, Relation};
use crate::once_map::OnceMap;
use crate::query::{Lockable, Page, Query};
use crate::types::{Bind, LogicalType, SqlType, Timestamp};
use crate::write::{Changes, OneRow};

pub mod access;
pub mod hints;
pub mod naming;
pub(crate) mod signed;
pub use signed::{GeneratesTokens, SignedId, TokenFor};

/// What Loco knows about one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[doc(hidden)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct ColumnInfo {
    /// Column name in the database.
    pub name: &'static str,
    /// Field name in the struct.
    pub field: &'static str,
    /// Logical SQL type.
    pub logical: LogicalType,
    /// Whether the column accepts NULL.
    pub nullable: bool,
    /// Whether the database supplies a value when none is given.
    pub has_default: bool,
    /// Whether the column is (part of) the primary key.
    pub primary_key: bool,
    /// `#[column(readonly)]` (Rails `attr_readonly`).
    pub readonly: bool,
    /// The database computes the column (`#[column(generated)]`): no insert or update names it.
    pub generated: bool,
    /// Set when the column is `Encrypted<S>`: how it is encrypted (Rails `encrypts`).
    pub encryption: Option<EncryptedColumn>,
    /// Set when the column is an `Attr<T>`: the type's `changed?` over two binds.
    pub changed: Option<crate::types::ChangedFn>,
    /// Set when the column is coded (`Coded<C>`): the stored bind as `inspect` shows it.
    pub inspect: Option<crate::types::InspectFn>,
    /// Reads the column out of a row whose select list is known only at run time.
    pub read: crate::types::ReadColumn,
}

impl ColumnInfo {
    /// The column of a field, as `#[model]` writes it. The switches are, in order, `nullable`,
    /// `has_default`, `primary_key`, `readonly` and `generated`; `of` is what its type
    /// says ([`SqlType::FACTS`]).
    #[doc(hidden)]
    #[must_use]
    pub const fn __of(
        name: &'static str,
        field: &'static str,
        [nullable, has_default, primary_key, readonly, generated]: [bool; 5],
        of: TypeFacts,
    ) -> Self {
        Self {
            name,
            field,
            read: of.read,
            logical: of.logical,
            nullable,
            has_default,
            primary_key,
            readonly,
            generated,
            encryption: of.encryption,
            changed: of.changed,
            inspect: of.inspect,
        }
    }
}

pub use crate::types::{EncryptedColumn, TypeFacts};

/// Where the column `name` is in `columns`: one source for every model, not a closure per model.
#[inline]
pub(crate) fn column_index(columns: &[ColumnInfo], name: &str) -> Option<usize> {
    columns.iter().position(|c| c.name == name)
}

/// The column `name` of `columns` (see [`column_index`]).
#[inline]
pub(crate) fn column_info(
    columns: &'static [ColumnInfo],
    name: &str,
) -> Option<&'static ColumnInfo> {
    columns.iter().find(|c| c.name == name)
}

/// What `Model::__scope_names` reads: `#[scopes]` writes an inherent `__SCOPES` that shadows this
/// empty one, so a model without a `#[scopes]` block has none.
#[doc(hidden)]
pub trait ScopeNames {
    const __SCOPES: &'static [&'static str] = &[];
}

impl<M: Model> ScopeNames for M {}

/// A type without fields that stands for one model.
///
/// The compiler takes a function for changed when the struct in its type arguments has other
/// fields than before, and compiles it and its neighbours again. Code that needs to tell models
/// apart, and not what is in them, names this one: a column added to the model leaves it as it is.
#[doc(hidden)]
pub trait ModelTag: 'static {
    type Model: Model<__Tag = Self>;
}

/// What `Fixtures::get` answers: the model itself, or for a model declared `strict_loading_by_default` its loaded
/// form with strict loading off. `#[model]` implements it.
#[diagnostic::on_unimplemented(
    message = "a fixture of `{Self}` is not read as `{Self}`",
    note = "strict loading is off for a fixture's record: for a model declared `strict_loading_by_default` use `Model::fixture(&fixtures, label)`, or the type `<Model as loco_orm::Model>::OfFixture`"
)]
pub trait FixtureRecord: Send + Sized {
    /// The model the row is read from.
    type Model: Model;

    /// The record of a fixture, from the row.
    #[doc(hidden)]
    fn of_fixture(row: Self::Model) -> Self;
}

/// A struct that maps to one table.
#[loco_orm_macros::terminals]
pub trait Model: Clone + Debug + Send + Sync + Sized + 'static {
    /// See [`ModelTag`].
    #[doc(hidden)]
    type __Tag: ModelTag<Model = Self>;
    /// The struct's name, used in errors.
    const NAME: &'static str;
    /// `#[model(model_name = ..)]`, else the struct's name.
    #[doc(hidden)]
    #[must_use]
    fn __model_name() -> naming::ModelName {
        naming::ModelName::new(Self::NAME)
    }
    /// The table name.
    const TABLE: &'static str;
    /// The plain columns as a tuple of `Rw` / `Ro` entries, indexed by `Col`'s `I`.
    #[doc(hidden)]
    type Cols;
    /// The names of `Cols`.
    #[doc(hidden)]
    const COLUMN_NAMES: &'static [&'static str];
    /// The columns, in the order rows are read.
    const COLUMNS: &'static [ColumnInfo];
    /// Every attribute name: the columns, then the `#[transient]` fields, each in declaration
    /// order (Rails `attribute_names`, which lists virtual attributes after the columns).
    const ATTRIBUTES: &'static [&'static str];
    /// `alias_attribute` pairs, `(alias, attribute)` (`#[model(alias_attribute(new_name =
    /// "name"))]`).
    const ALIASES: &'static [(&'static str, &'static str)] = &[];
    /// The columns Loco sets on create (`created_at`, and Rails' second spelling
    /// `created_on`: every field marked `#[timestamp(created)]`).
    const CREATED_AT: &'static [&'static str];
    /// The columns Loco sets on create and on every update (`updated_at`, `updated_on`:
    /// every field marked `#[timestamp(updated)]`).
    const UPDATED_AT: &'static [&'static str];
    /// `#[model(record_timestamps = false)]`: the managed timestamps are not set on create
    /// or by a bulk write unless that write says `.record_timestamps(true)` (Rails'
    /// `Model.record_timestamps = false`).
    const RECORD_TIMESTAMPS: bool = true;
    /// `#[model(database = "name")]` (Rails `establish_connection` / `connects_to` on the class):
    /// the [`Base`](crate::Base) whose database this model's queries go to. A model that names
    /// none is on `Base("ActiveRecord::Base")`.
    const DATABASE: crate::exec::Base = crate::exec::Base("ActiveRecord::Base");

    /// The executor this model uses under `scope`: the registry's database for [`Self::DATABASE`].
    ///
    /// # Errors
    /// `Error::ConnectionNotDefined` when the registry has no database for it.
    fn routed(
        registry: &crate::exec::Registry,
        scope: &crate::exec::Scope,
    ) -> Result<crate::exec::Routed> {
        registry.route(Self::DATABASE, scope)
    }
    /// `#[model(implicit_order_column = [..])]`: the columns `first`, `last`, `nth` and
    /// `paginate` order by when the query has no order, before the key's columns.
    /// Every relation declared on this model (`Post::relation_infos()`), for code generic over the model.
    #[doc(hidden)]
    #[must_use]
    fn __relation_infos() -> Vec<crate::load::RelationInfo> {
        Vec::new()
    }
    /// The names of the model's `#[scope]` functions, in declaration order.
    #[doc(hidden)]
    #[must_use]
    fn __scope_names() -> &'static [&'static str] {
        &[]
    }
    #[doc(hidden)]
    const IMPLICIT_ORDER: &'static [&'static str] = &[];
    /// The list ended in `none`: the key's columns are not appended.
    #[doc(hidden)]
    const IMPLICIT_ORDER_ONLY: bool = false;

    /// `#[model(enumerate_columns)]`: `to_sql` writes every column, not `"table".*` (Rails
    /// `enumerate_columns_in_select_statements`).
    #[doc(hidden)]
    const ENUMERATE_COLUMNS: bool = false;

    /// `#[model(select_star)]`: a read selects `"table".*`, and a column the table lost reads as NULL (Rails' cached
    /// columns after `remove_column`, `hot_compatibility_test`).
    #[doc(hidden)]
    const SELECT_STAR: bool = false;
    /// The columns of a `select_star` model: what is read by name from its `"table".*`.
    #[doc(hidden)]
    const STAR_COLUMNS: Option<&'static [ColumnInfo]> = if Self::SELECT_STAR {
        Some(Self::COLUMNS)
    } else {
        None
    };
    /// The columns of a composite key in key order, when that is not the struct's field order
    /// (empty otherwise): the implicit order follows it.
    #[doc(hidden)]
    const COMPOSITE_ORDER: &'static [&'static str] = &[];
    /// The `#[lock_version]` column, when the model has one: writes check and bump it.
    const LOCK_VERSION: Option<&'static str> = None;
    /// The `#[soft_delete]` column, when the model has one: every query of the
    /// model carries `column IS NULL`, `delete` sets the column.
    #[doc(hidden)]
    const SOFT_DELETE: Option<&'static str> = None;
    /// The single primary-key column, `None` for a composite or no key: a partial record always
    /// carries it (Rails reads `id` as nil when `select` left it out).
    #[doc(hidden)]
    const SINGLE_KEY: Option<&'static str> = None;
    /// The column that names the subtype (Rails `inheritance_column`): `sti(column = ..)`, else `type`.
    #[doc(hidden)]
    const INHERITANCE_COLUMN: &'static str = "type";

    /// Rails `content_columns`: the columns without the primary key, the inheritance column and
    /// those named `.._id` or `.._count`.
    #[must_use]
    fn content_columns() -> Vec<&'static ColumnInfo> {
        let content = |c: &&ColumnInfo| {
            !c.primary_key
                && c.name != Self::INHERITANCE_COLUMN
                && !c.name.ends_with("_id")
                && !c.name.ends_with("_count")
        };
        Self::COLUMNS.iter().filter(content).collect()
    }

    /// Rails `has_attribute?`: a column, a `#[transient]` attribute or an `alias_attribute`
    /// name.
    #[must_use]
    fn has_attribute(name: &str) -> bool {
        Self::ATTRIBUTES.contains(&name) || Self::ALIASES.iter().any(|(alias, _)| *alias == name)
    }

    /// Rails `Model.where("name" => value)` / `find_by("name" => value)`: a condition on the
    /// column a *string* attribute name resolves to at run time (an `alias_attribute` name
    /// included). A name no column answers to is [`Error::UnknownAttribute`]. An encrypted
    /// column matches every form the value may be stored as (the current scheme, each previous
    /// deterministic one and the clear text when supported), as `Encrypted::candidates` does for
    /// the typed column. Only a text column takes a string value.
    ///
    /// # Errors
    /// [`Error::UnknownAttribute`] for an unknown name; [`Error::Configuration`] when the
    /// column is not a text column.
    fn where_attribute(name: &str, value: &str) -> Result<crate::expr::Cond<Self>> {
        crate::expr::where_attribute::<Self>(name, value)
    }

    #[doc(hidden)]
    #[must_use]
    fn __filters() -> Option<&'static [crate::filter::AttrFilter]> {
        None
    }

    /// Rails `Model.filter_attributes`: the column names or name fragments the model filters, in order
    /// (its own list, else the process-wide default; a typed pattern or proc has no name and is left out).
    #[must_use]
    fn filter_attributes() -> Vec<String> {
        crate::filter::names_for::<Self>()
    }

    /// The text `Debug` shows for the column's value (Rails `attribute_for_inspect`): `[FILTERED]` when a
    /// `filter_attributes` entry applies, else the value's `Debug` text; `"None"` for NULL.
    #[must_use]
    fn attribute_for_inspect<C: Column<Model = Self>>(&self, column: C) -> String
    where
        C::Type: Debug,
    {
        crate::filter::attribute_for_inspect(self, column)
    }

    /// The `(column, text)` pairs `inspect` prints: all of them, or those `attributes_for_inspect` lists.
    #[doc(hidden)]
    fn __inspect_lines(&self, all: bool) -> Vec<(&'static str, String)> {
        let listed = if all {
            None
        } else {
            crate::inspect::listed::<Self>()
        };
        crate::inspect::lines::<Self>(
            &self.__binds(),
            &self.__transient_binds(),
            listed.as_deref(),
            Some(self),
        )
    }

    /// Rails' `inspect`: `#<Topic id: 1, title: "The First Topic", important: nil>`, every column
    /// in table order, values as Ruby writes them (see [`crate::inspect`]); a column a
    /// `filter_attributes` entry matches reads `[FILTERED]`.
    #[must_use]
    fn inspect(&self) -> String {
        if let Some(text) = self.__inspect_override() {
            return text;
        }
        let lines = self.__inspect_lines(false);
        crate::inspect::text::<Self>(&lines)
    }

    /// Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists.
    #[must_use]
    fn full_inspect(&self) -> String {
        let lines = self.__inspect_lines(true);
        crate::inspect::text::<Self>(&lines)
    }

    /// Ruby's `PP.pp(record)` text (Rails `pretty_print`): `#<Topic:0x… id: 1, ..>` with one
    /// attribute per line once it is wider than 79 columns, the attributes
    /// [`attributes_for_inspect`](Self::attributes_for_inspect) lists, and a newline at the end.
    /// A model whose [`Inspect::inspect_override`](crate::inspect::Inspect::inspect_override)
    /// returns a text prints that text.
    #[must_use]
    fn pretty_print(&self) -> String {
        if let Some(text) = self.__inspect_override() {
            return format!("{text}\n");
        }
        let lines = self.__inspect_lines(false);
        crate::inspect::pretty::<Self>(std::ptr::from_ref(self) as usize, &lines)
    }

    /// `pretty_print` as an element of a list, starting at column `indent`, without the newline.
    #[doc(hidden)]
    fn __pretty_at(&self, indent: usize) -> String {
        if let Some(text) = self.__inspect_override() {
            return text;
        }
        let lines = self.__inspect_lines(false);
        crate::inspect::pretty_at::<Self>(std::ptr::from_ref(self) as usize, &lines, indent)
    }

    /// Rails `Model.attributes_for_inspect`: the columns `inspect` and `pretty_print` list, in
    /// order; `None` is Rails' `:all` (every column, the default).
    #[must_use]
    fn attributes_for_inspect() -> Option<Vec<crate::write::dirty::ColumnRef<Self>>> {
        crate::inspect::listed::<Self>().map(|names| {
            names
                .iter()
                .map(|n| crate::write::dirty::ColumnRef::named(n))
                .collect()
        })
    }

    /// Rails `Model.attributes_for_inspect = [:id, :title]`: `inspect` and `pretty_print` list
    /// only these columns, in this order (`full_inspect` still lists every one). The setting is
    /// process-wide; dropping the returned guard restores the previous list
    /// ([`keep`](crate::inspect::InspectList::keep) leaves it set).
    fn set_attributes_for_inspect(
        columns: impl crate::inspect::InspectColumns<Self>,
    ) -> crate::inspect::InspectList<Self> {
        crate::inspect::InspectList::set(Some(columns.__names()))
    }

    /// Rails `Model.attributes_for_inspect = :all`: every column (the default).
    fn set_attributes_for_inspect_all() -> crate::inspect::InspectList<Self> {
        crate::inspect::InspectList::set(None)
    }

    /// Rails' `Model.inspect` (the class): `Topic(id: integer, title: string, ..)`, each column
    /// of the live table with Rails' type name, or `Topic(Table doesn't exist)`.
    fn inspect_class<E: Executor>(db: &E) -> impl Future<Output = Result<String>> + Send {
        crate::inspect::class::<Self, E>(db)
    }

    /// `#[model(inspect)]` routes this to [`Inspect::inspect_attribute`](crate::inspect::Inspect).
    #[doc(hidden)]
    fn __inspect_attribute(
        &self,
        _column: crate::write::dirty::ColumnRef<Self>,
        shown: String,
    ) -> String {
        shown
    }

    /// `#[model(inspect)]` routes this to [`Inspect::inspect_override`](crate::inspect::Inspect).
    #[doc(hidden)]
    fn __inspect_override(&self) -> Option<String> {
        None
    }

    /// Rails' `attribute_for_inspect(:name)`: the column's value as `inspect` writes it (a string
    /// over 50 characters is cut and ends in `...`, a NULL is `nil`, a filtered column
    /// `[FILTERED]`).
    #[must_use]
    fn attribute_inspect<C: Column<Model = Self>>(&self, _column: C) -> String {
        let at = Self::COLUMNS.iter().position(|c| c.name == C::NAME);
        match (at, at.and_then(|i| self.__bind_at(i))) {
            (Some(i), Some(b)) => self.__inspect_attribute(
                crate::write::dirty::ColumnRef::named(Self::COLUMNS[i].name),
                crate::inspect::attribute::<Self>(Self::COLUMNS[i].field, &b),
            ),
            _ => "nil".to_owned(),
        }
    }

    /// `#[model(cache_versioning)]` (Rails `cache_versioning`): `cache_key` carries no
    /// timestamp, `cache_version` does.
    #[doc(hidden)]
    const CACHE_VERSIONING: bool = false;
    /// `#[model(collection_cache_versioning)]`: a query's `cache_key` is stable, its
    /// `cache_version` is `"<size>-<timestamp>"`.
    #[doc(hidden)]
    const COLLECTION_CACHE_VERSIONING: bool = false;
    /// `#[model(cache_timestamp_format = number)]`.
    #[doc(hidden)]
    const CACHE_FORMAT: crate::integration::CacheFormat = crate::integration::CacheFormat::Usec;
    /// Rails `model_name.cache_key`: the struct's name, snake-cased and pluralised, unless
    /// `#[model(cache_key = "..")]`.
    #[doc(hidden)]
    const CACHE_KEY_NAME: &'static str = Self::TABLE;
    /// `false` for `#[model(view)]`: nothing writes to it.
    #[doc(hidden)]
    const WRITABLE: bool = true;
    /// `#[model(ignored_columns)]`: the table has columns the struct leaves out, so `to_sql_inline`
    /// (Rails `to_sql`) lists the columns instead of `"table".*`.
    #[doc(hidden)]
    const IGNORED_COLUMNS: bool = false;
    /// `#[model(ignored_columns = ["a", "b"])]` (Rails `ignored_columns`): the names the table
    /// has and the struct leaves out, for reflection only.
    #[doc(hidden)]
    const IGNORED_COLUMN_NAMES: &'static [&'static str] = &[];
    /// `#[model(param_delimiter = ",")]`: what joins a composite key in `to_param`.
    #[doc(hidden)]
    const PARAM_DELIMITER: &'static str = "_";
    /// The largest non-NULL `#[timestamp(updated)]` value of this record (Rails
    /// `max_updated_column_timestamp`).
    #[doc(hidden)]
    fn __cache_timestamp(&self) -> Option<Timestamp> {
        None
    }
    /// The first `#[timestamp(updated)]` value (Rails `:updated_at`): what a loaded collection's
    /// cache key reads.
    #[doc(hidden)]
    fn __collection_timestamp(&self) -> Option<Timestamp> {
        None
    }
    /// `#[model(to_param = field)]`: the field's text, `None` when blank.
    #[doc(hidden)]
    fn __param_suffix(&self) -> Option<String> {
        None
    }

    /// How many statements a write on this model sends.
    type Write: WriteKind;

    /// Whether the model declared `#[model(callbacks)]` and so has an `impl Callbacks`.
    #[doc(hidden)]
    const HOOKED: bool = false;

    /// Whether the model declared `#[model(inspect)]` and so has an `impl Inspect`.
    #[doc(hidden)]
    const OWN_INSPECT: bool = false;

    /// The `#[validate(..)]` rules the fields declare, in field order.
    #[doc(hidden)]
    const RULES: &'static [crate::validate::RuleInfo] = &[];

    /// Every rule the model's fields declare (Rails `Model.validators`); a model-level
    /// `validate = f` is not a validator.
    #[must_use]
    fn validators() -> &'static [crate::validate::RuleInfo] {
        Self::RULES
    }

    /// The rules declared on one column (Rails `Model.validators_on(:name)`).
    #[must_use]
    fn validators_on<C: Column<Model = Self>>(
        _column: C,
    ) -> Vec<&'static crate::validate::RuleInfo> {
        Self::RULES.iter().filter(|r| r.column == C::NAME).collect()
    }

    /// Whether a field declares `#[validate(..)]`.
    #[doc(hidden)]
    const VALIDATED: bool = false;

    /// The `has_many .. presence` relations (Rails `validates :players, presence: true`): a new owner with none
    /// attached is `blank`.
    #[doc(hidden)]
    const PRESENT_RELATIONS: &'static [&'static str] = &[];

    /// The `has_one .. required` relations (Rails `has_one :x, required: true`): a new owner with none
    /// attached `must exist`. Checked on create only, like `presence`.
    #[doc(hidden)]
    const REQUIRED_RELATIONS: &'static [&'static str] = &[];

    /// The `has_many` relations with `size(..)` or `presence`.
    #[doc(hidden)]
    const SIZED_RELATIONS: &'static [crate::write::Size] = &[];

    /// The `size(..)` and `presence` rules of this stored record, over the children the table holds, but for the
    /// relations named in `_but`.
    #[doc(hidden)]
    fn __stored_sizes<E: Executor>(
        &self,
        _db: &E,
        _but: &[&'static str],
        _errors: &mut crate::error::ValidationErrors,
    ) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }

    /// The `#[validate(..)]` rules over what a write sets.
    #[doc(hidden)]
    fn __validate(_draft: &Draft<'_, Self>, _errors: &mut crate::error::ValidationErrors) {}

    /// Whether a field declares a rule that needs a query (`uniqueness`).
    #[doc(hidden)]
    const QUERY_RULES: bool = false;

    /// Every rule in the order the fields and rules are declared (Rails runs validations in declaration
    /// order, so `errors` lists a `taken` where its `validates` stood). The default is the sync
    /// rules; a model with query rules generates both, interleaved.
    #[doc(hidden)]
    fn __validate_ordered<E: Executor>(
        draft: &Draft<'_, Self>,
        _db: &E,
        errors: &mut crate::error::ValidationErrors,
    ) -> impl Future<Output = Result<()>> + Send {
        if Self::VALIDATED {
            Self::__validate(draft, errors);
        }
        std::future::ready(Ok(()))
    }

    /// Whether a `belongs_to .. default = f` runs before validation.
    #[doc(hidden)]
    const DEFAULTS: bool = false;

    /// The `belongs_to` defaults: each NULL key takes the parent its `default` fn names.
    #[doc(hidden)]
    fn __defaults<E: Executor>(
        _draft: &mut Draft<'_, Self>,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    /// The key column and this record's key, when the model has one.
    #[doc(hidden)]
    fn __key_bind(&self) -> Option<(&'static [&'static str], Bind)> {
        None
    }

    /// The columns a `#[model(query_constraints = (..))]` row is addressed by; empty when
    /// the row is addressed by its key.
    #[doc(hidden)]
    const CONSTRAINTS: &'static [&'static str] = &[];

    /// Rails `query_constraints_list` for a model that may have no primary key: the declared
    /// `#[model(query_constraints = (..))]` columns, else `None`. A keyed model's list also falls back to a
    /// composite key ([`Keyed::query_constraints_list`]).
    #[must_use]
    fn declared_query_constraints() -> Option<&'static [&'static str]> {
        (!Self::CONSTRAINTS.is_empty()).then_some(Self::CONSTRAINTS)
    }

    /// This record's address when the model declares `query_constraints`: each constraint
    /// column with the value the record holds (`Bind::Null` for a `None`, matched `IS NULL`).
    #[doc(hidden)]
    fn __address(&self) -> Option<Vec<(&'static str, Bind)>> {
        None
    }

    /// The callback chain of a `#[model(callbacks)]` model (`None` for the others).
    #[doc(hidden)]
    #[must_use]
    fn __chain() -> Option<&'static crate::write::callbacks::ChainCore> {
        None
    }
    /// Decode a row a query loaded and run the chain's `after_find` / `after_initialize`:
    /// the one place a loaded row is built (eager loads and raw rows go through it too).
    #[doc(hidden)]
    fn __found(row: &Row, start: usize) -> Result<Self> {
        let model = Self::__from_row(row, start)?;
        model.__run_found();
        Ok(model)
    }
    /// Run the chain's `after_find` / `after_initialize` for this loaded row: [`Self::__found`]
    /// for a reader that decodes a row before it knows whether it keeps it.
    #[doc(hidden)]
    fn __run_found(&self) {
        if Self::HOOKED
            && let Some(chain) = Self::__chain()
        {
            chain.__found(self);
        }
    }
    /// This row with the given columns set to the given values, in memory only (what
    /// `touch_later` hands back before its `UPDATE` is sent).
    #[doc(hidden)]
    fn __with_binds(&self, sets: &[(&'static str, Bind)]) -> Self {
        let mut row = self.clone();
        for (name, bind) in sets {
            row.__set_bind(name, bind);
        }
        row.__set_references(sets);
        row
    }
    /// Set the polymorphic references of this row whose columns are among `sets`, in memory only.
    #[doc(hidden)]
    fn __set_references(&mut self, _sets: &[(&'static str, Bind)]) {}
    /// Set one column of this row to `bind`, in memory only.
    #[doc(hidden)]
    fn __set_bind(&mut self, _name: &str, _bind: &Bind) {}

    /// Whether a column says `#[column(normalize = f)]`.
    #[doc(hidden)]
    const NORMALIZES: bool = false;

    /// `#[column(initial = f)]`: what a new record holds before anything is set (Rails
    /// `column_defaults`); a value equal to it is not a change.
    #[doc(hidden)]
    #[must_use]
    fn __initial() -> Vec<(&'static str, Bind)> {
        Vec::new()
    }

    /// The `#[transient]` attributes with `#[column(initial = f)]`, by name.
    #[doc(hidden)]
    #[must_use]
    fn __transient_initial() -> Vec<(&'static str, Bind)> {
        Vec::new()
    }

    /// `#[column(normalize = f)]`: the value `f` makes of what is written to `column`.
    #[doc(hidden)]
    #[must_use]
    fn __normalize(_column: &str, bind: Bind) -> Bind {
        bind
    }

    /// Rails `normalize_value_for(:name, value)`: what assigning `value` to the column makes of it,
    /// through its `normalize` function when it has one. No record is needed.
    #[must_use]
    fn normalize_value_for<C, V, W>(column: C, value: V) -> Option<C::Type>
    where
        C: Column<Model = Self> + crate::write::SetKey<Self, V, W>,
    {
        let mut sets = Vec::new();
        column.__put(value, &mut sets);
        let (name, bind) = sets.pop()?;
        C::Type::from_bind(&Self::__normalize(name, bind))
    }

    /// The values of a new row once the columns it left unset are generated, its secure tokens
    /// filled and its normalizers run: what validates and what is inserted.
    #[doc(hidden)]
    #[must_use]
    fn __generated(values: Vec<(&'static str, Bind)>) -> Vec<(&'static str, Bind)> {
        values
    }

    /// Turn a virtual `password` among the values of a write into its digest
    /// (`#[has_secure_password]`); without `make`, only clear the digest of a NULL password.
    #[doc(hidden)]
    fn __assigned<V: crate::password::AssignedValues>(_values: &mut V, _make: bool) {}

    /// The virtual attributes `__assigned` hashes (`~password`).
    #[doc(hidden)]
    const PASSWORDS: &'static [&'static str] = &[];

    /// The columns a new row must be given (NOT NULL, no default, not generated): `create`
    /// is `Error::Validation` (`Blank`) for one left unset.
    #[doc(hidden)]
    const REQUIRED: &'static [&'static str] = &[];

    /// The name a `REQUIRED` column's error is filed under when it is not the column's own: `(key column,
    /// belongs_to, true)`, which `must exist`, and `(digest column, virtual password, false)`.
    #[doc(hidden)]
    const REQUIRED_AS: &'static [(&'static str, &'static str, bool)] = &[];

    /// The bit of a validation context of this model, by name (0 for none it knows).
    #[doc(hidden)]
    #[must_use]
    fn __context_mask(_name: crate::validate::ContextName) -> u64 {
        0
    }

    /// The value cast as the column's precision and scale say (`#[transient(decimal(..))]`), else
    /// as a decimal with neither.
    #[doc(hidden)]
    #[must_use]
    fn __cast_decimal(_column: &str, input: crate::validate::DecimalInput) -> Bind {
        crate::validate::DecimalCast::new(None, None).bind(input)
    }

    /// Whether a `#[column(generate)]` column must be filled by the time the row is sent.
    #[doc(hidden)]
    const GENERATED: bool = false;

    /// `#[column(generate)]`: `Error::Validation` (`Blank`) for a column still unset when the
    /// INSERT is about to be sent, whether or not validation ran.
    #[doc(hidden)]
    fn __check_generated(_new: &Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __before_write_in<E: Primary>(
        _draft: &mut Draft<'_, Self>,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __validate_in<E: Primary>(
        _draft: &Draft<'_, Self>,
        _errors: &mut crate::error::ValidationErrors,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __after_validation_in<E: Primary>(
        _draft: &mut Draft<'_, Self>,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __before_delete(&self) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __before_delete_in<E: Primary>(&self, _db: &E) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __after_write<E: Executor>(
        &self,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __after_write_in<E: Primary + Lockable>(
        &self,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __before_commit_in(
        &self,
        _op: Op,
        _tx: &crate::exec::Transaction<'_>,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __after_commit_in(
        &self,
        _op: Op,
        _db: &crate::exec::Db,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    #[doc(hidden)]
    fn __before_commit(&self, _op: Op) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __after_commit(&self, _op: Op, _in_order: bool) -> Result<()> {
        Ok(())
    }
    #[doc(hidden)]
    fn __after_rollback(&self, _op: Op, _in_order: bool) -> Result<()> {
        Ok(())
    }

    /// Whether a `belongs_to(.., touch)` relation moves a parent's `updated_at` when this
    /// model is written.
    #[doc(hidden)]
    const TOUCHES: bool = false;

    /// Touch the parents of the `touch` relations: this record's, and `old`'s when it
    /// pointed elsewhere before an update. `counted`: `Some(true)` when a `__count_parents` call
    /// follows for this write (create or delete), and it carries the stamp of a relation with both
    /// `touch` and `counter_cache` (one `UPDATE`); `None` for a touch, which moves no counter.
    #[doc(hidden)]
    fn __touch_parents<E: Executor>(
        &self,
        _old: Option<&Self>,
        _counted: Option<bool>,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    /// Whether a `belongs_to(.., counter_cache = field)` relation keeps a count on a parent.
    #[doc(hidden)]
    const COUNTS: bool = false;

    /// The count columns this model keeps for its children: each active
    /// `has_many(.., counter_cache = col)` names one (Rails `counter_cache_column?`).
    #[must_use]
    fn counter_cache_columns() -> Vec<&'static str> {
        Vec::new()
    }

    /// Each `belongs_to(.., counter_cache = field)`: the counters this model already moves, so a `has_many` that names the same column does not
    /// count the row twice (Rails `inverse_updates_counter_cache?`).
    #[doc(hidden)]
    #[must_use]
    fn __counted_parents() -> Vec<CountedParent> {
        Vec::new()
    }

    /// Move the counters of the parents: `delta` 1 for a create, -1 for a delete, 0 for an
    /// update (then `old` is the record before it). `merge`: the write also runs the touch of
    /// `__touch_parents` (it skips the relations counted here), so the counter `UPDATE` of a
    /// relation with both `touch` and `counter_cache` carries the stamp and the lock bump too.
    #[doc(hidden)]
    fn __count_parents<E: Executor>(
        &self,
        _old: Option<&Self>,
        _delta: i8,
        _merge: bool,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    /// Whether a `has_many`/`has_one` relation has a `dependent` option.
    #[doc(hidden)]
    const DEPENDENTS: bool = false;

    /// `#[model(destroy_async_batch_size = n)]`: how many children one `destroy_async` job of this owner takes
    /// (Rails `destroy_association_async_batch_size`); all of them without it.
    #[doc(hidden)]
    const DESTROY_ASYNC_BATCH_SIZE: Option<usize> = None;

    /// `#[model(strict_loading_by_default = ..)]` (Rails `self.strict_loading_by_default = ..`): `true` makes every
    /// record of the model strict, however it was read (`find` answers the plain record), `false` none of them.
    /// `None`, the model says nothing: [`set_strict_loading_by_default`](crate::load::set_strict_loading_by_default)
    /// decides.
    #[doc(hidden)]
    const STRICT_BY_DEFAULT: Option<bool> = None;

    /// What a record of a fixture is (feature `fixtures`): the model, or for a model that is
    /// strict by default the loaded form with strict loading off (Rails `FixtureSet#find`).
    type OfFixture: FixtureRecord<Model = Self>;

    /// The strict-loading mode of a plain record (Rails `self.strict_loading_mode`): what
    /// `#[model(strict_loading_mode = "n_plus_one_only")]` declares.
    #[doc(hidden)]
    type StrictMode: crate::load::StrictMode;

    /// Run the `dependent` options of the relations, before the record's own `DELETE`.
    /// `force` is false for a soft delete: a `has_and_belongs_to_many` join row stays.
    #[doc(hidden)]
    fn __dependents<E: Executor>(
        &self,
        _db: &E,
        _force: bool,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    /// Whether a `belongs_to` has a `dependent` option (Rails `dependent: :destroy` / `:delete`).
    #[doc(hidden)]
    const DEPENDENTS_AFTER: bool = false;

    /// Run the `dependent` options of the `belongs_to` relations, after the record's own `DELETE`.
    #[doc(hidden)]
    fn __dependents_after<E: Executor>(&self, _db: &E) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    /// Whether the model declared `#[model(default_scope = ..)]`.
    #[doc(hidden)]
    const SCOPED: bool = false;

    /// Whether the model declared a `default_scope_all_queries`.
    #[doc(hidden)]
    const ALL_QUERIES: bool = false;

    /// Every default scope of the model applied to an unscoped query, in the order
    /// declared.
    #[doc(hidden)]
    #[must_use]
    fn __default_scope(query: Query<Self>) -> Query<Self> {
        query
    }

    /// The default scopes declared `all_queries` applied to an unscoped query: the part
    /// of the default scope that also reaches a record's own `UPDATE`, `DELETE` and
    /// reload.
    #[doc(hidden)]
    #[must_use]
    fn __all_queries_scope(query: Query<Self>) -> Query<Self> {
        query
    }

    /// Whether the model is a single-table-inheritance subtype (`#[model(sti(..))]`).
    #[doc(hidden)]
    const STI: bool = false;
    /// A subtype that is its own base class (`sti(.., base = Self)`).
    #[doc(hidden)]
    const STI_OWN_BASE: bool = false;

    /// Whether `__sti_default` or `__sti_create_default` names a discriminator.
    #[doc(hidden)]
    const STI_DEFAULTS: bool = false;

    /// The model's `uniqueness` rules.
    #[doc(hidden)]
    const UNIQUE_RULES: &'static [crate::validate::UniqueRule] = &[];

    /// The `uniqueness` rules of the types above this one (`sti(.., within = [Base, Parent])`), in that order.
    #[doc(hidden)]
    const UNIQUE_RULES_ABOVE: &'static [&'static [crate::validate::UniqueRule]] = &[];

    /// The name of the family's base model, for a subtype (`sti(.., within = [Base])`).
    #[doc(hidden)]
    #[must_use]
    fn __sti_base_name() -> Option<&'static str> {
        None
    }

    /// The model whose class attributes this one inherits: the base class, or for a subtype that is its own base
    /// the root of the family above it.
    #[doc(hidden)]
    #[must_use]
    fn __sti_family_name() -> &'static str {
        Self::base_class_name()
    }

    /// Rails `sti_name`: what a subtype writes in its inheritance column (its kind's stored
    /// text, `"Namespaced::Company"` when the kind says so); the model's name for a model
    /// that is not a subtype.
    #[must_use]
    fn sti_name() -> String {
        match Self::__sti_default() {
            Some((_, Bind::Text(text) | Bind::Enum(_, text))) => text,
            _ => Self::NAME.to_owned(),
        }
    }

    /// Rails `base_class`: the name of the root model of this model's family (itself for a
    /// base model).
    #[must_use]
    fn base_class_name() -> &'static str {
        Self::__sti_base_name().unwrap_or(Self::NAME)
    }

    /// Rails `base_class?`: the model is the root of its family, not a subtype. A subtype below an abstract class says
    /// `sti(.., base = Self)` and is its own base.
    #[must_use]
    fn base_class() -> bool {
        !Self::STI || Self::STI_OWN_BASE
    }

    /// Rails `abstract_class?`: a model maps a table, so it never is (an abstract parent is an
    /// [`AbstractModel`], which has no table and no create shape).
    #[must_use]
    fn abstract_class() -> bool {
        false
    }

    /// Rails `descends_from_active_record?`: the model is a base model (a subtype of a
    /// single-table family is not).
    #[must_use]
    fn descends_from_base() -> bool {
        !Self::STI
    }

    /// The subtype's `type IN (..)` condition on an unscoped query. Unlike a default scope
    /// it survives `unscoped()` and `raw()`, as Rails' type condition does.
    #[doc(hidden)]
    #[must_use]
    fn __sti_scope(query: Query<Self>) -> Query<Self> {
        query
    }

    /// The discriminator column and this subtype's own value, written on create.
    #[doc(hidden)]
    #[must_use]
    fn __sti_default() -> Option<(&'static str, Bind)> {
        None
    }

    /// The discriminator a create starts with when it names none: the base's
    /// `sti(.., default = Kind::A)` (Rails' `inheritance_column` default).
    #[doc(hidden)]
    #[must_use]
    fn __sti_create_default() -> Option<(&'static str, Bind)> {
        None
    }

    /// Read a record from named column values, the way another model's row holds them
    /// (`becomes`). A column the row lacks is `Error::Decode`.
    #[doc(hidden)]
    fn __from_named(_get: &dyn Fn(&str) -> Option<Bind>) -> Result<Self> {
        Err(Error::Configuration(
            "`becomes` needs a target that declares `sti(..)` and has no `#[polymorphic]` field"
                .to_string(),
        ))
    }

    /// Rails `becomes`: this row read as another model over the same table, every
    /// attribute kept (the discriminator too). A column the target needs that this model
    /// does not hold, or whose value the target cannot read, is `Error::Decode`.
    fn becomes<T: Model>(&self) -> Result<T> {
        let binds = self.__binds();
        T::__from_named(&|name| {
            crate::model::column_index(Self::COLUMNS, name).and_then(|at| binds.get(at).cloned())
        })
    }

    /// Rails `becomes!`: as `becomes`, and the target's own discriminator value is written
    /// into the result (`type` changes to the target's).
    fn becomes_as<T: Model>(&self) -> Result<T> {
        let binds = self.__binds();
        let own = T::__sti_default();
        T::__from_named(&|name| {
            if let Some((column, value)) = &own
                && *column == name
            {
                return Some(value.clone());
            }
            crate::model::column_index(Self::COLUMNS, name).and_then(|at| binds.get(at).cloned())
        })
    }

    /// Rails `becomes!` with its change tracking: the target read from this row, the source's
    /// discriminator still the stored value and the target's own discriminator pending, so
    /// `attribute_change(Target::kind)` reads `(source, target)` (`cabbage.custom_type_change`).
    /// A target without `sti(..)` is `Error::Configuration`, as for `becomes`.
    fn becomes_as_changes<T: Writable + Keyed>(&self) -> Result<T::Changes<OneRow>> {
        let Some((column, value)) = T::__sti_default() else {
            return Err(Error::Configuration(
                "`becomes_as_changes` needs a target that declares `sti(..)`".to_string(),
            ));
        };
        let record: T = match self.becomes() {
            Ok(record) => record,
            Err(first) => {
                // The row's discriminator is NULL (a base row), which the target's `Kind` cannot
                // hold: read it with the target's own kind and remember the stored NULL.
                let Ok(record) = self.becomes_as::<T>() else {
                    return Err(first);
                };
                let was = Bind::Null(match &value {
                    Bind::I32(_) => LogicalType::Integer,
                    _ => LogicalType::Text,
                });
                return Ok(Changes::for_record(record)
                    .set_named(column, value)
                    .stored_as(column, was)
                    .into());
            }
        };
        Ok(Changes::for_record(record).set_named(column, value).into())
    }

    /// The record together with the relations `L` loaded.
    type Loaded<L: LoadSet<Self>>: Clone + Debug + Send + Sync + 'static;

    /// The relations every [`Model::query`] loads (`#[model(default_load = [rel, ..])]`):
    /// Rails' `default_scope { includes(..) }`. `()` when the model names none.
    type DefaultLoads: LoadSet<Self>;

    /// The scope [`Model::query`] is over: `Self`, and for a model with a
    /// `default_eager_load` the scope that includes the joined tables, so a typed filter on one
    /// of them type-checks after `query()`.
    #[doc(hidden)]
    type QueryScope: crate::scope::Scope;

    /// The default load list as a value.
    #[doc(hidden)]
    fn __default_loads() -> Self::DefaultLoads;

    /// `L`, with the strict mark in front when the model is `#[model(strict_loading_by_default)]`
    /// (Rails `self.strict_loading_by_default = true`): the loads of the rows a relation
    /// preloads of this model.
    #[doc(hidden)]
    type ByDefault<L: LoadSet<Self>>: LoadSet<Self>;

    /// [`Model::ByDefault`] of values.
    #[doc(hidden)]
    fn __by_default<L: LoadSet<Self>>(
        values: L::Values,
    ) -> <Self::ByDefault<L> as LoadSet<Self>>::Values;

    /// The changeset of this model: one setter per column.
    type Changes<T>: From<Changes<Self, T>>;

    #[doc(hidden)]
    fn __loaded<L: LoadSet<Self>>(model: Self, values: L::Values) -> Self::Loaded<L>;

    /// The record and the loaded values of a loaded row (`__loaded` undone).
    #[doc(hidden)]
    fn __unloaded<L: LoadSet<Self>>(loaded: Self::Loaded<L>) -> (Self, L::Values);

    /// Read a record from the columns starting at `start`.
    #[doc(hidden)]
    fn __from_row(row: &Row, start: usize) -> Result<Self>;

    /// The current value of every column, in `COLUMNS` order.
    #[doc(hidden)]
    fn __binds(&self) -> Vec<Bind>;

    /// The current value of the column at position `at` of `COLUMNS` (`None` past the end):
    /// one column's bind, without building the whole [`Model::__binds`] row. `#[model]` writes
    /// it per column; this default reads it from the row.
    #[doc(hidden)]
    fn __bind_at(&self, at: usize) -> Option<Bind> {
        self.__binds().into_iter().nth(at)
    }

    /// The find-by-key, insert-every-column and update-by-key statement text `#[model]` wrote at
    /// compile time, or `None` for a model whose shape it does not write (a composite
    /// key, single-table inheritance, `select_star`, polymorphic columns, ..).
    #[doc(hidden)]
    #[must_use]
    fn __static_sql() -> Option<&'static StaticSql> {
        None
    }

    /// The `#[transient]` attributes and their values, in declaration order.
    #[doc(hidden)]
    fn __transient_binds(&self) -> Vec<(&'static str, Bind)> {
        Vec::new()
    }

    /// What the record holds in the `#[transient]` attribute `~name`; `None` when nothing was assigned: Rails'
    /// attribute is nil on a loaded record, and a field that is no `Option` then holds its type's default.
    #[doc(hidden)]
    fn __transient_held(&self, _name: &str) -> Option<Bind> {
        None
    }

    /// The column called `name`, looked up at run time (Rails `find_by("name" => ..)`); see
    /// [`DynColumn`].
    #[must_use]
    fn column_named(name: &str) -> Option<DynColumn<Self>> {
        DynColumn::named(name)
    }

    /// The names of the encrypted columns (Rails `encrypted_attributes`).
    #[must_use]
    fn encrypted_attributes() -> Vec<&'static str> {
        Self::COLUMNS
            .iter()
            .filter(|c| c.encryption.is_some())
            .map(|c| c.name)
            .collect()
    }

    /// The names of the deterministically encrypted columns (Rails
    /// `deterministic_encrypted_attributes`).
    #[must_use]
    fn deterministic_encrypted_attributes() -> Vec<&'static str> {
        Self::COLUMNS
            .iter()
            .filter(|c| c.encryption.is_some_and(|e| e.deterministic))
            .map(|c| c.name)
            .collect()
    }

    /// A query over every row, with the model's default scope.
    #[must_use]
    fn query() -> Query<Self, Self::QueryScope, Self::DefaultLoads> {
        Query::new().with_loads(Self::__default_loads()).rescope()
    }

    /// The number of rows a `has_many` reaches from each of `parents` already in hand, in one grouped
    /// statement per chunk and aligned to `parents`: `Post::count_for(Post::comments, &posts)`.
    /// `Post::comments.filter(..)` counts a subset. The same count `with_count` loads, for rows
    /// that were read without it.
    fn count_for<'a, A, I, E>(
        relation: A,
        parents: &'a [Self],
        db: &'a E,
    ) -> impl std::future::Future<Output = Result<Vec<i64>>> + Send + 'a
    where
        A: crate::load::CountArg<Self, I> + 'a,
        E: Executor,
    {
        let count = relation.into_count();
        async move { crate::load::Load::load(&count, parents, db).await }
    }

    /// [`Model::count_for`] keyed by the parents' key instead of aligned to the list:
    /// `Post::count_for_keyed(Post::comments, &posts)` is a `HashMap<Id<Post>, i64>`. A
    /// composite key is a tuple; a parent without a key has no entry.
    fn count_for_keyed<'a, A, I, E>(
        relation: A,
        parents: &'a [Self],
        db: &'a E,
    ) -> impl std::future::Future<
        Output = Result<std::collections::HashMap<<A::Rel as crate::load::Relation>::Key, i64>>,
    > + Send
           + 'a
    where
        A: crate::load::CountArg<Self, I> + 'a,
        E: Executor,
    {
        let count = relation.into_count();
        async move { count.load_keyed(parents, db).await }
    }

    /// A query over every row without the default scope (Rails `unscoped`).
    #[must_use]
    fn unscoped() -> Query<Self> {
        Query::raw()
    }

    /// Insert a row from a `NewPost` (or a `Post::new()` draft) and return it as the database
    /// stored it (Rails `Post.create(..)`).
    fn create<E, N>(new: N, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        E: Executor + Suits<Self::Write>,
        N: crate::write::NewRow<Self>,
    {
        crate::write::insert::<Self, E>(new.__values(), db)
    }

    /// The first row whose columns equal the ones `new` was given, else the row `new` creates
    /// (Rails `Tag.find_or_create_by(name: "rust")`).
    fn find_or_create_by<E, N>(new: N, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable + Keyed,
        E: crate::query::Writes<Self>,
        for<'s> crate::exec::Savepoint<'s>: Suits<Self::Write>,
        N: crate::write::NewRecord<Self> + Send,
    {
        let node = crate::write::pinned::<Self>(&new.__given()).unwrap_or(Node::Const(true));
        async move {
            let (row, _) = Query::<Self>::new()
                .find_or_create_node(node, new, db)
                .await?;
            Ok(row)
        }
    }

    /// A query over the rows matching a condition.
    fn filter<C, I>(condition: C) -> Query<Self, Self::QueryScope, Self::DefaultLoads>
    where
        C: IntoCond<Self::QueryScope, I>,
    {
        Self::query().filter(condition)
    }

    /// `INNER JOIN` the target of a relation (Rails `Order.joins(:customer)`): `Self::query().joins(..)`.
    fn joins<J, I>(relation: J) -> Query<Self, J::Inner, Self::DefaultLoads>
    where
        J: crate::query::JoinArg<Self::QueryScope, I>,
    {
        Self::query().joins(relation)
    }

    /// `LEFT JOIN` the target of a relation (Rails `left_joins`): `Self::query().left_joins(..)`.
    fn left_joins<J, I>(relation: J) -> Query<Self, J::Outer, Self::DefaultLoads>
    where
        J: crate::query::JoinArg<Self::QueryScope, I>,
    {
        Self::query().left_joins(relation)
    }

    /// [`left_joins`](Model::left_joins) under Rails' other name for it (`left_outer_joins`).
    fn left_outer_joins<J, I>(relation: J) -> Query<Self, J::Outer, Self::DefaultLoads>
    where
        J: crate::query::JoinArg<Self::QueryScope, I>,
    {
        Self::query().left_joins(relation)
    }

    /// Group the rows (Rails `Order.group(:status)`): `Self::query().group(..)`.
    fn group<G, I>(keys: G) -> crate::query::Grouped<Self::QueryScope, Self, G::Output>
    where
        G: crate::query::Projection<Self::QueryScope, I>,
    {
        Self::query().group(keys)
    }

    /// `SUM(expr)` over every row (Rails `Order.sum(:total)`); zero over no rows, as Rails.
    fn sum<X, I, E>(
        expr: X,
        db: &E,
    ) -> impl Future<Output = Result<Option<<X::Type as crate::expr::Summable>::Sum>>> + Send
    where
        X: crate::expr::IntoExpr + Send,
        X::Type: crate::expr::Summable,
        X::Scope: crate::scope::Within<Self::QueryScope, I>,
        E: Executor,
    {
        async move { Self::query().__in_sum(expr, db).await }
    }

    /// `MIN(expr)` over every row (Rails `minimum(:col)`); `None` over no rows.
    fn minimum<X, I, E>(expr: X, db: &E) -> impl Future<Output = Result<Option<X::Type>>> + Send
    where
        X: crate::expr::IntoExpr + Send,
        X::Scope: crate::scope::Within<Self::QueryScope, I>,
        E: Executor,
    {
        async move { Self::query().__in_minimum(expr, db).await }
    }

    /// `MAX(expr)` over every row (Rails `maximum(:col)`); `None` over no rows.
    fn maximum<X, I, E>(expr: X, db: &E) -> impl Future<Output = Result<Option<X::Type>>> + Send
    where
        X: crate::expr::IntoExpr + Send,
        X::Scope: crate::scope::Within<Self::QueryScope, I>,
        E: Executor,
    {
        async move { Self::query().__in_maximum(expr, db).await }
    }

    /// `AVG(expr)` over every row as a double (Rails `average(:col)`); `None` over no rows.
    fn average<X, I, E>(expr: X, db: &E) -> impl Future<Output = Result<Option<f64>>> + Send
    where
        X: crate::expr::IntoExpr + Send,
        X::Type: crate::expr::Summable,
        X::Scope: crate::scope::Within<Self::QueryScope, I>,
        E: Executor,
    {
        async move { Self::query().__in_average(expr, db).await }
    }

    /// A query that matches nothing and sends no SQL.
    #[must_use]
    fn none() -> Query<Self, Self::QueryScope, Self::DefaultLoads> {
        Self::query().none()
    }

    /// Every row.
    fn all<E: Executor>(db: &E) -> impl Future<Output = Result<Vec<Self>>> + Send {
        async move { crate::query::fetch_models::<Self, E>(Query::<Self>::new().into_ast(), db).await }
    }

    /// The first row matching a condition (no ORDER BY, like Rails `where(..).take`).
    fn find_by<C, I, E>(condition: C, db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        C: IntoCond<Self, I>,
        E: Executor,
    {
        // A plain `column = value` on a model with no scope reuses the text of the last one.
        let work = match find_by_statement::<Self, C, I>(&condition, db.dialect()) {
            Some(statement) => Ok(statement),
            None => Err(Query::<Self>::new().filter(condition).into_ast()),
        };
        async move {
            let rows = match work {
                Ok(statement) => crate::query::fetch_statement::<Self, E>(statement, db).await?,
                Err(mut ast) => {
                    ast.limit = Some(1);
                    crate::query::fetch_models::<Self, E>(ast, db).await?
                }
            };
            Ok(rows.into_iter().next())
        }
    }

    /// The first row, in primary-key order.
    fn first<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_first(db).await }
    }

    /// The last row, in primary-key order.
    fn last<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_last(db).await }
    }

    /// The second row in primary-key order (Rails `Post.second`).
    fn second<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_second(db).await }
    }

    /// The third row in primary-key order (Rails `Post.third`).
    fn third<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_third(db).await }
    }

    /// The fourth row in primary-key order (Rails `Post.fourth`).
    fn fourth<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_fourth(db).await }
    }

    /// The fifth row in primary-key order (Rails `Post.fifth`).
    fn fifth<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_fifth(db).await }
    }

    /// The row before the last in primary-key order (Rails `Post.second_to_last`).
    fn second_to_last<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_second_to_last(db).await }
    }

    /// The row two before the last in primary-key order (Rails `Post.third_to_last`).
    fn third_to_last<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
    where
        Self: Ordered,
    {
        async move { Query::<Self>::new().__in_third_to_last(db).await }
    }

    /// Any `n` rows, no order added (Rails `Post.take(n)`).
    fn take_n<E: Executor>(n: u64, db: &E) -> impl Future<Output = Result<Vec<Self>>> + Send {
        async move { Query::<Self>::new().__in_take_n(n, db).await }
    }

    /// Load every row and delete each through its own `destroy`, hooks and `dependent:`
    /// relations included (Rails `Post.destroy_all`); answers the deleted records. One
    /// `DELETE` with no hooks is `Post::query().all_rows().delete_all().on(&db)`.
    fn destroy_all<E>(db: &E) -> impl Future<Output = Result<Vec<Self>>> + Send
    where
        Self: Record + Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { Query::<Self>::new().__in_destroy_all(db).await }
    }

    /// [`destroy_all`](Self::destroy_all) of the rows matching a condition (Rails
    /// `Post.destroy_by(..)`).
    fn destroy_by<C, I, E>(condition: C, db: &E) -> impl Future<Output = Result<Vec<Self>>> + Send
    where
        Self: Record + Writable,
        C: IntoCond<Self, I>,
        E: Executor + Suits<Self::Write>,
    {
        let query = Query::<Self>::new().filter(condition);
        async move { query.__in_destroy_all(db).await }
    }

    /// One `DELETE` of the rows matching a condition, no hooks (Rails `Post.delete_by(..)`).
    fn delete_by<C, I, E>(condition: C, db: &E) -> impl Future<Output = Result<u64>> + Send
    where
        Self: Writable,
        C: IntoCond<Self, I>,
        E: Executor + Suits<Self::Write>,
    {
        let query = Query::<Self>::new().filter(condition);
        async move { query.__in_delete_all(db).await }
    }

    /// The only row (Rails `sole`): `Error::NotFound` for none, `Error::MultipleRows` for more.
    fn sole<E: Executor>(db: &E) -> impl Future<Output = Result<Self>> + Send {
        async move { Query::<Self>::new().__in_sole(db).await }
    }

    /// Whether the table has a row.
    fn exists<E: Executor>(db: &E) -> impl Future<Output = Result<bool>> + Send {
        async move { Query::<Self>::new().__in_exists(db).await }
    }

    /// One page of rows in primary-key order, and the total. Pages start at 1.
    fn paginate<E: Executor>(
        page: u64,
        page_size: u64,
        db: &E,
    ) -> impl Future<Output = Result<Page<Self>>> + Send {
        async move {
            Query::<Self>::new()
                .__in_paginate(page, page_size, db)
                .await
        }
    }

    /// The number of rows.
    fn count<E: Executor>(db: &E) -> impl Future<Output = Result<i64>> + Send {
        async move { crate::query::count_rows::<E>(Query::<Self>::new().into_ast(), db).await }
    }
}

/// The points where application code joins a write, one function each. `#[model(callbacks)]`
/// on the struct says the application provides `impl Callbacks for Post`; every function
/// has a default that does nothing.
///
/// [`callbacks`](Self::callbacks) registers any number per point of Rails' chain. A model with
/// callbacks writes in a transaction, its own on the pool, else the open one (its `Write` is
/// `MultiStatement`): `after_write` can fail a write whose
/// statement has already run, and only a transaction can take that statement back.
pub trait Callbacks: Record {
    /// Register callbacks: any number per point (`before_validation`, `before_save`,
    /// `around_save`, `after_commit`, ..), in Rails' order. See [`crate::write::callbacks`].
    fn callbacks(_chain: &mut crate::write::callbacks::Chain<Self>) {}
    /// What [`callbacks`](Self::callbacks) registers.
    #[doc(hidden)]
    #[must_use]
    fn __registered() -> crate::write::callbacks::ChainCore {
        let mut chain = crate::write::callbacks::Chain::new();
        Self::callbacks(&mut chain);
        chain.into_core()
    }

    /// Normalise or reject a row about to be inserted. `Err` halts the write: no
    /// statement is sent and the call returns the error unchanged; `Error::Aborted` is
    /// the Rails `throw :abort`, see [`Error::aborted`].
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }

    /// Normalise or reject the changes about to be written; `Draft::record` is the
    /// row they apply to. Runs even when nothing differs, before the comparison.
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }

    /// [`before_create`](Self::before_create) / [`before_update`](Self::before_update) that may
    /// read and write: it receives the executor the write runs on, so a hook can create or
    /// look at other rows (`before_save { Book.create; throw :abort }`). An `Err` stops the
    /// write; the rows the hook wrote are the caller's transaction to keep or roll back.
    /// Runs right after `before_create` / `before_update`.
    fn before_save_in<E: Primary>(
        _draft: &mut Draft<'_, Self>,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::BeforeWriteIn);
        std::future::ready(Ok(()))
    }

    /// A rule that reads the database (Rails `validate :author_is_active`, with a query in it): it receives the
    /// executor the write runs on, and adds what is wrong to `errors`. Runs after the declared rules and
    /// the chain's `validate` callbacks, whether or not they passed. An `Err` stops the write and is
    /// returned unchanged.
    ///
    /// A check without a database (`valid()`) does not run it, as it does not run `uniqueness`.
    fn validate_in<E: Primary>(
        _draft: &Draft<'_, Self>,
        _errors: &mut crate::error::ValidationErrors,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::ValidateIn);
        std::future::ready(Ok(()))
    }

    /// The chain's `after_validation` that may read and write: it receives the executor the write runs
    /// on. Runs after those callbacks, whether or not the rules passed; a failed rule is what the write
    /// returns. For `before_validation`, use [`before_save_in`](Self::before_save_in), which runs
    /// before the rules.
    ///
    /// A check without a database (`valid()`) does not run it.
    fn after_validation_in<E: Primary>(
        _draft: &mut Draft<'_, Self>,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::AfterValidationIn);
        std::future::ready(Ok(()))
    }

    /// Stop or allow a delete.
    fn before_destroy(&self) -> Result<()> {
        Ok(())
    }

    /// [`before_destroy`](Self::before_destroy) that may read: it receives the executor the delete
    /// runs on, so a hook can look at the record's associations (`raise unless students.empty?`)
    /// or other rows before the delete. An `Err` stops the delete and, with it, the transaction
    /// the call holds. Runs after `before_destroy` and before the `before_destroy` chain.
    fn before_destroy_in<E: Primary>(&self, _db: &E) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::BeforeDeleteIn);
        std::future::ready(Ok(()))
    }

    /// After the statement, on the same transaction: an `Err` fails the call, so the
    /// block that holds the transaction rolls back (Rails: an exception in an
    /// `after_save` rolls back the save). `self` is the row as stored (the deleted row
    /// for `Op::Delete`).
    ///
    /// Rails has no single name for this: it is `after_save` and `after_destroy` in one hook,
    /// told apart by `op`. To register Rails-named callbacks one by one (`after_save`,
    /// `after_destroy`, `after_commit`, ...), use [`callbacks`](Self::callbacks).
    fn after_write<E: Executor>(
        &self,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::AfterWrite);
        std::future::ready(Ok(()))
    }

    /// [`after_write`](Self::after_write) that may take a row lock: it receives a
    /// [`Lockable`] primary executor, so the hook can lock the row it
    /// just stored (`after_save { with_lock { } }`) or any other. An `Err` fails the call like
    /// `after_write`. Runs right after `after_write`.
    fn after_write_in<E: Primary + Lockable>(
        &self,
        _op: Op,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::AfterWriteIn);
        std::future::ready(Ok(()))
    }

    /// After the enclosing transaction commits, in the order the writes were made. It
    /// cannot fail the write. Dropped, not run, when a savepoint around the write rolls
    /// back.
    fn after_commit(&self, _op: Op) {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::AfterCommit);
    }

    /// Just before the outermost transaction commits, inside it, once per row (Rails
    /// `before_commit { update(..) }`): it receives the transaction, so it may write; its
    /// writes commit with the rest and an `Err` rolls the whole transaction back. What the
    /// hook's own writes queue does not run its `before_commit_in` again.
    ///
    /// # Errors
    ///
    /// An `Err` is how the hook aborts: the commit is not issued, the transaction rolls back
    /// (the hook's writes and the transaction's own), and `commit` returns that error.
    fn before_commit_in(
        &self,
        _op: Op,
        _tx: &crate::exec::Transaction<'_>,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::BeforeCommitIn);
        std::future::ready(Ok(()))
    }

    /// After the outermost transaction committed, on the pool, once per row, in the order the
    /// writes were made (Rails `after_commit { update(..) }`): it may write, each write a
    /// transaction of its own. An `Err` is the error of the commit call, the commit stands.
    /// Guard on `op` as Rails guards with `on:` — a write made here runs this hook again.
    ///
    /// # Errors
    ///
    /// An `Err` surfaces as the commit's error after the `COMMIT`: the data stays committed and
    /// the remaining rows' hooks are not run.
    fn after_commit_in(
        &self,
        _op: Op,
        _db: &crate::exec::Db,
    ) -> impl Future<Output = Result<()>> + Send {
        crate::write::probe::ran::<Self>(crate::write::probe::Hook::AfterCommitIn);
        std::future::ready(Ok(()))
    }

    /// After the write was undone: the transaction rolled back or failed to commit, or a
    /// savepoint around the write rolled back. Also run when the block was left by a panic
    /// or a dropped future, and for a guard dropped without `commit` or `rollback`.
    fn after_rollback(&self, _op: Op) {}
}

/// A stored record as a draft reads it: its columns by position.
#[doc(hidden)]
pub trait Bound: std::any::Any + Send + Sync {
    fn bound(&self, at: usize) -> Option<Bind>;
    /// Every column.
    fn binds(&self) -> Vec<Bind>;
    /// [`Model::__transient_held`].
    fn transient(&self, name: &str) -> Option<Bind>;
    /// [`Model::__transient_binds`].
    fn transients(&self) -> Vec<(&'static str, Bind)>;
}

impl<M: Model> Bound for M {
    fn bound(&self, at: usize) -> Option<Bind> {
        self.__bind_at(at)
    }
    fn binds(&self) -> Vec<Bind> {
        self.__binds()
    }
    fn transient(&self, name: &str) -> Option<Bind> {
        self.__transient_held(name)
    }
    fn transients(&self) -> Vec<(&'static str, Bind)> {
        self.__transient_binds()
    }
}

/// The values a `before_*` hook sees and may change: the columns the create shape or
/// the changeset sets, by typed column.
pub struct Draft<'a, M: Model> {
    #[doc(hidden)]
    pub __core: DraftCore<'a>,
    pub(crate) record: Option<&'a M>,
}

/// A [`Draft`] without its model: what a model's own checks read, by column name. Its methods are
/// compiled with this crate, not once per model or column of an application.
#[doc(hidden)]
pub struct DraftCore<'a> {
    slot: DraftSlot<'a>,
    /// The record an update applies to.
    stored: Option<&'a dyn Bound>,
    pub(crate) facts: &'static crate::facts::Facts,
    /// The validation contexts asked for (a set of bits); 0 is the write's own.
    contexts: u64,
    /// `valid?` of a stored record: every column's rules apply, not only the changed ones.
    full: bool,
    /// A graph is writing this record with its children attached: `has_many .. presence` is the graph's check.
    attached: bool,
    /// The record an association builds this one for, a [`Bind::Held`].
    owner: Option<&'a Bind>,
}

/// The bit of a context mask a graph sets on its owner's create: children are attached.
pub(crate) const ATTACHED_BIT: u64 = 1 << 63;

pub(crate) enum DraftSlot<'a> {
    Create(&'a mut Vec<(&'static str, Bind)>),
    Update(&'a mut Vec<(&'static str, Node)>),
    /// The write of another draft, only to be read ([`Draft::view_ref_as`]).
    Read(Given<'a>),
}

/// What a write gives the columns, to read.
#[derive(Clone, Copy)]
pub(crate) enum Given<'a> {
    Create(&'a [(&'static str, Bind)]),
    Update(&'a [(&'static str, Node)]),
}

impl<'a> DraftCore<'a> {
    const fn given(&self) -> Given<'_> {
        match &self.slot {
            DraftSlot::Create(values) => Given::Create(values.as_slice()),
            DraftSlot::Update(sets) => Given::Update(sets.as_slice()),
            DraftSlot::Read(given) => *given,
        }
    }

    pub(crate) const fn new(
        slot: DraftSlot<'a>,
        stored: Option<&'a dyn Bound>,
        facts: &'static crate::facts::Facts,
    ) -> Self {
        Self {
            slot,
            stored,
            facts,
            contexts: 0,
            full: false,
            attached: false,
            owner: None,
        }
    }

    /// Checked as built for `owner`.
    pub(crate) const fn built_for(mut self, owner: Option<&'a Bind>) -> Self {
        self.owner = owner;
        self
    }

    /// The record an association builds this one for, when it is an `O`.
    pub(crate) fn owner<O: 'static>(&self) -> Option<&O> {
        match self.owner? {
            Bind::Held(held) => held.get(),
            _ => None,
        }
    }

    /// The stored record of an update.
    pub(crate) const fn stored(&self) -> Option<&'a dyn Bound> {
        self.stored
    }

    /// The same write, for a callback to read and change.
    pub(crate) const fn lend(&mut self) -> DraftCore<'_> {
        let slot = match &mut self.slot {
            DraftSlot::Create(values) => DraftSlot::Create(values),
            DraftSlot::Update(sets) => DraftSlot::Update(sets),
            DraftSlot::Read(given) => DraftSlot::Read(*given),
        };
        DraftCore {
            slot,
            stored: self.stored,
            facts: self.facts,
            contexts: self.contexts,
            full: self.full,
            attached: self.attached,
            owner: self.owner,
        }
    }

    /// The same write, for a callback to read.
    pub(crate) const fn lend_to_read(&self) -> DraftCore<'_> {
        self.seen_as(DraftSlot::Read(self.given()), self.stored, self.facts)
    }

    /// Check the rules of these contexts instead of the write's own.
    pub(crate) const fn in_contexts(mut self, contexts: u64) -> Self {
        self.attached = contexts & ATTACHED_BIT != 0;
        self.contexts = contexts & !ATTACHED_BIT;
        self
    }

    /// Check every column's rules, as `valid?` does on a stored record.
    pub(crate) const fn in_full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Whether the write makes a new record.
    pub(crate) const fn is_new(&self) -> bool {
        self.stored.is_none()
    }

    /// Whether a graph attached the children (so `has_many .. presence` is not a plain create's failure).
    pub(crate) const fn attached(&self) -> bool {
        self.attached
    }

    /// Whether a check of this write counts the children of a stored record: a graph counts them with those it
    /// attached.
    #[must_use]
    pub const fn counts_children(&self) -> bool {
        self.stored.is_some() && !self.attached
    }

    /// Whether a rule that runs in `rule` (a set of contexts; 0 for every context)
    /// applies to this write.
    #[must_use]
    pub const fn in_context(&self, rule: u64) -> bool {
        rule == 0 || self.active_contexts() & rule != 0
    }

    /// The contexts asked for, or the write's own.
    pub(crate) const fn active_contexts(&self) -> u64 {
        if self.contexts != 0 {
            self.contexts
        } else if self.stored.is_none() {
            1
        } else {
            2
        }
    }

    /// Whether a rule on the column applies by name (see [`applies`](Self::applies)).
    pub(crate) fn sets(&self, name: &str) -> bool {
        match self.given() {
            Given::Create(_) => true,
            Given::Update(sets) => sets.iter().any(|(n, _)| *n == name),
        }
    }

    /// Whether this write changes the column (Rails `attribute_changed?`): a new record sets
    /// it, a stored one changes it only when the value set differs from the loaded one. An
    /// expression counts as a change.
    pub(crate) fn changes(&self, name: &str) -> bool {
        match self.given() {
            Given::Create(_) => true,
            Given::Update(sets) => match sets.iter().find(|(n, _)| *n == name) {
                None => false,
                Some((_, Node::Bind(bind))) => {
                    let stored = crate::model::column_index(self.facts.columns, name)
                        .and_then(|at| self.stored.and_then(|r| r.bound(at)));
                    !stored
                        .as_ref()
                        .is_some_and(|s| crate::write::same_value(self.facts, name, s, bind))
                }
                Some(_) => true,
            },
        }
    }

    /// What the record would hold in the column after this write: the value the write
    /// sets, else the stored one. `None` when the write sets an expression.
    #[must_use]
    pub fn effective(&self, name: &str) -> Option<Bind> {
        self.held(name).map(Cow::into_owned)
    }

    /// [`effective`](Self::effective), without a copy of a value the write sets.
    pub(crate) fn held(&self, name: &str) -> Option<Cow<'_, Bind>> {
        let Some(at) = crate::model::column_index(self.facts.columns, name) else {
            // A `#[transient]` attribute has no column: what the write sets, or the record holds.
            return self
                .bind_of(name)
                .map(Cow::Borrowed)
                .or_else(|| self.stored.and_then(|r| r.transient(name)).map(Cow::Owned));
        };
        match self.given() {
            // A nullable column the write leaves unset is stored as NULL.
            Given::Create(_) => self.bind_of(name).map(Cow::Borrowed).or_else(|| {
                let c = &self.facts.columns[at];
                (c.nullable && !c.has_default).then(|| Cow::Owned(Bind::Null(c.logical)))
            }),
            Given::Update(sets) => match sets.iter().find(|(n, _)| *n == name) {
                Some((_, Node::Bind(bind))) => Some(Cow::Borrowed(bind)),
                Some(_) => None,
                None => self.stored.and_then(|r| r.bound(at)).map(Cow::Owned),
            },
        }
    }

    fn bind_of(&self, name: &str) -> Option<&Bind> {
        match self.given() {
            Given::Create(values) => values
                .iter()
                .rev()
                .find(|(n, _)| *n == name)
                .map(|(_, b)| b),
            Given::Update(sets) => {
                sets.iter()
                    .find(|(n, _)| *n == name)
                    .and_then(|(_, node)| match node {
                        Node::Bind(bind) => Some(bind),
                        _ => None,
                    })
            }
        }
    }

    /// Whether a rule on the column applies: a create always checks it (an unset column
    /// is NULL), an update only when it sets the column.
    #[must_use]
    pub fn applies(&self, name: &str) -> bool {
        self.full || self.stored.is_none() || self.is_set(name)
    }

    /// Whether only the database knows the column's value: an SQL expression, or the column's own
    /// default on a create that leaves it unset. A rule that refuses NULL leaves it alone.
    #[must_use]
    #[inline]
    pub fn unknown(&self, name: &str) -> bool {
        match self.given() {
            Given::Create(_) => {
                self.bind_of(name).is_none()
                    && crate::model::column_info(self.facts.columns, name)
                        .is_some_and(|c| c.has_default)
            }
            Given::Update(sets) => sets
                .iter()
                .any(|(n, node)| *n == name && !matches!(node, Node::Bind(_))),
        }
    }

    /// Whether the decimal this write gives the column came as a float.
    #[doc(hidden)]
    #[must_use]
    pub fn floated(&self, name: &str) -> bool {
        let floated = crate::validate::FLOATED;
        // Few writes hold the marker.
        self.is_set(floated)
            && self.bind_of(name).is_some_and(|value| match self.given() {
                Given::Create(values) => values.iter().any(|(n, b)| *n == floated && b == value),
                Given::Update(sets) => sets
                    .iter()
                    .any(|(n, node)| matches!(node, Node::Bind(b) if *n == floated && b == value)),
            })
    }

    /// What this write gives a number column, before its cast.
    #[doc(hidden)]
    #[must_use]
    pub fn given_text(&self, name: &str) -> Option<crate::validate::GivenNumber<'_>> {
        let mark = crate::validate::TEXTUAL;
        // Few writes hold the marker.
        if !self.is_set(mark) {
            return None;
        }
        // The last entry that is the column's value or its marker says which of the two holds.
        let text = |bind: &'_ Bind| match bind {
            Bind::Text(both) => both
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(['\0', '\x01']))
                .map(|text| both.len() - text.len()),
            _ => None,
        };
        let (marker, from) = match self.given() {
            Given::Create(values) => (values.iter().rev())
                .filter(|(n, _)| *n == name || *n == mark)
                .find_map(|(n, bind)| {
                    let from = (*n == mark).then(|| text(bind)).flatten();
                    (*n == name || from.is_some()).then_some((bind, from))
                })?,
            Given::Update(sets) => (sets.iter().rev())
                .filter(|(n, _)| *n == name || *n == mark)
                .find_map(|(n, node)| match node {
                    Node::Bind(bind) => {
                        let from = (*n == mark).then(|| text(bind)).flatten();
                        (*n == name || from.is_some()).then_some(Some((bind, from)))
                    }
                    _ => (*n == name).then_some(None),
                })??,
        };
        let Bind::Text(both) = marker else {
            return None;
        };
        let from = from?;
        Some(crate::validate::GivenNumber {
            text: both.get(from..)?,
            number: both.as_bytes().get(from - 1) == Some(&1),
        })
    }

    /// The enum columns last given a value that names no variant.
    pub(crate) fn unknown_labels(&self) -> Vec<&'static str> {
        let mark = crate::validate::UNKNOWN;
        if !self.is_set(mark) {
            return Vec::new();
        }
        let last = |name: &str| match self.given() {
            Given::Create(values) => values.iter().rposition(|(n, _)| *n == name),
            Given::Update(sets) => sets.iter().rposition(|(n, _)| *n == name),
        };
        let marked: Vec<(usize, &Bind)> = match self.given() {
            Given::Create(values) => (values.iter().enumerate())
                .filter(|(_, (name, _))| *name == mark)
                .map(|(at, (_, bind))| (at, bind))
                .collect(),
            Given::Update(sets) => (sets.iter().enumerate())
                .filter(|(_, (name, _))| *name == mark)
                .filter_map(|(at, (_, node))| match node {
                    Node::Bind(bind) => Some((at, bind)),
                    _ => None,
                })
                .collect(),
        };
        marked
            .into_iter()
            .filter_map(|(at, bind)| {
                let Bind::Text(column) = bind else {
                    return None;
                };
                let column = (self.facts.columns.iter()).find(|c| c.name == column.as_str())?;
                (last(column.name).is_none_or(|set| set < at)).then_some(column.field)
            })
            .collect()
    }

    fn is_set(&self, name: &str) -> bool {
        match self.given() {
            Given::Create(values) => values.iter().any(|(n, _)| *n == name),
            Given::Update(sets) => sets.iter().any(|(n, _)| *n == name),
        }
    }

    /// The value this write gives the column ([`Draft::get`]).
    #[must_use]
    pub fn read<T: SqlType>(&self, name: &str) -> Option<T> {
        if self.full {
            return self.current(name);
        }
        self.bind_of(name).and_then(T::from_bind)
    }

    /// What the record holds in the column once this write is applied ([`Draft::current`]).
    #[must_use]
    pub fn current<T: SqlType>(&self, name: &str) -> Option<T> {
        T::from_bind(&*self.held(name)?)
    }

    /// Give the entries added since `from` the value of `column`: what `%{value}` reads in them.
    #[doc(hidden)]
    pub fn attempted(
        &self,
        errors: &mut crate::error::ValidationErrors,
        column: &'static str,
        from: usize,
    ) {
        if errors.len() == from {
            return;
        }
        if let Some(value) = crate::write::unique_value(self, column) {
            errors.attempted_since(from, &value);
        }
    }

    fn put(&mut self, name: &'static str, bind: Bind) {
        match &mut self.slot {
            DraftSlot::Create(values) => {
                values.retain(|(n, _)| *n != name);
                values.push((name, bind));
            }
            DraftSlot::Update(sets) => {
                sets.retain(|(n, _)| *n != name);
                sets.push((name, Node::Bind(bind)));
            }
            // Such a draft is only ever lent as `&Draft`.
            DraftSlot::Read(_) => {}
        }
    }

    /// This write over another model's facts, `stored` as that model holds the record.
    const fn seen_as<'b>(
        &'b self,
        slot: DraftSlot<'b>,
        stored: Option<&'b dyn Bound>,
        facts: &'static crate::facts::Facts,
    ) -> DraftCore<'b> {
        DraftCore {
            slot,
            stored,
            facts,
            contexts: self.contexts,
            full: self.full,
            attached: self.attached,
            owner: self.owner,
        }
    }
}

/// A record without its type.
const fn bound<M: Model>(record: Option<&M>) -> Option<&dyn Bound> {
    match record {
        Some(record) => Some(record),
        None => None,
    }
}

impl<'a, M: Model> Draft<'a, M> {
    /// This write seen as a write of another model over the same table (a subtype's write read by its
    /// base's callbacks): the same values, `record` as the base holds it.
    pub(crate) fn view_as<N: Model, R>(
        &mut self,
        record: Option<&N>,
        f: impl FnOnce(&mut Draft<'_, N>) -> R,
    ) -> R {
        let core = &mut self.__core;
        let (contexts, full, attached) = (core.contexts, core.full, core.attached);
        let owner = core.owner;
        let slot = match &mut core.slot {
            DraftSlot::Create(values) => DraftSlot::Create(values),
            DraftSlot::Update(sets) => DraftSlot::Update(sets),
            DraftSlot::Read(given) => DraftSlot::Read(*given),
        };
        let mut view = Draft {
            __core: DraftCore {
                slot,
                stored: bound(record),
                facts: crate::facts::facts::<N>(),
                contexts,
                full,
                attached,
                owner,
            },
            record,
        };
        f(&mut view)
    }

    /// [`view_as`](Self::view_as) of a write that is only read (a `validate` callback).
    pub(crate) fn view_ref_as<N: Model, R>(
        &self,
        record: Option<&N>,
        f: impl FnOnce(&Draft<'_, N>) -> R,
    ) -> R {
        let slot = DraftSlot::Read(self.__core.given());
        let view = Draft {
            __core: self
                .__core
                .seen_as(slot, bound(record), crate::facts::facts::<N>()),
            record,
        };
        f(&view)
    }

    /// A draft over `core`, whose stored record is `record`.
    // Compiled into its callers: a copy per model would sit in one unit with every other model's.
    #[inline(always)]
    pub(crate) const fn over(core: DraftCore<'a>, record: Option<&'a M>) -> Self {
        Self {
            __core: core,
            record,
        }
    }

    pub(crate) const fn creating(values: &'a mut Vec<(&'static str, Bind)>) -> Self {
        let facts = crate::facts::facts::<M>();
        Self::over(DraftCore::new(DraftSlot::Create(values), None, facts), None)
    }

    pub(crate) const fn updating(record: &'a M, sets: &'a mut Vec<(&'static str, Node)>) -> Self {
        let facts = crate::facts::facts::<M>();
        Self::over(
            DraftCore::new(DraftSlot::Update(sets), Some(record), facts),
            Some(record),
        )
    }

    /// Check the rules of these contexts instead of the write's own.
    pub(crate) const fn in_contexts(self, contexts: u64) -> Self {
        Self::over(self.__core.in_contexts(contexts), self.record)
    }

    /// Checked as built for `owner` ([`DraftCore::built_for`]).
    pub(crate) const fn built_for(self, owner: Option<&'a Bind>) -> Self {
        Self::over(self.__core.built_for(owner), self.record)
    }

    /// Check every column's rules, as `valid?` does on a stored record.
    pub(crate) const fn in_full(self) -> Self {
        Self::over(self.__core.in_full(), self.record)
    }

    /// The stored row an update applies to; `None` while creating.
    #[must_use]
    pub const fn record(&self) -> Option<&M> {
        self.record
    }

    /// Whether this write sets the column (to a value, an expression or NULL).
    #[must_use]
    pub fn is_set<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.__core.is_set(C::NAME)
    }

    /// The value this write gives the column; `None` when it sets none, sets NULL, or
    /// (in an update) sets an expression such as `views + 1`.
    #[must_use]
    pub fn get<C: Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        self.__core.read(C::NAME)
    }

    /// What the record holds in the column once this write is applied: the value the write sets,
    /// else the stored one (Rails reading `qty` in a callback, where `qty_changed?` is the
    /// difference between this and [`Draft::record`]). `None` when the write sets NULL or an
    /// expression such as `views + 1`. [`get`](Self::get) answers only what the write sets.
    #[must_use]
    pub fn current<C: Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        self.__core.current(C::NAME)
    }

    /// Give the column a value, replacing what the write set before.
    pub fn set<C: Column<Model = M>>(&mut self, _column: C, value: impl Into<C::Type>) {
        self.__core.put(C::NAME, value.into().to_bind());
    }

    /// Set a nullable column to NULL.
    pub fn clear<C: Column<Model = M, Null = crate::types::Nullable>>(&mut self, _column: C) {
        self.__core
            .put(C::NAME, Bind::Null(<C::Type as SqlType>::LOGICAL));
    }
}

impl Error {
    /// The error a `before_*` hook returns to stop the write: Rails' `throw :abort`.
    #[must_use]
    pub const fn aborted<M: Model>(operation: Op) -> Self {
        Self::Aborted {
            model: M::NAME,
            operation,
        }
    }
}

/// A model whose unordered `first`, `last`, `first_n`, `last_n`, `nth` and `nth_last` have an
/// order to fall back on: a key (single or composite), `query_constraints` or an
/// `implicit_order_column`. A model with none of them (`primary_key = none`, a view without `#[primary_key]`) is not `Ordered`: Rails raises
/// `MissingRequiredOrderError` on `Edge.all.first`, here the call does not compile. Such a
/// model is read with `Query::first_in_order` / `last_in_order`, which take the order.
/// Implemented by `#[model]`.
pub trait Ordered: Model {}

/// A stored record compared the way Rails compares records (`==`, `eql?`, `hash` and `<=>`): by model
/// and key, whatever its other values. `HashSet<ByKey<Topic>>` holds a row once however often it
/// was read, `a == b` holds for two reads of the same row, and sorting a list of them orders it by key.
#[derive(Clone, Debug)]
pub struct ByKey<M>(pub M);

impl<M: Keyed> PartialEq for ByKey<M> {
    fn eq(&self, other: &Self) -> bool {
        self.0.key() == other.0.key()
    }
}

impl<M: Keyed> Eq for ByKey<M> {}

/// By key, as Rails' `<=>`. Records of two models do not compare: that is a type error here, `nil` in Rails.
impl<M: Keyed> PartialOrd for ByKey<M>
where
    M::Key: Ord,
{
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<M: Keyed> Ord for ByKey<M>
where
    M::Key: Ord,
{
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.key().cmp(&other.0.key())
    }
}

impl<M: Keyed> Hash for ByKey<M> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::any::TypeId::of::<M>().hash(state);
        self.0.key().hash(state);
    }
}

/// A model that has a primary key (Rails `primary_key`): `Key` is the type of that key (an `Id<Self>`
/// unless the model says otherwise), and `key()` reads it from a record.
#[loco_orm_macros::terminals]
pub trait Keyed: Ordered {
    /// The key type, usually `Id<Self>`.
    type Key: SqlType + Eq + Hash + Debug;
    /// The key column.
    #[doc(hidden)]
    const KEY_COLUMN: &'static str;
    /// The key columns in key order: one for an ordinary model, 2–4 for a composite key
    /// (`#[model(primary_key = (a, b))]`, whose `Key` is the tuple of the field types and whose
    /// `KEY_COLUMN` is a compile error when a relation or batch walk would need one column).
    #[doc(hidden)]
    const KEY_COLUMNS: &'static [&'static str] = &[Self::KEY_COLUMN];

    /// This record's key.
    fn key(&self) -> Self::Key;

    /// The row with this key, or `Error::NotFound`.
    fn find<E: Executor>(
        key: impl Into<Self::Key> + Send,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send {
        let key: Self::Key = key.into();
        async move {
            if let Some(statement) = find_statement::<Self>(&key, db.dialect())? {
                return match db.__fetch_first(statement).await? {
                    Some(row) => Self::__found(&crate::names::Names::whole::<Self>().row(row)?, 0),
                    None => Err(key_not_found::<Self>(&[&key], 0)),
                };
            }
            let mut ast = Query::<Self>::new().into_ast();
            ast.and_filter(key_filter::<Self>(&key));
            ast.limit = Some(1);
            // Boxed: the uncached path would otherwise size every `find` future.
            Box::pin(crate::query::fetch_models::<Self, E>(ast, db))
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| key_not_found::<Self>(&[&key], 0))
        }
    }

    /// The rows with these keys, in the order given. A repeated key is one row (Rails
    /// `ids.uniq`); a missing key is `Error::NotFound`. An empty list sends no SQL.
    fn find_many<E: Executor, K: Into<Self::Key>>(
        keys: impl IntoIterator<Item = K>,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self>>> + Send {
        let keys: Vec<Self::Key> = keys.into_iter().map(Into::into).collect();
        async move {
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            // Rails' `ids.uniq`: a repeated key is one row, and is named and counted once in the error.
            let keys = without_repeats(keys);
            let per_statement = keys_per_statement::<Self>(keys.len());
            let places: std::collections::HashMap<&Self::Key, usize> =
                keys.iter().enumerate().map(|(at, key)| (key, at)).collect();
            let mut rows: Vec<Option<Self>> = keys.iter().map(|_| None).collect();
            let mut found = 0;
            for chunk in keys.chunks(per_statement) {
                let mut ast = Query::<Self>::new().into_ast();
                ast.and_filter(keys_filter::<Self>(chunk));
                for row in crate::query::fetch_models::<Self, E>(ast, db).await? {
                    found += 1;
                    if let Some(&at) = places.get(&row.key()) {
                        rows[at] = Some(row);
                    }
                }
            }
            match rows.into_iter().collect() {
                Some(rows) => Ok(rows),
                None => Err(key_not_found::<Self>(
                    &keys.iter().collect::<Vec<_>>(),
                    found,
                )),
            }
        }
    }

    /// The rows with these keys that exist (Rails `where(id: ids)`): a missing key is no row, not an error, and a
    /// repeated key is one. An empty list sends no SQL.
    fn find_present<E: Executor, K: Into<Self::Key>>(
        keys: impl IntoIterator<Item = K>,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self>>> + Send {
        let keys: Vec<Self::Key> = keys.into_iter().map(Into::into).collect();
        async move {
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let keys = without_repeats(keys);
            let per_statement = keys_per_statement::<Self>(keys.len());
            let mut found = Vec::new();
            for chunk in keys.chunks(per_statement) {
                let mut ast = Query::<Self>::new().into_ast();
                ast.and_filter(keys_filter::<Self>(chunk));
                found.extend(crate::query::fetch_models::<Self, E>(ast, db).await?);
            }
            Ok(found)
        }
    }

    /// The key of every row.
    fn ids<E: Executor>(db: &E) -> impl Future<Output = Result<Vec<Self::Key>>> + Send {
        async move { Query::<Self>::new().__in_ids(db).await }
    }

    /// The columns rows are addressed by when they are not the primary key (Rails
    /// `query_constraints_list`): the `#[model(query_constraints = (..))]` columns when declared,
    /// else a composite-key model's key columns, else `None` for a one-column key.
    #[must_use]
    fn query_constraints_list() -> Option<&'static [&'static str]> {
        if !Self::CONSTRAINTS.is_empty() {
            Some(Self::CONSTRAINTS)
        } else if Self::KEY_COLUMNS.len() > 1 {
            Some(Self::KEY_COLUMNS)
        } else {
            None
        }
    }
}

/// `RecordNotFound` of `find`: the key column and the ids asked for as Rails writes them.
fn key_not_found<M: Keyed>(asked: &[&M::Key], found: usize) -> Error {
    key_not_found_where::<M>(asked, found, None)
}

/// [`key_not_found`] under a relation's conditions (`Couldn't find Book with 'id'=1 [WHERE ..]`).
pub(crate) fn key_not_found_where<M: Keyed>(
    asked: &[&M::Key],
    found: usize,
    conditions: Option<String>,
) -> Error {
    let asked: Vec<Bind> = asked.iter().map(|k| k.to_bind()).collect();
    values_not_found(M::NAME, M::KEY_COLUMNS.to_vec(), &asked, found, conditions)
}

/// The error of a write to, or a reload of, a record whose row is gone: it names the key.
pub(crate) fn record_gone<M: Keyed>(record: &M) -> Error {
    key_not_found::<M>(&[&record.key()], 0)
}

/// `Couldn't find Book with 'id'=1`, for `asked` values of `columns`.
pub(crate) fn values_not_found(
    model: &'static str,
    columns: Vec<&'static str>,
    asked: &[Bind],
    found: usize,
    conditions: Option<String>,
) -> Error {
    values_missing(model, columns, asked, found, &[], conditions)
}

/// [`values_not_found`], naming the `missing` ones (Rails' `not_found_ids`).
pub(crate) fn values_missing(
    model: &'static str,
    columns: Vec<&'static str>,
    asked: &[Bind],
    found: usize,
    missing: &[Bind],
    conditions: Option<String>,
) -> Error {
    fn inspect(bind: &Bind) -> String {
        match bind {
            Bind::Text(t) => format!("{t:?}"),
            Bind::I16(n) => n.to_string(),
            Bind::I32(n) => n.to_string(),
            Bind::I64(n) => n.to_string(),
            Bind::Uuid(u) => format!("\"{u}\""),
            Bind::Row(items) => format!(
                "[{}]",
                items.iter().map(inspect).collect::<Vec<_>>().join(", ")
            ),
            other => format!("{other:?}"),
        }
    }
    Error::NotFound {
        model,
        lookup: Some(Box::new(crate::error::KeyLookup {
            columns,
            ids: asked.iter().map(inspect).collect(),
            found,
            missing: missing.iter().map(inspect).collect(),
            conditions,
        })),
    }
}

/// The key as an expression: the column, or `(a, b)` for a composite key.
pub(crate) fn key_node<M: Keyed>() -> Node {
    key_columns_node(M::TABLE, M::KEY_COLUMNS)
}

/// `columns` as one expression: the column, or the row value `(a, b)`.
pub(crate) fn key_columns_node(table: &'static str, columns: &[&'static str]) -> Node {
    match columns {
        [one] => Node::column(table, one),
        many => Node::Row(many.iter().map(|c| Node::column(table, c)).collect()),
    }
}

/// The key columns as separate select columns.
pub(crate) fn key_select_columns<M: Keyed>() -> Vec<Node> {
    M::KEY_COLUMNS
        .iter()
        .map(|c| Node::column(M::TABLE, c))
        .collect()
}

/// The rows with none of these keys: `key != ?`, `key NOT IN (..)`, or `NOT (a = ? AND
/// b = ?)` per key of a composite key. No keys: no condition.
pub(crate) fn keys_excluded<M: Keyed>(keys: &[M::Key]) -> Option<Node> {
    use crate::ast::BinOp;
    let mut unique: Vec<&M::Key> = Vec::new();
    for key in keys {
        if !unique.contains(&key) {
            unique.push(key);
        }
    }
    match (M::KEY_COLUMNS.len(), unique.as_slice()) {
        (_, []) => None,
        (1, [one]) => Some(key_node::<M>().binary(BinOp::Ne, Node::Bind(one.to_bind()))),
        (1, many) => Some(Node::In {
            expr: Box::new(key_node::<M>()),
            list: many.iter().map(|k| Node::Bind(k.to_bind())).collect(),
            negated: true,
        }),
        (_, many) => many
            .iter()
            .map(|k| Node::Not(Box::new(key_filter::<M>(k))))
            .reduce(Node::and),
    }
}

/// How many of `total` keys go out in one statement: all of a one-column key (one `IN` list), a
/// chunk of a composite one, which binds a value per column.
pub(crate) fn keys_per_statement<M: Keyed>(total: usize) -> usize {
    match M::KEY_COLUMNS.len() {
        1 => total.max(1),
        width => crate::load::chunk_of(width),
    }
}

/// The rows with any of these keys: `key IN (..)`; for a composite key
/// `(a = ? AND b = ?) OR (..)`, the text Rails writes (a row-value `IN` is `in_list` on a tuple of
/// columns). A long list is `(a, b) IN (VALUES ..)`, see
/// [`LONG_ROW_LIST`](crate::render::LONG_ROW_LIST).
pub(crate) fn keys_filter<'k, M: Keyed>(keys: impl IntoIterator<Item = &'k M::Key>) -> Node {
    let keys: Vec<&M::Key> = keys.into_iter().collect();
    if M::KEY_COLUMNS.len() == 1 {
        return Node::In {
            expr: Box::new(key_node::<M>()),
            list: keys.iter().map(|k| Node::Bind(k.to_bind())).collect(),
            negated: false,
        };
    }
    if keys.len() > crate::render::LONG_ROW_LIST {
        let columns = Node::Row(key_select_columns::<M>());
        return crate::load::in_keys(columns, keys.iter().map(|k| k.to_bind()));
    }
    crate::load::balanced_or(keys.into_iter().map(|k| key_filter::<M>(k)).collect())
}

/// The three statements [`StaticSql`] holds the text of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StaticKind {
    /// `SELECT <columns> FROM t WHERE t.key = ? LIMIT ?` (`find`).
    Find = 0,
    /// `INSERT INTO t (<every column but the key>) VALUES (..) RETURNING <columns>` (`create`).
    Insert = 1,
    /// `UPDATE t SET <every column but the key> WHERE t.key = ?` (`update`; no `RETURNING`).
    Update = 2,
}

/// The statement text `#[model]` writes at compile time for one model: find-by-key,
/// insert-every-column and update-by-key, for SQLite and PostgreSQL.
///
/// The text is used for a statement only once it has been seen to be byte-identical to what
/// the renderer writes for the same shape: the first statement of each kind and dialect is
/// rendered as before and compared with the text (and its binds with the binds the fast path
/// would send). Equal, later statements of that shape skip the AST and the renderer and send
/// the text as is; different, the model keeps the rendered path for that kind and dialect.
#[doc(hidden)]
pub struct StaticSql {
    /// `[kind][dialect]`: the text for SQLite and for PostgreSQL of each [`StaticKind`].
    text: [[&'static str; 2]; 3],
    /// The columns of the `INSERT`, in `COLUMNS` order.
    insert_columns: &'static [&'static str],
    /// The columns the `UPDATE` sets, in `COLUMNS` order.
    update_columns: &'static [&'static str],
    /// `[kind][dialect]`: whether the text matched the renderer, once checked.
    checked: [[std::sync::OnceLock<Option<CheckedSql>>; 2]; 3],
}

impl StaticSql {
    /// The text of one model's statements, as `#[model]` writes it into the model's
    /// `__static_sql`: each array is `[SQLite, PostgreSQL]`.
    #[must_use]
    pub const fn new(
        find: [&'static str; 2],
        insert: [&'static str; 2],
        insert_columns: &'static [&'static str],
        update: [&'static str; 2],
        update_columns: &'static [&'static str],
    ) -> Self {
        Self {
            text: [find, insert, update],
            insert_columns,
            update_columns,
            checked: [const { [const { std::sync::OnceLock::new() }; 2] }; 3],
        }
    }

    /// The columns a statement of `kind` writes (empty for a find).
    pub(crate) const fn columns(&self, kind: StaticKind) -> &'static [&'static str] {
        match kind {
            StaticKind::Find => &[],
            StaticKind::Insert => self.insert_columns,
            StaticKind::Update => self.update_columns,
        }
    }

    const fn slot(
        &self,
        kind: StaticKind,
        dialect: crate::error::Dialect,
    ) -> (&std::sync::OnceLock<Option<CheckedSql>>, &'static str) {
        let at = match dialect {
            crate::error::Dialect::Sqlite => 0,
            crate::error::Dialect::Postgres => 1,
        };
        (
            &self.checked[kind as usize][at],
            self.text[kind as usize][at],
        )
    }

    /// Whether the text of `kind` can be sent for `dialect`: [`Prepared::Ready`] once it was
    /// seen equal to the rendered statement, [`Prepared::Unchecked`] before the first one.
    pub(crate) fn prepared(
        &'static self,
        kind: StaticKind,
        dialect: crate::error::Dialect,
    ) -> Prepared {
        match self.slot(kind, dialect).0.get() {
            Some(Some(checked)) => Prepared::Ready(checked),
            Some(None) => Prepared::Refused,
            None => Prepared::Unchecked,
        }
    }

    /// Compare the text of `kind` with `rendered`, the statement the renderer wrote for the same
    /// shape, and `binds` with the binds the fast path would send: the text is used from now on
    /// only when the SQL, the binds and every flag of the statement agree.
    pub(crate) fn check(
        &self,
        kind: StaticKind,
        dialect: crate::error::Dialect,
        rendered: &crate::ast::Statement,
        binds: &[Bind],
    ) {
        let (slot, text) = self.slot(kind, dialect);
        if slot.get().is_some() {
            return;
        }
        let same = rendered.sql.as_str() == text
            && rendered.binds == binds
            && rendered.reports.is_empty()
            && !rendered.skip_cache
            && !rendered.locked
            && !rendered.internal
            && !rendered.asynchronous
            && !rendered.local;
        let _ = slot.set(same.then(|| CheckedSql {
            sql: crate::ast::SqlText::from(text),
            label: rendered.label,
        }));
    }
}

/// Text of a [`StaticSql`] statement seen equal to the rendered one, shared by every statement
/// that sends it.
#[doc(hidden)]
pub struct CheckedSql {
    sql: crate::ast::SqlText,
    label: Option<&'static crate::ast::Label>,
}

impl CheckedSql {
    /// The statement with this text and `binds`, as the renderer would have written it.
    pub(crate) fn statement(&'static self, binds: Vec<Bind>) -> crate::ast::Statement {
        crate::ast::Statement {
            label: self.label,
            ..crate::ast::Statement::new(self.sql.kept(), binds)
        }
    }
}

/// [`StaticSql::prepared`]: whether a statement can be sent from the compile-time text.
pub(crate) enum Prepared {
    /// The text matched the renderer: send it.
    Ready(&'static CheckedSql),
    /// Not compared yet: render, then [`StaticSql::check`].
    Unchecked,
    /// The text differs from the renderer's for this model: render.
    Refused,
}

/// A bind the renderer writes as a bare placeholder (`?`, `$n`) and sends unchanged; the others
/// (arrays, enums, PostgreSQL types, rows, unencodable values) get a cast or are refused, so a
/// statement holding one takes the rendered path.
pub(crate) const fn plain_bind(bind: &Bind) -> bool {
    !matches!(
        bind,
        Bind::Array(..)
            | Bind::Pg(..)
            | Bind::Enum(..)
            | Bind::Unencodable(_)
            | Bind::Held(_)
            | Bind::Row(_)
            | Bind::Null(LogicalType::Array(_) | LogicalType::Enum(_) | LogicalType::Pg(_))
    )
}

/// `find` from the compile-time text: `None` when the key is not one plain bind or the text was
/// refused, so the caller renders.
fn static_find(
    finder: &Finder,
    sql: &'static StaticSql,
    key_bind: &Bind,
    dialect: crate::error::Dialect,
) -> Result<Option<crate::ast::Statement>> {
    if !plain_bind(key_bind) {
        return Ok(None);
    }
    let binds = || vec![key_bind.clone(), Bind::I64(1)];
    match sql.prepared(StaticKind::Find, dialect) {
        Prepared::Ready(checked) => Ok(Some(checked.statement(binds()))),
        Prepared::Refused => Ok(None),
        Prepared::Unchecked => {
            let statement = finder.render(key_bind.clone(), dialect)?;
            sql.check(StaticKind::Find, dialect, &statement, &binds());
            Ok(Some(statement))
        }
    }
}

/// `keys` with each one once, in the order given.
pub(crate) fn without_repeats<K: Hash + Eq + Clone>(keys: Vec<K>) -> Vec<K> {
    let mut seen = std::collections::HashSet::with_capacity(keys.len());
    let first: Vec<&K> = keys.iter().filter(|key| seen.insert(*key)).collect();
    if first.len() < keys.len() {
        return first.into_iter().cloned().collect();
    }
    drop((seen, first));
    keys
}

/// A statement's text and the binds that are the same each time.
type Kept = (crate::ast::SqlText, Vec<Bind>);

/// The statement `find` sends: the SQL text of `SELECT .. WHERE key = ? LIMIT 1` is rendered
/// once per model type and dialect and reused; only the key binds change. `None` when the
/// model's query carries anything but constants (a default scope, single-table inheritance),
/// or the first rendering is not of the expected shape: the caller then renders as usual.
fn find_statement<M: Keyed>(
    key: &M::Key,
    dialect: crate::error::Dialect,
) -> Result<Option<crate::ast::Statement>> {
    if const { M::SCOPED || M::STI } {
        return Ok(None);
    }
    let finder = Finder {
        model: crate::facts::facts::<M>(),
        key_columns: M::KEY_COLUMNS,
        start: start::<M>,
    };
    let key_bind = key.to_bind();
    // A NULL key component is `IS NULL`, a different shape from the cached `= ?`.
    let nulls = matches!(&key_bind, Bind::Row(items)
        if items.iter().any(|item| matches!(item, Bind::Null(_))));
    finder.statement(normalize_key_bind::<M>(key_bind), nulls, dialect)
}

/// The query of every row of `M`.
fn start<M: Model>() -> crate::ast::SelectAst {
    Query::<M>::new().into_ast()
}

/// What `find` reads of a model.
struct Finder {
    model: &'static crate::facts::Facts,
    key_columns: &'static [&'static str],
    start: fn() -> crate::ast::SelectAst,
}

impl Finder {
    /// The statement of the row whose key is `key`, a normalized one.
    fn render(&self, key: Bind, dialect: crate::error::Dialect) -> Result<crate::ast::Statement> {
        let mut ast = (self.start)();
        ast.and_filter(key_condition(self.model.table, self.key_columns, key));
        ast.limit = Some(1);
        crate::render::select(&ast, dialect)
    }

    fn statement(
        &self,
        key_bind: Bind,
        nulls: bool,
        dialect: crate::error::Dialect,
    ) -> Result<Option<crate::ast::Statement>> {
        static CACHE: OnceMap<(std::any::TypeId, crate::error::Dialect), Option<Kept>> =
            OnceMap::new();
        if let Some(sql) = (self.model.static_sql)()
            && let Some(found) = static_find(self, sql, &key_bind, dialect)?
        {
            return Ok(Some(found));
        }
        if nulls {
            return Ok(None);
        }
        let slot = (self.model.type_id, dialect);
        let hit = CACHE.get(&slot);
        if matches!(hit, Some(None)) {
            return Ok(None);
        }
        let Some(Some((sql, kept))) = hit else {
            let statement = self.render(key_bind.clone(), dialect)?;
            let binds = key_binds(key_bind);
            let n = binds.len();
            let usable = statement.reports.is_empty()
                && !statement.skip_cache
                && statement.binds.len() > n
                && statement.binds[..n] == binds[..];
            CACHE.get_or_insert_with(slot, || {
                usable.then(|| (statement.sql.clone(), statement.binds[n..].to_vec()))
            });
            return Ok(Some(statement));
        };
        let mut binds = key_binds(key_bind);
        binds.extend_from_slice(kept);
        Ok(Some(crate::ast::Statement {
            label: Some(crate::ast::Label::new(
                self.model.name,
                crate::ast::StatementKind::Load,
            )),
            ..crate::ast::Statement::new(sql.kept(), binds)
        }))
    }
}

/// The binds of a key, one for each column.
fn key_binds(key: Bind) -> Vec<Bind> {
    match key {
        Bind::Row(items) => items,
        bind => vec![bind],
    }
}

/// The statement `find_by` sends for a condition that is one column compared with one value, on
/// a model with nothing but its own table in the query: the text is rendered once per model,
/// dialect, column and operator, then only the bind changes. `None` for anything else (a scope,
/// single-table inheritance, soft delete, a join, another value kind), which renders as usual.
fn find_by_statement<M: Model, C: IntoCond<M, I>, I>(
    condition: &C,
    dialect: crate::error::Dialect,
) -> Option<crate::ast::Statement> {
    if const { M::SCOPED || M::STI || M::SOFT_DELETE.is_some() } {
        return None;
    }
    let declare = crate::encryption::declare_encrypted_attributes::<M>;
    let model = crate::facts::facts::<M>();
    find_by_node(model, condition.plain_node()?, declare, start::<M>, dialect)
}

/// [`find_by_statement`] of a condition's node.
fn find_by_node(
    model: &'static crate::facts::Facts,
    condition: &Node,
    declare: fn(),
    start: fn() -> crate::ast::SelectAst,
    dialect: crate::error::Dialect,
) -> Option<crate::ast::Statement> {
    use crate::ast::{Statement, StatementKind};
    type Key = (
        std::any::TypeId,
        crate::error::Dialect,
        &'static str,
        std::mem::Discriminant<BinOp>,
        u8,
    );
    static CACHE: OnceMap<Key, Option<Kept>> = OnceMap::new();
    let Node::Binary(left, op, right) = condition else {
        return None;
    };
    let (Node::Column { table, column }, Node::Bind(bind)) = (&**left, &**right) else {
        return None;
    };
    let kind = match bind {
        Bind::I64(_) => 0,
        Bind::I32(_) => 1,
        Bind::Text(_) => 2,
        _ => return None,
    };
    if *table != model.table {
        return None;
    }
    declare();
    let key = (
        model.type_id,
        dialect,
        *column,
        std::mem::discriminant(op),
        kind,
    );
    match CACHE.get(&key) {
        Some(Some((sql, kept))) => {
            let mut binds = Vec::with_capacity(1 + kept.len());
            binds.push(bind.clone());
            binds.extend_from_slice(kept);
            Some(Statement {
                label: Some(crate::ast::Label::new(model.name, StatementKind::Load)),
                ..Statement::new(sql.kept(), binds)
            })
        }
        Some(None) => None,
        None => {
            let mut ast = start();
            ast.and_filter(condition.clone());
            ast.limit = Some(1);
            let statement = crate::render::select(&ast, dialect).ok()?;
            let usable = statement.is_plain() && statement.binds.first() == Some(bind);
            CACHE.get_or_insert_with(key, || {
                usable.then(|| (statement.sql.clone(), statement.binds[1..].to_vec()))
            });
            Some(statement)
        }
    }
}

/// `key_column = key`; for a composite key `a = ? AND b = ?` (the text Rails writes, and the
/// same rows as `(a, b) = (?, ?)`), so a condition on one key column still reads as one.
pub(crate) fn key_filter<M: Keyed>(key: &M::Key) -> Node {
    key_filter_bind::<M>(key.to_bind())
}

/// A key as `#[column(normalize = ..)]` / `char = N` write it, so a finder compares with what is
/// stored (Rails normalizes the value of a finder).
pub(crate) fn normalize_key_bind<M: Keyed>(bind: Bind) -> Bind {
    if !M::NORMALIZES {
        return bind;
    }
    normalized_key(M::KEY_COLUMNS, M::__normalize, bind)
}

pub(crate) fn normalized_key(
    key_columns: &'static [&'static str],
    normalize: fn(&str, Bind) -> Bind,
    bind: Bind,
) -> Bind {
    match bind {
        Bind::Row(items) => Bind::Row(
            key_columns
                .iter()
                .zip(items)
                .map(|(column, bind)| match bind {
                    Bind::Null(_) => bind,
                    bind => normalize(column, bind),
                })
                .collect(),
        ),
        Bind::Null(_) => bind,
        bind => normalize(key_columns[0], bind),
    }
}

/// `key_filter` over a key already turned into its bind (a `Bind::Row` for a composite key).
pub(crate) fn key_filter_bind<M: Keyed>(bind: Bind) -> Node {
    key_condition(M::TABLE, M::KEY_COLUMNS, normalize_key_bind::<M>(bind))
}

/// The columns of `key` (a `Bind::Row` for several) equal to its values.
pub(crate) fn key_condition(
    table: &'static str,
    key_columns: &'static [&'static str],
    key: Bind,
) -> Node {
    use crate::ast::BinOp;
    match key {
        Bind::Row(items) => key_columns
            .iter()
            .zip(items)
            .map(|(column, bind)| match bind {
                // A nullable key component holding NULL is `IS NULL` (Rails `[nil, 5]`).
                Bind::Null(_) => Node::IsNull(Box::new(Node::column(table, column))),
                bind => Node::column(table, column).binary(BinOp::Eq, Node::Bind(bind)),
            })
            .reduce(|all, next| all.binary(BinOp::And, next))
            .unwrap_or_else(|| Node::Bind(Bind::Bool(true))),
        bind => Node::column(table, key_columns[0]).binary(BinOp::Eq, Node::Bind(bind)),
    }
}

/// The `WHERE` that addresses one record's row: its `query_constraints` when the model
/// declares them (a `None` column is `IS NULL`), else its key.
pub(crate) fn row_filter<M: Keyed>(record: &M) -> Node {
    match record.__address() {
        Some(pairs) => address_condition(M::TABLE, pairs),
        None => key_filter::<M>(&record.key()),
    }
}

pub(crate) fn address_condition(table: &'static str, pairs: Vec<(&'static str, Bind)>) -> Node {
    use crate::ast::BinOp;
    pairs
        .into_iter()
        .map(|(column, bind)| match bind {
            Bind::Null(_) => Node::IsNull(Box::new(Node::column(table, column))),
            bind => Node::column(table, column).binary(BinOp::Eq, Node::Bind(bind)),
        })
        .reduce(|all, next| all.binary(BinOp::And, next))
        .unwrap_or_else(|| Node::Bind(Bind::Bool(true)))
}

/// A model that can be created; `New` is its create shape with nothing set.
pub trait Writable: Model {
    /// The create shape returned by `Model::new()`.
    type New;

    /// `INSERT INTO table (columns) SELECT …`: copy what a typed select returns into
    /// this model's table in one statement. `columns` are this model's columns (one,
    /// or a tuple); the select must return exactly their types (`Option` for nullable
    /// columns), or it does not compile.
    fn insert_select<C, S, T>(
        columns: C,
        query: crate::query::Select<S, T>,
    ) -> crate::insert_select::InsertSelect<Self>
    where
        C: crate::insert_select::InsertColumns<Self, Row = T>,
    {
        crate::insert_select::InsertSelect::new(columns, query)
    }
}

/// A typed column constant such as `Post::title`.
pub trait Column: Copy + Send + Sync + 'static {
    /// The model the column belongs to.
    type Model: Model;
    /// The Rust type of a non-null value.
    type Type: SqlType;
    /// What `Some(..)` holds when a nullable column is set: the clear text of an `#[encrypts]`
    /// column, `Type` for every other.
    #[doc(hidden)]
    type Given: crate::expr::Given<Self::Type>;
    /// Whether the column accepts NULL.
    type Null: crate::types::Nullability;
    /// The name diagnostics print for the column.
    #[doc(hidden)]
    type Label;
    /// Column name in the database.
    const NAME: &'static str;
    /// The scale of a `#[column(decimal(p, s))]` column.
    #[doc(hidden)]
    const SCALE: Option<u32> = None;
    /// What reading the column through a projection (`select(col)`, a `group` tuple) does to the stored value: a
    /// `#[column(decimal(p, s))]` column casts to its scale, as Rails' column type does for a plucked value.
    #[doc(hidden)]
    fn post(value: Self::Type) -> Self::Type {
        value
    }
}

impl<C: Column> crate::error::ErrorKey for C {
    fn error_key(self) -> &'static str {
        // A `#[transient]` attribute is filed under its own name (`nickname`, not `~nickname`).
        C::NAME.strip_prefix('~').unwrap_or(C::NAME)
    }
}

/// A polymorphic reference (`#[polymorphic]`): the two columns that store it.
#[doc(hidden)]
pub trait Morph: Copy + Send + Sync + 'static {
    /// The model the reference belongs to.
    type Model: Model;
    /// The column holding the target's kind.
    const TYPE_COLUMN: &'static str;
    /// The column holding the target's key.
    const ID_COLUMN: &'static str;
    /// Every column of the key. One for an ordinary field; the tuple of
    /// `#[polymorphic(.., id = (a, b))]`: the target's composite key.
    const ID_COLUMNS: &'static [&'static str] = &[Self::ID_COLUMN];
    /// Which of `ID_COLUMNS` an ordinary field of the model writes itself.
    #[doc(hidden)]
    const SHARED: &'static [bool] = &[];
    /// `id_text`: the key column holds the text of a key that is no text.
    #[doc(hidden)]
    const TEXT_KEY: bool = false;
    /// `primary_key = column`: the key column holds a column of the target, not its key.
    #[doc(hidden)]
    const BY_COLUMN: bool = false;
    /// The logical type of the key, for the NULL an unset reference writes.
    #[doc(hidden)]
    const NULL_ID: crate::types::LogicalType;
    /// What the reference can be set to: the key enum.
    type Key;
    /// The stored kind and the key's bind of a reference.
    #[doc(hidden)]
    fn __parts(key: Self::Key) -> (&'static str, Bind);
}

/// A `#[polymorphic]` field declared `Option<..>`: kind and key may both be NULL.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`dependent = nullify` on a `has_many(.., as = ..)` clears the target's polymorphic reference, which must be optional",
    label = "declare this field `Option<..>`"
)]
pub trait OptionalMorph: Morph {}

/// Compile-time check of [`OptionalMorph`].
#[doc(hidden)]
pub const fn require_optional_morph<P: OptionalMorph>(_field: P) {}

/// A counter a model keeps on a parent through `belongs_to(.., counter_cache = column)`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct CountedParent {
    /// The parent's table.
    pub table: &'static str,
    /// The count column on it.
    pub column: &'static str,
    /// The columns of the counting model that name the parent.
    pub link: &'static [&'static str],
}

/// A `#[polymorphic]` reference that can point at `T`: the type string it stores for `T`,
/// and the key it holds when it does.
#[doc(hidden)]
pub trait MorphTo<T: Keyed>: Morph {
    /// The text stored in the type column for `T`.
    const STORED: &'static str;
    /// The column of `T` a `primary_key = column` reference holds; `None` is its key.
    #[doc(hidden)]
    const LINK_COLUMN: Option<&'static str> = None;
    /// What the key columns store for `record`: its key, or its `primary_key` column.
    #[doc(hidden)]
    fn __link(record: &T) -> Bind;
}

/// A row a finder returns: a model, or a model with loaded relations.
#[doc(hidden)]
pub trait FoundRow {
    /// The model's name, for `Error::NotFound`.
    const MODEL: &'static str;
}

/// `.required()` on the result of a finder (`find_by`, `first`, `last`): `Ok(None)`
/// becomes `Error::NotFound` naming the model. It is the one spelling of a Rails
/// bang finder.
pub trait Required<M>: crate::exec::sealed::Sealed {
    /// The row, or `Error::NotFound`.
    fn required(self) -> Result<M>;
}

impl<M: FoundRow> crate::exec::sealed::Sealed for Result<Option<M>> {}

impl<M: FoundRow> crate::exec::sealed::Sealed for Option<M> {}

/// `finder(..).await?.required()?` reads the same: an `Option` that is `None` is `NotFound`.
impl<M: FoundRow> Required<M> for Option<M> {
    fn required(self) -> Result<M> {
        self.ok_or(Error::not_found(M::MODEL))
    }
}

impl<M: FoundRow> Required<M> for Result<Option<M>> {
    fn required(self) -> Result<M> {
        self?.ok_or(Error::not_found(M::MODEL))
    }
}

/// Operations on one stored record.
#[loco_orm_macros::terminals]
pub trait Record: Keyed {
    /// The writer proxy of an association (`post.assoc(Post::comments).create(new).on(&db)`).
    fn assoc<R: crate::write::Assoc<Source = Self>>(&self, _relation: R) -> R::Proxy<'_>
    where
        Self: Sized,
    {
        if R::DEPRECATED {
            // A use is reported while the call runs, with the line that made it.
            crate::exec::track_sources();
        }
        crate::write::Strictly::strictly(
            R::__proxy(self),
            crate::load::strict_by_default::<Self>()
                && !<Self::StrictMode as crate::load::StrictMode>::N_PLUS_ONE,
        )
    }

    /// Whether the stored record passes every rule (Rails `valid?` on a loaded record: all
    /// columns, not only the changed ones), the `uniqueness` rules included: they query, leaving the
    /// record's own row out. `Error::Validation` carries the failures. For code that cannot
    /// await, [`valid_without_queries`](Self::valid_without_queries) skips the rules that query.
    fn valid<E: Executor>(&self, db: &E) -> impl Future<Output = Result<()>> + Send
    where
        Self: Writable,
    {
        crate::write::valid_record_with(self, 0, db)
    }

    /// [`valid`](Self::valid) without the rules that query (`uniqueness`): no executor, no await.
    fn valid_without_queries(&self) -> std::result::Result<(), crate::error::ValidationErrors>
    where
        Self: Writable,
    {
        crate::write::valid_record(self)
    }

    /// `valid` and the owner's children (Rails `valid?` with `validates_associated` and
    /// `validates_size_of` over the loaded or built children): the record's own failures, then the
    /// children's filed under their relation. The context is `update`, as for every stored record.
    fn valid_with(
        &self,
        children: impl crate::validate::ChildCheck,
    ) -> std::result::Result<(), crate::error::ValidationErrors>
    where
        Self: Writable,
    {
        let mut errors = self.valid_without_queries().err().unwrap_or_default();
        errors.children_in(
            children,
            Some(crate::validate::ValidationContext::context_name(
                crate::validate::Context::Update,
            )),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// [`valid_in`](Self::valid_in) and the owner's children checked in the same context (Rails
    /// `valid?(:name)` with `validates_associated .., on: :name`).
    fn valid_in_with(
        &self,
        context: impl crate::validate::ValidationContext,
        children: impl crate::validate::ChildCheck,
    ) -> std::result::Result<(), crate::error::ValidationErrors>
    where
        Self: Writable,
    {
        let mask = crate::validate::ValidationContext::mask(context);
        let mut errors = crate::write::valid_record_in(self, mask)
            .err()
            .unwrap_or_default();
        errors.children_in(
            children,
            Some(crate::validate::ValidationContext::context_name(context)),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// [`valid_without_queries`](Self::valid_without_queries) in a named context (Rails
    /// `valid?(:name)`): the rules without `on` and the rules of that context.
    fn valid_in(
        &self,
        context: impl crate::validate::ValidationContext,
    ) -> std::result::Result<(), crate::error::ValidationErrors>
    where
        Self: Writable,
    {
        crate::write::valid_record_in(self, crate::validate::ValidationContext::mask(context))
    }

    /// Write the columns `changes` sets and return the stored row (Rails
    /// `post.update(title: ..)`): `post.update(PostChanges { title: Some(..), ..Default::default() }).on(&db)`.
    /// Validations, callbacks, `updated_at` and the lock version work as for [`change`](Self::change).
    fn update<E, C>(&self, changes: C, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
        C: crate::write::ChangeRow<Self>,
    {
        let sets = changes.__sets().into_iter();
        sets.fold(Changes::for_record(self.clone()), |c, (name, bind)| {
            c.set_named(name, bind)
        })
        .__in_update(db)
    }

    /// Start a changeset for this record. Borrows the record (the changeset keeps its own
    /// copy as the baseline), so `product.change().set(Product::stock, product.stock - n)` reads the old
    /// value in the same expression; `update` returns the new record.
    fn change(&self) -> Self::Changes<OneRow>
    where
        Self: Writable,
    {
        Changes::for_record(self.clone()).into()
    }

    /// [`change`](Self::change) for a record you own and no longer need: starts the
    /// changeset without cloning it (the record becomes the baseline).
    fn into_change(self) -> Self::Changes<OneRow>
    where
        Self: Writable,
    {
        Changes::for_record(self).into()
    }

    /// Rails `increment(:views, by)`: a changeset that sets the column to the record's value
    /// plus `by` (NULL counts as 0), written by `update`, with its validation and hooks:
    /// `post.increment(Post::views, 1)?.update().on(&db)` is `post.increment(:views).save`.
    ///
    /// # Errors
    /// `Error::Configuration` when the sum does not fit the column.
    fn increment<C>(&self, column: C, by: i64) -> Result<Self::Changes<OneRow>>
    where
        Self: Writable,
        C: Column<Model = Self>,
        C::Type: crate::expr::Integer,
    {
        let _ = column;
        let bind = crate::write::counters::added::<Self>(self, C::NAME, by)?;
        Ok(Changes::for_record(self.clone())
            .set_named(C::NAME, bind)
            .into())
    }

    /// Rails `decrement(:views, by)`: [`increment`](Self::increment) by `-by`.
    ///
    /// # Errors
    /// `Error::Configuration` when the difference does not fit the column.
    fn decrement<C>(&self, column: C, by: i64) -> Result<Self::Changes<OneRow>>
    where
        Self: Writable,
        C: Column<Model = Self>,
        C::Type: crate::expr::Integer,
    {
        let by = by.checked_neg().ok_or_else(|| {
            Error::Configuration(format!("decrement by {by} does not fit the column"))
        })?;
        self.increment(column, by)
    }

    /// Rails `toggle(:published)`: a changeset that sets a boolean column to the opposite of
    /// the record's value (NULL becomes `true`), written by `update`.
    fn toggle<C>(&self, column: C) -> Self::Changes<OneRow>
    where
        Self: Writable,
        C: Column<Model = Self, Type = bool>,
    {
        let _ = column;
        let now = crate::write::tracked::read_attribute(self, C::NAME);
        let flipped = !matches!(now, Some(crate::types::Bind::Bool(true)));
        Changes::for_record(self.clone())
            .set_named(C::NAME, crate::types::Bind::Bool(flipped))
            .into()
    }

    /// Rails `increment!(:views, by)`: one `UPDATE .. SET views = COALESCE(views, 0) + by` of
    /// this row, as `update_counters` writes it: no validation, no hooks, no `updated_at`, no
    /// lock-version check. Answers the row as stored after the write. `Error::NotFound` when
    /// the row is gone.
    fn increment_now<C, E>(
        &self,
        column: C,
        by: i64,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: Column<Model = Self>,
        C::Type: crate::expr::Integer,
        E: Executor + Suits<Self::Write>,
    {
        let _ = column;
        crate::write::counters::increment_row::<Self, E>(self, C::NAME, by, db)
    }

    /// Rails `decrement!(:views, by)`: [`increment_now`](Self::increment_now) by `-by`.
    fn decrement_now<C, E>(
        &self,
        column: C,
        by: i64,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: Column<Model = Self>,
        C::Type: crate::expr::Integer,
        E: Executor + Suits<Self::Write>,
    {
        let _ = column;
        async move {
            let by = by.checked_neg().ok_or_else(|| {
                Error::Configuration(format!("decrement by {by} does not fit the column"))
            })?;
            crate::write::counters::increment_row::<Self, E>(self, C::NAME, by, db).await
        }
    }

    /// Rails `toggle!(:published)`: [`toggle`](Self::toggle) written at once the way
    /// `update_attribute` writes it, hooks and `updated_at` included and validation skipped.
    /// Answers the stored record.
    fn toggle_now<C, E>(&self, column: C, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: Column<Model = Self, Type = bool>,
        E: Executor + Suits<Self::Write>,
    {
        let _ = column;
        let now = crate::write::tracked::read_attribute(self, C::NAME);
        let flipped = !matches!(now, Some(crate::types::Bind::Bool(true)));
        let changes = Changes::<Self, OneRow>::for_record(self.clone())
            .set_named(C::NAME, crate::types::Bind::Bool(flipped))
            .skip_validation();
        async move { changes.__in_update(db).await }
    }

    /// Rails `lock!`: read this row again `FOR UPDATE` (`SELECT .. FOR UPDATE` on PostgreSQL;
    /// SQLite locks the database for the write transaction instead) and answer it. Run it
    /// inside a transaction, where the lock holds until the commit; `with_lock` on the
    /// transaction opens one for you.
    fn lock<E: Executor + crate::query::Lockable>(
        &self,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send {
        let key = self.key();
        async move { Query::<Self>::new().lock().__in_find(key, db).await }
    }

    /// Rails `record.with_lock { .. }`: begin a transaction, re-read this row `FOR UPDATE`
    /// ([`lock`](Self::lock)), and run `f` with the transaction and the row it got back.
    /// `Ok` commits, `Err` rolls back. [`Db::with_lock`](crate::exec::Db::with_lock) takes
    /// transaction options.
    fn with_lock<F, T, Er>(
        &self,
        f: F,
    ) -> crate::exec::Run<
        impl std::future::IntoFuture<
            Output = std::result::Result<T, Er>,
            IntoFuture = impl Future<Output = std::result::Result<T, Er>>,
        >,
        crate::exec::PrimaryOnly,
    >
    where
        F: AsyncFnOnce(&crate::exec::Transaction<'_>, Self) -> std::result::Result<T, Er>,
        Er: From<Error>,
    {
        crate::exec::Run::__lazy(move || async move {
            let cur = crate::exec::Current::get()?;
            let db = cur.__as_db().ok_or_else(|| {
                Error::Configuration(
                    "`with_lock` runs on a database; inside a transaction call `tx.with_lock(..)`"
                        .into(),
                )
            })?;
            db.with_lock(self, crate::exec::TxOptions::default(), f)
                .await
        })
    }

    /// Rails `destroy!`: delete this row with its callbacks (`before_destroy`, `around_destroy`,
    /// `after_destroy`, `after_commit`), `dependent` relations, counter caches, touches and
    /// lock check. Takes the record by value: Rails freezes a destroyed record, so writing
    /// to it or destroying it again raises there and does not compile here (read `id`
    /// first if you need it, or clone).
    fn destroy<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::delete_present::<Self, E>(&self, db).await }
    }

    /// [`destroy`](Self::destroy) that hands the record back, to ask later whether the row is gone
    /// (Rails `destroyed?`): after a rollback [`Saved::persisted`](crate::Saved::persisted) is `true` again.
    fn destroy_saved<E>(
        self,
        db: &E,
    ) -> impl Future<Output = Result<crate::write::dirty::Saved<Self>>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move {
            crate::write::delete_present::<Self, E>(&self, db).await?;
            let wrote = crate::write::dirty::Wrote::Destroyed;
            Ok(crate::write::dirty::Saved::new(self, Vec::new(), wrote).on(db))
        }
    }

    /// [`destroy`](Self::destroy) with the parent record in hand (Rails `reply.destroy` of a reply
    /// whose `belongs_to :topic, counter_cache: true, touch: true` target is loaded): the counter
    /// goes down silently, and the given parent runs its touch callbacks. By id
    /// ([`destroy`](Self::destroy)) the touch stays silent.
    #[allow(clippy::used_underscore_binding, reason = "type witness, never read")]
    fn destroy_with<R, E>(
        self,
        _relation: R,
        parent: &R::Target,
        db: &E,
    ) -> impl Future<Output = Result<()>> + Send
    where
        Self: Writable,
        R: Relation<Source = Self>,
        R::Target: Keyed + Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move {
            crate::write::delete_present::<Self, E>(&self, db).await?;
            if R::COUNTER_TOUCH {
                crate::write::touch_inner::<R::Target, E>(parent, Vec::new(), None, None, db)
                    .await?;
            }
            Ok(())
        }
    }

    /// Rails `delete`: one `DELETE` of this row by key, with none of what
    /// [`destroy`](Self::destroy) runs (no callbacks, `dependent` relations, counter caches or
    /// touches). With a `#[lock_version]` the statement names the version the record holds. A
    /// `#[soft_delete]` model marks the row instead. As in Rails, a row that is already gone is
    /// `Ok(())`, and so is one somebody else wrote in the meantime, which stays:
    /// [`destroy`](Self::destroy) answers `Error::Stale` for it.
    fn delete<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move {
            crate::write::delete_row::<Self, E>(&self, db)
                .await
                .map(|_| ())
        }
    }

    /// Rails `destroy` as a boolean: `Ok(true)` when the row went, `Ok(false)` when a
    /// `dependent: :restrict_with_error` relation refused it (the reason is the `Err` of
    /// [`destroy`](Self::destroy): a `base` error "Cannot delete record because dependent X exist");
    /// any other error stays an `Err`. `dependent: :restrict_with_exception` is
    /// `Error::DeleteRestricted`, as Rails raises `DeleteRestrictionError`.
    fn try_destroy<E>(&self, db: &E) -> impl Future<Output = Result<bool>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move {
            match crate::write::delete_present::<Self, E>(self, db).await {
                Ok(()) => Ok(true),
                Err(Error::Validation(errors))
                    if errors.details().next().is_some()
                        && errors.details().all(|(_, kind, _)| {
                            matches!(kind, crate::error::ErrorKind::Restricted { .. })
                        }) =>
                {
                    Ok(false)
                }
                Err(other) => Err(other),
            }
        }
    }

    /// Rails `readonly!`: this loaded record as a readonly row. [`Readonly`](crate::Readonly) has no
    /// `change`, `destroy`, `delete`, `touch` or `update_column(s)`, so a write through it does not compile
    /// (Rails raises `ReadOnlyRecord`); a `clone` stays readonly (Rails `dup` keeps the flag); [`into_writable`](crate::Readonly::into_writable) is the explicit way out.
    fn readonly(self) -> crate::query::Readonly<Self>
    where
        Self: Sized,
    {
        crate::query::Readonly::new(self)
    }

    /// Set `updated_at` (when the model has one) to the clock with one `UPDATE`, and
    /// return the row as stored. A model without a timestamp sends nothing. On a
    /// `#[lock_version]` model the version is checked and bumped, as for `update`.
    fn touch<E>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::touch_record::<Self, E>(self, Vec::new(), db).await }
    }

    /// [`touch`](Self::touch), and the result also says what the touch changed (Rails
    /// `saved_changes` after `touch`: the stamped columns, and a lock version it bumped).
    fn touch_saved<E>(
        &self,
        db: &E,
    ) -> impl Future<Output = Result<crate::write::dirty::Saved<Self>>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move {
            let stored = crate::write::touch_record::<Self, E>(self, Vec::new(), db).await?;
            Ok(crate::write::touched(self, stored).on(db))
        }
    }

    /// `touch`, and the named timestamp columns too: `post.touch_columns(Post::read_at).on(&db)`
    /// or a tuple of columns. They all get the same clock reading.
    fn touch_columns<C, E>(&self, columns: C, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: crate::write::StampColumns<Self> + Send,
        E: Executor + Suits<Self::Write>,
    {
        let names = columns.__names();
        async move { crate::write::touch_record::<Self, E>(self, names, db).await }
    }

    /// `has_secure_token`'s `regenerate_<name>`: a new random token in the column,
    /// written with one `UPDATE`, and the row as stored.
    fn regenerate<C, E>(&self, column: C, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: SecureToken<Model = Self, Type = String>,
        E: Executor + Suits<Self::Write>,
    {
        let _ = column;
        let record = self.clone();
        async move {
            let token = random_token(C::LENGTH);
            Changes::for_record(record)
                .__set_bind::<C>(crate::types::SqlType::to_bind(&token))
                .__in_update(db)
                .await
        }
    }

    /// `touch(time: t)`: as [`touch`](Self::touch), stamping `time`.
    fn touch_at<E>(&self, time: Timestamp, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::touch_record_at::<Self, E>(self, Vec::new(), Some(time), db).await }
    }

    /// `touch(:col, time: t)`: as [`touch_columns`](Self::touch_columns), stamping `time`.
    fn touch_columns_at<C, E>(
        &self,
        columns: C,
        time: Timestamp,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: crate::write::StampColumns<Self> + Send,
        E: Executor + Suits<Self::Write>,
    {
        let names = columns.__names();
        async move { crate::write::touch_record_at::<Self, E>(self, names, Some(time), db).await }
    }

    /// `touch_later`: inside a transaction the touch is queued and sent once, just before
    /// the transaction's commit (releasing a savepoint sends nothing), however many times it was asked for; the
    /// rows read meanwhile still hold the old stamps, and a rollback drops it. The row it returns
    /// holds the new stamps in memory (Rails reads them from the touched record). Outside a
    /// transaction it is `touch`. No statement is sent when it is called.
    fn touch_later<E>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::touch_later_record::<Self, E>(self, Vec::new(), db).await }
    }

    /// `touch_later(:col)`: also stamps the named columns.
    fn touch_columns_later<C, E>(
        &self,
        columns: C,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        C: crate::write::StampColumns<Self> + Send,
        E: Executor + Suits<Self::Write>,
    {
        let names = columns.__names();
        async move { crate::write::touch_later_record::<Self, E>(self, names, db).await }
    }

    /// Read this row again, or `Error::NotFound`.
    fn reload<E: Executor>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send {
        let key = self.key();
        let row = row_filter::<Self>(self);
        async move {
            db.__dirty_cache();
            // A default scope reaches a reload only when it is `all_queries`.
            let mut ast = if Self::ALL_QUERIES {
                Self::__all_queries_scope(Query::raw()).into_ast()
            } else {
                Query::<Self>::raw().into_ast()
            };
            // A reload is by key: it reads a soft-deleted row too.
            crate::query::lift_soft_delete(crate::facts::facts::<Self>(), &mut ast);
            ast.and_filter(row);
            ast.limit = Some(1);
            crate::query::fetch_models::<Self, E>(ast, db)
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| key_not_found::<Self>(&[&key], 0))
        }
    }

    /// Read this row again without any default scope, even an `all_queries` one
    /// (Rails `reload(unscoped: true)`).
    fn reload_unscoped<E: Executor>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send {
        let key = self.key();
        let row = row_filter::<Self>(self);
        async move {
            db.__dirty_cache();
            let mut ast = Query::<Self>::raw().into_ast();
            crate::query::lift_soft_delete(crate::facts::facts::<Self>(), &mut ast);
            ast.and_filter(row);
            ast.limit = Some(1);
            crate::query::fetch_models::<Self, E>(ast, db)
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| key_not_found::<Self>(&[&key], 0))
        }
    }

    /// A query over the rows a relation reaches from this record.
    fn related<R>(&self, relation: R) -> <R::Card as crate::load::Cardinality>::RowsIn<R>
    where
        R: Relation<Source = Self>,
    {
        related_of::<crate::load::ModeAll, _, _>(
            self,
            relation,
            crate::load::strict_by_default::<Self>(),
        )
    }

    /// [`Record::related`] of a `through` relation, typed over the tables the read joins: the middle
    /// table is in the query's scope, so a query of it merges in
    /// (`mary.related_through(Author::comments).merge_joined(Post::query().joins(Post::comments))`).
    fn related_through<R>(
        &self,
        relation: R,
    ) -> Query<R::Target, R::Scope, crate::load::LazyLoads<R>>
    where
        R: crate::load::ThroughScope<Source = Self, Card = crate::load::Many>,
    {
        self.related(relation).rescope()
    }

    /// [`Record::related`] without the target's default scope (Rails `Target.unscoped { record.assoc }`):
    /// the single-table-inheritance `type IN (..)` and the soft-delete term stay.
    fn related_unscoped<R>(&self, relation: R) -> <R::Card as crate::load::Cardinality>::RowsIn<R>
    where
        R: Relation<Source = Self>,
    {
        related_unscoped_of::<crate::load::ModeAll, _, _>(
            self,
            relation,
            crate::load::strict_by_default::<Self>(),
        )
    }

    /// This record marked `strict_loading` (Rails `strict_loading!`): it comes back as the
    /// loaded form of the model carrying the mark, whose `related(..)`, `related_unscoped(..)` and
    /// `related_through(..)` fail with [`Error::StrictLoading`]. What was loaded with `includes(..)`
    /// is read through its accessors as before.
    fn strict_loading(self) -> Self::Loaded<(crate::load::StrictMark, ())> {
        Self::__loaded::<(crate::load::StrictMark, ())>(self, ((), ()))
    }

    /// This record with strict loading switched off (Rails `strict_loading!(false)`): it comes
    /// back as the loaded form carrying [`crate::load::LooseMark`], whose `related(..)` reads like a plain
    /// record's, even for a model that is strict by default.
    fn strict_loading_off(self) -> Self::Loaded<(crate::load::LooseMark, ())> {
        Self::__loaded::<(crate::load::LooseMark, ())>(self, ((), ()))
    }

    /// This record in `strict_loading!(mode: :n_plus_one_only)`: see [`NPlusOneRecord`].
    fn strict_loading_n_plus_one(self) -> NPlusOneRecord<Self::Loaded<()>> {
        NPlusOneRecord(Self::__loaded::<()>(self, ()))
    }

    /// Whether the record is strict-loading (Rails `strict_loading?`): never a plain record;
    /// the loaded form answers for the mark it carries.
    fn is_strict_loading(&self) -> bool {
        crate::load::strict_by_default::<Self>()
    }

    /// Rails `strict_loading_all?`: the mode of the record is `:all`, the default, whether or not the record
    /// is strict. [`NPlusOneRecord`] and a model with `strict_loading_mode = "n_plus_one_only"` answer `false`.
    fn is_strict_loading_all(&self) -> bool {
        true
    }

    /// Rails `strict_loading_n_plus_one_only?`.
    fn is_strict_loading_n_plus_one_only(&self) -> bool {
        false
    }
}

/// A record in Rails' `strict_loading!(mode: :n_plus_one_only)`. It may lazy-load any
/// association; the rows read through a `has_many` come back strict, so the N+1 one level down
/// (reading an association of each of them) is the violation. The row of a `belongs_to` or `has_one` is not
/// strict and is in the mode itself, so a `has_many` read further down gives strict rows too. Rails
/// has no query-level form of this mode. Reads like the record it wraps (`Deref`), and answers `is_strict_loading()` `true`.
#[derive(Clone, Debug)]
pub struct NPlusOneRecord<T>(pub T);

impl<T> std::ops::Deref for NPlusOneRecord<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T, M> NPlusOneRecord<T>
where
    T: std::ops::Deref<Target = M>,
    M: Model,
{
    /// The record is strict-loading (Rails `strict_loading?`) though its own reads are allowed.
    #[must_use]
    pub const fn is_strict_loading(&self) -> bool {
        true
    }

    /// Rails `strict_loading_all?`: not the mode of this record.
    #[must_use]
    pub const fn is_strict_loading_all(&self) -> bool {
        false
    }

    /// Rails `strict_loading_n_plus_one_only?`: the mode of this record.
    #[must_use]
    pub const fn is_strict_loading_n_plus_one_only(&self) -> bool {
        true
    }

    /// [`Record::related`] for this mode: a collection comes back with every row strict, a single row
    /// in the mode.
    pub fn related<R>(&self, relation: R) -> <R::Card as crate::load::Cardinality>::RowsInN<R>
    where
        R: Relation<Source = M>,
    {
        related_of::<crate::load::ModeNPlusOne, M, R>(&self.0, relation, false)
    }

    /// [`Record::related_unscoped`] for this mode.
    pub fn related_unscoped<R>(
        &self,
        relation: R,
    ) -> <R::Card as crate::load::Cardinality>::RowsInN<R>
    where
        R: Relation<Source = M>,
    {
        related_unscoped_of::<crate::load::ModeNPlusOne, M, R>(&self.0, relation, false)
    }

    /// [`Record::related_through`] for this mode.
    pub fn related_through<R>(
        &self,
        relation: R,
    ) -> Query<R::Target, R::Scope, (crate::load::CollectionMark, crate::load::LazyLoads<R>)>
    where
        R: crate::load::ThroughScope<Source = M, Card = crate::load::Many>,
    {
        related_through_of::<crate::load::ModeNPlusOne, M, R>(&self.0, relation, false)
    }
}

#[loco_orm_macros::terminals]
impl<T, M> NPlusOneRecord<T>
where
    T: std::ops::Deref<Target = M> + Sync,
    M: Record,
{
    /// Rails `reload`: the row read again, in the mode, with nothing loaded.
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<NPlusOneRecord<M::Loaded<()>>> {
        let model: &M = &self.0;
        let row = model.__in_reload(db).await?;
        Ok(row.strict_loading_n_plus_one())
    }
}

/// Whether a lazy read of `R` is refused for a record that is `strict` or not (Rails
/// `Association#violates_strict_loading?`).
pub(crate) fn refuses_lazy<R: Relation>(strict: bool) -> bool {
    use crate::load::Inverse;
    let strict = strict || <R::Inv as Inverse<R>>::strict_lazy();
    (strict && !R::STRICT_LAZY_OFF) || R::STRICT_LAZY
}

/// Whether Rails answers a read of `R` through a NULL key before it looks at strict loading: a
/// `belongs_to` (`BelongsToAssociation#find_target?`), and a `has_many` through one
/// (`HasManyThroughAssociation#find_target`). A `has_one` is refused, through a `belongs_to` too.
fn reads_nothing<R: Relation>() -> bool {
    if R::THROUGH {
        !<R::Card as crate::load::Cardinality>::SINGLE
            && R::chain()
                .last()
                .is_some_and(|link| link.kind == "belongs_to")
    } else {
        R::KIND == "belongs_to"
    }
}

/// The lazy read of `R` from `model`, a record in the mode `X`, its query shaped by `shape` (the
/// default scope kept or lifted).
fn related_scoped<X, M, R>(
    model: &M,
    strict: bool,
    shape: impl FnOnce(Query<R::Target>) -> Query<R::Target>,
) -> X::Rows<R>
where
    X: crate::load::StrictMode,
    M: Model,
    R: Relation<Source = M>,
{
    let mut refused = refuses_lazy::<R>(strict);
    let query = if let Some(key) = R::source_key(model) {
        shape(crate::query::related_query_of::<R>(model, &key))
    } else {
        refused = refused && !reads_nothing::<R>();
        Query::<R::Target>::new().none()
    };
    X::rows::<R>(
        if refused {
            query.strict_violation(M::NAME, R::NAME, <R::Target as Model>::NAME)
        } else {
            query
        },
        model,
    )
}

/// [`Record::related`] of a record in the mode `X`, refusing to run when `strict`.
#[doc(hidden)]
pub fn related_of<X, M, R>(model: &M, _relation: R, strict: bool) -> X::Rows<R>
where
    X: crate::load::StrictMode,
    M: Model,
    R: Relation<Source = M>,
{
    related_scoped::<X, M, R>(model, strict, |q| q)
}

/// [`Record::related_unscoped`] of a record in the mode `X`, refusing to run when `strict`.
#[doc(hidden)]
pub fn related_unscoped_of<X, M, R>(model: &M, _relation: R, strict: bool) -> X::Rows<R>
where
    X: crate::load::StrictMode,
    M: Model,
    R: Relation<Source = M>,
{
    related_scoped::<X, M, R>(model, strict, Query::unscoped_default)
}

/// [`Record::related_through`] of a record in the mode `X`, refusing to run when `strict`.
#[doc(hidden)]
pub fn related_through_of<X, M, R>(model: &M, relation: R, strict: bool) -> X::Through<R>
where
    X: crate::load::StrictMode,
    M: Model,
    R: crate::load::ThroughScope<Source = M, Card = crate::load::Many>,
{
    X::through::<R>(related_of::<X, M, R>(model, relation, strict))
}

impl<M: Keyed> Record for M {}

/// A model with `#[soft_delete] deleted_at: Option<Timestamp>`:
/// `delete` and `delete_all` set the marker instead of deleting, every query filters
/// `deleted_at IS NULL`, and these two undo or bypass it.
#[loco_orm_macros::terminals]
pub trait SoftDelete: Record {
    /// Clear the deletion marker and set `updated_at`, as an update: its hooks run, no
    /// validation does. The record as stored.
    fn restore<E>(self, db: &E) -> impl Future<Output = Result<Self>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::restore_record::<Self, E>(self, db).await }
    }

    /// Really delete the row (paranoia's `really_destroy!`): `destroy` on a plain model (hooks,
    /// dependents, lock check). A soft-deleted row can be force-destroyed too.
    fn force_destroy<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send
    where
        Self: Writable,
        E: Executor + Suits<Self::Write>,
    {
        async move { crate::write::force_delete_record::<Self, E>(&self, db).await }
    }
}

/// What `sets` makes of the polymorphic reference kept in `kind` and `id`: the two binds, a column not
/// among them as `row` holds it. `None` when neither is.
#[doc(hidden)]
pub fn reference_set<M: Model>(
    row: &M,
    sets: &[(&'static str, Bind)],
    kind: &str,
    id: &str,
) -> Option<(Bind, Bind)> {
    let given = |name: &str| sets.iter().rev().find(|(set, _)| *set == name);
    if given(kind).is_none() && given(id).is_none() {
        return None;
    }
    let of =
        |name: &str| given(name).map_or_else(|| bind_of(row, name), |(_, bind)| Some(bind.clone()));
    Some((of(kind)?, of(id)?))
}

/// The stored value of the column named `name` in a record (`None` for an unknown name).
#[doc(hidden)]
#[must_use]
pub fn bind_of<M: Model>(row: &M, name: &str) -> Option<Bind> {
    let at = crate::model::column_index(M::COLUMNS, name)?;
    row.__bind_at(at)
}

/// `Self` is a single-table-inheritance model whose query may be read as a query of `N`: `N`
/// is `Self` or one of its ancestors up to the base, declared by `sti(.., within = [Base])`.
/// It is what makes `Hound::query().widen::<Mutt>()` a compile error.
pub trait StiWithin<N> {}

impl<M: Model> StiWithin<M> for M {}

// ---- secure tokens (Rails `has_secure_token`) -------------------------------------------

/// The 58 characters of Rails' `SecureRandom.base58`: no `0`, `O`, `I` or `l`.
const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// A random base58 token of `N` characters (24 unless the column says `secure_token(length = n)`).
///
/// `N` below 24 does not compile (Rails raises `MinimumLengthError`).
#[must_use]
pub fn secure_token<const N: usize>() -> String {
    const { assert!(N >= 24, "a secure token is at least 24 characters") };
    random_token(N)
}

/// Whether a bound value is a blank string (Rails `blank?`: empty or only whitespace): a
/// secure token column given one is generated, as `query_attribute` is false for it
/// (`secure_token.rb`: `new_record? && !query_attribute(attribute)`).
#[must_use]
pub fn bind_is_blank(bind: &crate::types::Bind) -> bool {
    matches!(bind, crate::types::Bind::Text(s) if s.trim().is_empty())
}

pub(crate) fn random_token(length: usize) -> String {
    let mut out = String::with_capacity(length);
    while out.len() < length {
        let id = uuid::Uuid::new_v4();
        let bytes = id.as_bytes();
        // Bytes 6 and 8 carry the version and variant bits: not random, so skipped.
        for (at, byte) in bytes.iter().enumerate() {
            // 232 = 4 * 58: a byte at or above it would favour the first characters.
            if at != 6 && at != 8 && *byte < 232 && out.len() < length {
                out.push(char::from(ALPHABET[usize::from(*byte) % 58]));
            }
        }
    }
    out
}

/// A `String` column declared `#[column(secure_token)]`: the token length, and the columns
/// [`Record::regenerate`] accepts.
pub trait SecureToken: Column {
    /// The token's length in characters.
    const LENGTH: usize;
}

/// The guard constructors of an executor: Rails' `Model.no_touching { .. }` and
/// `Model.suppress { .. }` as values.
pub trait ExecutorGuards: Executor {
    /// Rails `Model.no_touching { .. }` as a value: an executor on which `touch`, `touch_later`
    /// and `belongs_to(.., touch)` leave `M`'s table alone. Nothing else about writing changes,
    /// and executors that do not go through the guard are not affected.
    fn no_touching<M: Model>(&self) -> crate::exec::NoTouch<'_, Self>
    where
        Self: Sized,
    {
        crate::exec::NoTouch::over(self, vec![M::TABLE], false)
    }

    /// `ActiveRecord::Base.no_touching { .. }`: no table is touched through the guard.
    fn no_touching_all(&self) -> crate::exec::NoTouch<'_, Self>
    where
        Self: Sized,
    {
        crate::exec::NoTouch::over(self, Vec::new(), true)
    }

    /// Rails `Model.no_touching?`: whether a guard on this executor covers `M`.
    fn no_touching_for<M: Model>(&self) -> bool {
        self.__no_touch(M::TABLE)
    }

    /// Rails `Model.suppress { .. }` as a value: `create` and `update` of `M` through the
    /// returned executor write nothing and answer `Error::Suppressed`.
    fn suppress<M: Model>(&self) -> crate::exec::Suppressed<'_, Self>
    where
        Self: Sized,
    {
        crate::exec::Suppressed::over(self, vec![M::TABLE], false)
    }

    /// Rails `ActiveRecord::Base.while_preventing_writes { .. }` as a value: an executor on
    /// which every statement that changes data is `Error::ReadOnly` and never sent. Reads,
    /// `WITH` queries and comment-prefixed `SELECT`s go through.
    fn preventing_writes(&self) -> crate::exec::PreventWrites<'_, Self>
    where
        Self: Sized,
    {
        crate::exec::PreventWrites::over(self)
    }

    /// Rails `connection.preventing_writes?`.
    fn is_preventing_writes(&self) -> bool {
        self.__preventing_writes()
    }
}

impl<E: Executor> ExecutorGuards for E {}

/// Rails `self.abstract_class = true`: a parent that maps no table. Its descendants
/// are ordinary models, each the base of its own family (`LooseDescendant.base_class ==
/// LooseDescendant`); the abstract parent itself has no create shape, so `instantiate` on it
/// does not compile (Rails raises `NotImplementedError` at run time).
pub trait AbstractModel {
    /// The class name (Rails `name`).
    const NAME: &'static str;

    /// Rails `abstract_class?`.
    #[must_use]
    fn abstract_class() -> bool {
        true
    }

    /// Rails `base_class`: an abstract class is its own base.
    #[must_use]
    fn base_class_name() -> &'static str {
        Self::NAME
    }

    /// Rails `base_class?`.
    #[must_use]
    fn base_class() -> bool {
        true
    }
}

/// `ActiveRecord::Base`: the root every model descends from. It maps no table and is not
/// instantiable, yet `abstract_class?` reads false (Rails only sets it on subclasses).
#[derive(Clone, Copy, Debug, Default)]
pub struct Base;

impl Base {
    /// Rails `ActiveRecord::Base.abstract_class?`.
    #[must_use]
    pub const fn abstract_class() -> bool {
        false
    }
}

/// A class that can be instantiated (Rails `new`): every writable `#[model]`. An
/// [`AbstractModel`] and [`Base`] are not, so `instantiate::<AbstractCompany>()` is a compile
/// error carrying Rails' `NotImplementedError` message.
#[diagnostic::on_unimplemented(
    message = "{Self} is an abstract class and cannot be instantiated.",
    label = "abstract: no table, no create shape"
)]
pub trait Instantiable {
    /// The create shape with nothing set.
    type Shape;
    /// `Model.new` (the same as the model's own `new()`).
    fn instantiate() -> Self::Shape;
}

/// `M.new` through [`Instantiable`]: compiles only for a class that can be instantiated.
#[must_use]
pub fn instantiate<M: Instantiable>() -> M::Shape {
    M::instantiate()
}

/// A model whose empty create shape has a name the macros can write. `#[delegated_type]`
/// builds a delegate of a class chosen at run time: the variant of its `Built` enum holds this
/// shape.
#[doc(hidden)]
pub trait Blank: Model {
    /// The create shape with nothing set (`Model::new()`).
    type Shape;
    /// `Model::new()`.
    fn blank() -> Self::Shape;
}

/// One `#[delegated_type]` declaration, as reflection reads it: the role, the typed set
/// of delegate class names, and the two columns that store the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelegatedInfo {
    /// The role (`entryable`).
    pub role: &'static str,
    /// The class names of the delegates, in declaration order (Rails `entryable_types`).
    pub types: &'static [&'static str],
    /// The column holding the delegate's class (Rails `foreign_type`).
    pub foreign_type: &'static str,
    /// The column holding the delegate's key (Rails `foreign_key`).
    pub foreign_key: &'static str,
}

impl crate::exec::Transaction<'_> {
    /// Rails `record.with_lock(requires_new: true, joinable: ..) { .. }` inside this
    /// transaction: a savepoint block with `options` that re-reads `record`'s row `FOR UPDATE`
    /// (`lock!`; `options.lock_for_share()` for `FOR SHARE`) and runs `f` with the savepoint and the row it got back.
    pub async fn with_lock<M, F, T, Er>(
        &self,
        record: &M,
        options: crate::exec::TxOptions,
        f: F,
    ) -> std::result::Result<T, Er>
    where
        M: Keyed + Send + Sync,
        F: AsyncFnOnce(&crate::exec::Savepoint<'_>, M) -> std::result::Result<T, Er>,
        Er: From<Error>,
    {
        self.lock_guarded(record, options, false, f).await
    }

    /// `with_lock`; under a write guard (`prevent`) the locking read is refused, as a write is.
    async fn lock_guarded<M, F, T, Er>(
        &self,
        record: &M,
        options: crate::exec::TxOptions,
        prevent: bool,
        f: F,
    ) -> std::result::Result<T, Er>
    where
        M: Keyed + Send + Sync,
        F: AsyncFnOnce(&crate::exec::Savepoint<'_>, M) -> std::result::Result<T, Er>,
        Er: From<Error>,
    {
        self.core.check_nested(&options)?;
        lock_in(&self.core, record, 1, &options, prevent, f).await
    }
}

impl crate::exec::Current {
    /// [`Transaction::with_lock`](crate::exec::Transaction::with_lock) in the transaction
    /// statements run in, or in a new one outside it: `f` gets the savepoint as a
    /// [`Current`](crate::exec::Current), under the same write guard as this one.
    ///
    /// # Errors
    /// As `Transaction::with_lock`; `Error::Configuration` when there is no pool to open on.
    pub async fn with_lock<M, F, T, Er>(
        &self,
        record: &M,
        options: crate::exec::TxOptions,
        f: F,
    ) -> std::result::Result<T, Er>
    where
        M: Keyed + Send + Sync,
        F: AsyncFnOnce(&Self, M) -> std::result::Result<T, Er>,
        Er: From<Error>,
    {
        use crate::exec::{enter, Transaction};
        let prevent = self.__preventing_writes();
        let block = async |sp: &crate::exec::Savepoint<'_>, locked: M| {
            enter(&Transaction::of_savepoint(sp), prevent, async |c| {
                f(c, locked).await
            })
            .await
        };
        if let Some(at) = self.__tx_ref() {
            return at
                .view()
                .lock_guarded(record, options, prevent, block)
                .await;
        }
        self.transaction(async |c| {
            let at = c.__tx_ref().ok_or_else(|| {
                Error::Configuration("with_lock found no transaction to lock in".into())
            })?;
            at.view()
                .lock_guarded(record, options, prevent, block)
                .await
        })
        .await
    }
}

impl crate::exec::Savepoint<'_> {
    /// [`Transaction::with_lock`](crate::exec::Transaction::with_lock) one level in.
    pub async fn with_lock<M, F, T, Er>(
        &self,
        record: &M,
        options: crate::exec::TxOptions,
        f: F,
    ) -> std::result::Result<T, Er>
    where
        M: Keyed + Send + Sync,
        F: AsyncFnOnce(&crate::exec::Savepoint<'_>, M) -> std::result::Result<T, Er>,
        Er: From<Error>,
    {
        self.core.check_nested(&options)?;
        lock_in(&self.core, record, self.depth + 1, &options, false, f).await
    }
}

async fn lock_in<M, F, T, Er>(
    core: &std::sync::Arc<crate::exec::TxCore>,
    record: &M,
    depth: u32,
    options: &crate::exec::TxOptions,
    prevent: bool,
    f: F,
) -> std::result::Result<T, Er>
where
    M: Keyed + Send + Sync,
    F: AsyncFnOnce(&crate::exec::Savepoint<'_>, M) -> std::result::Result<T, Er>,
    Er: From<Error>,
{
    core.savepoint(
        async |sp: &crate::exec::Savepoint<'_>| {
            let guarded = crate::exec::PreventWrites::over_if(sp, prevent);
            let row = Query::<M>::new().lock_as(options.row_lock());
            let locked = row.__in_find(record.key(), &guarded).await?;
            f(sp, locked).await
        },
        depth,
        options.is_joinable(),
    )
    .await
}

// ---- A column looked up by name at run time ----
//
// Rails `find_by("name" => ..)`: the one string-keyed door into the typed query API. An encrypted
// column is compared with every form the value may be stored in (current scheme, previous schemes,
// clear text), as Rails' `ExtendedDeterministicQueries`.

/// One column of `M`, found by its name.
pub struct DynColumn<M: Model> {
    info: &'static ColumnInfo,
    _model: std::marker::PhantomData<fn() -> M>,
}

#[allow(clippy::expl_impl_clone_on_copy, reason = "avoids a derive's M: Clone")]
impl<M: Model> Clone for DynColumn<M> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M: Model> Copy for DynColumn<M> {}

impl<M: Model> std::fmt::Debug for DynColumn<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DynColumn({}.{})", M::TABLE, self.info.name)
    }
}

fn info_named(columns: &'static [ColumnInfo], name: &str) -> Option<&'static ColumnInfo> {
    columns.iter().find(|c| c.name == name || c.field == name)
}

impl<M: Model> DynColumn<M> {
    /// The column named `name` (its database name or its field name), or `None`.
    #[must_use]
    #[inline(always)]
    pub fn named(name: &str) -> Option<Self> {
        #[allow(
            clippy::manual_map,
            reason = "`map` on a type that names the model is one more function per model"
        )]
        match info_named(M::COLUMNS, name) {
            Some(info) => Some(Self {
                info,
                _model: std::marker::PhantomData,
            }),
            None => None,
        }
    }

    /// The column's database name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.info.name
    }

    /// What is known about the column.
    #[must_use]
    pub const fn info(&self) -> &'static ColumnInfo {
        self.info
    }

    /// `column = value` for a text value, as `find_by("name" => "Dune")` writes it.
    #[must_use]
    pub fn eq_text(self, value: &str) -> Cond<M> {
        self.eq(value.to_owned())
    }

    /// `column = value`. On an encrypted column `value` is the plaintext and the condition matches
    /// every stored form of it.
    #[must_use]
    // By value, like every comparison operator on a column: `col.eq(5)`, `col.eq(name)`.
    #[allow(clippy::needless_pass_by_value)]
    pub fn eq<V: SqlType>(self, value: V) -> Cond<M> {
        let column = Node::column(M::TABLE, self.info.name);
        let bind = value.to_bind();
        if let (Some(encrypted), Bind::Text(plain)) = (self.info.encryption, &bind) {
            let mut forms = (encrypted.stored_forms)(plain);
            return match forms.len() {
                0 => Cond::never(),
                1 => Cond::from_node(
                    column.binary(BinOp::Eq, Node::Bind(Bind::Text(forms.remove(0)))),
                ),
                _ => Cond::from_node(Node::In {
                    expr: Box::new(column),
                    list: forms
                        .into_iter()
                        .map(|t| Node::Bind(Bind::Text(t)))
                        .collect(),
                    negated: false,
                }),
            };
        }
        Cond::from_node(column.binary(BinOp::Eq, Node::Bind(bind)))
    }
}

/// The values of a copy of `record` (Rails `dup`): `defaults` (what `new()` holds) with every
/// column but the key, the generated columns, the managed timestamps and the lock version
/// replaced by the record's own value. `#[model]` calls it from `new_from`.
#[doc(hidden)]
#[must_use]
pub fn __new_from_values<M: Model>(
    record: &M,
    defaults: Vec<(&'static str, Bind)>,
) -> Vec<(&'static str, Bind)> {
    let mut values = defaults;
    for (info, bind) in M::COLUMNS.iter().zip(record.__binds()) {
        if info.primary_key
            || info.generated
            || M::CREATED_AT.contains(&info.name)
            || M::UPDATED_AT.contains(&info.name)
            || M::LOCK_VERSION == Some(info.name)
        {
            continue;
        }
        match values.iter_mut().find(|(name, _)| *name == info.name) {
            Some(slot) => slot.1 = bind,
            None => values.push((info.name, bind)),
        }
    }
    values
}

#[cfg(test)]
mod static_sql_tests {
    use super::{Bind, CheckedSql, Prepared, StaticKind, StaticSql};
    use crate::ast::Statement;
    use crate::error::Dialect;

    const FIND: &str = "SELECT \"a\".* FROM \"a\" WHERE \"a\".\"id\" = ? LIMIT ?";

    fn checked() -> &'static CheckedSql {
        static SQL: StaticSql = StaticSql::new([FIND, ""], ["", ""], &[], ["", ""], &[]);
        let rendered = Statement::new(FIND.to_owned(), vec![Bind::I64(1)]);
        SQL.check(
            StaticKind::Find,
            Dialect::Sqlite,
            &rendered,
            &[Bind::I64(1)],
        );
        match SQL.prepared(StaticKind::Find, Dialect::Sqlite) {
            Prepared::Ready(checked) => checked,
            _ => panic!("the text equals the rendered one"),
        }
    }

    /// Every thread that sends the statement uses this text: a count of its users would be one
    /// cache line all of them write to.
    #[test]
    fn a_statement_of_the_compile_time_text_does_not_count_its_users() {
        let checked = checked();
        let before = checked.sql.users();
        let statement = checked.statement(vec![Bind::I64(2)]);
        assert_eq!(statement.sql, FIND);
        assert_eq!(statement.clone().sql, checked.sql);
        assert_eq!(checked.sql.users(), before);
        drop(statement);
        assert_eq!(checked.sql.users(), before);
    }
}
