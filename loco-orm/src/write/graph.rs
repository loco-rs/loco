//! Typed autosave graphs: save a record together with the associated
//! records the caller attached, in one transaction.
//!
//! Rails keeps built children in the parent's association target and `save` walks them. Here
//! the caller says so: `Graph::create(parent_shape).has_many(Pirate::birds, bird_shape)` is a
//! value that holds the parent's write and every attached child, so nothing is ever loaded
//! implicitly (only what was attached is saved). Each attachment is checked against the
//! relation's kind: `has_many` needs a `has_many`, `belongs_to` a `belongs_to`.
//!
//! What a save does, in Rails' order: the `belongs_to` targets first (their key goes into the
//! parent's write), then the parent, then the `has_one` / `has_many` children (their key is
//! the parent's). The relation's `autosave` option says how much is saved:
//! - none written: only new records (a created shape or a nested graph); an attached change
//!   to a stored record, or a destroy, is ignored;
//! - `autosave`: new records, the changes of stored records, and the destroys;
//! - `autosave = false`: nothing.
//!
//! Validation (`validate`, and first thing in `save`) covers the parent's rules and, for a
//! relation that validates (`has_many` by default, any with `autosave` or `validate`), the
//! attached records' rules. A failure is filed on the parent under the relation: with
//! `autosave` as `ship.name` (`birds[1].name` with `index_errors`), otherwise as the
//! relation's own `is invalid`. A record queued for destruction is not validated.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;

use super::assoc::{
    habtm_ensure, habtm_remove, is_linked, join_exists, join_insert, join_one, join_remove,
    link_values, linked_sets, move_owner_counter, moved_counters, null_bind, one_hop,
    release_old_targets, write_columns, Assoc, CollectionIds, Owns, PartialRow, ThroughJoin,
};
use super::{
    callbacks::Interleaved, delete_record, insert_in_with, saved_of_insert, validate_new_rules,
    Changes, OneRow, Saved, Writable, SKIP_VALIDATION,
};
use crate::ast::Node;
use crate::error::{Error, ErrorKey, ErrorKind, Result, ValidationErrors};
use crate::exec::{AsPrimary, Erased, Executor, MultiStatement, PrimaryOnly, Run, Suits};
use crate::inspect::DebugValues;
use crate::load::{CollectionPoint, Many, OptionalOne, Relation};
use crate::model::{Column, Keyed, Model};
use crate::types::{Bind, SqlType};

/// How a relation saves what is attached to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// `autosave = false`.
    Off,
    /// No `autosave` written: new records only.
    New,
    /// `autosave`.
    On,
}

const fn mode<R: Relation>() -> Mode {
    match R::AUTOSAVE {
        Some(true) => Mode::On,
        Some(false) => Mode::Off,
        None => Mode::New,
    }
}

/// Rails' `reflection.collection?`: `has_many` and `has_and_belongs_to_many`.
pub(super) const fn is_collection<R: Relation>() -> bool {
    !<R::Card as crate::load::Cardinality>::SINGLE
}

/// A record marked for destruction leaves only under `autosave`: without it Rails ignores the mark
/// (`autosave && record.marked_for_destruction?`), and the record is validated and saved.
fn doomed<R: Relation, T: Keyed + Writable>(child: &impl Pending<T>) -> bool {
    child.__gone() || (child.__marked() && (mode::<R>() == Mode::On || child.__only_destroys()))
}

static INDEX_NESTED_ATTRIBUTE_ERRORS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Rails `ActiveRecord.index_nested_attribute_errors = true`: every graph files the failures of a
/// collection under `birds[1].name`, as if it had been given [`Graph::index_errors`] and each
/// relation `nested(index_errors)`. Off by default.
pub fn set_index_nested_attribute_errors(on: bool) {
    INDEX_NESTED_ATTRIBUTE_ERRORS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The `index_nested_attribute_errors` setting.
#[must_use]
pub fn index_nested_attribute_errors() -> bool {
    INDEX_NESTED_ATTRIBUTE_ERRORS.load(std::sync::atomic::Ordering::Relaxed)
}

/// How a count column of the owner moved with the records attached to it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// By a known number of rows.
    By(&'static str, i64),
    /// By a number only the table knows.
    Read(&'static str),
}

/// `by` children of `R` joined (or left) the owner.
pub(super) fn moved_by<R: Relation>(by: i64, out: &mut Vec<Moved>) {
    if by != 0 {
        out.extend(moved_counters::<R>().into_iter().map(|c| Moved::By(c, by)));
    }
}

/// Rails' `reflection.validate?`.
pub const fn validates<R: Relation>() -> bool {
    match (R::VALIDATE, R::AUTOSAVE) {
        (Some(validate), _) => validate,
        (None, Some(true)) => true,
        (None, _) => is_collection::<R>(),
    }
}

/// One attached record of a relation with `size(..)`: name, min, max, whether it counts (not
/// marked for destruction).
pub type Sized = (&'static str, Option<usize>, Option<usize>, bool, bool);

/// A `belongs_to` relation (emitted by `#[model]`).
pub trait Parent: Relation {}

/// The record an association callback (`before_add`, `after_add`, `before_remove`,
/// `after_remove`) is told about: a new record that has no row yet, or a stored one.
///
/// Rails passes the record itself, new or stored, and a callback tells them apart by
/// `id.nil?`. A draft is not a record here, so the two are a type.
pub enum Member<'a, T> {
    /// A record about to be written: the columns it will be written with.
    New(NewValues<'a, T>),
    /// A stored row.
    Stored(&'a T),
}

/// The columns a record that has no row yet will be written with: a callback reads one
/// the way it reads a stored row's, by typed column.
pub struct NewValues<'a, T> {
    values: &'a [(&'static str, Bind)],
    _row: PhantomData<fn() -> T>,
}

/// The values, those the model hides as `[FILTERED]`.
impl<T: Model> std::fmt::Debug for NewValues<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NewValues")?;
        DebugValues::<T>(self.values, PhantomData).fmt(f)
    }
}

impl<T: Model> std::fmt::Debug for Member<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::New(values) => f.debug_tuple("New").field(values).finish(),
            Self::Stored(row) => f.debug_tuple("Stored").field(row).finish(),
        }
    }
}

impl<T: Model> std::fmt::Debug for Attached<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attached")
            .field("shape", &self.shape.map(NewValues::<T>::of))
            // Whether they are there: a filter may hide the columns they are of.
            .field("key", &self.key.is_some())
            .field("stored", &self.stored.is_some())
            .field("marked", &self.marked)
            .finish()
    }
}

impl<T: Model> std::fmt::Debug for LoadedTarget<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedTarget")
            .field("stored", &self.stored)
            .field("built", &self.built)
            .field("held", &self.held)
            .finish()
    }
}

impl<T> Clone for NewValues<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for NewValues<'_, T> {}

impl<'a, T> NewValues<'a, T> {
    /// The values a write will send.
    #[must_use]
    pub const fn of(values: &'a [(&'static str, Bind)]) -> Self {
        Self {
            values,
            _row: PhantomData,
        }
    }

    /// The value the new record has in `column`; `None` when it sets none, or NULL.
    #[must_use]
    pub fn get<C: Column<Model = T>>(&self, _column: C) -> Option<C::Type> {
        self.values
            .iter()
            .rev()
            .find(|(name, _)| *name == C::NAME)
            .and_then(|(_, bind)| C::Type::from_bind(bind))
    }
}

/// One record attached under a relation of a graph that is being built, read back before the
/// save (Rails `owner.targets` before `save`). It is a typed *draft*, never a model value:
/// the columns a new record will be written with, or a stored record queued for
/// destruction.
pub struct Attached<'a, T> {
    shape: Option<&'a [(&'static str, Bind)]>,
    key: Option<&'a Bind>,
    stored: Option<Bind>,
    marked: bool,
    updates: bool,
    _row: PhantomData<fn() -> T>,
}

impl<'a, T> Attached<'a, T> {
    fn from_raw(t: RawTarget<'a>) -> Self {
        Self {
            shape: t.shape,
            key: t.key,
            stored: t.stored,
            marked: t.marked,
            updates: t.updates,
            _row: PhantomData,
        }
    }

    /// Whether the record has no row yet (it is a create shape).
    #[must_use]
    pub const fn new_record(&self) -> bool {
        self.shape.is_some() && self.key.is_none() && self.stored.is_none()
    }

    /// The key of the stored record this is, as text; `None` for a new record. A nested entry that
    /// names one (`{ "id": 7, .. }`) assigns to it: [`get`](Self::get) reads the values it assigns
    /// (Rails `birds_attributes=` over a loaded or unloaded target).
    #[must_use]
    pub fn key_text(&self) -> Option<String> {
        let key = self.key.or(self.stored.as_ref());
        key.map(super::nested::bind_text)
    }

    /// Whether the record is queued for destruction (Rails `marked_for_destruction?`).
    #[must_use]
    pub const fn marked_for_destruction(&self) -> bool {
        self.marked
    }

    /// The value the draft will be written with in `column`; `None` when it sets none, is
    /// NULL, or the target is a stored record (a stored target has no draft values to read).
    #[must_use]
    pub fn get<C: Column<Model = T>>(&self, column: C) -> Option<C::Type> {
        self.shape
            .and_then(|values| NewValues::<T>::of(values).get(column))
    }
}

/// What [`Graph::load_target`] answers: the stored rows (with whether the graph marks each for
/// destruction), then the records built and not saved.
pub struct LoadedTarget<'a, T> {
    /// The stored rows, and whether each is marked for destruction.
    pub stored: Vec<(T, bool)>,
    /// The records built and not saved, oldest first.
    pub built: Vec<Attached<'a, T>>,
    /// Stored records the graph holds that the read did not return (a relation that was already
    /// loaded as it stands).
    pub held: usize,
}

impl<T> LoadedTarget<'_, T> {
    /// How many records the target holds (`to_a.size`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.stored.len() + self.built.len() + self.held
    }

    /// Whether the target holds none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A target with its model erased: what a cons list can hand back for any relation.
#[doc(hidden)]
#[derive(Clone)]
pub struct RawTarget<'a> {
    pub(super) shape: Option<&'a [(&'static str, Bind)]>,
    pub(super) key: Option<&'a Bind>,
    /// The key of a stored record the graph holds (a `Destroy`, a graph over a stored record).
    pub(super) stored: Option<Bind>,
    pub(super) marked: bool,
    /// A nested entry of an `update_only` relation: it assigns to the stored record, if there is one.
    pub(super) updates: bool,
}

impl<'a> RawTarget<'a> {
    fn of<T: Keyed + Writable>(pending: &'a impl Pending<T>) -> Self {
        Self {
            shape: pending.__shape(),
            key: None,
            stored: pending.__stored().map(|row| row.key().to_bind()),
            marked: pending.__marked(),
            updates: false,
        }
    }
}

/// `Member::New` over `shape`, or the stored row.
pub(super) fn member<'a, T>(
    stored: Option<&'a T>,
    shape: &'a [(&'static str, Bind)],
) -> Member<'a, T> {
    stored.map_or_else(|| Member::New(NewValues::of(shape)), Member::Stored)
}

impl<T> Clone for Member<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Member<'_, T> {}

impl<'a, T> Member<'a, T> {
    /// The stored row, when there is one.
    #[must_use]
    pub const fn stored(&self) -> Option<&'a T> {
        match self {
            Self::New(_) => None,
            Self::Stored(row) => Some(row),
        }
    }

    /// The values of a record that has no row yet.
    #[doc(hidden)]
    #[must_use]
    pub const fn new_values(&self) -> Option<NewValues<'a, T>> {
        match self {
            Self::New(values) => Some(*values),
            Self::Stored(_) => None,
        }
    }
}

/// The owner an association callback is told about: a record that is not written yet (the
/// owner of a [`Graph::create`] attachment, where Rails runs the callbacks at `build`), or a
/// stored row.
#[derive(Debug)]
pub enum Owner<'a, S> {
    /// The owner has no row yet.
    New,
    /// A stored owner.
    Stored(&'a S),
}

impl<S> Clone for Owner<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Owner<'_, S> {}

impl<'a, S> Owner<'a, S> {
    /// The stored row, when there is one.
    #[must_use]
    pub const fn stored(&self) -> Option<&'a S> {
        match self {
            Self::New => None,
            Self::Stored(row) => Some(row),
        }
    }
}

type Callback<R> = &'static [fn(
    Owner<'_, <R as Relation>::Source>,
    Member<'_, <R as Relation>::Target>,
) -> Result<()>];

fn fire<R: Relation>(
    slot: Callback<R>,
    owner: Owner<'_, R::Source>,
    member: Member<'_, R::Target>,
) -> Result<()> {
    for callback in slot {
        callback(owner, member)?;
    }
    Ok(())
}

/// Run the `before_add` and `after_add` callbacks on a record that is still a shape of `values`.
pub(super) fn added_new<R: Relation>(
    owner: &R::Source,
    values: &[(&'static str, Bind)],
) -> Result<()> {
    before_add::<R>(owner, Member::New(NewValues::of(values)))?;
    after_add::<R>(owner, Member::New(NewValues::of(values)))
}

/// Run the `before_remove` and `after_remove` callbacks on a record that is still a shape of `values`.
pub(super) fn removed_new<R: Relation>(
    owner: &R::Source,
    values: &[(&'static str, Bind)],
) -> Result<()> {
    before_remove::<R>(owner, Member::New(NewValues::of(values)))?;
    after_remove::<R>(owner, Member::New(NewValues::of(values)))
}

/// The four association callbacks of a collection.
macro_rules! collection_callback {
    ($($name:ident: $list:ident;)+) => {$(
        pub(super) fn $name<R: Relation>(
            owner: &R::Source,
            member: Member<'_, R::Target>,
        ) -> Result<()> {
            fire::<R>(R::$list, Owner::Stored(owner), member)
        }
    )+};
}
collection_callback! {
    before_add: BEFORE_ADD;
    after_add: AFTER_ADD;
    before_remove: BEFORE_REMOVE;
    after_remove: AFTER_REMOVE;
}

/// The `_in` callbacks of `point`: the ones that get the database.
pub(super) fn fire_in<'a, R: Relation, E: Executor>(
    point: CollectionPoint,
    owner: &'a R::Source,
    member: Member<'a, R::Target>,
    db: &'a E,
) -> super::steps::DynFuture<'a, ()> {
    Box::pin(async move {
        let db = Erased::new(db);
        R::__collection_in(point, Owner::Stored(owner), member, &AsPrimary::over(&db)).await
    })
}

/// Whether `R` has a callback with a database at `point`.
pub(super) const fn has_in<R: Relation>(point: CollectionPoint) -> bool {
    R::POINTS_IN & point as u8 != 0
}

/// Whether nothing runs before or after a record is added to `R`.
pub(super) const fn adds_plainly<R: Relation>() -> bool {
    R::BEFORE_ADD.is_empty() && one_add::<R>()
}

/// Whether adding a record to `R` needs no transaction for its callbacks: none runs after the
/// write, and none can write.
pub(super) const fn one_add<R: Relation>() -> bool {
    R::AFTER_ADD.is_empty()
        && !has_in::<R>(CollectionPoint::BeforeAdd)
        && !has_in::<R>(CollectionPoint::AfterAdd)
}

/// Whether nothing runs before or after a record is removed from `R`.
pub(super) const fn removes_plainly<R: Relation>() -> bool {
    R::BEFORE_REMOVE.is_empty()
        && R::AFTER_REMOVE.is_empty()
        && !has_in::<R>(CollectionPoint::BeforeRemove)
        && !has_in::<R>(CollectionPoint::AfterRemove)
}

/// Run the callbacks of one point of a collection, then those that get the database:
/// `hooks!(before_add::<R>(owner, member, db))`. With `unless told`, the first kind has run already.
macro_rules! hooks {
    (before_add::<$r:ty>($($arg:expr),+ $(,)?) $(unless $told:expr)?) => {
        $crate::write::graph::hooks!(@ before_add, BeforeAdd, $r, ($($arg),+), (false $(|| $told)?))
    };
    (after_add::<$r:ty>($($arg:expr),+ $(,)?) $(unless $told:expr)?) => {
        $crate::write::graph::hooks!(@ after_add, AfterAdd, $r, ($($arg),+), (false $(|| $told)?))
    };
    (before_remove::<$r:ty>($($arg:expr),+ $(,)?)) => {
        $crate::write::graph::hooks!(@ before_remove, BeforeRemove, $r, ($($arg),+), (false))
    };
    (after_remove::<$r:ty>($($arg:expr),+ $(,)?)) => {
        $crate::write::graph::hooks!(@ after_remove, AfterRemove, $r, ($($arg),+), (false))
    };
    (@ $name:ident, $point:ident, $r:ty, ($owner:expr, $member:expr, $db:expr), ($told:expr)) => {{
        use $crate::load::CollectionPoint::$point;
        if !$told {
            $crate::write::graph::$name::<$r>($owner, $member)?;
        }
        if $crate::write::graph::has_in::<$r>($point) {
            $crate::write::graph::fire_in::<$r, _>($point, $owner, $member, $db).await?;
        }
    }};
}
pub(super) use hooks;

/// Whether `__persist` of an attached record with this mode writes it (a new record always,
/// a stored one when the mode saves stored records).
const fn writes(stored: bool, mode_: u8) -> bool {
    !matches!((stored, mode_), (_, MODE_OFF) | (true, MODE_NEW))
}

/// Something that can be attached to a graph as a record of `T`: a create shape, a nested
/// [`Graph`], a [`Destroy`], or a [`Destroyed`].
pub trait Pending<T: Keyed + Writable>: Send {
    /// Add what is wrong with the record to `errors`.
    #[doc(hidden)]
    fn __validate(&self, errors: &mut ValidationErrors);
    /// Whether the record is queued for destruction.
    #[doc(hidden)]
    fn __marked(&self) -> bool {
        false
    }
    /// Whether it is nothing but a destroy ([`Destroy`]): never saved in any other way.
    #[doc(hidden)]
    fn __only_destroys(&self) -> bool {
        false
    }
    /// Whether the record was destroyed before ([`Destroyed`]): neither validated nor saved.
    #[doc(hidden)]
    fn __gone(&self) -> bool {
        false
    }
    /// Assign the attributes of a nested entry to this record when it is the one the entry means.
    /// Where the saved row will be read from, when it did.
    #[doc(hidden)]
    fn __assign(&mut self, _entry: &Assignment<'_>) -> Option<Sibling<T>> {
        None
    }
    /// The key of the stored record this is (a destroy, or a graph over a stored record).
    #[doc(hidden)]
    fn __key(&self) -> Option<Bind> {
        None
    }
    /// The stored record this is (a destroy, or a graph over a stored record).
    #[doc(hidden)]
    fn __stored(&self) -> Option<&T> {
        None
    }
    /// The columns of the new record this is (a graph over a create shape).
    #[doc(hidden)]
    fn __shape(&self) -> Option<&[(&'static str, Bind)]> {
        None
    }
    /// The records attached under the relation `name` of this record (a nested graph).
    #[doc(hidden)]
    fn __kid_targets<'a>(&'a self, _name: &str, _out: &mut Vec<RawTarget<'a>>) {}
    /// Whether the record's own `size(..)` rules need the database (a stored record's children
    /// are not all attached: the rest are counted from the table).
    #[doc(hidden)]
    fn __deferred(&self) -> bool {
        false
    }
    /// Reads what the record's rules need and files their failures into `errors`.
    #[doc(hidden)]
    fn __resolve<E: Executor>(
        &mut self,
        _errors: &mut ValidationErrors,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
    /// Hash the passwords it holds (see `password::settled`), before the graph's transaction.
    #[doc(hidden)]
    fn __settle(&mut self) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
    /// Start from the row as it is stored now: another attachment of the graph has saved it.
    #[doc(hidden)]
    fn __refresh<E: Executor>(&mut self, _db: &E) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
    /// Drop what is attached under the relation `name` of this record (a nested graph).
    #[doc(hidden)]
    fn __forget_kid(&mut self, _name: &str) {}
    /// The rules of what is attached to this record, without its own.
    #[doc(hidden)]
    fn __validate_kids(&self, _errors: &mut ValidationErrors) {}
    /// Save the parents of this record and not the record itself: the columns it would be written
    /// with (a [`Graph::through_parent`] whose join record is another's to write).
    #[doc(hidden)]
    fn __lend<E: Executor>(
        &mut self,
        _skip: bool,
        _db: &E,
    ) -> impl Future<Output = Result<Vec<(&'static str, Bind)>>> + Send {
        async { Ok(Vec::new()) }
    }
    /// What the parents saved by `__lend` still have to do, now that `record` is written.
    #[doc(hidden)]
    fn __after_lend<E: Executor>(
        &mut self,
        _record: &T,
        _skip: bool,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
    /// Save it: `inject` is the key of the owner, `mode` what the relation saves. Answers the
    /// stored row when one was written.
    #[doc(hidden)]
    fn __persist<E: Executor>(
        self,
        inject: Vec<(&'static str, Bind)>,
        mode_: u8,
        skip: bool,
        db: &E,
    ) -> impl Future<Output = Result<Option<T>>> + Send;
}

/// The attributes of one nested entry of a relation that reaches one record.
#[doc(hidden)]
#[derive(Debug)]
pub struct Assignment<'a> {
    pub(super) key: Option<&'a Bind>,
    pub(super) values: &'a [(&'static str, Bind)],
    pub(super) marked: bool,
    pub(super) update_only: bool,
}

const MODE_OFF: u8 = 0;
const MODE_NEW: u8 = 1;
const MODE_ON: u8 = 2;
/// `MODE_NEW` under an owner that is itself new: a stored record attached to it is saved too
/// (Rails links and saves the existing records of a collection assigned to a new owner).
const MODE_FRESH: u8 = 3;

const fn code(mode: Mode) -> u8 {
    match mode {
        Mode::Off => MODE_OFF,
        Mode::New => MODE_NEW,
        Mode::On => MODE_ON,
    }
}

/// The mode a child of an owning relation is saved with: a new owner also saves the stored
/// records attached to it.
const fn owned_mode<R: Relation>(fresh: bool) -> u8 {
    match mode::<R>() {
        Mode::New if fresh => MODE_FRESH,
        other => code(other),
    }
}

/// Which way a value is attached (keeps the impls apart).
#[doc(hidden)]
pub struct ShapeMark;
/// A record another attachment of the same graph will have saved by the time it is read: create the
/// attachment with [`Graph::saved_into`], attach the `Sibling` where the record is wanted (a
/// polymorphic `belongs_to`, a `has_many`). Reading it before it is saved is `Error::Configuration`.
pub struct Sibling<T>(std::sync::Arc<std::sync::OnceLock<T>>);

impl<T> Clone for Sibling<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Sibling<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Sibling<T> {
    /// A sibling that holds nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self(std::sync::Arc::default())
    }

    /// The saved record, once the attachment that saves it has run.
    #[must_use]
    pub fn get(&self) -> Option<&T> {
        self.0.get()
    }
}

#[doc(hidden)]
pub struct SiblingMark;

impl<T: Keyed + Writable> IntoChild<T, SiblingMark> for Sibling<T> {
    type Child = Self;
    fn __into_child(self) -> Self {
        self
    }
}

impl<T: Keyed + Writable + Sync> Pending<T> for Sibling<T> {
    fn __validate(&self, _errors: &mut ValidationErrors) {}
    fn __key(&self) -> Option<Bind> {
        self.0.get().map(|record| record.key().to_bind())
    }
    fn __stored(&self) -> Option<&T> {
        self.0.get()
    }
    async fn __persist<E: Executor>(
        self,
        inject: Vec<(&'static str, Bind)>,
        mode_: u8,
        skip: bool,
        db: &E,
    ) -> Result<Option<T>> {
        let Some(record) = self.0.get() else {
            return Err(Error::Configuration(
                "a Sibling was read before the attachment that saves it".into(),
            ));
        };
        // Under a `has_many` / `has_one` the saved record takes the owner's key.
        if mode_ == MODE_OFF || is_linked::<T>(record, &inject) {
            return Ok(Some(record.clone()));
        }
        write_columns::<T, E>(record, inject, skip, false, db)
            .await
            .map(Some)
    }
}

#[doc(hidden)]
pub struct GraphMark;
#[doc(hidden)]
pub struct DestroyMark;

/// What can be attached: a create shape (a new record), a nested [`Graph`], or a [`Destroy`].
#[doc(hidden)]
pub trait IntoChild<T: Keyed + Writable, I = ()> {
    /// The attachable form.
    type Child: Pending<T>;
    /// Convert.
    #[doc(hidden)]
    fn __into_child(self) -> Self::Child;
}

impl<T, N> IntoChild<T, ShapeMark> for N
where
    T: Keyed + Writable,
    N: PartialRow<T> + Send,
{
    type Child = Graph<T, ()>;
    fn __into_child(self) -> Self::Child {
        Graph::create(self)
    }
}

impl<T: Keyed + Writable, K: Kids<T>> IntoChild<T, GraphMark> for Graph<T, K> {
    type Child = Self;
    fn __into_child(self) -> Self {
        self
    }
}

impl<T: Keyed + Writable> IntoChild<T, DestroyMark> for Destroy<T> {
    type Child = Self;
    fn __into_child(self) -> Self {
        self
    }
}

impl<T: Keyed + Writable> IntoChild<T, DestroyMark> for Destroyed<T> {
    type Child = Self;
    fn __into_child(self) -> Self {
        self
    }
}

#[doc(hidden)]
pub struct SharedMark;

/// One new record that two paths of a graph reach (Rails `club.simple_members.build` and `program.members << member`, the
/// same member under two owners): it is written once, by whichever path saves first, and the path that comes second links
/// the row the first wrote.
pub struct Shared<T: Keyed + Writable> {
    state: std::sync::Arc<std::sync::Mutex<SharedState<T>>>,
}

enum SharedState<T: Keyed + Writable> {
    Waiting(Option<Box<Graph<T, ()>>>),
    Saved(T),
}

impl<T: Keyed + Writable> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }
}

impl<T: Keyed + Writable> Shared<T> {
    /// A new record, not written yet.
    pub fn new<N: PartialRow<T> + Send>(new: N) -> Self {
        Self {
            state: std::sync::Arc::new(std::sync::Mutex::new(SharedState::Waiting(Some(
                Box::new(Graph::create(new)),
            )))),
        }
    }
}

impl<T: Keyed + Writable> IntoChild<T, SharedMark> for Shared<T> {
    type Child = Self;
    fn __into_child(self) -> Self {
        self
    }
}

impl<T: Keyed + Writable> Pending<T> for Shared<T> {
    fn __validate(&self, errors: &mut ValidationErrors) {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let SharedState::Waiting(Some(graph)) = &*state {
            graph.__validate(errors);
        }
    }

    async fn __settle(&mut self) -> Result<()> {
        // Taken out of the lock, as `__persist` does.
        let waiting = match &mut *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            SharedState::Waiting(graph) => graph.take(),
            SharedState::Saved(_) => None,
        };
        let Some(mut graph) = waiting else {
            return Ok(());
        };
        let settled = graph.__settle().await;
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = SharedState::Waiting(Some(graph));
        settled
    }

    async fn __persist<E: Executor>(
        self,
        inject: Vec<(&'static str, Bind)>,
        mode_: u8,
        skip: bool,
        db: &E,
    ) -> Result<Option<T>> {
        // The state is taken out of the lock: nothing waits on it across a write.
        let waiting = {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match &mut *state {
                SharedState::Saved(row) => Ok(row.clone()),
                SharedState::Waiting(graph) => Err(graph.take()),
            }
        };
        let row = match waiting {
            // The row the first path wrote takes the key of this one's owner.
            Ok(row) if mode_ != MODE_OFF && !is_linked::<T>(&row, &inject) => {
                Some(write_columns::<T, E>(&row, inject, skip, false, db).await?)
            }
            Ok(row) => return Ok(Some(row)),
            Err(Some(graph)) => graph.__persist(inject, mode_, skip, db).await?,
            Err(None) => return Ok(None),
        };
        if let Some(row) = &row {
            *self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                SharedState::Saved(row.clone());
        }
        Ok(row)
    }
}

/// A stored record queued for destruction on save (Rails `mark_for_destruction`). It is
/// destroyed, with its callbacks and dependents, when the relation says `autosave`.
#[derive(Clone)]
pub struct Destroy<T>(pub T);

impl<T: Keyed + Writable> Pending<T> for Destroy<T> {
    async fn __refresh<E: Executor>(&mut self, db: &E) -> Result<()> {
        match crate::model::Record::__in_reload(&self.0, db).await {
            Ok(now) => self.0 = now,
            // Destroyed already.
            Err(Error::NotFound { .. }) => {}
            Err(other) => return Err(other),
        }
        Ok(())
    }

    fn __validate(&self, _errors: &mut ValidationErrors) {}

    fn __only_destroys(&self) -> bool {
        true
    }

    fn __marked(&self) -> bool {
        true
    }

    fn __key(&self) -> Option<Bind> {
        Some(self.0.key().to_bind())
    }

    fn __stored(&self) -> Option<&T> {
        Some(&self.0)
    }

    async fn __persist<E: Executor>(
        self,
        _inject: Vec<(&'static str, Bind)>,
        mode_: u8,
        _skip: bool,
        db: &E,
    ) -> Result<Option<T>> {
        if mode_ == MODE_ON {
            delete_record::<T, E>(&self.0, db).await?;
        }
        Ok(None)
    }
}

/// A record that was destroyed before and is still held (Rails: `destroyed?` is true). The save
/// leaves it alone: it is not validated, nothing is written for it, and the owner keeps its keys.
#[derive(Clone)]
pub struct Destroyed<T>(pub T);

impl<T: Keyed + Writable> Pending<T> for Destroyed<T> {
    fn __validate(&self, _errors: &mut ValidationErrors) {}

    fn __gone(&self) -> bool {
        true
    }

    fn __key(&self) -> Option<Bind> {
        Some(self.0.key().to_bind())
    }

    fn __stored(&self) -> Option<&T> {
        Some(&self.0)
    }

    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    async fn __persist<E: Executor>(
        self,
        _inject: Vec<(&'static str, Bind)>,
        _mode: u8,
        _skip: bool,
        _db: &E,
    ) -> Result<Option<T>> {
        Ok(None)
    }
}

#[derive(Clone)]
#[allow(
    clippy::large_enum_variant,
    reason = "one per graph; a box would cost an allocation"
)]
enum Root<M: Keyed + Writable> {
    New(Vec<(&'static str, Bind)>),
    Existing(Changes<M, OneRow>),
}

/// A record to save and the associated records attached to it. Build it with
/// [`Graph::create`] (a new record) or [`Graph::update`] / [`Graph::of`] (a stored one),
/// attach with `has_many` / `has_one` / `belongs_to`, then `save`.
#[derive(Clone)]
#[must_use = "a graph does nothing until `.save().on(&db)` is awaited"]
pub struct Graph<M: Keyed + Writable, K = ()> {
    root: Root<M>,
    kids: K,
    skip: bool,
    indexed: bool,
    marked: bool,
    /// Where the saved record is handed to sibling attachments (see [`Sibling`]).
    siblings: Vec<Sibling<M>>,
}

impl<M: Keyed + Writable> Graph<M, ()> {
    const fn rooted(root: Root<M>) -> Self {
        Self {
            root,
            kids: (),
            skip: false,
            indexed: false,
            marked: false,
            siblings: Vec::new(),
        }
    }

    /// A new record: its create shape (a `belongs_to` key or an owner key may be left unset
    /// when the graph provides it). A column the shape does not set starts with the equality
    /// condition of the model's default scope, as with every create.
    pub fn create<N: PartialRow<M>>(shape: N) -> Self {
        let mut values = shape.__partial();
        super::default_values::<M>(&mut values);
        Self::rooted(Root::New(values))
    }

    /// A graph with no shape yet: [`ScopedGraph`](super::ScopedGraph) gives it one at `create`.
    /// A new record from the columns it will be written with.
    #[doc(hidden)]
    pub(crate) const fn __from_values(values: Vec<(&'static str, Bind)>) -> Self {
        Self::rooted(Root::New(values))
    }

    pub(crate) const fn unshaped() -> Self {
        Self::rooted(Root::New(Vec::new()))
    }

    /// A stored record with changes: `Graph::update(post.change().set(Post::title, "x"))`.
    pub fn update(changes: impl Into<Changes<M, OneRow>>) -> Self {
        Self::rooted(Root::Existing(changes.into()))
    }

    /// A stored record without changes of its own (Rails `post.save` after building children).
    pub fn of(record: &M) -> Self {
        Self::update(Changes::<M, OneRow>::for_record(record.clone()))
    }
}

impl<M: Keyed + Writable, K> Graph<M, K> {
    /// Queue this record for destruction when it is attached to another graph (Rails
    /// `record.mark_for_destruction` on a record that was never saved): under a relation with
    /// `autosave` it is not validated and never written. Without `autosave` it is validated and saved
    /// like any other, as in Rails. It counts for no presence / size rule either way.
    /// `Destroy(record)` is the same for a stored record.
    pub const fn mark_for_destruction(mut self) -> Self {
        self.marked = true;
        self
    }

    /// The graph with the create shape of its new record replaced (a stored record is kept).
    pub(crate) fn reshaped(mut self, shape: Vec<(&'static str, Bind)>) -> Self {
        if matches!(self.root, Root::New(_)) {
            self.root = Root::New(shape);
        }
        self
    }

    /// Save without the parent's validation (Rails `save(validate: false)`); attached records
    /// are saved without theirs too.
    pub const fn skip_validation(mut self) -> Self {
        self.skip = true;
        self
    }

    /// File the failures of a collection under `birds[0].name` (Rails `index_errors`).
    pub const fn index_errors(mut self) -> Self {
        self.indexed = true;
        self
    }

    /// Attach a record to a `has_many … through` over one plain link: the target is
    /// saved as `has_many` saves it, then the join row that links the two is written with
    /// both keys in the same save. The join record's own rules are checked first.
    pub fn through<R, G, I>(self, _relation: R, child: G) -> Graph<M, (Through<R, G::Child>, K)>
    where
        R: ThroughJoin + Relation<Source = M, Card = Many>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
    {
        self.__push(Through::new(child.__into_child(), Vec::new()))
    }

    /// Attach a record to a `has_one … through` over one plain link (Rails `member.club = club` on a member that is
    /// not saved): the target is saved, then the join row that links the two is written with both keys in the same
    /// save. `join` gives the join row what the link's scope would (`current_membership`'s `type`).
    ///
    /// The owner has one join row: a target attached before under this relation gives way, and a join row that the owner
    /// has, or that another call on this graph writes, is updated.
    pub fn through_one<R, G, I, J>(
        self,
        _relation: R,
        child: G,
        join: J,
    ) -> Graph<M, (Through<R, G::Child>, K)>
    where
        R: ThroughJoin + Relation<Source = M, Card = OptionalOne>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        J: PartialRow<R::Join>,
        K: Kids<M>,
    {
        let this = self.__forgetting(R::NAME);
        let mut through = Through::new(child.__into_child(), join.__partial());
        let mut joins = Vec::new();
        this.kids.__targets(R::JOIN_NAME, &mut joins);
        through.counted = joins.is_empty();
        through.looks = !through.counted || this.kids.__links(R::JOIN_NAME);
        this.__push(through)
    }

    /// Assign the target of a `has_one … through` a `belongs_to` (Rails `MemberDetail.new(member_type: type)`): the join
    /// record (`member`) is built new and holds the target as its parent, so the owner reports one new record under the
    /// join relation (`member_detail.member.new_record?`). The save writes the target, then the join record with the
    /// target's key, then the owner with the join record's key. A relation with a `source_type` writes the
    /// polymorphic reference of the join record.
    ///
    /// The owner has one join record: when it points at a stored one, or the graph holds one (from
    /// [`belongs_to`](Self::belongs_to) or an earlier `through_parent`), the target goes to that record. A
    /// `belongs_to` of the join relation after this call replaces both the join record and its target.
    pub fn through_parent<R, G, I>(
        self,
        _relation: R,
        target: G,
    ) -> Graph<
        M,
        (
            Belongs<
                R::JoinRel,
                Graph<R::Join, (<R::Via as ViaParent<R::Join, R::Target>>::Kid<G::Child>, ())>,
            >,
            K,
        ),
    >
    where
        R: super::assoc::ThroughJoin + Relation<Source = M, Card = OptionalOne>,
        R::JoinRel: Parent<Source = M, Target = R::Join>,
        R::Via: ViaParent<R::Join, R::Target>,
        R::Join: Keyed + Writable,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        K: Kids<M>,
    {
        let join = Graph::<R::Join, ()>::unshaped()
            .__push(<R::Via as ViaParent<R::Join, R::Target>>::kid(
                target.__into_child(),
            ));
        let mut link = Belongs::<R::JoinRel, _>::new(join);
        let mut this = self;
        let mut held = Vec::new();
        this.kids
            .__targets(<R::JoinRel as Relation>::NAME, &mut held);
        if held.is_empty() {
            link.share.owner = this.__link_to_stored::<R::JoinRel>();
        } else {
            link.share.lends = true;
            let source = <R::Via as ViaParent<R::Join, R::Target>>::names();
            this.kids.__expect(<R::JoinRel as Relation>::NAME, &source);
        }
        this.__push(link)
    }

    /// The values of the link columns of a `belongs_to`, when the owner points at a record.
    fn __link_to_stored<R: Relation<Source = M>>(&self) -> Option<Vec<(&'static str, Bind)>> {
        let given: Vec<(&'static str, Bind)> = match &self.root {
            Root::New(values) => values.clone(),
            Root::Existing(changes) => {
                let mut values: Vec<_> = changes
                    .__record()
                    .map(|record| {
                        let binds = record.__binds();
                        M::COLUMNS.iter().map(|c| c.name).zip(binds).collect()
                    })
                    .unwrap_or_default();
                values.extend(changes.__set_binds());
                values
            }
        };
        let mut link = Vec::new();
        for column in one_hop::<R>().source_cols() {
            let bind = given.iter().rev().find(|(name, _)| *name == column)?;
            if matches!(bind.1, Bind::Null(_)) {
                return None;
            }
            link.push(bind.clone());
        }
        Some(link)
    }

    /// [`through`](Self::through) with attributes on the join record
    /// (`post.people.where(readers: { skimmer: true })`).
    pub fn through_with<R, G, I, J>(
        self,
        _relation: R,
        child: G,
        join: J,
    ) -> Graph<M, (Through<R, G::Child>, K)>
    where
        R: ThroughJoin + Relation<Source = M, Card = Many>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        J: PartialRow<R::Join>,
    {
        self.__push(Through::new(child.__into_child(), join.__partial()))
    }

    /// Attach a record to a `has_many`. A stored record that is not the owner's yet joins it, its
    /// changes included (Rails `owner.children << child`); of one that is, only `autosave` saves the
    /// changes.
    pub fn has_many<R, G, I>(self, _relation: R, child: G) -> Graph<M, (Has<R, G::Child>, K)>
    where
        R: Owns<Source = M, Card = Many>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        K: Kids<M>,
    {
        self.__push_owned(child.__into_child())
    }

    fn __push_owned<R, G>(self, child: G) -> Graph<M, (Has<R, G>, K)>
    where
        R: Relation<Source = M>,
        R::Target: Keyed + Writable,
        G: Pending<R::Target>,
        K: Kids<M>,
    {
        let mut has = Has::new(child);
        has.sees_owner = sees_owner::<R>(matches!(self.root, Root::Existing(_)));
        has.again = has
            .child
            .as_ref()
            .and_then(|child: &G| child.__stored())
            .is_some_and(|row| {
                self.kids
                    .__saves(<R::Target as Model>::TABLE, &row.key().to_bind())
            });
        self.__push(has)
    }

    /// Attach a record to a `has_one`: it takes the place of the one the owner has, which leaves as
    /// `dependent` says when the graph is saved (Rails `firm.build_account`, `firm.account = account`),
    /// and of one attached before.
    pub fn has_one<R, G, I>(self, _relation: R, child: G) -> Graph<M, (Has<R, G::Child>, K)>
    where
        R: Owns<Source = M, Card = OptionalOne>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        K: Kids<M>,
    {
        self.__forgetting(R::NAME)
            .__push_owned(child.__into_child())
    }

    /// Attach a record to a `has_and_belongs_to_many`: it is saved as the relation's `autosave`
    /// says, then linked through the join table (a [`Destroy`] unlinks it and keeps the row).
    pub fn habtm<R, G, I>(self, _relation: R, child: G) -> Graph<M, (HabtmKid<R, G::Child>, K)>
    where
        R: crate::load::Habtm + Relation<Source = M>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
    {
        self.__push(HabtmKid::new(child.__into_child()))
    }

    /// Attach a record that is already one of the owner's `has_and_belongs_to_many` targets
    /// (Rails `pirate.parrots.create(..)`, change it, `save`): it is saved when it changed and is
    /// not linked again, so no query is sent for a link that exists.
    pub fn habtm_loaded<R, G, I>(
        self,
        _relation: R,
        child: G,
    ) -> Graph<M, (HabtmKid<R, G::Child>, K)>
    where
        R: crate::load::Habtm + Relation<Source = M>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
    {
        self.__push(HabtmKid::loaded(child.__into_child()))
    }

    /// Set a collection from keys (Rails `author.update(name: .., post_ids: [..])`): after the
    /// row is written, the relation's members become the rows of `ids` (a `has_many`, a
    /// `through` or a `has_and_belongs_to_many`; `Error::NotFound` when one has no row). It runs
    /// in the graph's transaction, so a failure here or in the row's own write undoes both.
    pub fn set_ids<R, I>(self, _relation: R, ids: I) -> Graph<M, (SetIds<R>, K)>
    where
        R: Assoc<Source = M>,
        R::Target: Keyed,
        for<'a> R::Proxy<'a>: CollectionIds<R>,
        I: IntoIterator,
        I::Item: Into<<R::Target as Keyed>::Key>,
        K: Kids<M>,
    {
        self.__forgetting(R::NAME).__push(SetIds {
            ids: Some(ids.into_iter().map(Into::into).collect()),
            _relation: PhantomData,
        })
    }

    /// Attach the record a `belongs_to` points at: it is saved first and its key becomes the
    /// parent's foreign key. It takes the place of one attached before.
    pub fn belongs_to<R, G, I>(self, _relation: R, parent: G) -> Graph<M, (Belongs<R, G::Child>, K)>
    where
        R: Parent<Source = M>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        K: Kids<M>,
    {
        self.__forgetting(R::NAME)
            .__push(Belongs::new(parent.__into_child()))
    }

    /// Attach the record a polymorphic `#[polymorphic]` field points at (`chef.employable =
    /// DrinkDesigner.new`): it is saved first, and its kind and key become the field's two
    /// columns. A new record is saved; a stored one is only linked. It takes the place of one attached
    /// before, whatever its type.
    pub fn belongs_to_morph<F, T, G, I>(
        self,
        _field: F,
        parent: G,
    ) -> Linked<M, BelongsMorph<F, G::Child, T>, K>
    where
        F: crate::model::Morph<Model = M> + crate::model::MorphTo<T>,
        T: Keyed + Writable,
        G: IntoChild<T, I>,
        K: Kids<M>,
    {
        self.__forgetting(F::TYPE_COLUMN).__push(BelongsMorph {
            parent: Some(parent.__into_child()),
            _field: PhantomData,
        })
    }

    /// Attach one new record as the parent of two `belongs_to` relations that point at the
    /// same model (`order.billing = order.shipping = Customer.new`): it is saved once and its
    /// key becomes both foreign keys. It takes the place of what was attached to either before, and a
    /// later [`belongs_to`](Self::belongs_to) of one of them leaves it to the other.
    pub fn belongs_to_both<R1, R2, G, I>(
        self,
        _first: R1,
        _second: R2,
        parent: G,
    ) -> Linked<M, BelongsBoth<R1, R2, G::Child>, K>
    where
        R1: Parent<Source = M>,
        R2: Parent<Source = M, Target = R1::Target>,
        R1::Target: Keyed + Writable,
        G: IntoChild<R1::Target, I>,
        K: Kids<M>,
    {
        self.__forgetting(R1::NAME)
            .__forgetting(R2::NAME)
            .__push(BelongsBoth {
                parent: Some(parent.__into_child()),
                destroy_after: None,
                first: Link::new(),
                second: Link::new(),
                _relations: PhantomData,
            })
    }

    /// Hand the record this graph saves to `sibling`, so another attachment of the same owner can
    /// refer to it (Rails builds `ship.parts.build(..)` and `ship.treasures.build(looter: part)`
    /// from one in-memory part). The attachment that reads it must come after this one.
    pub fn saved_into(mut self, sibling: &Sibling<M>) -> Self {
        self.siblings.push(sibling.clone());
        self
    }

    /// Set a column of the record this graph saves, after attachments too (Rails `log.developer_id = 1`).
    /// A foreign key that no longer points at the record attached under its `belongs_to` lets go of that
    /// record: it is neither validated nor saved, as Rails drops a stale target.
    pub fn set<C, V, W>(mut self, _column: C, value: V) -> Self
    where
        C: Column<Model = M>,
        V: super::build::BuildValue<C, C::Null, W>,
        K: Kids<M>,
    {
        let bind = value.build_bind();
        self.kids.__repoint(C::NAME, &bind);
        self.root = match self.root {
            Root::New(mut values) => {
                values.retain(|(name, _)| *name != C::NAME);
                values.push((C::NAME, bind));
                Root::New(values)
            }
            Root::Existing(changes) => Root::Existing(changes.put_node(C::NAME, Node::Bind(bind))),
        };
        self
    }

    /// The graph without what was attached under the relation called `name`: an assignment replaces it.
    pub(super) fn __forgetting(mut self, name: &str) -> Self
    where
        K: Kids<M>,
    {
        self.kids.__forget(name);
        self
    }

    /// Hand a nested entry to the record attached under `name`, if it is the one the entry means.
    pub(super) fn __assign(
        &mut self,
        name: &str,
        entry: &Assignment<'_>,
    ) -> Option<Box<dyn std::any::Any>>
    where
        K: Kids<M>,
    {
        self.kids.__assign(name, entry)
    }

    #[doc(hidden)]
    pub(super) fn __push<H>(self, kid: H) -> Graph<M, (H, K)> {
        Graph {
            root: self.root,
            kids: (kid, self.kids),
            skip: self.skip,
            indexed: self.indexed,
            marked: self.marked,
            siblings: self.siblings,
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed + Writable, K: Kids<M>> Graph<M, K> {
    /// Whether the record and what is attached pass their rules (Rails `valid?`); rules that
    /// need a query (`uniqueness`) run when the records are written.
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        self.check(true)
    }

    /// The rules on the owner and the attached records; `sized` adds the `size(..)` rules over
    /// the attached records only (a stored owner's are counted against the table instead,
    /// see [`Graph::size_failures`]).
    fn check(&self, sized: bool) -> Result<(), ValidationErrors> {
        self.check_as(sized, true)
    }

    /// [`check`](Self::check); `own` false leaves the owner's own rules out (a stored record
    /// attached to another graph with no changes is not validated again, Rails'
    /// `changed_for_autosave?` guard in `association_valid?`).
    fn check_as(&self, sized: bool, own: bool) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if let Root::New(values) = &self.root {
            if let Err(own) = validate_new_rules::<M>(values) {
                errors.nest_flat(&own);
            }
        } else if let Root::Existing(changes) = &self.root
            && own
            && let Err(own) = changes.validate_rules()
        {
            errors.nest_flat(&own);
        }
        self.kids.__validate(
            &mut errors,
            self.indexed || index_nested_attribute_errors(),
            &mut Vec::new(),
        );
        // `has_many .. presence` on a new owner: something must be attached under the relation.
        if matches!(self.root, Root::New(_)) {
            for name in M::PRESENT_RELATIONS {
                if self.kids.__count(name) == 0 {
                    errors.push_named(name, ErrorKind::Blank);
                }
            }
            for name in M::REQUIRED_RELATIONS {
                if self.kids.__count(name) == 0 {
                    errors.push_named(name, ErrorKind::Required);
                }
            }
        }
        // `size(min, max)` over the records attached to a relation.
        if sized {
            errors.nest_flat(&self.size_failures(&[]));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The `size(..)` failures of the attached records. `rest` is, per relation, the rows the
    /// table holds for a stored owner and how many of them are attached (a stored child the
    /// graph names is already among the attached ones).
    fn size_failures(&self, rest: &[(&'static str, usize, usize)]) -> ValidationErrors {
        let mut errors = ValidationErrors::new();
        let mut sizes = Vec::new();
        self.kids.__sizes(&mut sizes);
        let mut done: Vec<&'static str> = Vec::new();
        for (name, min, max, _, presence) in &sizes {
            if done.contains(name) {
                continue;
            }
            done.push(name);
            let attached = sizes
                .iter()
                .filter(|(n, _, _, counted, _)| n == name && *counted)
                .count();
            let stored = rest
                .iter()
                .find(|(n, _, _)| n == name)
                .map_or(0, |(_, total, _)| *total);
            let named: usize = rest
                .iter()
                .filter(|(n, _, _)| n == name)
                .map(|(_, _, named)| *named)
                .sum();
            let len = attached + stored.saturating_sub(named);
            super::Size {
                name,
                min: *min,
                max: *max,
                presence: *presence,
            }
            .check(len, &mut errors);
        }
        // A new owner has none of what is not attached; `presence` is checked beside this.
        if matches!(self.root, Root::New(_)) {
            for size in M::SIZED_RELATIONS {
                if !size.presence && !done.contains(&size.name) {
                    size.check(0, &mut errors);
                }
            }
        }
        errors
    }

    /// Whether a stored owner has `size(..)` rules to count against the table.
    const fn sizes_deferred(&self) -> bool {
        if !matches!(self.root, Root::Existing(_)) {
            return false;
        }
        !M::SIZED_RELATIONS.is_empty()
    }

    /// The `size(..)` failures of a stored owner: what is attached with what the table holds.
    async fn stored_failures<E: Executor>(
        &mut self,
        owner: &M,
        errors: &mut ValidationErrors,
        db: &E,
    ) -> Result<()> {
        let mut rest = Vec::new();
        self.kids.__rest(owner, db, &mut rest).await?;
        errors.nest_flat(&self.size_failures(&rest));
        let mut attached = Vec::new();
        self.kids.__sizes(&mut attached);
        let attached: Vec<&'static str> = attached.iter().map(|size| size.0).collect();
        owner.__stored_sizes(db, &attached, errors).await
    }

    /// Take back a record that was attached as a create shape and not saved yet (Rails
    /// `post.people.delete(built)`): the first one attached under `relation` with exactly the
    /// columns of `shape` leaves the graph. Answers the graph unchanged when none matches.
    pub fn detach<R: Relation, N: PartialRow<R::Target>>(mut self, _relation: R, shape: N) -> Self {
        let shape = shape.__partial();
        self.kids.__detach(R::NAME, &shape);
        self
    }

    /// How many records are attached under `relation` (a `through` relation also counts under
    /// its join relation: Rails' `category.categorizations.size` of the join records the
    /// assignment builds). Nothing is read.
    pub fn attached<R: Relation<Source = M>>(&self, _relation: R) -> usize {
        self.kids.__count(R::NAME)
    }

    /// How many records the inverse collection of the parent attached under a `belongs_to` holds
    /// (Rails `interest.human.interests.size` after `interest.build_human`, with
    /// `has_many_inversing`): the graph's record, when the relation declares a collection as its
    /// inverse and a parent is attached; 0 when no inverse is declared or no parent is attached.
    /// Nothing is read.
    #[must_use]
    pub fn inverse_size<R: Relation<Source = M>>(&self, relation: R) -> usize {
        usize::from(
            self.attached(relation) > 0
                && crate::load::inverse_of(relation).is_some_and(|info| info.collection),
        )
    }

    /// Whether the records attached under a `has_one` / `has_many` have their parent set in
    /// memory (Rails `book.association(:order).loaded?` after `order.book = book`, the inverse
    /// the declaration names): a record is attached, and the relation declares an inverse (an
    /// `as =` relation has one, the target's polymorphic `belongs_to`).
    /// Nothing is read.
    #[must_use]
    pub fn inverse_loaded<R: Relation<Source = M>>(&self, relation: R) -> bool {
        self.attached(relation) > 0 && crate::load::has_inverse(relation)
    }

    /// Whether `record` is attached under `relation` (Rails `firm.clients.include?(client)` on a
    /// firm that is not saved yet): a stored record is in the collection only when the graph
    /// holds it, so a record that was never attached is not, and nothing is read.
    pub fn includes<R>(&self, _relation: R, record: &R::Target) -> bool
    where
        R: Relation<Source = M>,
        R::Target: Keyed,
    {
        self.kids.__holds(R::NAME, &record.key().to_bind())
    }

    /// Whether the graph changes the link of a `belongs_to` (Rails `parent_changed?`), read before
    /// the save: the owner's foreign-key changes, or a new parent attached with
    /// [`belongs_to`](Self::belongs_to) that the save will insert first.
    #[must_use]
    pub fn association_changed<R: Relation<Source = M>>(&self, relation: R) -> bool {
        if let Root::Existing(changes) = &self.root
            && changes.association_changed(relation)
        {
            return true;
        }
        self.kids.__link_pending(R::NAME)
    }

    /// `validates_presence_of :relation` over what is attached: a record marked for destruction
    /// does not count (Rails' `PresenceValidator` skips them), so only marked ones is `Blank`
    /// under the relation.
    pub fn validate_presence_of<R: Relation<Source = M>>(
        &self,
        relation: R,
    ) -> Result<(), ValidationErrors> {
        if self
            .targets(relation)
            .iter()
            .any(|t| !t.marked_for_destruction())
        {
            return Ok(());
        }
        let mut errors = ValidationErrors::default();
        errors.push_named(R::NAME, ErrorKind::Blank);
        Err(errors)
    }

    /// `validates_absence_of :relation` over what is attached: a record marked for destruction
    /// does not count, one that is not marked files `Present` once however many there are.
    pub fn validate_absence_of<R: Relation<Source = M>>(
        &self,
        relation: R,
    ) -> Result<(), ValidationErrors> {
        if self
            .targets(relation)
            .iter()
            .all(Attached::marked_for_destruction)
        {
            return Ok(());
        }
        let mut errors = ValidationErrors::default();
        errors.push_named(R::NAME, ErrorKind::Present);
        Err(errors)
    }

    /// The records a `through` relation reaches among the new records of the graph (Rails `author.comments` on an author
    /// whose `posts.build` holds a `comments.build`): those attached under the source relation of each record attached
    /// under the join relation. Nothing is read from the database.
    pub fn through_targets<R: super::assoc::ThroughJoin<Source = M>>(
        &self,
        _relation: R,
    ) -> Vec<Attached<'_, R::Target>> {
        let mut raw = Vec::new();
        self.kids.__through_targets(
            <R as super::assoc::ThroughJoin>::JOIN_NAME,
            <R as super::assoc::ThroughJoin>::SOURCE_NAME,
            &mut raw,
        );
        raw.into_iter().map(Attached::from_raw).collect()
    }
    /// The record attached under the polymorphic `belongs_to` `field` as a `T`, before the save
    /// (Rails `entry.entryable` on an unsaved entry): `None` when the graph attached none.
    pub fn morph_target<F, T>(&self, _field: F) -> Option<Attached<'_, T>>
    where
        F: crate::model::Morph<Model = M> + crate::model::MorphTo<T>,
        T: Keyed + Writable,
    {
        let mut raw = Vec::new();
        self.kids.__morph_targets(
            F::TYPE_COLUMN,
            <F as crate::model::MorphTo<T>>::STORED,
            &mut raw,
        );
        raw.pop().map(Attached::from_raw)
    }

    /// The records attached under `relation`, oldest first, read back before the save (Rails
    /// `owner.relation.to_a` on a record being built). Each is a typed draft, never a model
    /// value. Nothing is read from the database.
    pub fn targets<R: Relation<Source = M>>(&self, _relation: R) -> Vec<Attached<'_, R::Target>> {
        let mut raw = Vec::new();
        self.kids.__targets(R::NAME, &mut raw);
        raw.into_iter().map(Attached::from_raw).collect()
    }

    /// The target of `relation` as Rails loads it (`owner.relation.to_a`, a `Preloader` over the
    /// owner), merging what is stored with what is held in memory (`merge_target_lists`): the
    /// stored rows come first (a stored row the graph holds keeps its `marked_for_destruction`),
    /// then the records built and not saved, which a load never drops. An owner that is not saved
    /// reads nothing, and a `belongs_to` with a parent attached is already loaded: neither sends a
    /// statement.
    pub async fn load_target<R, E>(
        &self,
        relation: R,
        db: &E,
    ) -> Result<LoadedTarget<'_, R::Target>>
    where
        R: Relation<Source = M>,
        R::Target: Keyed,
        E: Executor,
        K: Sync,
    {
        let attached = self.targets(relation);
        let single = !crate::load::RelationInfo::describe(relation).collection;
        // A nested entry that names a stored record assigns to it, so the record is read; with any
        // other record attached a single-record relation is loaded as it stands.
        let already = single
            && !attached.is_empty()
            && !attached.iter().any(|a| a.key.is_some() || a.updates);
        let owner_key = match &self.root {
            Root::Existing(changes) => changes.__record().and_then(R::source_key),
            Root::New(_) => None,
        };
        let mut binds = Vec::new();
        let stored = if self.kids.__ids(R::NAME, &mut binds) {
            // The collection was set from keys: they are its stored rows, whatever the table links.
            let keys = binds
                .iter()
                .filter_map(<<R::Target as Keyed>::Key as SqlType>::from_bind)
                .collect();
            super::assoc::rows_for_ids::<R::Target, E>(keys, db).await?
        } else {
            match (&owner_key, already) {
                (Some(key), false) => crate::query::related_query::<R>(key).__in_all(db).await?,
                _ => Vec::new(),
            }
        };
        let mut rows = Vec::with_capacity(stored.len());
        for row in stored {
            let key = row.key().to_bind();
            let mut marked = false;
            let mut row = row;
            for a in &attached {
                let named = a.key.is_some_and(|k| *k == key) || (single && a.updates);
                if named {
                    row = row.__with_binds(a.shape.unwrap_or_default());
                }
                marked |= a.marked && (named || a.stored.as_ref() == Some(&key));
            }
            rows.push((row, marked));
        }
        // Stored records the graph holds that the read did not return (a loaded `belongs_to`, a parent
        // attached as it stands) are still in the target.
        let held = attached
            .iter()
            .filter(|a| {
                a.stored
                    .as_ref()
                    .is_some_and(|k| !rows.iter().any(|(row, _)| row.key().to_bind() == *k))
            })
            .count();
        let updated = single && !rows.is_empty();
        let built = attached
            .into_iter()
            .filter(|a| a.new_record() && !(a.updates && updated))
            .collect();
        Ok(LoadedTarget {
            stored: rows,
            built,
            held,
        })
    }

    /// The foreign-key columns a `belongs_to` attachment sets on the owner, as Rails reads them
    /// right after `owner.parent = new_parent` and before any save (`comment.blog_id` once
    /// `comment.blog_post = blog_post`): each key column of the link with the value the attached
    /// parent's create shape holds for the column it points at; `None` for a part the parent does
    /// not set. Empty when no parent is attached. Nothing is read.
    #[must_use]
    pub fn assigned_link<R: Relation<Source = M>>(
        &self,
        relation: R,
    ) -> Vec<(&'static str, Option<Bind>)> {
        let Some(hop) = R::hops().into_iter().next() else {
            return Vec::new();
        };
        let mut raw = Vec::new();
        self.kids.__targets(R::NAME, &mut raw);
        let Some(shape) = raw.iter().find_map(|t| t.shape) else {
            return Vec::new();
        };
        let _ = relation;
        let mut pairs = vec![(hop.from_col, hop.to_col)];
        pairs.extend(hop.rest.iter().copied());
        pairs
            .into_iter()
            .map(|(from, to)| {
                (
                    from,
                    shape
                        .iter()
                        .rev()
                        .find(|(name, _)| *name == to)
                        .map(|(_, b)| b.clone()),
                )
            })
            .collect()
    }

    /// [`assigned_link`](Self::assigned_link) of a polymorphic field (Rails `sponsor.sponsorable_id` right after
    /// `sponsor.sponsorable = member`): its type column with the stored name of the attached record's model, then its
    /// key columns with what the record holds for them, `None` for a new record that has no such value yet. Empty
    /// when nothing is attached. Nothing is read.
    #[must_use]
    pub fn assigned_morph<F: crate::model::Morph<Model = M>>(
        &self,
        _field: F,
    ) -> Vec<(&'static str, Option<Bind>)> {
        let mut out = Vec::new();
        self.kids.__morph_link(F::TYPE_COLUMN, &mut out);
        out
    }

    /// The keys [`set_ids`](Self::set_ids) named for `relation`, in the order given (Rails
    /// `company.contract_ids` on a record that is not saved, after `company.contract_ids = [..]`):
    /// empty when none were set. Nothing is read from the database.
    #[must_use]
    pub fn ids<R: Relation<Source = M>>(&self, _relation: R) -> Vec<<R::Target as Keyed>::Key>
    where
        R::Target: Keyed,
    {
        let mut binds = Vec::new();
        self.kids.__ids(R::NAME, &mut binds);
        binds
            .iter()
            .filter_map(<<R::Target as Keyed>::Key as SqlType>::from_bind)
            .collect()
    }

    /// Save the record and what is attached, atomically: a transaction on a pool, a savepoint
    /// inside an open transaction.
    ///
    /// # Errors
    /// `Error::Validation` when a rule fails (nothing is written), or the first failure of a
    /// write, which rolls everything back.
    #[track_caller]
    pub fn save(
        self,
    ) -> Run<
        impl IntoFuture<Output = Result<M>, IntoFuture = impl Future<Output = Result<M>>>,
        PrimaryOnly<MultiStatement>,
    > {
        let at = std::panic::Location::caller();
        let graph = Box::new(self);
        Run::__lazy(move || async move {
            graph
                .in_scope_from(at)
                .await
                .map(super::dirty::Saved::into_record)
        })
    }

    #[doc(hidden)]
    pub async fn __in_save<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<MultiStatement> + crate::exec::Transact,
    {
        Box::new(self).saved_in(db).await.map(Saved::into_record)
    }

    // The graph is boxed from here on. By value it is in every future below, each of which a debug build
    // copies more than once, and so again for every record attached to an attached one: a few levels outgrew
    // the 2 MB stack of a worker thread.
    async fn in_scope_from(
        self: Box<Self>,
        at: &'static std::panic::Location<'static>,
    ) -> Result<Saved<M>> {
        let saving = Box::pin(self.in_scope());
        if crate::exec::__listening() {
            Box::pin(crate::exec::__source(at, saving)).await
        } else {
            saving.await
        }
    }

    /// The executor in scope: a pool opens a transaction, an open transaction a savepoint.
    async fn in_scope(self: Box<Self>) -> Result<Saved<M>> {
        let cur = crate::exec::Current::get()?;
        if let Some(db) = cur.__as_db() {
            return self.saved_in(db).await;
        }
        // An open transaction: its own (lazy) savepoint block, so a save that writes nothing
        // sends nothing (Rails `assert_no_queries { ship.save! }`).
        match cur.__tx_ref() {
            Some(crate::exec::TxRef::Tx(tx)) => {
                cur.__dirty_cache();
                return self.saved_in(tx).await;
            }
            Some(crate::exec::TxRef::Savepoint(sp)) => {
                cur.__dirty_cache();
                return self.saved_in(sp).await;
            }
            None => {}
        }
        if let Some(sp) = cur.__savepoint().await? {
            let saved = self.saved_in(&sp).await;
            if saved.is_ok() {
                sp.commit().await?;
            } else {
                sp.rollback().await.ok();
            }
            return saved;
        }
        match cur.__bulk_pool() {
            Some(db) => self.saved_in(db).await,
            None => Err(Error::Configuration(
                "saving a graph needs a database or a transaction".into(),
            )),
        }
    }

    /// [`save`](Self::save) that leaves the graph intact: a failed save keeps what was built, so
    /// a second `save_ref` writes it (Rails keeps the in-memory objects across a rolled-back
    /// `save!`, `transactions_test.rb:385`).
    ///
    /// # Errors
    /// As [`save`](Self::save).
    #[track_caller]
    pub fn save_ref(
        &self,
    ) -> Run<
        impl IntoFuture<Output = Result<M>, IntoFuture = impl Future<Output = Result<M>>>,
        PrimaryOnly<MultiStatement>,
    >
    where
        Self: Clone,
    {
        self.clone().save()
    }

    /// [`save`](Self::save), and the result also says what the write changed
    /// (Rails `saved_change_to_name` after `car.save`).
    #[track_caller]
    pub fn save_saved(
        self,
    ) -> Run<
        impl IntoFuture<Output = Result<Saved<M>>, IntoFuture = impl Future<Output = Result<Saved<M>>>>,
        PrimaryOnly<MultiStatement>,
    > {
        let at = std::panic::Location::caller();
        let graph = Box::new(self);
        Run::__lazy(move || async move {
            let saved = graph.in_scope_from(at).await?;
            Ok(saved.on(&crate::exec::Current::get()?))
        })
    }

    #[doc(hidden)]
    pub async fn __in_save_saved<E>(self, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<MultiStatement> + crate::exec::Transact,
    {
        Ok(Box::new(self).saved_in(db).await?.on(db))
    }

    async fn saved_in<E>(mut self: Box<Self>, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<MultiStatement> + crate::exec::Transact,
    {
        self.kids.__precheck()?;
        if !self.skip && !self.kids.__reads() && !self.sizes_deferred() {
            // Nothing to read: a failure is known before a transaction is opened.
            self.validate().map_err(Error::Validation)?;
        }
        // Before the transaction, so that no connection waits for the hashing.
        Box::pin(self.__settle()).await?;
        // A transaction on a pool, a savepoint inside one: a failing child takes the parent
        // back out either way (Rails' `save` is atomic; the fixture transaction is not joinable).
        // Inside it, every rule (owner and attached, with their reads) runs before any write.
        let ends = db.__pool().is_some();
        super::watch::holding(ends, async {
            let saved = Box::pin(super::watch::seen::<M, _>(
                db.transaction(async move |tx| Box::pin(self.checked(tx)).await),
                |watch, saved| watch.refresh(saved.__record_mut()),
            ))
            .await?;
            let sets = super::watch::settled::<M>(&saved);
            Ok(saved.__with_counters(&sets))
        })
        .await
    }

    /// [`save`](Self::save) inside the transaction `db` already is (nested attributes of nested
    /// attributes: the grandchildren are saved with the child, in the graph's own transaction).
    #[doc(hidden)]
    pub async fn __save_in<E: Executor>(self, db: &E) -> Result<M> {
        self.kids.__precheck()?;
        Box::pin(Box::new(self).checked(db))
            .await
            .map(Saved::into_record)
    }

    /// Validate the owner and what is attached (reading what the attached records need), then
    /// write. Nothing is written before every failure is known.
    async fn checked<E: Executor>(mut self: Box<Self>, db: &E) -> Result<Saved<M>> {
        let skip = self.skip;
        let deferred = self.sizes_deferred();
        let mut errors = match self.check(!deferred) {
            Err(errors) if !skip => errors,
            _ => ValidationErrors::new(),
        };
        let (current, fresh) = match &self.root {
            Root::Existing(changes) => (changes.__record().cloned(), false),
            Root::New(_) => (None, true),
        };
        if let (true, Some(record)) = (deferred, current.as_ref()) {
            self.stored_failures(record, &mut errors, db).await?;
        }
        self.kids
            .__resolve(current.as_ref(), fresh, &mut errors, db)
            .await?;
        if !skip && !errors.is_empty() {
            return Err(Error::Validation(errors));
        }
        self.persist_saved(Vec::new(), skip, db).await
    }

    #[allow(clippy::similar_names, reason = "names kept as written")]
    async fn persist_saved<E: Executor>(
        self: Box<Self>,
        inject: Vec<(&'static str, Bind)>,
        skip: bool,
        db: &E,
    ) -> Result<Saved<M>> {
        let Self {
            root,
            mut kids,
            skip: own,
            siblings,
            ..
        } = *self;
        let skip = skip || own;
        let mut extra = inject;
        let fresh = matches!(root, Root::New(_));
        let current = match &root {
            Root::Existing(changes) => changes.__record(),
            Root::New(_) => None,
        };
        if fresh {
            kids.__attach()?;
        }
        let mut lent = Vec::new();
        kids.__lend(skip, db, &mut lent).await?;
        if !lent.is_empty() {
            kids.__borrow(&mut lent);
        }
        if let Some((relation, _)) = lent.first() {
            return Err(Error::Configuration(format!(
                "`{}` holds no record of `{relation}` that can take the target of a `through_parent`: attach the target to that record",
                M::NAME
            )));
        }
        kids.__before(current, &mut extra, skip, db).await?;
        let mut hook = Hook {
            kids: &mut kids,
            fresh,
            skip,
            owner: std::marker::PhantomData::<fn() -> M>,
        };
        let saved = match root {
            Root::New(mut values) => {
                values.extend(extra);
                super::start_row::<M>(&mut values);
                if skip {
                    values.push((SKIP_VALIDATION, Bind::Bool(true)));
                }
                // The graph checked `has_many .. presence` over what it attached.
                values.push((
                    crate::validate::CONTEXT,
                    Bind::I64(crate::model::ATTACHED_BIT.cast_signed()),
                ));
                let names: Vec<&'static str> = values
                    .iter()
                    .map(|(name, _)| *name)
                    .filter(|name| *name != SKIP_VALIDATION && *name != crate::validate::CONTEXT)
                    .collect();
                let stored = insert_in_with::<M, E, _>(values, db, &mut hook).await?;
                saved_of_insert::<M>(&names, stored)
            }
            Root::Existing(mut changes) => {
                let model = crate::facts::facts::<M>();
                for (column, bind) in extra {
                    // A link that stands is not written again; another one is, and is refused.
                    if model.is_readonly(column)
                        && changes.__record().is_some_and(|record| {
                            crate::model::column_index(M::COLUMNS, column)
                                .and_then(|at| record.__binds().into_iter().nth(at))
                                .is_some_and(|was| {
                                    crate::write::same_value(model, column, &was, &bind)
                                })
                        })
                    {
                        continue;
                    }
                    changes = changes.put_node(column, Node::Bind(bind));
                }
                if skip {
                    changes = changes.skip_validation();
                }
                let (record, changed) = changes
                    .attached()
                    .update_in_with(db, &mut hook, true)
                    .await?;
                Saved::new(record, changed, super::dirty::Wrote::Updated)
            }
        };
        super::watch::hold::<M>(&saved, false);
        for sibling in &siblings {
            let _ = sibling.0.set((*saved).clone());
        }
        kids.__after(&saved, fresh, skip, db).await?;
        let mut kept = Vec::new();
        kids.__kept(&mut kept);
        kids.__after_lend(&kept, skip, db).await?;
        let mut moved = Vec::new();
        kids.__moved(&mut moved);
        let sets = super::counters::moved::<M, E>(&saved, &moved, db).await?;
        Ok(saved.__with_kept(kept).__with_counters(&sets))
    }
}

impl<M, K> Pending<M> for Graph<M, K>
where
    M: Keyed + Writable,
    K: Kids<M>,
{
    fn __validate(&self, errors: &mut ValidationErrors) {
        // A stored record's `size(..)` rules count the table too: `__resolve` files them.
        let unchanged =
            matches!(&self.root, Root::Existing(changes) if !changes.has_changes_to_save());
        if let Err(own) = self.check_as(!self.sizes_deferred(), !unchanged) {
            errors.nest_flat(&own);
        }
    }

    async fn __settle(&mut self) -> Result<()> {
        if !M::PASSWORDS.is_empty() {
            match &mut self.root {
                Root::New(values) => {
                    let given = std::mem::take(values);
                    *values = crate::password::settled::<M, _>(given).await?;
                }
                Root::Existing(changes) => *changes = changes.clone().settled().await?,
            }
        }
        self.kids.__settle().await
    }

    async fn __refresh<E: Executor>(&mut self, db: &E) -> Result<()> {
        if let Root::Existing(changes) = &mut self.root
            && let Some(record) = changes.__record()
        {
            let now = crate::model::Record::__in_reload(record, db).await?;
            changes.__rebase(now);
        }
        Ok(())
    }

    fn __forget_kid(&mut self, name: &str) {
        self.kids.__forget(name);
    }

    fn __validate_kids(&self, errors: &mut ValidationErrors) {
        self.kids.__validate(
            errors,
            self.indexed || index_nested_attribute_errors(),
            &mut Vec::new(),
        );
    }

    async fn __lend<E: Executor>(
        &mut self,
        skip: bool,
        db: &E,
    ) -> Result<Vec<(&'static str, Bind)>> {
        let mut values = match &mut self.root {
            Root::New(values) => std::mem::take(values),
            Root::Existing(_) => Vec::new(),
        };
        self.kids
            .__before(None, &mut values, skip || self.skip, db)
            .await?;
        Ok(values)
    }

    async fn __after_lend<E: Executor>(&mut self, record: &M, skip: bool, db: &E) -> Result<()> {
        self.kids
            .__after(record, false, skip || self.skip, db)
            .await
    }

    fn __deferred(&self) -> bool {
        self.sizes_deferred() || self.kids.__reads()
    }

    fn __kid_targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        self.kids.__targets(name, out);
    }

    async fn __resolve<E: Executor>(
        &mut self,
        errors: &mut ValidationErrors,
        db: &E,
    ) -> Result<()> {
        let (current, fresh) = match &self.root {
            Root::Existing(changes) => (changes.__record().cloned(), false),
            Root::New(_) => (None, true),
        };
        if let (true, Some(record)) = (self.sizes_deferred(), current.as_ref()) {
            self.stored_failures(record, errors, db).await?;
        }
        self.kids
            .__resolve(current.as_ref(), fresh, errors, db)
            .await
    }

    fn __marked(&self) -> bool {
        self.marked
    }

    fn __assign(&mut self, entry: &Assignment<'_>) -> Option<Sibling<M>> {
        match &mut self.root {
            Root::New(values) if entry.key.is_none() => {
                for (column, bind) in entry.values {
                    values.retain(|(name, _)| name != column);
                    values.push((column, bind.clone()));
                }
            }
            Root::Existing(changes)
                if entry.update_only
                    || entry.key.is_some_and(|key| {
                        changes
                            .__record()
                            .is_some_and(|r| r.key().to_bind() == *key)
                    }) =>
            {
                for (column, bind) in entry.values {
                    *changes = changes.clone().put_node(column, Node::Bind(bind.clone()));
                }
            }
            _ => return None,
        }
        self.marked |= entry.marked;
        if self.siblings.is_empty() {
            self.siblings.push(Sibling::new());
        }
        self.siblings.first().cloned()
    }

    fn __key(&self) -> Option<Bind> {
        match &self.root {
            Root::Existing(changes) => changes.__record().map(|r| r.key().to_bind()),
            Root::New(_) => None,
        }
    }

    fn __stored(&self) -> Option<&M> {
        match &self.root {
            Root::Existing(changes) => changes.__record(),
            Root::New(_) => None,
        }
    }

    fn __shape(&self) -> Option<&[(&'static str, Bind)]> {
        match &self.root {
            Root::New(values) => Some(values),
            Root::Existing(_) => None,
        }
    }

    async fn __persist<E: Executor>(
        self,
        inject: Vec<(&'static str, Bind)>,
        mode_: u8,
        skip: bool,
        db: &E,
    ) -> Result<Option<M>> {
        if self.marked && mode_ == MODE_ON {
            // A draft marked for destruction is never written, a stored record is deleted. Without
            // `autosave` the mark says nothing.
            if let Some(record) = self.__owner() {
                delete_record::<M, E>(record, db).await?;
            }
            return Ok(None);
        }
        match (&self.root, mode_) {
            // A stored record's changes are saved only by `autosave`.
            (_, MODE_OFF) | (Root::Existing(_), MODE_NEW) => return Ok(None),
            _ => {}
        }
        let mut this = Box::new(self);
        // A stored record attached to another graph with nothing changed is not validated again
        // (Rails `association_valid?` skips a record that is not `changed_for_autosave?`).
        if let Root::Existing(changes) = &mut this.root
            && !changes.has_changes_to_save()
            && let Some(record) = changes.__record()
            && inject.iter().all(|(name, bind)| {
                let stored = record.__binds();
                crate::model::column_index(M::COLUMNS, name)
                    .and_then(|at| stored.get(at))
                    .is_some_and(|was| {
                        crate::write::same_value(crate::facts::facts::<M>(), name, was, bind)
                    })
            })
        {
            *changes = changes.clone().skip_validation();
        }
        // Its own allocation: the graph this record is attached to does not hold this one's futures.
        Box::pin(this.persist_saved(inject, skip, db))
            .await
            .map(|saved| Some(saved.into_record()))
    }
}

impl ValidationErrors {
    /// File `other`'s failures here under their own names.
    fn nest_flat(&mut self, other: &Self) {
        for (name, kind, message) in other.details() {
            self.push_entry(name.to_owned(), kind.clone(), message.to_owned());
        }
    }

    /// `validates_associated`: file `is invalid` under `relation` when any of the
    /// associated records' own validations failed (one error however many failed, Rails'
    /// `validates_associated`). Each item is what `valid()` / `validate()` of the associated
    /// record answered.
    pub fn associated<R: Relation, I>(&mut self, _relation: R, results: I)
    where
        I: IntoIterator<Item = Result<(), Self>>,
    {
        if results.into_iter().any(|r| r.is_err()) {
            self.push_named(R::NAME, ErrorKind::Invalid);
        }
    }

    /// `validates_size_of :items, within: 1..2`: the association holds `len` records;
    /// outside `min..=max` files `too_short` / `too_long` under the relation (Rails counts the
    /// association target, built records included).
    pub fn size_of<R: Relation>(
        &mut self,
        _relation: R,
        len: usize,
        min: Option<usize>,
        max: Option<usize>,
    ) {
        if R::PRESENCE && len == 0 {
            self.push_named(R::NAME, ErrorKind::Blank);
        } else if let Some(count) = min.filter(|c| len < *c) {
            self.push_named(R::NAME, ErrorKind::TooShort { count });
        } else if let Some(count) = max.filter(|c| len > *c) {
            self.push_named(R::NAME, ErrorKind::TooLong { count });
        }
    }

    /// [`associated`](Self::associated) with a message of your own (`message: ".."`).
    pub fn associated_with<R: Relation, I>(&mut self, _relation: R, results: I, message: &str)
    where
        I: IntoIterator<Item = Result<(), Self>>,
    {
        if results.into_iter().any(|r| r.is_err()) {
            self.push_entry(R::NAME.to_owned(), ErrorKind::Invalid, message.to_owned());
            // The rule's own message: a catalog leaves it alone.
            self.mark_last_explicit();
        }
    }

    /// The failures of the relation's children seen from the owner (Rails
    /// `errors.objects.select { |e| e.is_a?(NestedError) }`): each is a child's error filed
    /// as `relation[i].column` or `relation.column`. `owner` is the record the errors belong to,
    /// which the caller holds; [`NestedError::base`] hands it back.
    pub fn nested<'a, R: Relation>(
        &'a self,
        _relation: R,
        owner: &'a R::Source,
    ) -> impl Iterator<Item = NestedError<'a, R>> + 'a {
        self.details().filter_map(move |(name, kind, message)| {
            let rest = name.strip_prefix(R::NAME)?;
            let (index, column) = rest.split_once('.')?;
            let index = if index.is_empty() {
                None
            } else {
                Some(
                    index
                        .strip_prefix('[')?
                        .strip_suffix(']')?
                        .parse::<usize>()
                        .ok()?,
                )
            };
            Some(NestedError {
                owner,
                attribute: name,
                index,
                inner: InnerError {
                    attribute: column,
                    kind,
                    message,
                },
                _relation: std::marker::PhantomData,
            })
        })
    }

    /// The messages filed under a relation of the graph (Rails `errors["account"]`: `is
    /// invalid`, for a relation without `autosave`).
    pub fn on_relation<R: Relation>(&self, _relation: R) -> impl Iterator<Item = &str> {
        self.under(R::NAME).map(|(_, message)| message)
    }

    /// The kinds filed under a relation of the graph (`too_short` / `too_long` of `size(..)`,
    /// `invalid` of `validates_associated`).
    pub fn kinds_on_relation<R: Relation>(&self, _relation: R) -> impl Iterator<Item = &ErrorKind> {
        self.under(R::NAME).map(|(kind, _)| kind)
    }

    /// The messages filed under `relation.column` (Rails `errors["ship.name"]`).
    pub fn on_assoc<R: Relation, C: Column<Model = R::Target>>(
        &self,
        _relation: R,
        column: C,
    ) -> impl Iterator<Item = &str> {
        let key = format!("{}.{}", R::NAME, column.error_key());
        self.under(key).map(|(_, message)| message)
    }

    /// The failures of one attached record itself, by its place among those of the relation (Rails
    /// `reply.replies.last.errors`), also when the relation files only `is invalid`. `None` for a
    /// record that failed nothing.
    pub fn of_child<R: Relation>(&self, _relation: R, index: usize) -> Option<&Self> {
        self.child(R::NAME, index)
    }

    /// The messages filed under `relation[index].column` (Rails with `index_errors`).
    pub fn on_assoc_at<R: Relation, C: Column<Model = R::Target>>(
        &self,
        _relation: R,
        index: usize,
        column: C,
    ) -> impl Iterator<Item = &str> {
        let key = format!("{}[{index}].{}", R::NAME, column.error_key());
        self.under(key).map(|(_, message)| message)
    }

    /// The kinds filed under `relation[index].column`.
    pub fn kinds_on_assoc_at<R: Relation, C: Column<Model = R::Target>>(
        &self,
        _relation: R,
        index: usize,
        column: C,
    ) -> impl Iterator<Item = &ErrorKind> {
        let key = format!("{}[{index}].{}", R::NAME, column.error_key());
        self.under(key).map(|(kind, _)| kind)
    }

    /// The kinds filed under `relation.column`.
    pub fn kinds_on_assoc<R: Relation, C: Column<Model = R::Target>>(
        &self,
        _relation: R,
        column: C,
    ) -> impl Iterator<Item = &ErrorKind> {
        let key = format!("{}.{}", R::NAME, column.error_key());
        self.under(key).map(|(kind, _)| kind)
    }
}

// ---- the attached records ---------------------------------------------------------------------

/// The columns of a join record and the relation that leads to it, from one [`Graph::through_parent`]
/// to the attachment that writes the record.
#[doc(hidden)]
pub type Lent = (&'static str, Vec<(&'static str, Bind)>);

/// The provided methods [`Kids`] and [`Kid`] share: what an attachment does when it holds nothing.
macro_rules! attachment_defaults {
    () => {
        /// Hash the passwords of what is attached, before the graph's transaction.
        #[doc(hidden)]
        fn __settle(&mut self) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        /// Take the first new record attached under `name` with exactly these columns off the graph.
        #[doc(hidden)]
        fn __detach(&mut self, _name: &str, _shape: &[(&'static str, Bind)]) -> bool {
            false
        }
        /// How many records are attached under the relation called `name`.
        #[doc(hidden)]
        fn __count(&self, _name: &str) -> usize {
            0
        }
        /// Whether a `belongs_to` called `name` holds a new parent that is not saved yet.
        #[doc(hidden)]
        fn __link_pending(&self, _name: &str) -> bool {
            false
        }
        /// The records attached under the relation called `name`, oldest first.
        #[doc(hidden)]
        fn __targets<'a>(&'a self, _name: &str, _out: &mut Vec<RawTarget<'a>>) {}
        /// The records a `through` relation reaches: those attached under the `source` relation of each record attached under the
        /// join relation `joins`.
        #[doc(hidden)]
        fn __through_targets<'a>(
            &'a self,
            _join: &str,
            _source: &str,
            _out: &mut Vec<RawTarget<'a>>,
        ) {
        }
        /// The record a polymorphic `belongs_to` attachment of this `type` column and stored name holds.
        #[doc(hidden)]
        fn __morph_targets<'a>(
            &'a self,
            _type_column: &str,
            _stored: &str,
            _out: &mut Vec<RawTarget<'a>>,
        ) {
        }
        /// The columns the polymorphic `belongs_to` of this `type` column sets on the owner, with the value the record
        /// attached now holds for each.
        #[doc(hidden)]
        fn __morph_link(&self, _type_column: &str, _out: &mut Vec<(&'static str, Option<Bind>)>) {}
        /// The keys a [`Graph::set_ids`] names for the relation called `name`; whether one does.
        #[doc(hidden)]
        fn __ids(&self, _name: &str, _out: &mut Vec<Bind>) -> bool {
            false
        }
        /// Drop what is attached under the relation called `name`.
        #[doc(hidden)]
        fn __forget(&mut self, _name: &str) {}
        /// The owner's `column` is set to `bind`: drop a parent attached over it that `bind` does not name.
        #[doc(hidden)]
        fn __repoint(&mut self, _column: &str, _bind: &Bind) {}
        /// Hand a nested entry to the record attached under the relation called `name`: where the
        /// saved row will be read from ([`Sibling`]), when the record took it.
        #[doc(hidden)]
        fn __assign(
            &mut self,
            _name: &str,
            _entry: &Assignment<'_>,
        ) -> Option<Box<dyn std::any::Any>> {
            None
        }
        /// How the owner's count columns moved with what was saved here.
        #[doc(hidden)]
        fn __moved(&self, _out: &mut Vec<Moved>) {}
        /// The parents saved by `belongs_to` attachments.
        #[doc(hidden)]
        fn __kept(&self, _out: &mut Vec<super::dirty::Kept>) {}
        /// See the attachment.
        #[doc(hidden)]
        fn __attach(&mut self) -> Result<()> {
            Ok(())
        }
        /// Whether a stored row of `table` with this key is saved by a `has_one` / `has_many` attachment.
        #[doc(hidden)]
        fn __saves(&self, _table: &str, _key: &Bind) -> bool {
            false
        }
        /// Whether a `through` that reaches one record writes the join row of the relation `name`.
        #[doc(hidden)]
        fn __links(&self, _name: &str) -> bool {
            false
        }
        /// A later attachment gives the record under `name` its `source`: the names a failure for
        /// the lack of it is filed under. The source attached to it before gives way.
        #[doc(hidden)]
        fn __expect(&mut self, _name: &str, _source: &[&'static str]) {}
        /// Save the parents of a join record that is attached elsewhere, and answer the columns
        /// that record gets.
        #[doc(hidden)]
        fn __lend<E: Executor>(
            &mut self,
            _skip: bool,
            _db: &E,
            _out: &mut Vec<Lent>,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        /// Take the columns lent to the record attached here.
        #[doc(hidden)]
        fn __borrow(&mut self, _lent: &mut Vec<Lent>) {}
        /// What the parents saved by `__lend` still have to do, with the join record in `kept`.
        #[doc(hidden)]
        fn __after_lend<E: Executor>(
            &mut self,
            _kept: &[super::dirty::Kept],
            _skip: bool,
            _db: &E,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        /// See [`Kid::__after_at`].
        #[doc(hidden)]
        fn __after_at<E: Executor>(
            &mut self,
            _relation: &'static str,
            _record: &M,
            _fresh: bool,
            _skip: bool,
            _db: &E,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        /// Checks that need no query and run before anything is written (a `limit`).
        #[doc(hidden)]
        fn __precheck(&self) -> Result<()> {
            Ok(())
        }
        /// One entry per attached record of a relation with `size(..)`: name, min, max.
        #[doc(hidden)]
        fn __sizes(&self, _out: &mut Vec<Sized>) {}
        /// For a stored owner: per relation with `size(..)`, the rows the table holds and how many
        /// of them this attachment names (they are counted among the attached ones).
        #[doc(hidden)]
        fn __rest<E: Executor>(
            &mut self,
            _owner: &M,
            _db: &E,
            _out: &mut Vec<(&'static str, usize, usize)>,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        /// Whether `__resolve` reads the database (then validation happens inside the transaction).
        #[doc(hidden)]
        fn __reads(&self) -> bool {
            false
        }
        /// Reads what the attached records need and files their failures, before the first write.
        #[doc(hidden)]
        fn __resolve<E: Executor>(
            &mut self,
            _current: Option<&M>,
            _fresh: bool,
            _errors: &mut ValidationErrors,
            _db: &E,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        #[doc(hidden)]
        fn __before<E: Executor>(
            &mut self,
            _current: Option<&M>,
            _values: &mut Vec<(&'static str, Bind)>,
            _skip: bool,
            _db: &E,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
        #[doc(hidden)]
        fn __after<E: Executor>(
            &mut self,
            _record: &M,
            _fresh: bool,
            _skip: bool,
            _db: &E,
        ) -> impl Future<Output = Result<()>> + Send {
            async { Ok(()) }
        }
    };
}

/// The cons list of what is attached to a graph.
#[doc(hidden)]
pub trait Kids<M: Keyed + Writable>: Send {
    attachment_defaults!();
    /// Whether a stored record with this key is attached under the relation called `name`. No
    /// default: an attachment that holds records and forgot to say so would answer `false`.
    #[doc(hidden)]
    fn __holds(&self, name: &str, key: &Bind) -> bool;
    #[doc(hidden)]
    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    );
}

impl<M: Keyed + Writable> Kids<M> for () {
    fn __validate(&self, _: &mut ValidationErrors, _: bool, _: &mut Vec<(&'static str, usize)>) {}
    fn __holds(&self, _: &str, _: &Bind) -> bool {
        false
    }
}

impl<M, H, T> Kids<M> for (H, T)
where
    M: Keyed + Writable,
    H: Kid<M>,
    T: Kids<M>,
{
    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    ) {
        // The list is built front to back by pushing in front: visit the older ones first.
        self.1.__validate(errors, indexed, seen);
        self.0.__validate(errors, indexed, seen);
    }
    async fn __settle(&mut self) -> Result<()> {
        self.1.__settle().await?;
        self.0.__settle().await
    }
    async fn __before<E: Executor>(
        &mut self,
        current: Option<&M>,
        values: &mut Vec<(&'static str, Bind)>,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        self.1.__before(current, values, skip, db).await?;
        self.0.__before(current, values, skip, db).await
    }
    fn __reads(&self) -> bool {
        self.0.__reads() || self.1.__reads()
    }
    fn __sizes(&self, out: &mut Vec<Sized>) {
        self.1.__sizes(out);
        self.0.__sizes(out);
    }
    async fn __rest<E: Executor>(
        &mut self,
        owner: &M,
        db: &E,
        out: &mut Vec<(&'static str, usize, usize)>,
    ) -> Result<()> {
        self.1.__rest(owner, db, out).await?;
        self.0.__rest(owner, db, out).await
    }
    fn __precheck(&self) -> Result<()> {
        self.1.__precheck()?;
        self.0.__precheck()
    }
    async fn __resolve<E: Executor>(
        &mut self,
        current: Option<&M>,
        fresh: bool,
        errors: &mut ValidationErrors,
        db: &E,
    ) -> Result<()> {
        self.1.__resolve(current, fresh, errors, db).await?;
        self.0.__resolve(current, fresh, errors, db).await
    }
    async fn __after<E: Executor>(
        &mut self,
        record: &M,
        fresh: bool,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        self.1.__after(record, fresh, skip, db).await?;
        self.0.__after(record, fresh, skip, db).await
    }
    fn __attach(&mut self) -> Result<()> {
        self.1.__attach()?;
        self.0.__attach()
    }

    fn __kept(&self, out: &mut Vec<super::dirty::Kept>) {
        self.1.__kept(out);
        self.0.__kept(out);
    }

    fn __count(&self, name: &str) -> usize {
        self.0.__count(name) + self.1.__count(name)
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        self.0.__holds(name, key) || self.1.__holds(name, key)
    }

    fn __link_pending(&self, name: &str) -> bool {
        self.0.__link_pending(name) || self.1.__link_pending(name)
    }

    fn __saves(&self, table: &str, key: &Bind) -> bool {
        self.0.__saves(table, key) || self.1.__saves(table, key)
    }

    fn __links(&self, name: &str) -> bool {
        self.0.__links(name) || self.1.__links(name)
    }

    fn __expect(&mut self, name: &str, source: &[&'static str]) {
        self.1.__expect(name, source);
        self.0.__expect(name, source);
    }

    async fn __lend<E: Executor>(&mut self, skip: bool, db: &E, out: &mut Vec<Lent>) -> Result<()> {
        self.1.__lend(skip, db, out).await?;
        self.0.__lend(skip, db, out).await
    }

    fn __borrow(&mut self, lent: &mut Vec<Lent>) {
        self.1.__borrow(lent);
        self.0.__borrow(lent);
    }

    async fn __after_lend<E: Executor>(
        &mut self,
        kept: &[super::dirty::Kept],
        skip: bool,
        db: &E,
    ) -> Result<()> {
        self.1.__after_lend(kept, skip, db).await?;
        self.0.__after_lend(kept, skip, db).await
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        self.1.__targets(name, out);
        self.0.__targets(name, out);
    }

    fn __through_targets<'a>(&'a self, join: &str, source: &str, out: &mut Vec<RawTarget<'a>>) {
        self.1.__through_targets(join, source, out);
        self.0.__through_targets(join, source, out);
    }

    fn __morph_targets<'a>(
        &'a self,
        type_column: &str,
        stored: &str,
        out: &mut Vec<RawTarget<'a>>,
    ) {
        self.1.__morph_targets(type_column, stored, out);
        self.0.__morph_targets(type_column, stored, out);
    }

    fn __morph_link(&self, type_column: &str, out: &mut Vec<(&'static str, Option<Bind>)>) {
        self.1.__morph_link(type_column, out);
        self.0.__morph_link(type_column, out);
    }

    fn __ids(&self, name: &str, out: &mut Vec<Bind>) -> bool {
        let older = self.1.__ids(name, out);
        self.0.__ids(name, out) || older
    }

    fn __forget(&mut self, name: &str) {
        self.1.__forget(name);
        self.0.__forget(name);
    }

    fn __repoint(&mut self, column: &str, bind: &Bind) {
        self.1.__repoint(column, bind);
        self.0.__repoint(column, bind);
    }

    fn __assign(&mut self, name: &str, entry: &Assignment<'_>) -> Option<Box<dyn std::any::Any>> {
        self.0
            .__assign(name, entry)
            .or_else(|| self.1.__assign(name, entry))
    }

    fn __moved(&self, out: &mut Vec<Moved>) {
        self.1.__moved(out);
        self.0.__moved(out);
    }

    fn __detach(&mut self, name: &str, shape: &[(&'static str, Bind)]) -> bool {
        self.0.__detach(name, shape) || self.1.__detach(name, shape)
    }

    async fn __after_at<E: Executor>(
        &mut self,
        relation: &'static str,
        record: &M,
        fresh: bool,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        self.1.__after_at(relation, record, fresh, skip, db).await?;
        self.0.__after_at(relation, record, fresh, skip, db).await
    }
}

/// A graph's kids, handed to the write so a marked relation is saved where the chain says.
struct Hook<'a, K, M> {
    kids: &'a mut K,
    fresh: bool,
    skip: bool,
    owner: std::marker::PhantomData<fn() -> M>,
}

impl<M: Keyed + Writable, K: Kids<M>> Interleaved for Hook<'_, K, M> {
    fn __at<E: Executor>(
        &mut self,
        relation: &'static str,
        record: &dyn crate::model::Bound,
        db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        self.kids.__after_at(
            relation,
            super::callbacks::own::<M>(record),
            self.fresh,
            self.skip,
            db,
        )
    }
}

/// One attachment.
#[doc(hidden)]
pub trait Kid<M: Keyed + Writable>: Send {
    attachment_defaults!();
    /// Whether a stored record with this key is attached under the relation called `name`. No
    /// default: an attachment that holds records and forgot to say so would answer `false`.
    #[doc(hidden)]
    fn __holds(&self, name: &str, key: &Bind) -> bool;
    #[doc(hidden)]
    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    );
}

/// Run the add callbacks of a new owner's attachment now, as Rails does at `build`; whether any ran.
fn fire_adds<R, G>(child: &G) -> Result<bool>
where
    R: Relation,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
{
    let member = member(child.__stored(), child.__shape().unwrap_or(&[]));
    fire::<R>(R::BEFORE_ADD, Owner::New, member)?;
    fire::<R>(R::AFTER_ADD, Owner::New, member)?;
    Ok(!R::BEFORE_ADD.is_empty() || !R::AFTER_ADD.is_empty())
}

/// Whether the attached record is the stored one with this `key`, and stays.
fn holds<T, G>(child: Option<&G>, key: &Bind) -> bool
where
    T: Keyed + Writable,
    G: Pending<T>,
{
    child.is_some_and(|c| !c.__marked() && c.__key().as_ref() == Some(key))
}

/// Drop the attached child when it is the new record of this `shape` and `named` says the relation fits.
fn take_matching<T, G>(child: &mut Option<G>, shape: &[(&'static str, Bind)], named: bool) -> bool
where
    T: Keyed + Writable,
    G: Pending<T>,
{
    let matches = named && child.as_ref().is_some_and(|c| c.__shape() == Some(shape));
    if matches {
        *child = None;
    }
    matches
}

/// `__after_at` of a kid that saves when its own relation's `autosave` marker is reached.
macro_rules! kid_after_at {
    () => {
        async fn __after_at<E: Executor>(
            &mut self,
            relation: &'static str,
            record: &M,
            fresh: bool,
            skip: bool,
            db: &E,
        ) -> Result<()> {
            if relation == R::NAME {
                Kid::<M>::__after(self, record, fresh, skip, db).await?;
            }
            Ok(())
        }
    };
}

/// Whether a new `has_one` / `has_many` child has its owner when its rules run: a stored owner gives it
/// the key, one that is not saved is reached through the inverse (Rails `set_inverse_instance`).
pub(super) fn sees_owner<R: Relation>(stored: bool) -> bool {
    R::KIND != "belongs_to"
        && !R::THROUGH
        && (stored || <R::Inv as crate::load::Inverse<R>>::declared())
}

fn check_validity<R, T, G>(child: &G, errors: &mut ValidationErrors, at: At, sees_owner: bool)
where
    R: Relation,
    T: Keyed + Writable,
    G: Pending<T>,
{
    if !validates::<R>() || doomed::<R, T>(child) {
        return;
    }
    let mut own = ValidationErrors::new();
    child.__validate(&mut own);
    file_child::<R>(errors, own, at, sees_owner);
}

/// File a child's failures under its relation: nested by name when the relation autosaves, else
/// one `invalid` (Rails' `validate_associated_records`).
fn file_child<R: Relation>(
    errors: &mut ValidationErrors,
    mut own: ValidationErrors,
    at: At,
    sees_owner: bool,
) {
    // The owner gives the child its foreign key when it saves it, so a child that has its owner is
    // not blank on it.
    if sees_owner && let Some(hop) = R::hops().first() {
        for column in hop.to_cols() {
            own.forgive(column, &ErrorKind::Blank);
        }
    }
    file_failures::<R>(errors, own, at);
}

/// [`file_child`] of the failures as they are.
fn file_failures<R: Relation>(errors: &mut ValidationErrors, own: ValidationErrors, at: At) {
    if own.is_empty() {
        return;
    }
    if R::AUTOSAVE == Some(true) {
        errors.nest(R::NAME, at.indexed.then_some(at.index), &own);
    } else {
        errors.push_named(R::NAME, ErrorKind::Invalid);
    }
    errors.keep_child(R::NAME, at.index, own);
}

/// Where a child sits among the attachments of its relation, and whether its errors say so
/// (`index_errors`).
#[derive(Clone, Copy, Debug, Default)]
struct At {
    index: usize,
    indexed: bool,
}

/// The position of the next attachment of relation `R` (Rails' `index_errors` counts per relation).
fn next_index<R: Relation>(seen: &mut Vec<(&'static str, usize)>) -> usize {
    if let Some(i) = seen.iter().position(|(name, _)| *name == R::NAME) {
        seen[i].1 += 1;
        seen[i].1 - 1
    } else {
        seen.push((R::NAME, 1));
        0
    }
}

/// A child's validation failure during the save, filed under its relation as the check before the
/// save files one.
fn nested_failure<R: Relation>(error: Error, at: At) -> Error {
    match error {
        Error::Validation(inner) => {
            let mut errors = ValidationErrors::new();
            file_failures::<R>(&mut errors, inner, at);
            Error::Validation(errors)
        }
        other => other,
    }
}

/// Whether a new record, or one attached to it, breaks a rule: Rails' `save` validates it whole before it writes any
/// of it. `given` are the columns its save adds.
fn is_invalid<T, G>(record: &G, given: &[(&'static str, Bind)]) -> bool
where
    T: Keyed + Writable,
    G: Pending<T>,
{
    let mut own = ValidationErrors::new();
    record.__validate(&mut own);
    for (column, _) in given {
        own.forgive(column, &ErrorKind::Blank);
        own.forgive(column, &ErrorKind::Required);
    }
    !own.is_empty()
}

/// Whether an attached record is written without its rules: `skip_validation` on the owner is Rails' `save(validate: false)`,
/// which leaves the records it autosaves unchecked and still checks a new record of any other relation.
fn skips<R: Relation>(skip: bool) -> bool {
    skip && mode::<R>() == Mode::On
}

/// Whether an invalid new child is left unsaved (Rails: `has_one`, or a relation with
/// `validate: false`, and no `autosave`) instead of failing the save.
fn leaves_invalid_unsaved<R: Relation>(error: &Error) -> bool {
    matches!(error, Error::Validation(_))
        && mode::<R>() == Mode::New
        && (R::KIND == "has_one" || !validates::<R>())
}

/// Whether the relation has a rule on how many records it holds.
const fn is_sized<R: Relation>() -> bool {
    R::SIZE_MIN.is_some() || R::SIZE_MAX.is_some()
}

/// The entry of one attached record for the `size(..)` rule of its relation. One that is not
/// `counted` (marked for destruction, Rails' `LengthValidator`) still tells that the relation is attached.
fn push_size<R: Relation>(counted: bool, out: &mut Vec<Sized>) {
    if is_sized::<R>() {
        out.push((R::NAME, R::SIZE_MIN, R::SIZE_MAX, counted, R::PRESENCE));
    }
}

/// For a stored owner: the rows it has under a `through` or a `habtm` with a `size(..)` rule, and
/// whether the attached record is one of them.
async fn push_rest<R, E>(
    owner: &R::Source,
    child: Option<Bind>,
    db: &E,
    out: &mut Vec<(&'static str, usize, usize)>,
) -> Result<()>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    if !is_sized::<R>() {
        return Ok(());
    }
    let (Some(total), Some(key)) = (
        super::stored_children::<R, E>(owner, db).await?,
        R::source_key(owner),
    ) else {
        return Ok(());
    };
    let named = match child {
        Some(child) => {
            let mut one = crate::query::related_query::<R>(&key).into_ast();
            one.and_filter(crate::model::key_filter_bind::<R::Target>(child));
            one.limit = Some(1);
            crate::query::fetch_models::<R::Target, E>(one, db)
                .await?
                .len()
        }
        None => 0,
    };
    out.push((R::NAME, total, named));
    Ok(())
}

/// A `has_one` / `has_many` attachment: saved after the parent, with the parent's key.
#[doc(hidden)]
#[derive(Clone)]
pub struct Has<R, G> {
    child: Option<G>,
    attached: bool,
    /// How many children joined the owner here, less those that left.
    joined: i64,
    /// An earlier attachment of the graph saves the same row.
    again: bool,
    /// See [`sees_owner`].
    sees_owner: bool,
    place: std::sync::OnceLock<At>,
    _relation: PhantomData<fn() -> R>,
}

impl<R, G> Has<R, G> {
    fn at(&self) -> At {
        self.place.get().copied().unwrap_or_default()
    }

    pub(crate) const fn new(child: G) -> Self {
        Self {
            child: Some(child),
            attached: false,
            joined: 0,
            again: false,
            sees_owner: true,
            place: std::sync::OnceLock::new(),
            _relation: PhantomData,
        }
    }
}

impl<M, R, G> Kid<M> for Has<R, G>
where
    M: Keyed + Writable,
    R: Owns<Source = M>,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.child {
            record.__settle().await?;
        }
        Ok(())
    }

    fn __sizes(&self, out: &mut Vec<Sized>) {
        if !self.again {
            push_size::<R>(self.child.as_ref().is_some_and(|c| !c.__marked()), out);
        }
    }
    async fn __rest<E: Executor>(
        &mut self,
        owner: &M,
        db: &E,
        out: &mut Vec<(&'static str, usize, usize)>,
    ) -> Result<()> {
        if !is_sized::<R>() || self.again {
            return Ok(());
        }
        let (Some(total), Some(key)) = (
            super::stored_children::<R, E>(owner, db).await?,
            R::source_key(owner),
        ) else {
            return Ok(());
        };
        let link = link_values::<R>(&one_hop::<R>(), &key);
        let stored = self.child.as_ref().and_then(Pending::__stored);
        let named = stored.is_some_and(|row| is_linked::<R::Target>(row, &link));
        out.push((R::NAME, total, usize::from(named)));
        Ok(())
    }
    fn __reads(&self) -> bool {
        self.child.as_ref().is_some_and(Pending::__deferred)
    }
    async fn __resolve<E: Executor>(
        &mut self,
        _current: Option<&M>,
        _fresh: bool,
        errors: &mut ValidationErrors,
        db: &E,
    ) -> Result<()> {
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        if !child.__deferred() || doomed::<R, R::Target>(child) || !validates::<R>() {
            return Ok(());
        }
        let mut own = ValidationErrors::new();
        child.__resolve(&mut own, db).await?;
        file_child::<R>(errors, own, self.at(), self.sees_owner);
        Ok(())
    }
    fn __detach(&mut self, name: &str, shape: &[(&'static str, Bind)]) -> bool {
        take_matching::<R::Target, G>(&mut self.child, shape, name == R::NAME)
    }

    fn __forget(&mut self, name: &str) {
        if name == R::NAME {
            self.child = None;
        }
    }

    fn __assign(&mut self, name: &str, entry: &Assignment<'_>) -> Option<Box<dyn std::any::Any>> {
        let child = self.child.as_mut().filter(|_| name == R::NAME)?;
        child.__assign(entry).map(|row| Box::new(row) as _)
    }

    fn __saves(&self, table: &str, key: &Bind) -> bool {
        table == <R::Target as Model>::TABLE
            && self
                .child
                .as_ref()
                .and_then(Pending::__stored)
                .is_some_and(|row| row.key().to_bind() == *key)
    }

    fn __moved(&self, out: &mut Vec<Moved>) {
        moved_by::<R>(self.joined, out);
    }

    fn __count(&self, name: &str) -> usize {
        usize::from(self.child.is_some() && name == R::NAME)
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        name == R::NAME && holds::<R::Target, G>(self.child.as_ref(), key)
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(child), true) = (&self.child, name == R::NAME) {
            out.push(RawTarget::of::<R::Target>(child));
        }
    }

    fn __through_targets<'a>(&'a self, join: &str, source: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(child), true) = (&self.child, join == R::NAME) {
            child.__kid_targets(source, out);
        }
    }

    fn __attach(&mut self) -> Result<()> {
        let Some(child) = &self.child else {
            return Ok(());
        };
        if doomed::<R, R::Target>(child) {
            return Ok(());
        }
        self.attached = fire_adds::<R, G>(child)?;
        Ok(())
    }

    kid_after_at!();

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    ) {
        let Some(child) = &self.child else { return };
        let index = next_index::<R>(seen);
        let indexed = indexed && R::KIND == "has_many";
        let at = *self.place.get_or_init(|| At { index, indexed });
        check_validity::<R, R::Target, G>(child, errors, at, self.sees_owner);
    }

    async fn __after<E: Executor>(
        &mut self,
        record: &M,
        fresh: bool,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        let Some(mut child) = self.child.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        let Some(key) = R::source_key(record) else {
            return Ok(());
        };
        if self.again {
            child.__refresh(db).await?;
        }
        super::watch::hold(record, <R::Inv as crate::load::Inverse<R>>::declared());
        let inject = link_values::<R>(&one_hop::<R>(), &key);
        let before = child.__stored().cloned();
        let shape: Vec<(&'static str, Bind)> =
            child.__shape().map(<[_]>::to_vec).unwrap_or_default();
        let linked = before
            .as_ref()
            .is_some_and(|row| is_linked::<R::Target>(row, &inject));
        let mode_ = match owned_mode::<R>(fresh) {
            // A stored record that is not the owner's joins it: Rails saves it with the assignment.
            MODE_NEW if before.is_some() && !linked => MODE_FRESH,
            mode_ => mode_,
        };
        // `autosave` with `validate: false` inserts the child without its rules (`association.insert_record(record,
        // false)`); without `autosave` a new invalid child is left unsaved instead.
        let skip = skips::<R>(skip || !validates::<R>());
        if doomed::<R, R::Target>(&child) {
            self.joined = -i64::from(linked && mode_ == MODE_ON);
            move_owner_counter::<R, E>(record, self.joined, db).await?;
            return persist_marked::<M, R, G, E>(record, child, before, inject, mode_, skip, db)
                .await;
        }
        let written = writes(before.is_some(), mode_);
        if written && !fresh && !linked && !is_collection::<R>() {
            let keep = before.as_ref().map(Keyed::key);
            let left = release_old_targets::<R, E>(record, &key, keep.as_ref(), db).await?;
            self.joined -= i64::try_from(left).unwrap_or(0);
        }
        if !skip
            && written
            && before.is_none()
            && mode::<R>() == Mode::New
            && (R::KIND == "has_one" || !validates::<R>())
            && is_invalid(&child, &inject)
        {
            return Ok(());
        }
        if written {
            hooks!(before_add::<R>(record, member(before.as_ref(), &shape), db) unless self.attached);
        }
        match child.__persist(inject, mode_, skip, db).await {
            // A stored record that cannot join stops the save; a new one is left unsaved.
            Err(Error::Validation(errors)) if before.is_some() && !linked && !validates::<R>() => {
                Err(Error::HasOneNotSaved {
                    association: R::NAME,
                    existing: false,
                    errors: Box::new(errors),
                })
            }
            Err(error) if leaves_invalid_unsaved::<R>(&error) => Ok(()),
            Err(error) => Err(nested_failure::<R>(error, self.at())),
            Ok(None) => Ok(()),
            Ok(Some(row)) => {
                let joins = i64::from(!linked);
                self.joined += joins;
                move_owner_counter::<R, E>(record, joins, db).await?;
                if written {
                    hooks!(after_add::<R>(record, Member::Stored(&row), db) unless self.attached);
                }
                Ok(())
            }
        }
    }
}

/// A child marked for destruction under a `has_one` / `has_many`: under `autosave` its removal
/// callbacks run around the write, otherwise the write alone.
#[allow(clippy::too_many_arguments)] // reason: the facts `Has::__after` already holds, passed on
async fn persist_marked<M, R, G, E>(
    record: &M,
    child: G,
    before: Option<R::Target>,
    inject: Vec<(&'static str, Bind)>,
    mode_: u8,
    skip: bool,
    db: &E,
) -> Result<()>
where
    M: Keyed + Writable,
    R: Owns<Source = M>,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
    E: Executor,
{
    if mode_ == MODE_ON
        && let Some(row) = &before
    {
        hooks!(before_remove::<R>(record, Member::Stored(row), db));
        child.__persist(inject, mode_, skip, db).await?;
        hooks!(after_remove::<R>(record, Member::Stored(row), db));
        return Ok(());
    }
    child.__persist(inject, mode_, skip, db).await.map(|_| ())
}

/// A habtm child marked for destruction: only the join row goes.
async fn habtm_destroy_marked<M, R, E>(
    record: &M,
    owner: &R::Key,
    stored: Option<Bind>,
    before: Option<R::Target>,
    db: &E,
) -> Result<()>
where
    M: Keyed + Writable,
    R: crate::load::Habtm + Relation<Source = M>,
    R::Target: Keyed + Writable,
    E: Executor,
{
    let Some(target) = stored else {
        return Ok(());
    };
    if let Some(row) = &before {
        hooks!(before_remove::<R>(record, Member::Stored(row), db));
    }
    habtm_remove::<R, E>(owner, target, db).await?;
    if let Some(row) = &before {
        hooks!(after_remove::<R>(record, Member::Stored(row), db));
    }
    Ok(())
}

/// A `has_many through` child marked for destruction: as a habtm, the join rows go and the
/// target stays.
async fn through_destroy_marked<M, R, E>(
    record: &M,
    owner: &R::Key,
    before: Option<R::Target>,
    db: &E,
) -> Result<()>
where
    M: Keyed + Writable,
    R: ThroughJoin + Relation<Source = M>,
    R::Target: Keyed + Writable,
    E: Executor,
{
    let Some(target) = before else {
        return Ok(());
    };
    hooks!(before_remove::<R>(record, Member::Stored(&target), db));
    join_remove::<R, E>(owner, &target, db).await?;
    hooks!(after_remove::<R>(record, Member::Stored(&target), db));
    Ok(())
}

/// The record a `belongs_to` attachment linked, and what is left to do for it once the owner is written.
#[derive(Clone)]
struct Link {
    /// Whether the relation still takes its record from here.
    on: bool,
    kept: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>,
    /// Whether the owner points at the parent since this save.
    joined: bool,
}

impl Link {
    const fn new() -> Self {
        Self {
            on: true,
            kept: None,
            joined: false,
        }
    }

    /// Give the owner its foreign key. It takes the target column the link names (`primary_key =
    /// col`), else the target's key, component by component for a composite link.
    fn point<R>(
        &mut self,
        current: Option<&R::Source>,
        parent: R::Target,
        values: &mut Vec<(&'static str, Bind)>,
    ) where
        R: Parent,
        R::Target: Keyed + Writable,
    {
        let sets = super::assoc::linked_sets::<R>(&one_hop::<R>(), &parent);
        self.joined = !current.is_some_and(|row| is_linked::<R::Source>(row, &sets));
        values.extend(sets);
        super::watch::hold(&parent, true);
        self.kept = Some(std::sync::Arc::new(parent));
    }

    async fn after<R, E>(&mut self, db: &E) -> Result<()>
    where
        R: Parent,
        R::Target: Keyed + Writable,
        E: Executor,
    {
        // The write of the owner counted it on the parent: the record in hand follows
        // (Rails `target.increment!`).
        if self.joined
            && <R::Source as Model>::COUNTS
            && let Some(kept) = &self.kept
            && let Some(parent) = kept.downcast_ref::<R::Target>()
        {
            let hop = one_hop::<R>();
            let link = hop.source_cols();
            let moved: Vec<Moved> = <R::Source as Model>::__counted_parents()
                .into_iter()
                .filter(|c| c.table == hop.to_table && c.link == link)
                .map(|c| Moved::By(c.column, 1))
                .collect();
            let mut sets = super::counters::moved::<R::Target, E>(parent, &moved, db).await?;
            sets.extend(super::watch::settled(parent));
            self.kept = Some(std::sync::Arc::new(parent.__with_binds(&sets)));
        }
        Ok(())
    }
}

/// NULL for the foreign key of a `belongs_to`.
fn unlink<R: Relation>() -> impl Iterator<Item = (&'static str, Bind)> {
    one_hop::<R>()
        .source_cols()
        .into_iter()
        .map(|c| (c, null_bind(crate::facts::facts::<R::Source>(), c)))
}

/// Save the record attached under a `belongs_to`: the one the owner links to, if any. `given` are the
/// columns other attachments lent it.
async fn save_parent<R, G, E>(
    parent: G,
    given: Vec<(&'static str, Bind)>,
    skip: bool,
    db: &E,
) -> Result<Option<R::Target>>
where
    R: Parent,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
    E: Executor,
{
    let skip = skips::<R>(skip);
    let stored = parent.__stored().cloned();
    // A stored join record is written when it is given a target, whatever `autosave` says (Rails
    // `through_record.update(attributes)`).
    let mode_ = match code(mode::<R>()) {
        MODE_OFF | MODE_NEW if stored.is_some() && !given.is_empty() => MODE_FRESH,
        mode_ => mode_,
    };
    if !skip && stored.is_none() && mode::<R>() == Mode::New && is_invalid(&parent, &given) {
        return Ok(None);
    }
    match parent.__persist(given, mode_, skip, db).await {
        // A stored parent whose changes are not saved here is still the record the child
        // links to (Rails `Reply.create!(topic: topic)` sets the key, saves nothing).
        Ok(saved) => Ok(saved.or(stored)),
        // A `belongs_to` without `autosave` leaves an invalid new parent unsaved (Rails).
        Err(Error::Validation(_)) if mode::<R>() == Mode::New => Ok(None),
        Err(other) => Err(nested_failure::<R>(other, At::default())),
    }
}

/// How a join record is shared between the attachments that give it a target.
#[derive(Clone)]
struct Share {
    /// The join record is attached elsewhere: only its target is saved here.
    lends: bool,
    /// The join record the owner points at, by the link columns: it is updated.
    owner: Option<Vec<(&'static str, Bind)>>,
    /// The names of the sources other attachments give this record.
    expects: Vec<&'static str>,
    /// The columns they gave.
    given: Vec<(&'static str, Bind)>,
}

/// A `belongs_to` attachment: saved before the child, its key becomes the foreign key.
#[doc(hidden)]
#[derive(Clone)]
pub struct Belongs<R, G> {
    parent: Option<G>,
    destroy_after: Option<G>,
    link: Link,
    share: Share,
    _relation: PhantomData<fn() -> R>,
}

impl<R, G> Belongs<R, G> {
    const fn new(parent: G) -> Self {
        Self {
            parent: Some(parent),
            destroy_after: None,
            link: Link::new(),
            share: Share {
                lends: false,
                owner: None,
                expects: Vec::new(),
                given: Vec::new(),
            },
            _relation: PhantomData,
        }
    }

    /// Whether the record under `name` is written here.
    fn holds_own(&self, name: &str) -> bool
    where
        R: Relation,
    {
        name == R::NAME && !self.share.lends && self.parent.is_some()
    }
}

impl<M, R, G> Kid<M> for Belongs<R, G>
where
    M: Keyed + Writable,
    R: Parent<Source = M>,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.parent {
            record.__settle().await?;
        }
        Ok(())
    }

    fn __count(&self, name: &str) -> usize {
        usize::from(self.holds_own(name))
    }

    fn __forget(&mut self, name: &str) {
        if name == R::NAME {
            self.parent = None;
        }
    }

    fn __repoint(&mut self, column: &str, bind: &Bind) {
        if self.holds_own(R::NAME)
            && let Some(parent) = &self.parent
            && leaves::<R, _>(parent, column, bind)
        {
            self.parent = None;
        }
    }

    fn __assign(&mut self, name: &str, entry: &Assignment<'_>) -> Option<Box<dyn std::any::Any>> {
        // The join record the owner points at is stored: attributes without a key are another record's.
        if !self.holds_own(name) || (self.share.owner.is_some() && !entry.update_only) {
            return None;
        }
        let parent = self.parent.as_mut()?;
        parent.__assign(entry).map(|row| Box::new(row) as _)
    }

    fn __kept(&self, out: &mut Vec<super::dirty::Kept>) {
        if let Some(kept) = &self.link.kept {
            out.push((R::NAME, kept.clone()));
        }
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        self.holds_own(name) && holds::<R::Target, G>(self.parent.as_ref(), key)
    }

    fn __link_pending(&self, name: &str) -> bool {
        self.holds_own(name)
            && self.share.owner.is_none()
            && self
                .parent
                .as_ref()
                .is_some_and(|p| !p.__marked() && p.__stored().is_none() && p.__key().is_none())
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(parent), true) = (&self.parent, self.holds_own(name)) {
            let mut target = RawTarget::of::<R::Target>(parent);
            if let Some(link) = &self.share.owner {
                target.stored = link.first().map(|(_, key)| key.clone());
            }
            out.push(target);
        }
    }

    fn __through_targets<'a>(&'a self, join: &str, source: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(parent), true) = (&self.parent, join == R::NAME) {
            parent.__kid_targets(source, out);
        }
    }

    fn __expect(&mut self, name: &str, source: &[&'static str]) {
        if let (Some(parent), true) = (&mut self.parent, name == R::NAME) {
            if let Some(relation) = source.first() {
                parent.__forget_kid(relation);
            }
            self.share.expects.extend(source);
        }
    }

    async fn __lend<E: Executor>(&mut self, skip: bool, db: &E, out: &mut Vec<Lent>) -> Result<()> {
        if let (Some(parent), true) = (&mut self.parent, self.share.lends) {
            let sets = parent.__lend(skip, db).await?;
            if !sets.is_empty() {
                out.push((R::NAME, sets));
            }
        }
        Ok(())
    }

    fn __borrow(&mut self, lent: &mut Vec<Lent>) {
        if self.holds_own(R::NAME) {
            lent.retain_mut(|(name, sets)| {
                let mine = *name == R::NAME;
                if mine {
                    self.share.given.append(sets);
                }
                !mine
            });
        }
    }

    async fn __after_lend<E: Executor>(
        &mut self,
        kept: &[super::dirty::Kept],
        skip: bool,
        db: &E,
    ) -> Result<()> {
        if let (Some(parent), true) = (&mut self.parent, self.share.lends)
            && let Some(join) = kept
                .iter()
                .find(|(name, _)| *name == R::NAME)
                .and_then(|(_, record)| record.downcast_ref::<R::Target>())
        {
            parent.__after_lend(join, skip, db).await?;
        }
        Ok(())
    }

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        _: bool,
        _: &mut Vec<(&'static str, usize)>,
    ) {
        let Some(parent) = &self.parent else { return };
        if !validates::<R>() || doomed::<R, R::Target>(parent) {
            return;
        }
        let mut own = ValidationErrors::new();
        if self.share.lends || self.share.owner.is_some() {
            parent.__validate_kids(&mut own);
        } else {
            parent.__validate(&mut own);
            for name in &self.share.expects {
                own.forgive(name, &ErrorKind::Blank);
                own.forgive(name, &ErrorKind::Required);
            }
        }
        file_child::<R>(errors, own, At::default(), false);
    }

    async fn __before<E: Executor>(
        &mut self,
        current: Option<&M>,
        values: &mut Vec<(&'static str, Bind)>,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        if self.share.lends {
            return Ok(());
        }
        let Some(mut parent) = self.parent.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        if doomed::<R, R::Target>(&parent) {
            // Rails nulls the key and destroys the parent in the same save.
            if mode::<R>() == Mode::On {
                values.extend(unlink::<R>());
            }
            self.destroy_after = Some(parent);
            return Ok(());
        }
        let given = std::mem::take(&mut self.share.given);
        if let Some(link) = self.share.owner.take()
            && let Some(join) = crate::query::related_query_of_values::<R>(&link)
                .__in_first(db)
                .await?
        {
            let mut sets = parent.__lend(skip, db).await?;
            sets.extend(given);
            let saved = if is_linked::<R::Target>(&join, &sets) {
                join
            } else {
                write_columns::<R::Target, E>(&join, sets, skip, false, db)
                    .await
                    .map_err(|e| nested_failure::<R>(e, At::default()))?
            };
            self.link.point::<R>(current, saved, values);
            // Its target has more to do once the owner is written.
            self.share.lends = true;
            self.parent = Some(parent);
            return Ok(());
        }
        if let Some(record) = save_parent::<R, G, E>(parent, given, skip, db).await? {
            self.link.point::<R>(current, record, values);
        }
        Ok(())
    }

    async fn __after<E: Executor>(&mut self, _: &M, _: bool, skip: bool, db: &E) -> Result<()> {
        self.link.after::<R, E>(db).await?;
        match self.destroy_after.take() {
            Some(parent) => parent
                .__persist(Vec::new(), code(mode::<R>()), skip, db)
                .await
                .map(|_| ()),
            None => Ok(()),
        }
    }
}

/// Whether a foreign key of `R` set to `bind` no longer points at `parent` (a new record has no key yet: NULL).
fn leaves<R: Relation, G: Pending<R::Target>>(parent: &G, column: &str, bind: &Bind) -> bool
where
    R::Target: Keyed + Writable,
{
    let hop = one_hop::<R>();
    match parent.__stored() {
        Some(row) => linked_sets::<R>(&hop, row)
            .iter()
            .any(|(name, held)| *name == column && held != bind),
        None => hop.source_cols().contains(&column) && !matches!(bind, Bind::Null(_)),
    }
}

/// One parent record attached to two `belongs_to` relations of the same model: saved once, its
/// key written to both foreign keys.
#[doc(hidden)]
#[derive(Clone)]
pub struct BelongsBoth<R1, R2, G> {
    parent: Option<G>,
    destroy_after: Option<G>,
    first: Link,
    second: Link,
    _relations: PhantomData<fn() -> (R1, R2)>,
}

impl<R1: Relation, R2: Relation, G> BelongsBoth<R1, R2, G> {
    /// Whether the record is the one under `name`.
    fn holds_own(&self, name: &str) -> bool {
        self.parent.is_some()
            && ((name == R1::NAME && self.first.on) || (name == R2::NAME && self.second.on))
    }
}

impl<M, R1, R2, G> Kid<M> for BelongsBoth<R1, R2, G>
where
    M: Keyed + Writable,
    R1: Parent<Source = M>,
    R2: Parent<Source = M, Target = R1::Target>,
    R1::Target: Keyed + Writable,
    G: Pending<R1::Target>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.parent {
            record.__settle().await?;
        }
        Ok(())
    }

    fn __count(&self, name: &str) -> usize {
        usize::from(self.holds_own(name))
    }

    fn __forget(&mut self, name: &str) {
        self.first.on &= name != R1::NAME;
        self.second.on &= name != R2::NAME;
        if !self.first.on && !self.second.on {
            self.parent = None;
        }
    }

    fn __repoint(&mut self, column: &str, bind: &Bind) {
        let Some(parent) = &self.parent else { return };
        let first = leaves::<R1, _>(parent, column, bind);
        let second = leaves::<R2, _>(parent, column, bind);
        for (left, name) in [(first, R1::NAME), (second, R2::NAME)] {
            if left {
                Kid::<M>::__forget(self, name);
            }
        }
    }

    fn __kept(&self, out: &mut Vec<super::dirty::Kept>) {
        for (name, link) in [(R1::NAME, &self.first), (R2::NAME, &self.second)] {
            if let Some(kept) = &link.kept {
                out.push((name, kept.clone()));
            }
        }
    }

    fn __link_pending(&self, name: &str) -> bool {
        self.holds_own(name)
            && self
                .parent
                .as_ref()
                .is_some_and(|p| !p.__marked() && p.__stored().is_none() && p.__key().is_none())
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        self.holds_own(name) && holds::<R1::Target, G>(self.parent.as_ref(), key)
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(parent), true) = (&self.parent, self.holds_own(name)) {
            out.push(RawTarget::of::<R1::Target>(parent));
        }
    }

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        _: bool,
        _: &mut Vec<(&'static str, usize)>,
    ) {
        if let Some(parent) = &self.parent {
            if self.first.on {
                check_validity::<R1, R1::Target, G>(parent, errors, At::default(), false);
            } else {
                check_validity::<R2, R2::Target, G>(parent, errors, At::default(), false);
            }
        }
    }

    async fn __before<E: Executor>(
        &mut self,
        current: Option<&M>,
        values: &mut Vec<(&'static str, Bind)>,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        let Some(parent) = self.parent.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        let (dooms, autosaves) = if self.first.on {
            (doomed::<R1, R1::Target>(&parent), mode::<R1>() == Mode::On)
        } else {
            (doomed::<R2, R2::Target>(&parent), mode::<R2>() == Mode::On)
        };
        if dooms {
            if autosaves {
                if self.first.on {
                    values.extend(unlink::<R1>());
                }
                if self.second.on {
                    values.extend(unlink::<R2>());
                }
                self.destroy_after = Some(parent);
            }
            return Ok(());
        }
        let saved = if self.first.on {
            save_parent::<R1, G, E>(parent, Vec::new(), skip, db).await?
        } else {
            save_parent::<R2, G, E>(parent, Vec::new(), skip, db).await?
        };
        if let Some(saved) = saved {
            if self.first.on {
                self.first.point::<R1>(current, saved.clone(), values);
            }
            if self.second.on {
                self.second.point::<R2>(current, saved, values);
            }
        }
        Ok(())
    }

    async fn __after<E: Executor>(&mut self, _: &M, _: bool, skip: bool, db: &E) -> Result<()> {
        self.first.after::<R1, E>(db).await?;
        self.second.after::<R2, E>(db).await?;
        if let Some(parent) = self.destroy_after.take() {
            parent.__persist(Vec::new(), MODE_ON, skip, db).await?;
        }
        Ok(())
    }
}

/// The `source` of a `through` that a join record `J` holds its target `T` by: a `belongs_to`, or the
/// polymorphic reference of a `source_type`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "the `source` of this `through` is not a `belongs_to` of `{J}`, so its join record cannot hold the target"
)]
pub trait ViaParent<J, T> {
    /// The attachment of the join record.
    type Kid<G>;
    /// The name the target is attached under, then its columns on the join record.
    #[doc(hidden)]
    fn names() -> Vec<&'static str>;
    #[doc(hidden)]
    fn kid<G>(target: G) -> Self::Kid<G>;
}

impl<R: Parent> ViaParent<R::Source, R::Target> for R {
    type Kid<G> = Belongs<R, G>;
    fn names() -> Vec<&'static str> {
        std::iter::once(R::NAME)
            .chain(one_hop::<R>().source_cols())
            .collect()
    }
    fn kid<G>(target: G) -> Belongs<R, G> {
        Belongs::new(target)
    }
}

impl<F, T> ViaParent<F::Model, T> for super::assoc::MorphVia<F>
where
    T: Keyed,
    F: crate::model::MorphTo<T>,
{
    type Kid<G> = BelongsMorph<F, G, T>;
    fn names() -> Vec<&'static str> {
        std::iter::once(F::TYPE_COLUMN)
            .chain(F::ID_COLUMNS.iter().copied())
            .collect()
    }
    fn kid<G>(target: G) -> BelongsMorph<F, G, T> {
        BelongsMorph {
            parent: Some(target),
            _field: PhantomData,
        }
    }
}

/// A polymorphic parent: saved before the child, its kind and key written to the field's columns.
#[doc(hidden)]
#[derive(Clone)]
pub struct BelongsMorph<F, G, T> {
    parent: Option<G>,
    _field: PhantomData<fn() -> (F, T)>,
}

impl<M, F, T, G> Kid<M> for BelongsMorph<F, G, T>
where
    M: Keyed + Writable,
    F: crate::model::Morph<Model = M> + crate::model::MorphTo<T>,
    T: Keyed + Writable,
    G: Pending<T>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.parent {
            record.__settle().await?;
        }
        Ok(())
    }

    fn __repoint(&mut self, column: &str, bind: &Bind) {
        let id = F::ID_COLUMNS.contains(&column);
        if let Some(parent) = &self.parent
            && (id || column == F::TYPE_COLUMN)
            && !(id && F::ID_COLUMNS.len() == 1 && parent.__key().as_ref() == Some(bind))
        {
            self.parent = None;
        }
    }

    /// Its type column stands for the field.
    fn __forget(&mut self, name: &str) {
        if name == F::TYPE_COLUMN {
            self.parent = None;
        }
    }

    /// A polymorphic field is no relation with a name: `morph_target` reads what it holds.
    fn __holds(&self, _: &str, _: &Bind) -> bool {
        false
    }

    fn __morph_targets<'a>(
        &'a self,
        type_column: &str,
        stored: &str,
        out: &mut Vec<RawTarget<'a>>,
    ) {
        if let Some(parent) = &self.parent
            && type_column == F::TYPE_COLUMN
            && stored == <F as crate::model::MorphTo<T>>::STORED
        {
            out.push(RawTarget::of::<T>(parent));
        }
    }

    fn __morph_link(&self, type_column: &str, out: &mut Vec<(&'static str, Option<Bind>)>) {
        let Some(parent) = self
            .parent
            .as_ref()
            .filter(|_| type_column == F::TYPE_COLUMN)
        else {
            return;
        };
        out.push((
            F::TYPE_COLUMN,
            Some(Bind::Text(
                <F as crate::model::MorphTo<T>>::STORED.to_owned(),
            )),
        ));
        if let Some(record) = parent.__stored() {
            let key = <F as crate::model::MorphTo<T>>::__link(record);
            let columns = crate::expr::morph_id_columns::<F>(key);
            out.extend(columns.into_iter().map(|(name, bind)| (name, Some(bind))));
            return;
        }
        let shape = parent.__shape().unwrap_or_default();
        let link = <F as crate::model::MorphTo<T>>::LINK_COLUMN;
        let held = link.as_ref().map_or(T::KEY_COLUMNS, std::slice::from_ref);
        out.extend(F::ID_COLUMNS.iter().zip(held).map(|(to, from)| {
            let set = shape.iter().rev().find(|(name, _)| name == from);
            (*to, set.map(|(_, bind)| bind.clone()))
        }));
    }

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        _: bool,
        _: &mut Vec<(&'static str, usize)>,
    ) {
        if let Some(parent) = &self.parent {
            parent.__validate(errors);
        }
    }

    async fn __before<E: Executor>(
        &mut self,
        _: Option<&M>,
        values: &mut Vec<(&'static str, Bind)>,
        _: bool,
        db: &E,
    ) -> Result<()> {
        let Some(parent) = self.parent.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        // A stored parent is only linked: its key is read before `__persist` (which leaves a
        // stored record's changes to `autosave`).
        let link = <F as crate::model::MorphTo<T>>::__link;
        let stored = parent.__stored().map(link);
        let key = match parent.__persist(Vec::new(), MODE_NEW, false, db).await? {
            Some(saved) => Some(link(&saved)),
            None => stored,
        };
        if let Some(key) = key {
            values.push((
                F::TYPE_COLUMN,
                Bind::Text(<F as crate::model::MorphTo<T>>::STORED.to_owned()),
            ));
            values.extend(crate::expr::morph_id_columns::<F>(key));
        }
        Ok(())
    }
}

/// A `has_and_belongs_to_many` attachment: saved after the parent, then linked by a join row.
#[doc(hidden)]
#[derive(Clone)]
pub struct HabtmKid<R, G> {
    child: Option<G>,
    attached: bool,
    /// The record is already one of the owner's targets (Rails `parrots.create` then `save`): it
    /// is saved when it changed, and never linked again.
    linked: bool,
    place: std::sync::OnceLock<At>,
    _relation: PhantomData<fn() -> R>,
}

impl<R, G> HabtmKid<R, G> {
    fn at(&self) -> At {
        self.place.get().copied().unwrap_or_default()
    }

    const fn new(child: G) -> Self {
        Self {
            child: Some(child),
            attached: false,
            linked: false,
            place: std::sync::OnceLock::new(),
            _relation: PhantomData,
        }
    }

    const fn loaded(child: G) -> Self {
        Self {
            child: Some(child),
            attached: false,
            linked: true,
            place: std::sync::OnceLock::new(),
            _relation: PhantomData,
        }
    }
}

impl<M, R, G> Kid<M> for HabtmKid<R, G>
where
    M: Keyed + Writable,
    R: crate::load::Habtm + Relation<Source = M>,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.child {
            record.__settle().await?;
        }
        Ok(())
    }

    fn __sizes(&self, out: &mut Vec<Sized>) {
        if let Some(child) = &self.child {
            push_size::<R>(!child.__marked(), out);
        }
    }

    async fn __rest<E: Executor>(
        &mut self,
        owner: &M,
        db: &E,
        out: &mut Vec<(&'static str, usize, usize)>,
    ) -> Result<()> {
        match &self.child {
            Some(child) => push_rest::<R, E>(owner, child.__key(), db, out).await,
            None => Ok(()),
        }
    }

    fn __detach(&mut self, name: &str, shape: &[(&'static str, Bind)]) -> bool {
        take_matching::<R::Target, G>(&mut self.child, shape, name == R::NAME)
    }

    fn __forget(&mut self, name: &str) {
        if name == R::NAME {
            self.child = None;
        }
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        name == R::NAME && holds::<R::Target, G>(self.child.as_ref(), key)
    }

    fn __count(&self, name: &str) -> usize {
        usize::from(self.child.is_some() && name == R::NAME)
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(child), true) = (&self.child, name == R::NAME) {
            out.push(RawTarget::of::<R::Target>(child));
        }
    }

    fn __attach(&mut self) -> Result<()> {
        let Some(child) = &self.child else {
            return Ok(());
        };
        if doomed::<R, R::Target>(child) || self.linked {
            return Ok(());
        }
        self.attached = fire_adds::<R, G>(child)?;
        Ok(())
    }

    kid_after_at!();

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    ) {
        let Some(child) = &self.child else { return };
        let index = next_index::<R>(seen);
        let at = *self.place.get_or_init(|| At { index, indexed });
        check_validity::<R, R::Target, G>(child, errors, at, false);
    }

    async fn __after<E: Executor>(
        &mut self,
        record: &M,
        fresh: bool,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        let Some(child) = self.child.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        let Some(owner) = R::source_key(record) else {
            return Ok(());
        };
        let stored = child.__key();
        let before = child.__stored().cloned();
        let shape: Vec<(&'static str, Bind)> =
            child.__shape().map(<[_]>::to_vec).unwrap_or_default();
        if doomed::<R, R::Target>(&child) {
            return habtm_destroy_marked::<M, R, E>(record, &owner, stored, before, db).await;
        }
        let mode_ = owned_mode::<R>(fresh);
        if !self.linked {
            hooks!(before_add::<R>(record, member(before.as_ref(), &shape), db) unless self.attached);
        }
        let saved = match child
            .__persist(Vec::new(), mode_, skips::<R>(skip), db)
            .await
        {
            Ok(saved) => saved,
            // An invalid new record is left unsaved and unlinked, as for `Has`.
            Err(error) if leaves_invalid_unsaved::<R>(&error) => return Ok(()),
            Err(error) => return Err(nested_failure::<R>(error, self.at())),
        };
        let Some(row) = saved.or(before) else {
            return Ok(());
        };
        if self.linked {
            return Ok(());
        }
        habtm_ensure::<R, E>(&owner, row.key().to_bind(), fresh, db).await?;
        hooks!(after_add::<R>(record, Member::Stored(&row), db) unless self.attached);
        Ok(())
    }
}

/// A `has_many … through` attachment: the target is saved like a `has_many` child, then
/// one join row links it to the owner.
#[derive(Clone)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct Through<R, G> {
    child: Option<G>,
    attached: bool,
    /// Whether a join row was written here, and whether one may have gone.
    joined: bool,
    unlinked: bool,
    join: Vec<(&'static str, Bind)>,
    /// The join record counts as one of the join relation: false when another attachment has it.
    counted: bool,
    /// A new owner may have a join row by the time this one is saved.
    looks: bool,
    place: std::sync::OnceLock<At>,
    _relation: PhantomData<fn() -> R>,
}

impl<R, G> Through<R, G> {
    fn at(&self) -> At {
        self.place.get().copied().unwrap_or_default()
    }

    const fn new(child: G, join: Vec<(&'static str, Bind)>) -> Self {
        Self {
            child: Some(child),
            attached: false,
            joined: false,
            unlinked: false,
            join,
            counted: true,
            looks: false,
            place: std::sync::OnceLock::new(),
            _relation: PhantomData,
        }
    }
}

impl<M, R, G> Kid<M> for Through<R, G>
where
    M: Keyed + Writable,
    R: ThroughJoin + Relation<Source = M>,
    R::Target: Keyed + Writable,
    G: Pending<R::Target>,
{
    async fn __settle(&mut self) -> Result<()> {
        if let Some(record) = &mut self.child {
            record.__settle().await?;
        }
        let join = std::mem::take(&mut self.join);
        self.join = crate::password::settled::<R::Join, _>(join).await?;
        Ok(())
    }

    fn __sizes(&self, out: &mut Vec<Sized>) {
        if let Some(child) = &self.child {
            push_size::<R>(!child.__marked(), out);
        }
    }

    async fn __rest<E: Executor>(
        &mut self,
        owner: &M,
        db: &E,
        out: &mut Vec<(&'static str, usize, usize)>,
    ) -> Result<()> {
        match &self.child {
            Some(child) => push_rest::<R, E>(owner, child.__key(), db, out).await,
            None => Ok(()),
        }
    }

    fn __detach(&mut self, name: &str, shape: &[(&'static str, Bind)]) -> bool {
        take_matching::<R::Target, G>(
            &mut self.child,
            shape,
            name == R::NAME || name == R::JOIN_NAME,
        )
    }

    /// The target goes with its join record when that is replaced.
    fn __forget(&mut self, name: &str) {
        if name == R::NAME || name == R::JOIN_NAME {
            self.child = None;
        }
    }

    fn __links(&self, name: &str) -> bool {
        self.child.is_some() && name == R::JOIN_NAME && !is_collection::<R>()
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        name == R::NAME && holds::<R::Target, G>(self.child.as_ref(), key)
    }

    fn __moved(&self, out: &mut Vec<Moved>) {
        moved_by::<R::JoinRel>(i64::from(self.joined), out);
        if self.unlinked {
            let columns = moved_counters::<R::JoinRel>();
            out.extend(columns.into_iter().chain(R::counter()).map(Moved::Read));
        }
    }

    fn __count(&self, name: &str) -> usize {
        usize::from(
            self.child.is_some()
                && (name == R::NAME || (self.counted && name == <R as ThroughJoin>::JOIN_NAME)),
        )
    }

    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if let (Some(child), true) = (&self.child, name == R::NAME) {
            out.push(RawTarget::of::<R::Target>(child));
        } else if self.child.is_some() && self.counted && name == <R as ThroughJoin>::JOIN_NAME {
            // The join record the assignment builds, as `attached` counts it.
            out.push(RawTarget {
                stored: None,
                shape: Some(&self.join),
                key: None,
                marked: false,
                updates: false,
            });
        }
    }

    fn __attach(&mut self) -> Result<()> {
        let Some(child) = &self.child else {
            return Ok(());
        };
        if doomed::<R, R::Target>(child) {
            return Ok(());
        }
        self.attached = fire_adds::<R, G>(child)?;
        // The add callbacks of the join association run at the write: a join row names its target
        // by key, and a new target has none before.
        Ok(())
    }

    kid_after_at!();

    fn __validate(
        &self,
        errors: &mut ValidationErrors,
        indexed: bool,
        seen: &mut Vec<(&'static str, usize)>,
    ) {
        let Some(child) = &self.child else { return };
        let index = next_index::<R>(seen);
        let at = *self.place.get_or_init(|| At { index, indexed });
        check_validity::<R, R::Target, G>(child, errors, at, false);
        if validates::<R>()
            && !doomed::<R, R::Target>(child)
            && validate_new_rules::<R::Join>(&self.join).is_err()
        {
            // The join record is invalid: Rails files `is invalid` under the join association.
            errors.push_named(<R as ThroughJoin>::JOIN_NAME, ErrorKind::Invalid);
        }
    }

    async fn __after<E: Executor>(
        &mut self,
        record: &M,
        fresh: bool,
        skip: bool,
        db: &E,
    ) -> Result<()> {
        let Some(child) = self.child.take().filter(|c| !c.__gone()) else {
            return Ok(());
        };
        let Some(owner) = R::source_key(record) else {
            return Ok(());
        };
        let before = child.__stored().cloned();
        let shape: Vec<(&'static str, Bind)> =
            child.__shape().map(<[_]>::to_vec).unwrap_or_default();
        if doomed::<R, R::Target>(&child) {
            self.unlinked = true;
            return through_destroy_marked::<M, R, E>(record, &owner, before, db).await;
        }
        hooks!(before_add::<R>(record, member(before.as_ref(), &shape), db) unless self.attached);
        let saved = match child
            .__persist(Vec::new(), owned_mode::<R>(fresh), skips::<R>(skip), db)
            .await
        {
            Ok(saved) => saved,
            Err(error) if leaves_invalid_unsaved::<R>(&error) => return Ok(()),
            Err(error) => return Err(nested_failure::<R>(error, self.at())),
        };
        let Some(target) = saved.or(before) else {
            return Ok(());
        };
        let join = std::mem::take(&mut self.join);
        if !is_collection::<R>() {
            // One join row: the one the owner has takes the target (Rails `create_through_record`).
            let looks = !fresh || self.looks;
            self.joined = join_one::<R, E>(record, &owner, &target, join, looks, db).await?;
            return Ok(());
        }
        // A new owner has no join rows: nothing is read.
        if !fresh && join_exists::<R, E>(&owner, &target, db).await? {
            return Ok(());
        }
        join_insert::<R, E>(record, &owner, &target, join, db).await?;
        self.joined = true;
        hooks!(after_add::<R>(record, Member::Stored(&target), db) unless self.attached);
        Ok(())
    }
}

/// A collection set from keys, after the parent is written.
#[doc(hidden)]
#[derive(Clone)]
pub struct SetIds<R: Relation>
where
    R::Target: Keyed,
{
    ids: Option<Vec<<R::Target as Keyed>::Key>>,
    _relation: PhantomData<fn() -> R>,
}

impl<M, R> Kid<M> for SetIds<R>
where
    M: Keyed + Writable,
    R: Assoc<Source = M>,
    R::Target: Keyed,
    for<'a> R::Proxy<'a>: CollectionIds<R>,
{
    /// The keys are all the owner will have, so what is stored does not count.
    fn __sizes(&self, out: &mut Vec<Sized>) {
        if let Some(ids) = &self.ids {
            let once: std::collections::HashSet<_> = ids.iter().collect();
            for _ in &once {
                push_size::<R>(true, out);
            }
            if once.is_empty() {
                push_size::<R>(false, out);
            }
        }
    }

    async fn __rest<E: Executor>(
        &mut self,
        owner: &M,
        db: &E,
        out: &mut Vec<(&'static str, usize, usize)>,
    ) -> Result<()> {
        if self.ids.is_some()
            && is_sized::<R>()
            && let Some(total) = super::stored_children::<R, E>(owner, db).await?
        {
            out.push((R::NAME, total, total));
        }
        Ok(())
    }

    fn __count(&self, name: &str) -> usize {
        if name == R::NAME {
            self.ids.as_ref().map_or(0, Vec::len)
        } else {
            0
        }
    }

    /// Only the keys are known: each is a stored target with no values to read.
    fn __targets<'a>(&'a self, name: &str, out: &mut Vec<RawTarget<'a>>) {
        if name == R::NAME {
            for _ in self.ids.iter().flatten() {
                out.push(RawTarget {
                    stored: None,
                    shape: None,
                    key: None,
                    marked: false,
                    updates: false,
                });
            }
        }
    }

    fn __ids(&self, name: &str, out: &mut Vec<Bind>) -> bool {
        let named = name == R::NAME && self.ids.is_some();
        if named {
            out.extend(self.ids.iter().flatten().map(SqlType::to_bind));
        }
        named
    }

    fn __forget(&mut self, name: &str) {
        if name == R::NAME {
            self.ids = None;
        }
    }

    fn __holds(&self, name: &str, key: &Bind) -> bool {
        name == R::NAME && self.ids.iter().flatten().any(|id| id.to_bind() == *key)
    }

    kid_after_at!();

    fn __moved(&self, out: &mut Vec<Moved>) {
        out.extend(
            <R::Source as Model>::counter_cache_columns()
                .into_iter()
                .map(Moved::Read),
        );
    }

    fn __validate(&self, _: &mut ValidationErrors, _: bool, _: &mut Vec<(&'static str, usize)>) {}

    async fn __after<E: Executor>(
        &mut self,
        record: &M,
        fresh: bool,
        _: bool,
        db: &E,
    ) -> Result<()> {
        let Some(ids) = self.ids.take() else {
            return Ok(());
        };
        R::__proxy(record)
            .__set_ids(ids, fresh, db)
            .await
            .map(|_| ())
    }
}

/// A child's own failure, as the child filed it (Rails `NestedError#inner_error`).
#[derive(Clone, Copy, Debug)]
pub struct InnerError<'a> {
    /// The child's column (`pitch`, `base`).
    pub attribute: &'a str,
    /// What broke.
    pub kind: &'a ErrorKind,
    /// The message.
    pub message: &'a str,
}

/// A child's failure seen from its owner (Rails `ActiveRecord::Associations::NestedError`).
pub struct NestedError<'a, R: Relation> {
    owner: &'a R::Source,
    attribute: &'a str,
    index: Option<usize>,
    inner: InnerError<'a>,
    _relation: std::marker::PhantomData<R>,
}

impl<'a, R: Relation> NestedError<'a, R> {
    /// The class Rails answers for this object.
    #[must_use]
    pub const fn class_name(&self) -> &'static str {
        "ActiveRecord::Associations::NestedError"
    }

    /// The owner the failure is about (Rails `error.base`).
    #[must_use]
    pub const fn base(&self) -> &'a R::Source {
        self.owner
    }

    /// The name the owner files it under: `tuning_pegs[1].pitch`, or `pet.name`.
    #[must_use]
    pub const fn attribute(&self) -> &'a str {
        self.attribute
    }

    /// The position among the relation's children when the errors are indexed.
    #[must_use]
    pub const fn index(&self) -> Option<usize> {
        self.index
    }

    /// What broke (Rails `error.type`).
    #[must_use]
    pub const fn kind(&self) -> &'a ErrorKind {
        self.inner.kind
    }

    /// The message.
    #[must_use]
    pub const fn message(&self) -> &'a str {
        self.inner.message
    }

    /// The child's own failure.
    #[must_use]
    pub const fn inner_error(&self) -> InnerError<'a> {
        self.inner
    }
}

/// A [`Graph`] of `M` with the link `A` prepended to its chain `K`.
pub type Linked<M, A, K> = Graph<M, (A, K)>;

impl<M: Keyed + Writable, K> Graph<M, K> {
    /// The stored owner the graph updates (`None` for a new record).
    pub(super) const fn __owner(&self) -> Option<&M> {
        match &self.root {
            Root::Existing(changes) => changes.__record(),
            Root::New(_) => None,
        }
    }
}
