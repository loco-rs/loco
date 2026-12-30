//! Dirty tracking: what a changeset would change, and what a save did change.
//!
//! A record is a value and never mutates, so "dirty" belongs to the changeset
//! (`record.change().set(Post::title, "x")`), and "saved changes" to what `update_saved` returns.
//! Columns are named by the typed column constant, never by a string: [`ColumnRef`]
//! identifies one without exposing its name, and `AttributeChange::was(Post::title)` reads a value
//! at its Rust type.

use std::any::Any;
use std::marker::PhantomData;
use std::ops::Deref;
use std::sync::Arc;

/// The stored value and the one to write for a changed column.
pub(crate) type Change<T> = Option<(Option<T>, Option<T>)>;

use crate::exec::Within;
use crate::model::{Column, Model};
use crate::types::{Bind, SqlType};

/// Whether `side`, the value of the column `C` before or after a change, is `value`.
pub(crate) fn is_value<C, V, W>(side: Option<&Bind>, value: V) -> bool
where
    C: Column,
    V: crate::expr::Assign<C, W>,
{
    let facts = crate::facts::facts::<C::Model>();
    side.is_some_and(|side| crate::write::same_value(facts, C::NAME, side, &value.assign_bind()))
}

/// One column of model `M`, as a changeset or a save reports it. Compare it with a
/// column constant through [`ColumnRef::is`].
pub struct ColumnRef<M> {
    name: &'static str,
    _model: PhantomData<fn() -> M>,
}

impl<M> Clone for ColumnRef<M> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M> Copy for ColumnRef<M> {}
impl<M> PartialEq for ColumnRef<M> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}
impl<M> Eq for ColumnRef<M> {}
impl<M> std::fmt::Debug for ColumnRef<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

impl<M: Model> ColumnRef<M> {
    #[inline(always)]
    pub(crate) const fn named(name: &'static str) -> Self {
        Self {
            name,
            _model: PhantomData,
        }
    }

    /// The column's name in the database, for reports and logs. A column is chosen with its
    /// typed constant ([`is`](Self::is)), never with this text.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Whether this is the column `C`.
    #[must_use]
    pub fn is<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.name == C::NAME
    }
}

/// One column that differs: the value it held and the value it holds (or will hold).
/// `now` is unknown (`None` from [`AttributeChange::now`] with `known() == false`) when the write
/// sets an expression such as `col + 1`.
pub struct AttributeChange<M> {
    column: ColumnRef<M>,
    was: Bind,
    now: Option<Bind>,
}

impl<M> Clone for AttributeChange<M> {
    fn clone(&self) -> Self {
        Self {
            column: self.column,
            was: self.was.clone(),
            now: self.now.clone(),
        }
    }
}
/// A value `filter_attributes` hides, or any value of a `#[model(inspect)]` model, reads `[FILTERED]`.
impl<M: Model> std::fmt::Debug for AttributeChange<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = |bind| crate::inspect::debug_value::<M>(self.column.name, bind);
        write!(f, "{:?}: {} -> ", self.column, shown(&self.was))?;
        match &self.now {
            Some(now) => f.write_str(&shown(now)),
            None => f.write_str("?"),
        }
    }
}

impl<M: Model> AttributeChange<M> {
    pub(crate) const fn new(name: &'static str, was: Bind, now: Option<Bind>) -> Self {
        Self {
            column: ColumnRef::named(name),
            was,
            now,
        }
    }

    /// The column.
    #[must_use]
    pub const fn column(&self) -> ColumnRef<M> {
        self.column
    }

    pub(crate) const fn now_bind(&self) -> Option<&Bind> {
        self.now.as_ref()
    }

    /// Whether the new value is known (it is not when an expression sets it).
    #[must_use]
    pub const fn known(&self) -> bool {
        self.now.is_some()
    }

    /// The value before, when this change is of column `C`; `None` for NULL or another column.
    #[must_use]
    pub fn was<C: Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        (self.column.name == C::NAME)
            .then(|| C::Type::from_bind(&self.was))
            .flatten()
    }

    /// The value after, when this change is of column `C`; `None` for NULL, an expression
    /// or another column.
    #[must_use]
    pub fn now<C: Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        if self.column.name != C::NAME {
            return None;
        }
        self.now.as_ref().and_then(C::Type::from_bind)
    }
}

/// A field of a `Json<T>` (or `hstore`, see [`Key::hstore`]) document column, as a typed projection (Rails `store_accessor :settings, :color`):
/// `Key::new(User::settings, |s| s.color.clone())`. Declare it once as a const next to the model and ask a
/// changeset, a create shape or a [`Saved`] about it (`will_save_change_to_key`, `attribute_change_key`,
/// `attribute_was_key`, `saved_change_to_key`, `saved_key_change`, `key_before_last_save`). A NULL document
/// reads as `T::default()` (Rails' empty store).
///
/// [`writes`](Self::writes) makes it a key `.set(key, value)` takes too.
pub struct Key<M, T, V, A = Reads> {
    column: &'static str,
    decode: fn(&Bind) -> Option<T>,
    encode: fn(T) -> Bind,
    read: fn(&T) -> V,
    write: Option<fn(&mut T, V)>,
    _model: PhantomData<(fn() -> M, A)>,
}

/// A [`Key`] that is read only.
#[derive(Debug)]
#[allow(clippy::empty_enums)]
pub enum Reads {}

/// A [`Key`] that can be set.
#[derive(Debug)]
#[allow(clippy::empty_enums)]
pub enum Writes {}

impl<M, T, V, A> Clone for Key<M, T, V, A> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M, T, V, A> Copy for Key<M, T, V, A> {}

impl<M: Model, T, V> Key<M, T, V> {
    /// The key `read` of the document column `column`. The column must be a `Json<T>` column of `M`.
    pub const fn new<C>(_column: C, read: fn(&T) -> V) -> Self
    where
        C: Column<Model = M, Type = crate::types::Json<T>>,
        T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
    {
        Self {
            column: C::NAME,
            decode: decode_json::<T>,
            encode: |document| crate::types::Json(document).into_bind(),
            read,
            write: None,
            _model: PhantomData,
        }
    }

    /// The same key, which `write` puts into a document: `User::new().set(User::COLOR, "red")` and
    /// `user.change().set(User::COLOR, "red")` change it and keep the other keys (Rails `user.color = "red"`).
    /// `Key::new(User::settings, |s| s.color.clone()).writes(|s, color| s.color = color)`.
    #[must_use]
    pub const fn writes(self, write: fn(&mut T, V)) -> Key<M, T, V, Writes> {
        Key {
            column: self.column,
            decode: self.decode,
            encode: self.encode,
            read: self.read,
            write: Some(write),
            _model: PhantomData,
        }
    }
}

impl<M: Model, T: Default, V> Key<M, T, V, Writes> {
    pub(crate) const fn column_name(&self) -> &'static str {
        self.column
    }

    /// The document of `held` with this key set to `value`; no document is the default one.
    pub(crate) fn written(&self, held: Option<&Bind>, value: V) -> Bind {
        let mut document = held.and_then(|b| (self.decode)(b)).unwrap_or_default();
        if let Some(write) = self.write {
            write(&mut document, value);
        }
        (self.encode)(document)
    }
}

fn decode_json<T>(bind: &Bind) -> Option<T>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
{
    <crate::types::Json<T> as SqlType>::from_bind(bind).map(|j| j.0)
}

fn decode_text_json<T>(bind: &Bind) -> Option<T>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
{
    <crate::serialized::AsText<crate::types::Json<T>> as SqlType>::from_bind(bind).map(|j| j.0 .0)
}

fn decode_text_serialized<T>(bind: &Bind) -> Option<T>
where
    T: serde::Serialize
        + serde::de::DeserializeOwned
        + Default
        + PartialEq
        + Clone
        + Send
        + Sync
        + 'static,
{
    <crate::serialized::AsText<crate::serialized::Serialized<T>> as SqlType>::from_bind(bind)
        .map(|j| j.0 .0)
}

impl<M: Model, T, V> Key<M, T, V> {
    /// The key `read` of a store kept in a `text` column that writes the empty store as NULL
    /// (`AsText<Serialized<T>>`, Rails `store :settings, coder: JSON`):
    /// `Key::text_serialized(Account::settings, |s| s.color.clone())`.
    pub const fn text_serialized<C>(_column: C, read: fn(&T) -> V) -> Self
    where
        C: Column<Model = M, Type = crate::serialized::AsText<crate::serialized::Serialized<T>>>,
        T: serde::Serialize
            + serde::de::DeserializeOwned
            + Default
            + PartialEq
            + Clone
            + Send
            + Sync
            + 'static,
    {
        Self {
            column: C::NAME,
            decode: decode_text_serialized::<T>,
            encode: |document| {
                crate::serialized::AsText(crate::serialized::Serialized(document)).into_bind()
            },
            read,
            write: None,
            _model: PhantomData,
        }
    }

    /// The key `read` of a JSON document kept in a `text` column (`AsText<Json<T>>`), Rails' default `store
    /// :settings, coder: JSON` over a `text` column: `Key::text_json(Profile::settings, |s| s.color.clone())`.
    pub const fn text_json<C>(_column: C, read: fn(&T) -> V) -> Self
    where
        C: Column<Model = M, Type = crate::serialized::AsText<crate::types::Json<T>>>,
        T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
    {
        Self {
            column: C::NAME,
            decode: decode_text_json::<T>,
            encode: |document| crate::serialized::AsText(crate::types::Json(document)).into_bind(),
            read,
            write: None,
            _model: PhantomData,
        }
    }
}

impl<M: Model, T, V> Key<M, T, V> {
    /// The key `read` of a store with a codec of its own (`Coded<Yaml<T>>`, Rails `store :settings` with its default
    /// coder): `Key::coded(Account::settings, |s| s.color.clone())`.
    pub const fn coded<C, K>(_column: C, read: fn(&T) -> V) -> Self
    where
        C: Column<Model = M, Type = crate::coded::Coded<K>>,
        K: crate::coded::Codec<Value = T>,
        T: Clone + Send + Sync + 'static,
    {
        Self {
            column: C::NAME,
            decode: |bind| <crate::coded::Coded<K> as SqlType>::from_bind(bind).map(|c| c.0),
            encode: |document| crate::coded::Coded::<K>(document).into_bind(),
            read,
            write: None,
            _model: PhantomData,
        }
    }
}

impl<M: Model, V> Key<M, crate::pg_value::Hstore, V> {
    /// The key `read` of the `hstore` column `column` (Rails `store_accessor :settings, :language` over
    /// an `hstore`): `Key::hstore(Store::settings, |h| h.get("language").map(str::to_owned))`. A NULL store
    /// reads as the empty store.
    pub const fn hstore<C>(_column: C, read: fn(&crate::pg_value::Hstore) -> V) -> Self
    where
        C: Column<Model = M, Type = crate::pg_value::Hstore>,
    {
        Self {
            column: C::NAME,
            decode: <crate::pg_value::Hstore as SqlType>::from_bind,
            encode: SqlType::into_bind,
            read,
            write: None,
            _model: PhantomData,
        }
    }
}

impl<M: Model, T: Default, V: PartialEq, A> Key<M, T, V, A> {
    /// The key's value in a stored bind of the column; a NULL or absent document reads as the default.
    pub(crate) fn value_of(&self, bind: Option<&Bind>) -> V {
        let doc = bind.and_then(|b| (self.decode)(b)).unwrap_or_default();
        (self.read)(&doc)
    }

    pub(crate) fn of_changes(&self, changes: &[AttributeChange<M>]) -> Option<(V, V)> {
        let change = changes.iter().find(|c| c.column.name == self.column)?;
        let was = self.value_of(Some(&change.was));
        let now = self.value_of(change.now.as_ref());
        (was != now).then_some((was, now))
    }

    /// The key's value in the document before the change, `None` when the column is not among the
    /// changes (Rails `color_was` / `color_before_last_save`, which return `nil` for an unchanged
    /// store column). When the column changed, the previous document's value is returned even if this
    /// key was left alone.
    pub(crate) fn was_of_changes(&self, changes: &[AttributeChange<M>]) -> Option<V> {
        let change = changes.iter().find(|c| c.column.name == self.column)?;
        Some(self.value_of(Some(&change.was)))
    }

    /// [`of_changes`](Self::of_changes) of the changes of a [`Tracked`](crate::write::tracked::Tracked).
    pub(crate) fn of_binds(&self, changes: &[(&'static str, Bind, Bind)]) -> Option<(V, V)> {
        let (_, was, now) = changes.iter().find(|(name, ..)| *name == self.column)?;
        let (was, now) = (self.value_of(Some(was)), self.value_of(Some(now)));
        (was != now).then_some((was, now))
    }

    pub(crate) fn was_of_binds(&self, changes: &[(&'static str, Bind, Bind)]) -> Option<V> {
        let (_, was, _) = changes.iter().find(|(name, ..)| *name == self.column)?;
        Some(self.value_of(Some(was)))
    }

    #[doc(hidden)]
    #[must_use]
    pub fn __of_changes(&self, changes: &[AttributeChange<M>]) -> Option<(V, V)> {
        self.of_changes(changes)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn __was_of_changes(&self, changes: &[AttributeChange<M>]) -> Option<V> {
        self.was_of_changes(changes)
    }
}

/// The changes a set of values makes against stored values: columns whose value differs.
pub(crate) fn diff<M: Model>(
    stored: &[Bind],
    pairs: impl IntoIterator<Item = (&'static str, Option<Bind>)>,
) -> Vec<AttributeChange<M>> {
    let mut out: Vec<AttributeChange<M>> = Vec::new();
    for (name, now) in pairs {
        let Some(at) = crate::model::column_index(M::COLUMNS, name) else {
            continue;
        };
        let Some(was) = stored.get(at) else { continue };
        let same = match (&now, was) {
            (Some(Bind::Null(_)), Bind::Null(_)) => true,
            (Some(now), was) => {
                crate::write::same_value(crate::facts::facts::<M>(), name, now, was)
            }
            (None, _) => false,
        };
        if !same {
            out.retain(|c| c.column.name != name);
            out.push(AttributeChange::new(name, was.clone(), now));
        }
    }
    out
}

/// [`diff`] of every column against the values just stored, without its model: only a changed
/// column clones a bind.
pub(crate) fn diff_binds(
    model: &crate::facts::Facts,
    stored: &[Bind],
    now: &[Bind],
) -> Vec<(&'static str, Bind, Option<Bind>)> {
    let mut out: Vec<(&'static str, Bind, Option<Bind>)> = Vec::new();
    for (column, (was, now)) in model.columns.iter().zip(stored.iter().zip(now)) {
        let same = match (now, was) {
            (Bind::Null(_), Bind::Null(_)) => true,
            (now, was) => crate::write::same_value(model, column.name, now, was),
        };
        if !same {
            out.retain(|(name, ..)| *name != column.name);
            out.push((column.name, was.clone(), Some(now.clone())));
        }
    }
    out
}

/// What a column of `changes` list holds, as the typed readers of a changeset and of a
/// save share them.
pub(crate) fn change_to<M: Model, C: Column<Model = M>>(
    changes: &[AttributeChange<M>],
) -> Change<C::Type> {
    changes.iter().find(|c| c.column.name == C::NAME).map(|c| {
        (
            C::Type::from_bind(&c.was),
            c.now.as_ref().and_then(C::Type::from_bind),
        )
    })
}

/// What a write did to its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wrote {
    Created,
    Updated,
    Touched,
    Destroyed,
}

/// One write of a record, as [`Saved`] remembers it.
#[derive(Clone)]
struct Write {
    wrote: Wrote,
    within: Within,
    /// The key columns it changed and what they held, once another write came after it.
    key_was: Vec<(&'static str, Bind)>,
}

/// A record just written by [`update_saved`](crate::write::Changes::update_saved), with
/// what that write changed (Rails `saved_changes`). It dereferences to the record.
///
/// It also knows whether the write still stands. Rails puts a record back when the transaction it was
/// written in rolls back; a record here is a plain value and keeps what it holds, its key too.
/// Ask the `Saved`: [`persisted`](Self::persisted), [`new_record`](Self::new_record),
/// [`destroyed`](Self::destroyed) and [`current_key`](Self::current_key) answer what Rails does,
/// after the rollback of the transaction, of a savepoint, or of any block around the write.
pub struct Saved<M: Model> {
    record: M,
    changes: Vec<AttributeChange<M>>,
    kept: Vec<Kept>,
    first: Write,
    later: Vec<Write>,
}

/// A parent a graph saved, kept under its relation's name (see [`Saved::parent`]).
#[doc(hidden)]
pub type Kept = (&'static str, Arc<dyn Any + Send + Sync>);

#[loco_orm_macros::terminals]
impl<M: Model> Saved<M> {
    pub(super) const fn __record_mut(&mut self) -> &mut M {
        &mut self.record
    }
    pub(crate) const fn new(record: M, changes: Vec<AttributeChange<M>>, wrote: Wrote) -> Self {
        Self {
            record,
            changes,
            kept: Vec::new(),
            first: Write {
                wrote,
                within: Within::none(),
                key_was: Vec::new(),
            },
            later: Vec::new(),
        }
    }

    /// The write was made on `db`: what is open there can still undo it.
    pub(crate) fn on<E: crate::exec::Executor>(mut self, db: &E) -> Self {
        self.first.within = Within::of(db);
        self
    }

    fn writes(&self) -> impl DoubleEndedIterator<Item = &Write> {
        std::iter::once(&self.first).chain(&self.later)
    }

    /// The writes no rollback took back, the last one first.
    fn standing(&self) -> impl Iterator<Item = &Write> {
        self.writes()
            .rev()
            .skip_while(|write| write.within.undone())
    }

    /// Whether the record has no row: its create was rolled back (Rails `new_record?`).
    #[must_use]
    pub fn new_record(&self) -> bool {
        self.first.wrote == Wrote::Created && self.standing().next().is_none()
    }

    /// Whether the last write that stands destroyed the record (Rails `destroyed?`).
    #[must_use]
    pub fn destroyed(&self) -> bool {
        (self.standing().next()).is_some_and(|write| write.wrote == Wrote::Destroyed)
    }

    /// Whether the record has a row (Rails `persisted?`): it is neither a
    /// [`new_record`](Self::new_record) nor [`destroyed`](Self::destroyed). The database is not asked.
    #[must_use]
    pub fn persisted(&self) -> bool {
        !self.new_record() && !self.destroyed()
    }

    /// Whether the last save that stands inserted the row (Rails `previously_new_record?`). Take the
    /// saves of a record together with [`and_then`](Self::and_then).
    #[must_use]
    pub fn previously_new_record(&self) -> bool {
        self.standing()
            .find(|write| matches!(write.wrote, Wrote::Created | Wrote::Updated))
            .is_some_and(|write| write.wrote == Wrote::Created)
    }

    /// Rails `dup` of a saved record: a second value holding the same record and the same `saved_changes`.
    #[must_use]
    pub fn dup(&self) -> Self
    where
        M: Clone,
        AttributeChange<M>: Clone,
    {
        Self {
            record: self.record.clone(),
            changes: self.changes.clone(),
            kept: self.kept.clone(),
            first: self.first.clone(),
            later: self.later.clone(),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn __with_kept(mut self, kept: Vec<Kept>) -> Self {
        self.kept = kept;
        self
    }

    /// The record with its count columns where the graph's children moved them; no change of the
    /// write itself (Rails `clear_comments_count_change`).
    pub(crate) fn __with_counters(mut self, sets: &[(&'static str, crate::types::Bind)]) -> Self {
        for (column, bind) in sets {
            self.record.__set_bind(column, bind);
        }
        self
    }

    /// The parent a [`Graph`](crate::write::Graph) built and saved through the `belongs_to`
    /// relation `R`, without a query (Rails `client.build_firm(..); client.save!; client.firm`
    /// reads the in-memory target). `None` when the graph attached no parent under `R`.
    #[must_use]
    pub fn parent<R>(&self, _relation: R) -> Option<&R::Target>
    where
        R: crate::load::Relation<Source = M>,
        R::Target: Model,
    {
        self.kept
            .iter()
            .find(|(name, _)| *name == R::NAME)
            .and_then(|(_, any)| any.downcast_ref::<R::Target>())
    }

    /// What the nested entries of the `has_many` / `has_one` / habtm relation `R` became when the
    /// graph saved, in the order they were given (Rails `association(:r).nested_attributes_target`):
    /// `None` for an entry that was rejected. Empty when the graph attached none under `R`.
    #[must_use]
    pub fn nested_target<R>(&self, _relation: R) -> Vec<Option<R::Target>>
    where
        R: crate::load::Relation<Source = M>,
        R::Target: Model,
    {
        self.kept
            .iter()
            .filter(|(name, _)| *name == R::NAME)
            .find_map(|(_, any)| any.downcast_ref::<Vec<Option<R::Target>>>())
            .cloned()
            .unwrap_or_default()
    }

    /// The record as stored.
    #[must_use]
    pub fn into_record(self) -> M {
        self.record
    }

    /// Whether the write changed anything (Rails `saved_changes?`).
    #[must_use]
    pub const fn has_saved_changes(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Every column the write changed, with its old and new value (Rails `saved_changes`).
    #[must_use]
    pub fn saved_changes(&self) -> &[AttributeChange<M>] {
        &self.changes
    }

    /// Whether the write changed the column (Rails `saved_change_to_attribute?`).
    #[must_use]
    pub fn saved_change_to_attribute<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.changes.iter().any(|c| c.column.name == C::NAME)
    }

    /// Whether the write changed the column and it held `value` before (Rails
    /// `saved_change_to_attribute?(:title, from: value)`).
    #[must_use]
    pub fn saved_change_from<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: crate::expr::Assign<C, W>,
    {
        let change = self.changes.iter().find(|c| c.column.name == C::NAME);
        is_value::<C, V, W>(change.map(|c| &c.was), value)
    }

    /// Whether the write changed the column and it holds `value` now (Rails
    /// `saved_change_to_attribute?(:title, to: value)`).
    #[must_use]
    pub fn saved_change_into<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: crate::expr::Assign<C, W>,
    {
        let change = self.changes.iter().find(|c| c.column.name == C::NAME);
        is_value::<C, V, W>(change.and_then(|c| c.now.as_ref()), value)
    }

    /// The old and new value the write gave the column (Rails `saved_change_to_attribute`):
    /// `None` when it did not change it.
    #[must_use]
    pub fn saved_change_to<C: Column<Model = M>>(&self, _column: C) -> Change<C::Type> {
        change_to::<M, C>(&self.changes)
    }

    /// Whether the write changed the key of a document column (Rails `saved_change_to_color?`).
    #[must_use]
    pub fn saved_change_to_key<T: Default, V: PartialEq, A>(&self, key: Key<M, T, V, A>) -> bool {
        self.saved_key_change(key).is_some()
    }

    /// The key's value before and after the write (Rails `saved_change_to_color`); `None` when the
    /// write left it alone, also when it replaced the document with one that reads the same.
    #[must_use]
    pub fn saved_key_change<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<(V, V)> {
        key.of_changes(&self.changes)
    }

    /// The key's value before the write (Rails `color_before_last_save`); `None` when the write did
    /// not change the column (Rails returns `nil` there too).
    #[must_use]
    pub fn key_before_last_save<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<V> {
        key.was_of_changes(&self.changes)
    }

    /// Whether the write changed the link of the relation (Rails `parent_previously_changed?`
    /// of a `belongs_to`): its foreign-key columns, and a polymorphic one's type column.
    #[must_use]
    pub fn association_previously_changed<R: crate::load::Relation<Source = M>>(
        &self,
        _relation: R,
    ) -> bool {
        let names: Vec<&'static str> = self.changes.iter().map(|c| c.column.name).collect();
        super::assoc::link_changed::<R>(&names)
    }

    /// [`association_previously_changed`](Self::association_previously_changed) as Rails' method
    /// call: a deprecated association reports `tire_previously_changed?` to `db`.
    pub fn association_previously_changed_on<R, E>(
        &self,
        relation: R,
        db: &E,
    ) -> std::result::Result<bool, crate::error::Error>
    where
        R: crate::load::Relation<Source = M>,
        E: crate::exec::Executor,
    {
        db.__report(&crate::load::uses_of_type::<R>(
            crate::ast::UseContext::Method(crate::ast::MethodKind::PreviouslyChanged),
        ))?;
        Ok(self.association_previously_changed(relation))
    }

    /// Whether the write changed the polymorphic reference `field` (Rails
    /// `author_previously_changed?`): its key columns or its kind column.
    #[must_use]
    pub fn morph_previously_changed<P: crate::model::Morph<Model = M>>(&self, _field: P) -> bool {
        self.changes
            .iter()
            .any(|c| c.column.name == P::TYPE_COLUMN || P::ID_COLUMNS.contains(&c.column.name))
    }

    /// The value the column held before the write (Rails `attribute_before_last_save`).
    /// A column the write left alone still holds it, so this is the current value then.
    #[must_use]
    pub fn attribute_before_last_save<C: Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        match change_to::<M, C>(&self.changes) {
            Some((was, _)) => was,
            None => attribute::<M, C>(&self.record, column),
        }
    }
}

impl<M: Model + crate::model::Keyed + crate::model::Writable> Saved<M> {
    /// The dirty state a rolled-back write leaves (Rails `test_rollback_dirty_changes`: after
    /// `raise ActiveRecord::Rollback` the record is dirty again with the same `changes`): a
    /// changeset over `original`, the row as it was before the write, holding each column the
    /// write changed at the value it gave it. The managed `updated_at` columns and the lock
    /// version are left out, since the retry stamps and bumps them itself.
    ///
    /// It is the caller's word that the write was rolled back; [`persisted`](Self::persisted) and
    /// the others know.
    #[must_use]
    pub fn rolled_back(&self, original: M) -> M::Changes<crate::write::OneRow> {
        crate::write::Changes::pending(original, &self.changes).into()
    }
}

/// The key columns among `changes`, and what they held.
fn key_was<M: Model>(changes: &[AttributeChange<M>]) -> Vec<(&'static str, Bind)> {
    let is_key =
        |name| crate::model::column_info(M::COLUMNS, name).is_some_and(|column| column.primary_key);
    (changes.iter())
        .filter(|change| is_key(change.column.name))
        .map(|change| (change.column.name, change.was.clone()))
        .collect()
}

impl<M: crate::model::Keyed> Saved<M> {
    /// The record's key as Rails' `id` reads it: `None` once the create was rolled back, and the old
    /// key when an update that changed it was. The record itself keeps the key it was given.
    #[must_use]
    pub fn current_key(&self) -> Option<M::Key> {
        if self.new_record() {
            return None;
        }
        let mut record = self.record.clone();
        for write in self
            .writes()
            .rev()
            .take_while(|write| write.within.undone())
        {
            let alone = self.later.is_empty().then(|| key_was(&self.changes));
            for (name, was) in alone.as_ref().unwrap_or(&write.key_was) {
                record.__set_bind(name, was);
            }
        }
        Some(record.key())
    }
}

impl<M: Model> Saved<M> {
    /// Two writes of one transaction taken together (Rails keeps one `changes` across `save`s
    /// until the transaction ends): each column keeps the value the *earlier* write found and
    /// the one the *later* write left. The record is the later write's. Which of the two still
    /// stands is asked of each, so the two may also be of two transactions:
    ///
    /// ```no_run
    /// # use loco_orm::prelude::*;
    /// # #[model]
    /// # pub struct Post { pub id: Id<Post>, pub title: Option<String> }
    /// # async fn run(db: Db) -> loco_orm::Result<()> {
    /// let post = Post::new().create_saved().await?;
    /// let (id, copy) = (post.id, post.dup());
    /// let post = db
    ///     .transaction::<_, _, loco_orm::Error>(async |tx| {
    ///         let destroyed = copy.into_record().destroy_saved().await?;
    ///         tx.set_rollback_only();
    ///         Ok(post.and_then(destroyed))
    ///     })
    ///     .await?;
    /// assert!(post.persisted() && !post.destroyed());
    /// assert_eq!(post.current_key(), Some(id));
    /// # Ok(())
    /// # }
    /// # fn main() {}
    /// ```
    #[must_use]
    pub fn and_then(self, later: Self) -> Self {
        let mut first = self.first;
        let mut writes = self.later;
        if writes.is_empty() {
            first.key_was = key_was(&self.changes);
        }
        let mut next = later.first;
        if later.later.is_empty() {
            next.key_was = key_was(&later.changes);
        }
        writes.push(next);
        writes.extend(later.later);
        let mut changes = self.changes;
        for change in later.changes {
            match changes
                .iter_mut()
                .find(|c| c.column.name == change.column.name)
            {
                Some(first) => first.now = change.now,
                None => changes.push(change),
            }
        }
        // A column the later write put back where the earlier one found it is no change.
        changes.retain(|c| c.now.as_ref() != Some(&c.was));
        Self {
            record: later.record,
            changes,
            kept: Vec::new(),
            first,
            later: writes,
        }
    }
}

impl<M: Model> Deref for Saved<M> {
    type Target = M;
    fn deref(&self) -> &M {
        &self.record
    }
}

/// The value a record holds in a column, at its Rust type; `None` for NULL.
pub(crate) fn attribute<M: Model, C: Column<Model = M>>(record: &M, _column: C) -> Option<C::Type> {
    if C::NAME.starts_with('~') {
        return C::Type::from_bind(&record.__transient_held(C::NAME)?);
    }
    let at = M::COLUMNS.iter().position(|c| c.name == C::NAME)?;
    record.__bind_at(at).as_ref().and_then(C::Type::from_bind)
}

/// What a create shape would change (Rails `changes` of `Model.new(..)`): each column it sets
/// to a non-NULL value, from NULL (a new record's was) to the value. A later set of a column
/// wins; names that are not columns (the shape's own markers) are skipped.
#[doc(hidden)]
#[must_use]
pub fn new_record_changes<M: Model>(values: &[(&'static str, Bind)]) -> Vec<AttributeChange<M>> {
    let mut out: Vec<AttributeChange<M>> = Vec::new();
    let initial = M::__initial();
    for (name, bind) in values {
        // `will_change` of a `#[transient]` attribute (`~~name`): a change from nil to nil, filed under `~name`.
        if name.starts_with("~~") {
            let real: &'static str = &name[1..];
            out.retain(|c| c.column.name != real);
            out.push(AttributeChange::new(real, bind.clone(), Some(bind.clone())));
            continue;
        }
        let Some(column) = crate::model::column_info(M::COLUMNS, name) else {
            continue;
        };
        out.retain(|c| c.column.name != *name);
        // A lock column starts at 0 (Rails' lock type reads NULL as 0), so a new record's 0 is
        // no change.
        if M::LOCK_VERSION == Some(*name) && matches!(bind, Bind::I32(0) | Bind::I64(0)) {
            continue;
        }
        // A starting value is the record's `was` only when the database supplies it (`#[column(default, initial = f)]`,
        // Rails' column default). An attribute default (`attribute :x, default: ..` over a column the database does not
        // fill) differs from what the database holds, so it is a change from NULL, as in Rails (`Post.new.changed`).
        let initial = initial
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b)
            .filter(|_| column.has_default);
        if matches!(bind, Bind::Null(_)) && initial.is_none() {
            continue;
        }
        // A value equal to the starting one is not a change (`Developer.new(salary: 70000)`).
        if initial.is_some_and(|was| {
            crate::write::same_value(crate::facts::facts::<M>(), name, was, bind)
        }) {
            continue;
        }
        out.push(AttributeChange::new(
            name,
            initial.cloned().unwrap_or(Bind::Null(column.logical)),
            Some(bind.clone()),
        ));
    }
    out
}

/// [`new_record_changes`] of one column, as the typed pair.
#[doc(hidden)]
#[must_use]
pub fn new_record_change_to<M: Model, C: Column<Model = M>>(
    values: &[(&'static str, Bind)],
) -> Change<C::Type> {
    change_to::<M, C>(&new_record_changes::<M>(values))
}
