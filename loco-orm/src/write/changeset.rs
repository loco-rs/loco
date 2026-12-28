//! The methods every model's changeset (`PostChangeset<T>`) has, written once.
//!
//! `#[model]` emits `PostChangeset<T>`, a newtype over [`Changes`] with one setter per column, and
//! implements [`ChangeSet`] for it by naming the three ways in and out of the wrapper. The rest
//! (`update`, `changed`, `skip_validation`, `touch_all`, ..) is a default method here, so a model
//! does not carry its own copy. The traits are in the prelude, as Rails' methods are always there.

use std::future::Future;

use super::dirty::{self, AttributeChange, ColumnRef, Key, Saved};
use super::{AssembledInput, CastInput, Changes, ComposedParts, ManyRows, OneRow, StampColumns};
use crate::col::Settable;
use crate::error::{Result, ValidationErrors};
use crate::exec::{Executor, Suits};
use crate::model::{Column, Keyed, Model, Writable};
use crate::types::{AttributeInput, EnumLabels, Timestamp};

/// A model's changeset type: a [`Changes`] behind a newtype that carries the column setters.
pub trait ChangeSet: Sized + Send + Sync {
    /// The model the changeset writes.
    type Model: Model;
    /// [`OneRow`] (a stored record) or [`ManyRows`] (every row a query matches).
    type Rows;

    #[doc(hidden)]
    fn __wrap(changes: Changes<Self::Model, Self::Rows>) -> Self;
    #[doc(hidden)]
    fn __unwrap(self) -> Changes<Self::Model, Self::Rows>;
    #[doc(hidden)]
    fn __inner(&self) -> &Changes<Self::Model, Self::Rows>;

    /// Do not move `updated_at` (nor touch the parents) with this write (Rails
    /// `save(touch: false)`).
    #[must_use]
    fn no_touch(self) -> Self {
        Self::__wrap(self.__unwrap().__no_touch())
    }

    /// Add the scope of a `Scoped` made with `scoping_all_queries` to this write's `WHERE`
    /// (Rails `scoping(all_queries: true)` reaches the record's own `UPDATE`).
    #[must_use]
    fn within<S, L: Clone>(self, scoped: &crate::query::Scoped<Self::Model, S, L>) -> Self {
        Self::__wrap(self.__unwrap().within(scoped))
    }
}

/// The changeset of one stored record (`PostChangeset<OneRow>`).
#[loco_orm_macros::terminals]
pub trait ChangeSetOne: ChangeSet<Rows = OneRow, Model: Keyed + Writable> {
    /// Skip the `#[validate]` rules for this write (`save(validate: false)`).
    #[must_use]
    fn skip_validation(self) -> Self {
        Self::__wrap(self.__unwrap().skip_validation())
    }

    /// Hash a password set here, and check a `password_challenge`, now instead of at the write (it
    /// takes tens of milliseconds, on another thread). A write hashes before it takes a
    /// connection; call this before a transaction of your own, which holds one. The error is
    /// [`Error::PasswordQueueFull`](crate::Error::PasswordQueueFull) when too many callers wait already.
    fn hash_passwords(self) -> impl Future<Output = Result<Self>> + Send {
        async move { Ok(Self::__wrap(self.__unwrap().hash_passwords().await?)) }
    }

    /// Write the columns whose value differs and return the stored row.
    fn update<E>(self, db: &E) -> impl Future<Output = Result<Self::Model>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__unwrap().__in_update(db).await }
    }

    /// `update` from inside a callback hook (`Callbacks::after_write`), on the hook's own
    /// executor (the transaction the write runs in). It skips the `Suits<M::Write>` check, so
    /// call it only from a hook.
    fn update_in_hook<E>(self, db: &E) -> impl Future<Output = Result<Self::Model>> + Send
    where
        E: Executor + Sync,
    {
        async move { self.__unwrap().__in_update_in_hook(db).await }
    }

    /// Like `update`, and the result also holds what the write changed (`saved_changes`).
    fn update_saved<E>(self, db: &E) -> impl Future<Output = Result<Saved<Self::Model>>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__unwrap().__in_update_saved(db).await }
    }

    /// Rails `update_columns` / `update_column`: write exactly the assigned columns with one
    /// `UPDATE`; no validation, callbacks, `updated_at` or lock bump.
    fn update_columns<E>(self, db: &E) -> impl Future<Output = Result<Self::Model>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__unwrap().__in_update_columns(db).await }
    }

    /// [`cascade`](Self::cascade) and [`update`](Self::update), then the new key in the
    /// `children` you hold too, as Rails sets it on the loaded child:
    /// `order.change().set(Order::shop_id, 3).update_cascading(Order::book, [&mut book])`.
    /// They are the relation's rows: a child that does not hold the owner's old key is left as
    /// it is. A `#[lock_version]` moves with the child's row. Nothing changes when the write fails.
    fn update_cascading<'c, R, I, E>(
        self,
        relation: R,
        children: I,
        db: &E,
    ) -> impl Future<Output = Result<Self::Model>> + Send
    where
        R: crate::load::Relation<Source = Self::Model> + super::assoc::Owns,
        R::Target: Writable + 'c,
        I: IntoIterator<Item = &'c mut R::Target> + Send,
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move {
            self.__unwrap()
                .__in_update_cascading(relation, children, db)
                .await
        }
    }

    /// [`update_columns`](Self::update_columns) that also writes timestamps (Rails
    /// `update_columns(title: "x", touch: true)`): `Stamps::now()`, `Stamps::at(time)`, and
    /// `.and(Post::written_on)` for more columns than `updated_at`.
    fn update_columns_touching<E>(
        self,
        stamps: super::Stamps<Self::Model>,
        db: &E,
    ) -> impl Future<Output = Result<Self::Model>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move {
            self.__unwrap()
                .__in_update_columns_touching(stamps, db)
                .await
        }
    }

    /// `touch` of the record: the stamps are written, this changeset's pending changes are not
    /// and stay pending.
    fn touch_saved<E>(&self, db: &E) -> impl Future<Output = Result<Saved<Self::Model>>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__inner().__in_touch_saved(db).await }
    }

    /// The columns this changeset would change (`changed`).
    fn changed(&self) -> Vec<ColumnRef<Self::Model>> {
        self.__inner().changed()
    }

    /// Whether it would change anything (Rails `has_changes_to_save?`, alias `changed?`).
    fn has_changes_to_save(&self) -> bool {
        self.__inner().has_changes_to_save()
    }

    /// Every change with the stored value and the one to write (`changes`).
    fn changes(&self) -> Vec<AttributeChange<Self::Model>> {
        self.__inner().changes()
    }

    /// Whether it changes the column (`will_save_change_to_attribute?`).
    fn will_save_change_to<C: Column<Model = Self::Model>>(&self, column: C) -> bool {
        self.__inner().will_save_change_to(column)
    }

    /// The stored value and the one to write for a changed column.
    fn attribute_change<C: Column<Model = Self::Model>>(
        &self,
        column: C,
    ) -> dirty::Change<C::Type> {
        self.__inner().attribute_change(column)
    }

    /// Whether it changes the key of a document column (`color_changed?`).
    fn will_save_change_to_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<Self::Model, T, V, A>,
    ) -> bool {
        self.__inner().will_save_change_to_key(key)
    }

    /// The key's value before and after (`color_change`).
    fn attribute_change_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<Self::Model, T, V, A>,
    ) -> Option<(V, V)> {
        self.__inner().attribute_change_key(key)
    }

    /// The key's value in the stored document (`color_was`); `None` when the column is
    /// unchanged.
    fn attribute_was_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<Self::Model, T, V, A>,
    ) -> Option<V> {
        self.__inner().attribute_was_key(key)
    }

    /// The value the record holds now (`attribute_was`).
    fn attribute_was<C: Column<Model = Self::Model>>(&self, column: C) -> Option<C::Type> {
        self.__inner().attribute_was(column)
    }

    /// The aggregate as the record holds it once written (Rails `customer.address` after
    /// assigning it).
    fn composed<V: crate::query::Composed<Self::Model>>(&self) -> Option<V> {
        self.__inner().__composed::<V>()
    }

    /// The value the column holds once written (the one set, else stored).
    fn attribute<C: Column<Model = Self::Model>>(&self, column: C) -> Option<C::Type> {
        self.__inner().attribute(column)
    }

    /// Set a column by an untyped value, cast as Rails casts what is assigned: `"12"` in an integer column is
    /// 12, `"0"` in a boolean one is `false`, an enum takes its label or its stored value.
    /// [`before_type_cast`](Self::before_type_cast) answers `input` from then on. The error is for a value the
    /// column's type refuses, such as a label no variant of an enum has.
    fn assign<C>(self, column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = Self::Model, Type: CastInput> + Settable,
    {
        self.__unwrap().assign(column, input).map(Self::__wrap)
    }

    /// [`assign`](Self::assign) of an enum column that takes any value (Rails `enum .., validate: true`): one that names
    /// no variant makes the column NULL, and is an `inclusion` error of [`validate`](Self::validate) and of the update.
    fn assign_validated<C>(self, column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = Self::Model, Type: CastInput + EnumLabels> + Settable,
    {
        self.__unwrap()
            .assign_validated(column, input)
            .map(Self::__wrap)
    }

    /// Set a date or time by its parts, as an HTML form sends them (Rails' multiparameter attributes):
    /// `post.change().assign_parts(Post::written_on, [("written_on(1i)", "2004"), ("written_on(2i)", "6"), ..])?`. The
    /// pairs of other attributes are left alone; blank parts make NULL, and parts that make no value are
    /// [`Error::MultiparameterAssignment`](crate::Error::MultiparameterAssignment). A [`Zoned`](crate::zone::Zoned) column
    /// reads them in the current zone, any other in UTC.
    fn assign_parts<C, K, V>(
        self,
        column: C,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self>
    where
        C: Column<Model = Self::Model, Type: AssembledInput> + Settable,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        self.__unwrap()
            .assign_parts(column, pairs)
            .map(Self::__wrap)
    }

    /// Set the columns of a value object by its parts (Rails `"address(1)" => "The Street"` of a
    /// `composed_of :address`), see [`ComposedParts`].
    fn assign_composed_parts<V, K, P>(self, pairs: impl IntoIterator<Item = (K, P)>) -> Result<Self>
    where
        V: ComposedParts<Self::Model>,
        K: AsRef<str>,
        P: AsRef<str>,
    {
        self.__unwrap()
            .assign_composed_parts::<V, K, P>(pairs)
            .map(Self::__wrap)
    }

    /// Rails `<attr>_before_type_cast`: the value [`assign`](Self::assign) was given for the column, else what the
    /// column holds, as the database stores it.
    fn before_type_cast<C: Column<Model = Self::Model>>(&self, column: C) -> AttributeInput {
        self.__inner().before_type_cast(column)
    }

    /// Rails `<attr>_came_from_user?`: the column was set, and not from parts.
    fn came_from_user<C: Column<Model = Self::Model>>(&self, column: C) -> bool {
        self.__inner().came_from_user(column)
    }

    /// Rails `attribute_present?` of the record with these changes.
    fn present<C: Column<Model = Self::Model>>(&self, column: C) -> bool {
        crate::present::Attribute::present(&self.attribute(column))
    }

    /// Rails `title?` of the record with these changes.
    fn predicate<C: Column<Model = Self::Model>>(&self, column: C) -> bool {
        crate::present::Attribute::predicate(&self.attribute(column))
    }

    /// The record with the values set here, nothing written: what a method of the model reads
    /// after an assignment (Rails `john.color = "red"; john.color`).
    fn unsaved(&self) -> Option<Self::Model> {
        self.__inner().unsaved()
    }

    /// Drop the pending change of a column (`restore_attribute!`).
    #[must_use]
    fn restore<C: Column<Model = Self::Model>>(self, column: C) -> Self {
        Self::__wrap(self.__unwrap().restore(column))
    }

    /// Mark the column changed whatever its value (`attribute_will_change!`).
    #[must_use]
    fn will_change<C: Column<Model = Self::Model> + Settable>(self, column: C) -> Self {
        Self::__wrap(self.__unwrap().will_change(column))
    }

    /// Keep the column's value in memory and drop its pending write
    /// (`clear_attribute_change`).
    #[must_use]
    fn clear_change<C: Column<Model = Self::Model>>(self, column: C) -> Self {
        Self::__wrap(self.__unwrap().clear_change(column))
    }

    /// Keep every value in memory and drop all pending writes (`clear_changes_information`).
    #[must_use]
    fn clear_changes(self) -> Self {
        Self::__wrap(self.__unwrap().clear_changes())
    }

    /// Drop every pending change (`restore_attributes`).
    #[must_use]
    fn restore_all(self) -> Self {
        Self::__wrap(self.__unwrap().restore_all())
    }

    /// Assign the record's key (`person.id = 42`): the statement is
    /// `UPDATE .. SET key = <new> WHERE key = <stored>`.
    #[must_use]
    fn rekey(self, key: impl Into<<Self::Model as Keyed>::Key>) -> Self {
        Self::__wrap(self.__unwrap().rekey(key))
    }

    /// Carry a key change into the rows of a `has_one` / `has_many` in the same save:
    /// `UPDATE child SET fk = <new> WHERE fk = <old>` after the owner's.
    #[must_use]
    fn cascade<R: crate::load::Relation<Source = Self::Model> + super::assoc::Owns>(
        self,
        relation: R,
    ) -> Self {
        Self::__wrap(self.__unwrap().cascade(relation))
    }

    /// Whether it changes the relation's link (`parent_changed?`).
    fn association_changed<R: crate::load::Relation<Source = Self::Model>>(
        &self,
        relation: R,
    ) -> bool {
        self.__inner().association_changed(relation)
    }

    /// [`association_changed`](Self::association_changed) as Rails' method call: a deprecated
    /// association reports `parent_changed?` to `db`.
    fn association_changed_on<R: crate::load::Relation<Source = Self::Model>, E: Executor>(
        &self,
        relation: R,
        db: &E,
    ) -> Result<bool> {
        self.__inner().association_changed_on(relation, db)
    }

    /// Whether it changes the polymorphic reference `field` (`author_changed?`).
    fn morph_changed<P: crate::model::Morph<Model = Self::Model>>(&self, field: P) -> bool {
        self.__inner().morph_changed(field)
    }

    /// Check the `#[validate]` rules on the columns set (`valid?`), sending nothing.
    fn validate(&self) -> Result<(), ValidationErrors> {
        self.__inner().validate()
    }
}

impl<C> ChangeSetOne for C where C: ChangeSet<Rows = OneRow, Model: Keyed + Writable> {}

/// Never implemented: names what `rekey` on many rows should be.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`rekey` changes one row's key; on many rows use `rekey_with`",
    label = "a query matches many rows, which have no single key to set"
)]
pub trait RekeyNeedsOneRow {}

/// The changeset of every row a query matches (`PostChangeset<ManyRows>`).
#[loco_orm_macros::terminals]
pub trait ChangeSetMany: ChangeSet<Rows = ManyRows, Model: Writable> {
    /// Not available on many rows: it exists to say so.
    #[doc(hidden)]
    fn rekey<K>(self, _key: K) -> Self
    where
        Self: RekeyNeedsOneRow + Sized,
    {
        unreachable!()
    }

    /// `SET key = <expr>` on every row of the query (Rails `update_all("id = id + 1")`): a
    /// single-column key.
    #[must_use]
    fn rekey_with<X: crate::expr::IntoExpr>(self, expr: X) -> Self {
        Self::__wrap(self.__unwrap().rekey_with(expr))
    }

    /// Move a counter column of every row the query names by `by`, a NULL counted as 0 (Rails
    /// `relation.update_counters(replies_count: 1)`): `col = COALESCE(col, 0) + by`, written by
    /// [`update_all`](Self::update_all). `Model::counters` does it for keys in hand.
    ///
    /// # Errors
    /// `Error::Configuration` for a delta the column's type does not hold.
    fn add<C: Column<Model = Self::Model>>(self, column: C, by: i64) -> Result<Self> {
        Ok(Self::__wrap(self.__unwrap().add(column, by)?))
    }

    /// Leave the lock version where it is in this `update_all`: Rails' string form
    /// (`update_all("hits = hits + 1")`) does not move it, its hash form does.
    #[must_use]
    fn keep_version(self) -> Self {
        Self::__wrap(self.__unwrap().keep_version())
    }

    /// Also stamp every `#[timestamp(updated)]` column in this `update_all` (Rails
    /// `update_all(..)` with `touch_all` in one statement), which alone is a bare UPDATE. It is for a
    /// query's `update_all` only: `update_columns` on one record does not take it.
    #[must_use]
    fn touch(self) -> Self {
        Self::__wrap(self.__unwrap().touch())
    }

    /// One `UPDATE … WHERE`; returns the number of rows written.
    fn update_all<E>(self, db: &E) -> impl Future<Output = Result<u64>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__unwrap().__in_update_all(db).await }
    }

    /// `touch_all`: the managed `updated_at` columns to `time` or the clock, in one
    /// `UPDATE … WHERE`.
    fn touch_all<E>(
        self,
        time: Option<Timestamp>,
        db: &E,
    ) -> impl Future<Output = Result<u64>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
    {
        async move { self.__unwrap().__in_touch_all(time, db).await }
    }

    /// `touch_all(:created_at, time:)`: the named timestamp columns too.
    fn touch_all_columns<E, C>(
        self,
        columns: C,
        time: Option<Timestamp>,
        db: &E,
    ) -> impl Future<Output = Result<u64>> + Send
    where
        E: Executor + Suits<<Self::Model as Model>::Write>,
        C: StampColumns<Self::Model> + Send,
    {
        async move {
            self.__unwrap()
                .__in_touch_all_columns(columns, time, db)
                .await
        }
    }
}

impl<C> ChangeSetMany for C where C: ChangeSet<Rows = ManyRows, Model: Writable> {}
