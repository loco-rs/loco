//! Callback chains: several callbacks per point, in Rails' order.
//!
//! A model that declares `#[model(callbacks)]` may also register a chain from
//! [`Callbacks::callbacks`](crate::model::Callbacks::callbacks). Every point takes any number of
//! callbacks; they run in the order they were registered, and so do `after_commit` /
//! `after_rollback` (Rails 8.1's `run_after_transaction_callbacks_in_order_defined`, true in a new
//! app: `ConnectOptions::run_after_transaction_callbacks_in_order_defined(false)` or
//! [`Chain::commit_in_reverse_order`] restore `ActiveRecord`'s own reverse order). A callback halts the write by returning `Err` (`Error::aborted` is
//! Rails' `throw :abort`); no later callback runs and no statement is sent.
//!
//! The order of one save, as in Rails: `before_validation`, the rules and `validate`
//! callbacks, `after_validation`; then `before_save`, `around_save` (before the yield),
//! `before_create` / `before_update`, `around_create` / `around_update`, the statement,
//! the around callbacks' after halves (innermost first), `after_create` / `after_update`,
//! the `around_save` after half, `after_save`; then, once the transaction commits,
//! `after_commit`. A destroy is `before_destroy`, `around_destroy`, the statement,
//! `after_destroy`.
//!
//! An `around_*` callback is the Rails `yield` split in two: it runs its before half and
//! returns the closure that is the after half.

use std::future::Future;

use super::assoc::Owns;
use super::graph::{Has, IntoChild, Kid, NewValues};
use super::Writable;
use crate::error::{Error, Op, Result, ValidationErrors};
use crate::exec::{Executor, Savepoint, Transaction, TxRef};
use crate::load::{Many, OptionalOne};
use crate::model::Keyed;
use crate::model::{Draft, Model};
use crate::validate::ValidationContexts;

/// A `before_save` / `before_create` callback that may build children.
#[doc(hidden)]
pub type BeforeKids<M> =
    Box<dyn Fn(&mut Draft<'_, M>, &mut Pending<M>) -> Result<()> + Send + Sync>;
/// A callback that may read and change what a write sets.
pub type Before<M> = Box<dyn Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync>;
/// A callback that sees the stored row.
pub type After<M> = Box<dyn Fn(&M) -> Result<()> + Send + Sync>;
/// An `after_create` / `after_update` / `after_save` callback: the stored row and what the write changed.
pub(crate) type AfterWrite<M> = Box<dyn Fn(&M, &SavedChanges<'_, M>) -> Result<()> + Send + Sync>;

/// What the last write changed (Rails `saved_changes`, `saved_change_to_<attr>?`,
/// `attribute_before_last_save`), read in `after_create` / `after_update` / `after_save`.
/// A create compares every column with NULL (Rails' attributes before the first save are nil);
/// an update compares the stored row before the write with the row after it.
pub struct SavedChanges<'a, M: Model> {
    before: Option<&'a [crate::types::Bind]>,
    after: Vec<crate::types::Bind>,
    _model: std::marker::PhantomData<fn() -> M>,
}

impl<'a, M: Model> SavedChanges<'a, M> {
    fn new(before: Option<&'a [crate::types::Bind]>, after: Vec<crate::types::Bind>) -> Self {
        Self {
            before,
            after,
            _model: std::marker::PhantomData,
        }
    }

    fn at(column: &str) -> Option<usize> {
        crate::model::column_index(M::COLUMNS, column)
    }

    fn was(&self, at: usize) -> Option<crate::types::Bind> {
        match self.before {
            Some(before) => before.get(at).cloned(),
            None => Some(crate::types::Bind::Null(M::COLUMNS[at].logical)),
        }
    }

    fn differs(&self, at: usize) -> bool {
        let now = self.after.get(at);
        match (self.was(at), now) {
            (Some(was), Some(now)) => {
                let null = |b: &crate::types::Bind| matches!(b, crate::types::Bind::Null(_));
                if null(&was) && null(now) {
                    false
                } else {
                    &was != now
                }
            }
            _ => false,
        }
    }

    /// Whether the write is a create (every set column is a change from nil).
    #[must_use]
    pub const fn created(&self) -> bool {
        self.before.is_none()
    }

    /// Rails `saved_change_to_<attr>?`: the last write changed the column.
    #[must_use]
    pub fn changed<C: crate::model::Column<Model = M>>(&self, _column: C) -> bool {
        Self::at(C::NAME).is_some_and(|at| self.differs(at))
    }

    /// Rails `saved_change_to_<attr>`: the value before and after, when the write changed it.
    #[must_use]
    pub fn change<C: crate::model::Column<Model = M>>(
        &self,
        _column: C,
    ) -> Option<(Option<C::Type>, Option<C::Type>)> {
        let at = Self::at(C::NAME)?;
        if !self.differs(at) {
            return None;
        }
        let decode = |b: Option<crate::types::Bind>| {
            b.and_then(|b| <C::Type as crate::types::SqlType>::from_bind(&b))
        };
        Some((decode(self.was(at)), decode(self.after.get(at).cloned())))
    }

    /// Rails `attribute_before_last_save`: the value the column held before the write.
    #[must_use]
    pub fn before<C: crate::model::Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        let at = Self::at(C::NAME)?;
        self.was(at)
            .and_then(|b| <C::Type as crate::types::SqlType>::from_bind(&b))
    }

    /// Rails `saved_changes.keys`: the columns the write changed, in column order.
    #[must_use]
    pub fn columns(&self) -> Vec<&'static str> {
        (0..M::COLUMNS.len())
            .filter(|&at| self.differs(at))
            .map(|at| M::COLUMNS[at].name)
            .collect()
    }

    /// Rails `saved_changes?`: the write changed anything.
    #[must_use]
    pub fn any(&self) -> bool {
        (0..M::COLUMNS.len()).any(|at| self.differs(at))
    }
}
/// A callback of a row loaded through a relation: the relation's type and the callback, which gets
/// the row and the owner it was loaded through.
#[doc(hidden)]
pub type Through<M> = (
    std::any::TypeId,
    Box<dyn Fn(&M, &dyn std::any::Any) + Send + Sync>,
);
/// A callback that sees a row loaded by a query (it cannot fail the load).
#[doc(hidden)]
pub type Fetched<M> = Box<dyn Fn(&M) + Send + Sync>;
/// `after_initialize`: `None` for a new record, the row for a loaded one.
#[doc(hidden)]
pub type Initialized<M> = Box<dyn Fn(Option<&M>) + Send + Sync>;
/// `after_initialize` for a record an association builds: it sees the values the owner set
/// (the foreign key included), as Rails' `car.build_bulb` does.
pub type Built<M> = Box<dyn for<'a> Fn(NewValues<'a, M>) + Send + Sync>;
/// A `validate` callback: it adds to the errors.
#[doc(hidden)]
pub type Check<M> = Box<dyn Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync>;
/// The after half of an `around_*` callback.
#[doc(hidden)]
pub type Finish<M> = Box<dyn FnOnce(Option<&M>) -> Result<()> + Send>;

/// Keep an around's after half where `keep` puts it; `true` when the callback did not yield.
fn enter<M: Model>(began: Result<Yield<M>>, keep: impl FnOnce(Finish<M>)) -> Result<bool> {
    match began? {
        Yield::Run(finish) => {
            keep(finish);
            Ok(false)
        }
        Yield::Skip(finish) => {
            keep(finish);
            Ok(true)
        }
    }
}

/// How far a `Yield::Skip` reached: an `around_save` leaves out the whole write, an `around_create|update` only
/// what is inside it (the `after_create|update` callbacks still run).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Skipped {
    Save,
    Write,
}

/// What an around callback's before half decides (`around_*_or_skip`): `Run` yields to the rest of the chain, and
/// its after half runs when that is done; `Skip` does not yield, as Rails' `around_save { |_, blk| blk.call unless x }`
/// does: the rest of the chain and the statement are left out and nothing is written, but it is not a halt: the after
/// halves and the `after_*` callbacks still run on the stored row. A create has no record yet, so it runs the after
/// halves (with `None`) and ends as a halt.
pub enum Yield<M> {
    /// Go on; the after half runs once the write is done.
    Run(Finish<M>),
    /// Do not yield; the after half still runs, with no row.
    Skip(Finish<M>),
}
/// An `around_save` / `around_create` / `around_update` callback.
#[doc(hidden)]
pub type AroundWrite<M> = Box<dyn Fn(&mut Draft<'_, M>) -> Result<Yield<M>> + Send + Sync>;
/// A `before_destroy` callback.
/// It also gets whether the row is destroyed by an owner's `dependent: :destroy`.
#[doc(hidden)]
pub type Gate<M> = Box<dyn Fn(&M, bool) -> Result<()> + Send + Sync>;
/// An `around_destroy` callback.
#[doc(hidden)]
pub type AroundDestroy<M> = Box<dyn Fn(&M) -> Result<Yield<M>> + Send + Sync>;
/// An `after_commit` / `after_rollback` callback.
#[doc(hidden)]
pub type Settled<M> = Box<dyn Fn(&M, Op) -> Result<()> + Send + Sync>;

/// One callback of a chain, by its index in the chain's list for that kind. Rails keeps `before_*`,
/// `around_*` and `after_*` of one event in one list: a callback runs where it stands in it (`before`s
/// front to back, an `around` nests the rest, `after`s back to front), `prepend: true` puts one first and
/// every `after_*` is registered with `prepend: true`. `Chain` keeps that list per event as `Step`s.
#[derive(Clone, Copy)]
enum Step {
    Before(usize),
    Kids(usize),
    Around(usize),
    After(usize),
    /// Where `dependents()` stood: the `dependent` cascades run here.
    Dependents,
}

/// Declares [`Chain`] and its `Default` (every field starts empty) from one list of fields.
macro_rules! chain {
    ($($(#[$meta:meta])* $field:ident: $ty:ty,)+) => {
        /// The callbacks of one model, built once by [`Callbacks::callbacks`](crate::model::Callbacks::callbacks).
        pub struct Chain<M: Model> {
            $($(#[$meta])* $field: $ty,)+
        }

        impl<M: Model> Default for Chain<M> {
            fn default() -> Self {
                Self { $($field: Default::default(),)+ }
            }
        }
    };
}

chain! {
    after_initialize: Vec<Initialized<M>>,
    after_build: Vec<Built<M>>,
    after_find: Vec<Fetched<M>>,
    after_find_through: Vec<Through<M>>,
    after_initialize_through: Vec<Through<M>>,
    before_validation: Vec<(When, Before<M>)>,
    validate: Vec<(When, Check<M>)>,
    after_validation: Vec<(When, Before<M>)>,
    before_save: Vec<Before<M>>,
    before_save_kids: Vec<BeforeKids<M>>,
    before_create_kids: Vec<BeforeKids<M>>,
    around_save: Vec<AroundWrite<M>>,
    before_create: Vec<Before<M>>,
    around_create: Vec<AroundWrite<M>>,
    after_create: Vec<AfterWrite<M>>,
    before_update: Vec<Before<M>>,
    around_update: Vec<AroundWrite<M>>,
    after_update: Vec<AfterWrite<M>>,
    after_save: Vec<AfterWrite<M>>,
    after_touch: Vec<After<M>>,
    before_destroy: Vec<Gate<M>>,
    around_destroy: Vec<AroundDestroy<M>>,
    after_destroy: Vec<After<M>>,
    before_commit: Vec<(Vec<Op>, Settled<M>)>,
    after_commit: Vec<(Vec<Op>, Settled<M>)>,
    after_rollback: Vec<(Vec<Op>, Settled<M>)>,
    commit_in_order: Option<bool>,
    /// Names of callbacks (`Chain::name`): `(point, index in that point's list, name)`.
    names: Vec<(&'static str, usize, &'static str)>,
    /// Callbacks a subtype took from its base (`Chain::inherit`): `(point, name, switch)`;
    /// `skip_callback` turns the switch off.
    inherited: Vec<(
        &'static str,
        Option<&'static str>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    )>,
    /// `before_destroy` callbacks run before the `dependent` cascade (see
    /// [`Chain::destroy_hooks_before_dependents`]).
    hooks_before_dependents: bool,
    /// Where `autosave(relation)` was written: the number of callbacks registered before it.
    marks_create: Vec<(usize, &'static str)>,
    marks_update: Vec<(usize, &'static str)>,
    save_order: Vec<Step>,
    create_order: Vec<Step>,
    update_order: Vec<Step>,
    destroy_order: Vec<Step>,
}

mod inherit;
pub use inherit::Point;

/// What a write's after callbacks hand control to at an `autosave(relation)` marker: the
/// attached records of that relation (a graph's kids), saved in the write's transaction.
#[doc(hidden)]
pub trait Interleaved<M: Model>: Send {
    /// Save the attached records of `relation`, if any are still pending.
    fn __at<E: Executor>(
        &mut self,
        relation: &'static str,
        record: &M,
        db: &E,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// A write with no graph attached.
#[doc(hidden)]
pub struct NoKids;

impl<M: Model> Interleaved<M> for NoKids {
    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    async fn __at<E: Executor>(&mut self, _: &'static str, _: &M, _: &E) -> Result<()> {
        Ok(())
    }
}

impl<M: Model, K: Interleaved<M>> Interleaved<M> for &mut K {
    async fn __at<E: Executor>(
        &mut self,
        relation: &'static str,
        record: &M,
        db: &E,
    ) -> Result<()> {
        (**self).__at(relation, record, db).await
    }
}

macro_rules! register {
    ($($(#[$doc:meta])* $name:ident: $field:ident, $ty:ty;)+) => {$(
        $(#[$doc])*
        pub fn $name(
            &mut self,
            callback: impl Fn($ty) -> Result<()> + Send + Sync + 'static,
        ) -> &mut Self {
            self.$field.push(Box::new(callback));
            self
        }
    )+};
}

impl<M: Model> Chain<M> {
    /// An empty chain.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the autosave of a `has_one` / `has_many` runs among the callbacks.
    ///
    /// Rails registers it as an `after_create` / `after_update` callback at the position the
    /// association is declared, so a callback registered before this call sees the attached
    /// records unsaved and one registered after it sees them saved. A [`Graph`](crate::Graph)
    /// save honours the position; a relation with no marker is saved after the whole chain.
    pub fn autosave<R: crate::load::Relation<Source = M>>(&mut self, _relation: R) -> &mut Self {
        self.marks_create.push((self.after_create.len(), R::NAME));
        self.marks_update.push((self.after_update.len(), R::NAME));
        self
    }

    /// Where the `dependent` cascades of the relations run among the `before_destroy` callbacks.
    ///
    /// Rails registers `has_many :tasks, dependent: :destroy` as a `before_destroy` callback at the
    /// position the association is declared: a `before_destroy` registered before this call runs
    /// before the dependents are destroyed, one registered after it runs after them. Without the
    /// marker the cascade runs before every `before_destroy` callback.
    pub fn dependents(&mut self) -> &mut Self {
        self.destroy_order.push(Step::Dependents);
        self
    }

    /// `before_*(prepend: true)`, `around_*(prepend: true)` and `validate(prepend: true)`: what `register` adds
    /// goes in front of everything registered so far, in the order it is written inside `register`
    /// (two `prepend: true` statements in Rails put the later one first; call `prepend` twice for that).
    ///
    /// The `after_*` callbacks keep their registration order: Rails forces `prepend: true` on every
    /// `after_*` model callback (`ActiveModel::Callbacks#_define_after_model_callback`), so its own `prepend`
    /// option changes nothing there, and `after_commit_prepend` is the one that moves.
    pub fn prepend(&mut self, register: impl FnOnce(&mut Self)) -> &mut Self {
        let mut front = Self::new();
        register(&mut front);
        // Each event with an order list: append the vectors (so no index of `self` moves) and put the
        // front's steps, shifted past `self`'s callbacks, ahead of `self`'s.
        // `Kids` is its own vector: shifted by the matching length.
        let kids_save = self.before_save_kids.len();
        let kids_create = self.before_create_kids.len();
        self.before_save_kids.append(&mut front.before_save_kids);
        self.before_create_kids
            .append(&mut front.before_create_kids);
        let shifted = |steps: &[Step], by: [usize; 3], kids: usize| -> Vec<Step> {
            steps
                .iter()
                .map(|step| match *step {
                    Step::Before(i) => Step::Before(i + by[0]),
                    Step::Around(i) => Step::Around(i + by[1]),
                    Step::After(i) => Step::After(i + by[2]),
                    Step::Kids(i) => Step::Kids(i + kids),
                    Step::Dependents => Step::Dependents,
                })
                .collect()
        };
        let mut save = shifted(
            &front.save_order,
            [
                self.before_save.len(),
                self.around_save.len(),
                self.after_save.len(),
            ],
            kids_save,
        );
        self.before_save.append(&mut front.before_save);
        self.around_save.append(&mut front.around_save);
        self.after_save.append(&mut front.after_save);
        save.append(&mut self.save_order);
        self.save_order = save;
        let mut create = shifted(
            &front.create_order,
            [self.before_create.len(), self.around_create.len(), 0],
            kids_create,
        );
        self.before_create.append(&mut front.before_create);
        self.around_create.append(&mut front.around_create);
        create.append(&mut self.create_order);
        self.create_order = create;
        let mut update = shifted(
            &front.update_order,
            [self.before_update.len(), self.around_update.len(), 0],
            0,
        );
        self.before_update.append(&mut front.before_update);
        self.around_update.append(&mut front.around_update);
        update.append(&mut self.update_order);
        self.update_order = update;
        let mut destroy = shifted(
            &front.destroy_order,
            [
                self.before_destroy.len(),
                self.around_destroy.len(),
                self.after_destroy.len(),
            ],
            0,
        );
        self.before_destroy.append(&mut front.before_destroy);
        self.around_destroy.append(&mut front.around_destroy);
        self.after_destroy.append(&mut front.after_destroy);
        destroy.append(&mut self.destroy_order);
        self.destroy_order = destroy;
        // Validations and the rest keep one vector: the front's go first.
        macro_rules! splice {
            ($($field:ident),+) => {$(
                front.$field.append(&mut self.$field);
                self.$field = std::mem::take(&mut front.$field);
            )+};
        }
        splice!(before_validation, validate);
        macro_rules! follow {
            ($($field:ident),+) => {$(
                self.$field.append(&mut front.$field);
            )+};
        }
        follow!(
            after_initialize,
            after_build,
            after_find,
            after_find_through,
            after_initialize_through,
            after_validation,
            after_create,
            after_update,
            after_touch,
            before_commit,
            after_commit,
            after_rollback
        );
        self
    }

    /// `after_initialize`: after a record is built (`None`) and after a row is loaded.
    pub fn after_initialize(
        &mut self,
        callback: impl Fn(Option<&M>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_initialize.push(Box::new(callback));
        self
    }

    /// `after_initialize` of a record an association builds (`car.build_bulb`,
    /// `car.create_bulb`): it runs once the owner's key is set, and reads it from the values.
    pub fn after_build(
        &mut self,
        callback: impl for<'a> Fn(NewValues<'a, M>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_build.push(Box::new(callback));
        self
    }

    /// `after_find`: after a query loaded a row, before `after_initialize`.
    pub fn after_find(&mut self, callback: impl Fn(&M) + Send + Sync + 'static) -> &mut Self {
        self.after_find.push(Box::new(callback));
        self
    }

    /// `after_find` of a row loaded through `inverse`'s owner (Rails sets the inverse instance
    /// before `after_find` runs, so the callback may read it): `callback` gets the row and its
    /// owner, once the inverse slot holds it. It runs for a lazy read of the owner's relation, a
    /// preload and an eager load, and not for a row loaded any other way.
    pub fn after_find_with<I: crate::load::Relation<Source = M>>(
        &mut self,
        _inverse: I,
        callback: impl Fn(&M, &I::Target) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_find_through
            .push((std::any::TypeId::of::<I>(), through::<M, I>(callback)));
        self
    }

    /// `after_initialize` of a row loaded through `inverse`'s owner; see
    /// [`after_find_with`](Self::after_find_with).
    pub fn after_initialize_with<I: crate::load::Relation<Source = M>>(
        &mut self,
        _inverse: I,
        callback: impl Fn(&M, &I::Target) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_initialize_through
            .push((std::any::TypeId::of::<I>(), through::<M, I>(callback)));
        self
    }

    /// `before_validation`, for every write.
    pub fn before_validation(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_validation
            .push((When::ALWAYS, Box::new(callback)));
        self
    }

    /// `before_validation(on: ..)`: only in these contexts. `Op::Create` and `Op::Update` are the
    /// write's own; `PostContext::Publish` is one the model names, and `[a, b]` is either.
    pub fn before_validation_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_validation
            .push((When::on(contexts), Box::new(callback)));
        self
    }

    /// `before_validation(except_on: ..)`: in every context but these.
    pub fn before_validation_except_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_validation
            .push((When::except_on(contexts), Box::new(callback)));
        self
    }

    /// `validate { .. }`: add errors after the declared rules.
    pub fn validate(
        &mut self,
        callback: impl Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync + 'static,
    ) -> &mut Self {
        self.validate.push((When::ALWAYS, Box::new(callback)));
        self
    }

    /// `validate(on: ..)`, with the contexts of [`before_validation_on`](Self::before_validation_on).
    pub fn validate_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync + 'static,
    ) -> &mut Self {
        self.validate.push((When::on(contexts), Box::new(callback)));
        self
    }

    /// `validate(except_on: ..)`: in every context but these.
    pub fn validate_except_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync + 'static,
    ) -> &mut Self {
        self.validate
            .push((When::except_on(contexts), Box::new(callback)));
        self
    }

    /// `after_validation`, for every write.
    pub fn after_validation(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_validation
            .push((When::ALWAYS, Box::new(callback)));
        self
    }

    /// `after_validation(on: ..)`, with the contexts of [`before_validation_on`](Self::before_validation_on).
    pub fn after_validation_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_validation
            .push((When::on(contexts), Box::new(callback)));
        self
    }

    /// `after_validation(except_on: ..)`: in every context but these.
    pub fn after_validation_except_on(
        &mut self,
        contexts: impl ValidationContexts,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_validation
            .push((When::except_on(contexts), Box::new(callback)));
        self
    }

    /// `before_save` that builds children: a create and an update. The callback gets the
    /// draft and a [`Pending`] handle; what it builds is inserted by the relation's
    /// `autosave` marker (or after the `after_*` callbacks when the relation has none), in
    /// the write's transaction. A failing child takes the parent back out.
    pub fn before_save_with_children(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>, &mut Pending<M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_save_kids.push(Box::new(callback));
        self.save_order
            .push(Step::Kids(self.before_save_kids.len() - 1));
        self
    }

    /// [`before_save_with_children`](Self::before_save_with_children) for a create only
    /// (Rails `before_create { |d| d.audit_logs.build .. }`).
    pub fn before_create_with_children(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>, &mut Pending<M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_create_kids.push(Box::new(callback));
        self.create_order
            .push(Step::Kids(self.before_create_kids.len() - 1));
        self
    }

    /// `before_save`: a create and an update, before `before_create` / `before_update`.
    pub fn before_save(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_save.push(Box::new(callback));
        self.save_order
            .push(Step::Before(self.before_save.len() - 1));
        self
    }

    /// `before_create`.
    pub fn before_create(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_create.push(Box::new(callback));
        self.create_order
            .push(Step::Before(self.before_create.len() - 1));
        self
    }

    /// `before_update`.
    pub fn before_update(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_update.push(Box::new(callback));
        self.update_order
            .push(Step::Before(self.before_update.len() - 1));
        self
    }

    /// `after_save`: after `after_create` / `after_update`. Registered at the front of the save list, as
    /// Rails does for every `after_*` (they still run in the order they were written).
    pub fn after_save(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_save_changes(move |row, _| callback(row))
    }

    /// `after_destroy`: the row that was deleted.
    pub fn after_destroy(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_destroy.push(Box::new(callback));
        self.destroy_order
            .insert(0, Step::After(self.after_destroy.len() - 1));
        self
    }

    register! {
        /// `after_touch`: after `touch` wrote the timestamps.
        after_touch: after_touch, &M;
    }

    /// `after_create`: the row as stored.
    pub fn after_create(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_create_changes(move |row, _| callback(row))
    }

    /// `after_update`.
    pub fn after_update(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_update_changes(move |row, _| callback(row))
    }

    /// `after_create` that reads what the write changed (Rails `saved_change_to_<attr>?`).
    pub fn after_create_changes(
        &mut self,
        callback: impl Fn(&M, &SavedChanges<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_create.push(Box::new(callback));
        self
    }

    /// `after_update` that reads what the write changed.
    pub fn after_update_changes(
        &mut self,
        callback: impl Fn(&M, &SavedChanges<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_update.push(Box::new(callback));
        self
    }

    /// `after_save` that reads what the write changed (`after_save { .. if saved_change_to_qty? }`).
    pub fn after_save_changes(
        &mut self,
        callback: impl Fn(&M, &SavedChanges<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_save.push(Box::new(callback));
        self.save_order
            .insert(0, Step::After(self.after_save.len() - 1));
        self
    }

    /// Run the `before_destroy` callbacks before the `dependent` cascade. The default is Rails'
    /// with the associations declared first: `dependent: :destroy` children go first, then the
    /// owner's own `before_destroy` callbacks run (a callback that halts takes them back). Rails
    /// `before_destroy ..., prepend: true` (or a callback declared above the association) is this.
    pub const fn destroy_hooks_before_dependents(&mut self) -> &mut Self {
        self.hooks_before_dependents = true;
        self
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn hooks_before_dependents(&self) -> bool {
        self.hooks_before_dependents
    }

    /// `before_destroy`.
    pub fn before_destroy(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_destroy_by(move |row, _| callback(row))
    }

    /// `before_destroy` that also learns `destroyed_by_association`: `true` when the row is
    /// destroyed by an owner's `dependent: :destroy` (owner delete cascade, `has_one/has_many`
    /// replace or clear), `false` for a destroy called directly. A hook has no record handle,
    /// so the answer is an argument, not ambient state.
    pub fn before_destroy_by(
        &mut self,
        callback: impl Fn(&M, bool) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_destroy.push(Box::new(callback));
        self.destroy_order
            .push(Step::Before(self.before_destroy.len() - 1));
        self
    }

    /// `around_save`: run the before half, return the after half.
    pub fn around_save(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_save_or_skip(move |draft| callback(draft).map(Yield::Run))
    }

    /// `around_create`.
    pub fn around_create(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_create_or_skip(move |draft| callback(draft).map(Yield::Run))
    }

    /// `around_update`.
    pub fn around_update(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_update_or_skip(move |draft| callback(draft).map(Yield::Run))
    }

    /// `around_destroy`.
    pub fn around_destroy(
        &mut self,
        callback: impl Fn(&M) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_destroy_or_skip(move |row| callback(row).map(Yield::Run))
    }

    /// `around_save` that may not yield ([`Yield::Skip`]).
    pub fn around_save_or_skip(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Yield<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_save.push(Box::new(callback));
        self.save_order
            .push(Step::Around(self.around_save.len() - 1));
        self
    }

    /// `around_create` that may not yield ([`Yield::Skip`]).
    pub fn around_create_or_skip(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Yield<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_create.push(Box::new(callback));
        self.create_order
            .push(Step::Around(self.around_create.len() - 1));
        self
    }

    /// `around_update` that may not yield ([`Yield::Skip`]).
    pub fn around_update_or_skip(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Yield<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_update.push(Box::new(callback));
        self.update_order
            .push(Step::Around(self.around_update.len() - 1));
        self
    }

    /// `around_destroy` that may not yield ([`Yield::Skip`]): the row stays and the destroy is
    /// `NotDestroyed`.
    pub fn around_destroy_or_skip(
        &mut self,
        callback: impl Fn(&M) -> Result<Yield<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_destroy.push(Box::new(callback));
        self.destroy_order
            .push(Step::Around(self.around_destroy.len() - 1));
        self
    }

    /// `before_commit`: just before the transaction's `COMMIT`, in registration order.
    pub fn before_commit(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.try_before_commit(unit(callback))
    }

    /// `before_commit` that may raise: an `Err` rolls the transaction back and is the
    /// error of the write (or of the transaction block) that was committing.
    pub fn try_before_commit(
        &mut self,
        callback: impl Fn(&M, Op) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_commit.push((Vec::new(), Box::new(callback)));
        self
    }

    /// `before_commit(on: [..])`.
    pub fn before_commit_on(
        &mut self,
        on: &[Op],
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_commit
            .push((on.to_vec(), Box::new(unit(callback))));
        self
    }

    /// `after_commit`, for every write: in the order written (the pool's
    /// `run_after_transaction_callbacks_in_order_defined`, default true).
    pub fn after_commit(&mut self, callback: impl Fn(&M, Op) + Send + Sync + 'static) -> &mut Self {
        self.try_after_commit(unit(callback))
    }

    /// `after_commit` that may raise: the transaction has committed, and the error is the
    /// error of the write or block that committed it. The callbacks after it do not run
    /// (Rails: the exception unwinds the chain).
    pub fn try_after_commit(
        &mut self,
        callback: impl Fn(&M, Op) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_commit.push((Vec::new(), Box::new(callback)));
        self
    }

    /// `after_commit(on: [..])` (`on: :destroy` is `Op::Delete`; `after_save_commit` is
    /// `[Op::Create, Op::Update]`).
    pub fn after_commit_on(
        &mut self,
        on: &[Op],
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_commit
            .push((on.to_vec(), Box::new(unit(callback))));
        self
    }

    /// `after_commit(prepend: true)`: first in the list, ahead of everything registered so far.
    pub fn after_commit_prepend(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_commit
            .insert(0, (Vec::new(), Box::new(unit(callback))));
        self
    }

    /// `after_rollback`, for every write.
    pub fn after_rollback(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.try_after_rollback(unit(callback))
    }

    /// `after_rollback` that may raise: every callback still runs, and the first error is
    /// the error of the block that rolled back (a block's own error wins over it).
    pub fn try_after_rollback(
        &mut self,
        callback: impl Fn(&M, Op) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_rollback.push((Vec::new(), Box::new(callback)));
        self
    }

    /// `after_rollback(on: [..])`.
    pub fn after_rollback_on(
        &mut self,
        on: &[Op],
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_rollback
            .push((on.to_vec(), Box::new(unit(callback))));
        self
    }

    /// Commit and rollback callbacks of this model run in the order they were registered,
    /// whatever the pool's `run_after_transaction_callbacks_in_order_defined` says.
    pub const fn commit_in_definition_order(&mut self) -> &mut Self {
        self.commit_in_order = Some(true);
        self
    }

    /// Commit and rollback callbacks of this model run in reverse of the order they were
    /// registered (`ActiveRecord`'s own default), whatever the pool's setting says.
    pub const fn commit_in_reverse_order(&mut self) -> &mut Self {
        self.commit_in_order = Some(false);
        self
    }
}

/// The validation contexts a callback runs in (`on`), or stays out of (`except_on`), as sets of bits.
#[derive(Clone, Copy)]
struct When {
    on: Option<u64>,
    except: u64,
}

impl When {
    const ALWAYS: Self = Self {
        on: None,
        except: 0,
    };

    #[allow(clippy::needless_pass_by_value, reason = "the callers own the list")]
    fn on(contexts: impl ValidationContexts) -> Self {
        Self {
            on: Some(contexts.masks()),
            except: 0,
        }
    }

    #[allow(clippy::needless_pass_by_value, reason = "the callers own the list")]
    fn except_on(contexts: impl ValidationContexts) -> Self {
        Self {
            on: None,
            except: contexts.masks(),
        }
    }

    const fn applies<M: Model>(self, draft: &Draft<'_, M>) -> bool {
        let active = draft.__core.active_contexts();
        let on = match self.on {
            Some(on) => active & on != 0,
            None => true,
        };
        on && active & self.except == 0
    }
}

/// The after halves of the around callbacks of one write, innermost first at the end.
pub(crate) struct Staged<M: Model> {
    /// By the index of the `around_save` that returned it.
    save: Vec<Option<Finish<M>>>,
    /// The `around_create|update` halves, innermost last; an `around_destroy` half sits at its own index.
    write: Vec<Option<Finish<M>>>,
    built: Pending<M>,
    /// The stored row's values before an update (`None` for a create): what `SavedChanges` compares.
    before: Option<Vec<crate::types::Bind>>,
    /// An around that did not yield: the rest of the chain and the statement were left out.
    skipped: Option<Skipped>,
}

impl<M: Model> Staged<M> {
    pub(crate) const fn skipped(&self) -> Option<Skipped> {
        self.skipped
    }

    pub(crate) const fn none() -> Self {
        Self {
            save: Vec::new(),
            write: Vec::new(),
            built: Pending { kids: Vec::new() },
            before: None,
            skipped: None,
        }
    }
}

/// Children a `before_save_with_children` / `before_create_with_children` callback built
/// for the record being written. Nothing is sent when they are built: the write
/// inserts them with the parent's key where the chain's `autosave(relation)` marker stands.
pub struct Pending<M: Model> {
    kids: Vec<Box<dyn BuiltKid<M>>>,
}

impl<M: Model + Keyed + Writable> Pending<M> {
    /// Build a record of a `has_many` (Rails `audit_logs.build message: ".."`).
    pub fn build<R, G, I>(&mut self, _relation: R, child: G)
    where
        R: Owns<Source = M, Card = Many>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        Has<R, G::Child>: Kid<M> + 'static,
    {
        self.kids
            .push(Box::new(Has::<R, G::Child>::new(child.__into_child())));
    }

    /// Build the record of a `has_one`.
    pub fn build_one<R, G, I>(&mut self, _relation: R, child: G)
    where
        R: Owns<Source = M, Card = OptionalOne>,
        R::Target: Keyed + Writable,
        G: IntoChild<R::Target, I>,
        Has<R, G::Child>: Kid<M> + 'static,
    {
        self.kids
            .push(Box::new(Has::<R, G::Child>::new(child.__into_child())));
    }
}

impl<M: Model> Pending<M> {
    /// How many records are waiting to be inserted.
    #[must_use]
    pub fn len(&self) -> usize {
        self.kids.len()
    }

    /// Whether nothing is waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kids.is_empty()
    }
}

impl<M: Model> Pending<M> {
    /// Insert what is waiting under `relation` (`None`: whatever is left).
    async fn save<E: Executor>(
        &mut self,
        relation: Option<&'static str>,
        row: &M,
        fresh: bool,
        db: &E,
    ) -> Result<()> {
        if self.kids.is_empty() {
            return Ok(());
        }
        let Some(tx) = db.__tx_ref() else {
            return Err(crate::error::Error::Unsupported {
                feature: "children built in a callback outside a transaction",
                dialect: db.dialect(),
            });
        };
        for kid in &mut self.kids {
            match tx {
                TxRef::Tx(tx) => kid.save_tx(relation, row, fresh, tx).await?,
                TxRef::Savepoint(sp) => kid.save_sp(relation, row, fresh, sp).await?,
            }
        }
        Ok(())
    }
}

type Boxed<'a> = std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

/// One built child, saved through the same path a graph's attachment takes.
#[doc(hidden)]
pub trait BuiltKid<M: Model>: Send {
    fn save_tx<'a>(
        &'a mut self,
        relation: Option<&'static str>,
        row: &'a M,
        fresh: bool,
        tx: &'a Transaction<'a>,
    ) -> Boxed<'a>;
    fn save_sp<'a>(
        &'a mut self,
        relation: Option<&'static str>,
        row: &'a M,
        fresh: bool,
        sp: &'a Savepoint<'a>,
    ) -> Boxed<'a>;
}

impl<M: Keyed + Writable, K: Kid<M> + 'static> BuiltKid<M> for K {
    fn save_tx<'a>(
        &'a mut self,
        relation: Option<&'static str>,
        row: &'a M,
        fresh: bool,
        tx: &'a Transaction<'a>,
    ) -> Boxed<'a> {
        match relation {
            Some(name) => Box::pin(Kid::__after_at(self, name, row, fresh, false, tx)),
            None => Box::pin(Kid::__after(self, row, fresh, false, tx)),
        }
    }
    fn save_sp<'a>(
        &'a mut self,
        relation: Option<&'static str>,
        row: &'a M,
        fresh: bool,
        sp: &'a Savepoint<'a>,
    ) -> Boxed<'a> {
        match relation {
            Some(name) => Box::pin(Kid::__after_at(self, name, row, fresh, false, sp)),
            None => Box::pin(Kid::__after(self, row, fresh, false, sp)),
        }
    }
}

/// A commit or rollback callback that cannot fail, as the fallible form the lists hold.
fn unit<M: Model>(
    callback: impl Fn(&M, Op) + Send + Sync + 'static,
) -> impl Fn(&M, Op) -> Result<()> + Send + Sync + 'static {
    move |row, op| {
        callback(row, op);
        Ok(())
    }
}

fn through<M: Model, I: crate::load::Relation<Source = M>>(
    callback: impl Fn(&M, &I::Target) + Send + Sync + 'static,
) -> Box<dyn Fn(&M, &dyn std::any::Any) + Send + Sync> {
    Box::new(move |row, owner| {
        if let Some(owner) = owner.downcast_ref::<I::Target>() {
            callback(row, owner);
        }
    })
}

impl<M: Model> Chain<M> {
    /// Run the callbacks registered for rows loaded through relation `I`.
    #[doc(hidden)]
    pub fn __found_through<I: crate::load::Relation<Source = M>>(
        &self,
        row: &M,
        owner: &I::Target,
    ) {
        let key = std::any::TypeId::of::<I>();
        for (id, callback) in self
            .after_find_through
            .iter()
            .chain(&self.after_initialize_through)
        {
            if *id == key {
                callback(row, owner);
            }
        }
    }

    #[doc(hidden)]
    pub fn __initialized(&self, row: Option<&M>) {
        for callback in &self.after_initialize {
            callback(row);
        }
    }

    #[doc(hidden)]
    pub fn __built(&self, values: &[(&'static str, crate::types::Bind)]) {
        for callback in &self.after_build {
            callback(NewValues::of(values));
        }
    }

    #[doc(hidden)]
    pub fn __found(&self, row: &M) {
        for callback in &self.after_find {
            callback(row);
        }
        self.__initialized(Some(row));
    }

    pub(crate) fn run_before_validation(&self, draft: &mut Draft<'_, M>) -> Result<()> {
        for (when, callback) in &self.before_validation {
            if when.applies(draft) {
                callback(draft).map_err(halted_validation)?;
            }
        }
        Ok(())
    }

    pub(crate) fn validate_all(&self, draft: &Draft<'_, M>, errors: &mut ValidationErrors) {
        for (when, callback) in &self.validate {
            if when.applies(draft) {
                callback(draft, errors);
            }
        }
    }

    pub(crate) fn run_after_validation(&self, draft: &mut Draft<'_, M>) -> Result<()> {
        for (when, callback) in &self.after_validation {
            if when.applies(draft) {
                callback(draft).map_err(halted_validation)?;
            }
        }
        Ok(())
    }

    /// `before_save`, `around_save`, `before_create|update`, `around_create|update`, each kind in the order
    /// of its event's list.
    ///
    /// A `before_*` that halts (or an `around_*` that fails) after an `around_*` began leaves that around's
    /// after half to run, innermost first, with `None` (no stored row): Rails' `yield` returns and the code
    /// after it goes on (`ActiveSupport::Callbacks`, an around callback is a block around the rest of the
    /// chain). The halt is still the `Err`.
    pub(crate) fn begin(&self, draft: &mut Draft<'_, M>, op: Op) -> Result<Staged<M>> {
        let mut pending = Staged::none();
        pending.before = draft.record().map(Model::__binds);
        match self.begin_steps(draft, op, &mut pending) {
            Ok(()) => Ok(pending),
            Err(error) => {
                self.unwind(&mut pending);
                Err(error)
            }
        }
    }

    /// Whether a callback that runs after the rules of a create, and before its `INSERT`, may set a column.
    pub(crate) fn fills_after_validation(&self) -> bool {
        !(self.after_validation.is_empty()
            && self.before_save.is_empty()
            && self.before_save_kids.is_empty()
            && self.around_save.is_empty()
            && self.before_create.is_empty()
            && self.before_create_kids.is_empty()
            && self.around_create.is_empty())
    }

    /// Whether a create (`Op::Create`) or update of this chain runs nothing after its
    /// statement: no `around_*`, `after_*`, commit or rollback callback, no children built
    /// in a `before_*` and no `autosave` marker. Only then can its write go without a
    /// transaction (`write::probe`).
    pub(crate) fn only_before(&self, op: Op) -> bool {
        let common = self.around_save.is_empty()
            && self.after_save.is_empty()
            && self.before_save_kids.is_empty()
            && self.before_commit.is_empty()
            && self.after_commit.is_empty()
            && self.after_rollback.is_empty();
        common
            && if op == Op::Create {
                self.around_create.is_empty()
                    && self.after_create.is_empty()
                    && self.before_create_kids.is_empty()
                    && self.marks_create.is_empty()
            } else {
                self.around_update.is_empty()
                    && self.after_update.is_empty()
                    && self.marks_update.is_empty()
            }
    }

    /// The after halves of a skipped create (no record to hand them), innermost first.
    pub(crate) fn unwind_skipped(&self, mut pending: Staged<M>) {
        self.unwind(&mut pending);
    }

    /// The after halves of the arounds that began, innermost first, called with no row.
    fn unwind(&self, pending: &mut Staged<M>) {
        for finish in std::mem::take(&mut pending.write)
            .into_iter()
            .rev()
            .flatten()
        {
            let _ = finish(None);
        }
        let mut save = std::mem::take(&mut pending.save);
        for step in self.save_order.iter().rev() {
            if let Step::Around(i) = *step
                && let Some(finish) = save.get_mut(i).and_then(Option::take)
            {
                let _ = finish(None);
            }
        }
    }

    fn begin_steps(&self, draft: &mut Draft<'_, M>, op: Op, pending: &mut Staged<M>) -> Result<()> {
        pending.save.resize_with(self.around_save.len(), || None);
        if self.begin_save_steps(draft, pending)? {
            pending.skipped = Some(Skipped::Save);
            return Ok(());
        }
        let skipped = if op == Op::Create {
            self.begin_create_steps(draft, pending)?
        } else {
            self.begin_update_steps(draft, pending)?
        };
        if skipped {
            pending.skipped = Some(Skipped::Write);
        }
        Ok(())
    }

    /// The `save` list up to the first around that did not yield. Whether one did not.
    fn begin_save_steps(&self, draft: &mut Draft<'_, M>, pending: &mut Staged<M>) -> Result<bool> {
        for step in &self.save_order {
            match *step {
                Step::Before(i) => self.before_save[i](draft)?,
                Step::Kids(i) => self.before_save_kids[i](draft, &mut pending.built)?,
                Step::Around(i) => {
                    if enter::<M>(self.around_save[i](draft), |finish| {
                        pending.save[i] = Some(finish);
                    })? {
                        return Ok(true);
                    }
                }
                Step::After(_) | Step::Dependents => {}
            }
        }
        Ok(false)
    }

    /// The `create` list, as [`begin_save_steps`](Self::begin_save_steps) runs the `save` one.
    fn begin_create_steps(
        &self,
        draft: &mut Draft<'_, M>,
        pending: &mut Staged<M>,
    ) -> Result<bool> {
        for step in &self.create_order {
            match *step {
                Step::Before(i) => self.before_create[i](draft)?,
                Step::Kids(i) => self.before_create_kids[i](draft, &mut pending.built)?,
                Step::Around(i) => {
                    if enter::<M>(self.around_create[i](draft), |finish| {
                        pending.write.push(Some(finish));
                    })? {
                        return Ok(true);
                    }
                }
                Step::After(_) | Step::Dependents => {}
            }
        }
        Ok(false)
    }

    /// The `update` list, as [`begin_save_steps`](Self::begin_save_steps) runs the `save` one.
    fn begin_update_steps(
        &self,
        draft: &mut Draft<'_, M>,
        pending: &mut Staged<M>,
    ) -> Result<bool> {
        for step in &self.update_order {
            match *step {
                Step::Before(i) => self.before_update[i](draft)?,
                Step::Around(i) => {
                    if enter::<M>(self.around_update[i](draft), |finish| {
                        pending.write.push(Some(finish));
                    })? {
                        return Ok(true);
                    }
                }
                Step::Kids(_) | Step::After(_) | Step::Dependents => {}
            }
        }
        Ok(false)
    }

    /// The after half of a write: the around callbacks' after halves, `after_create|update`
    /// (the attached records of a marked relation are saved where its marker stands),
    /// the `around_save` after half, `after_save`.
    pub(crate) async fn finish_with<K: Interleaved<M>, E: Executor>(
        &self,
        row: &M,
        op: Op,
        pending: Staged<M>,
        kids: &mut K,
        db: &E,
    ) -> Result<()> {
        let Staged {
            save,
            write,
            mut built,
            before,
            ..
        } = pending;
        let saved = SavedChanges::new(before.as_deref(), row.__binds());
        for finish in write.into_iter().rev().flatten() {
            finish(Some(row))?;
        }
        self.run_after_callbacks(row, op, &saved, &mut built, kids, db)
            .await?;
        self.run_save_after_halves(row, save, &saved)
    }

    /// `after_create|update` in order, the attached records of a marked relation saved where its
    /// marker stands, then the relations without a marker.
    async fn run_after_callbacks<K: Interleaved<M>, E: Executor>(
        &self,
        row: &M,
        op: Op,
        saved: &SavedChanges<'_, M>,
        built: &mut Pending<M>,
        kids: &mut K,
        db: &E,
    ) -> Result<()> {
        let fresh = op == Op::Create;
        let (after, marks) = match op {
            Op::Create => (&self.after_create, &self.marks_create),
            _ => (&self.after_update, &self.marks_update),
        };
        let mut done = 0;
        for (at, relation) in marks {
            for callback in &after[done..*at] {
                callback(row, saved)?;
            }
            done = *at;
            kids.__at(relation, row, db).await?;
            built.save(Some(relation), row, fresh, db).await?;
        }
        for callback in &after[done..] {
            callback(row, saved)?;
        }
        // A relation without a marker: new children are saved after the row (Rails' default).
        built.save(None, row, fresh, db).await?;
        Ok(())
    }

    /// The `around_save` after halves and the `after_save` callbacks, back to front of the save list.
    fn run_save_after_halves(
        &self,
        row: &M,
        mut save: Vec<Option<Finish<M>>>,
        saved: &SavedChanges<'_, M>,
    ) -> Result<()> {
        for step in self.save_order.iter().rev() {
            match *step {
                Step::Around(i) => {
                    if let Some(finish) = save.get_mut(i).and_then(Option::take) {
                        finish(Some(row))?;
                    }
                }
                Step::After(i) => self.after_save[i](row, saved)?,
                Step::Before(_) | Step::Kids(_) | Step::Dependents => {}
            }
        }
        Ok(())
    }

    /// The after half of a write an around did not yield to (`Yield::Skip`): Rails still runs the after halves, the
    /// `after_create|update` callbacks (when only the inner write was left out) and `after_save`, on the record as it
    /// is in memory. Nothing was written, so nothing changed, and the built children are not saved.
    pub(crate) fn finish_skipped(&self, row: &M, op: Op, pending: Staged<M>) -> Result<()> {
        let Staged {
            save,
            write,
            before,
            skipped,
            ..
        } = pending;
        let saved = SavedChanges::new(before.as_deref(), row.__binds());
        for finish in write.into_iter().rev().flatten() {
            finish(Some(row))?;
        }
        if skipped == Some(Skipped::Write) {
            let after = if op == Op::Create {
                &self.after_create
            } else {
                &self.after_update
            };
            for callback in after {
                callback(row, &saved)?;
            }
        }
        let mut save = save;
        for step in self.save_order.iter().rev() {
            match *step {
                Step::Around(i) => {
                    if let Some(finish) = save.get_mut(i).and_then(Option::take) {
                        finish(Some(row))?;
                    }
                }
                Step::After(i) => self.after_save[i](row, &saved)?,
                Step::Before(_) | Step::Kids(_) | Step::Dependents => {}
            }
        }
        Ok(())
    }

    pub(crate) fn has_before_commit(&self) -> bool {
        !self.before_commit.is_empty()
    }

    #[doc(hidden)]
    pub fn __touched(&self, row: &M) -> Result<()> {
        for callback in &self.after_touch {
            callback(row)?;
        }
        Ok(())
    }

    /// `before_destroy` and `around_destroy` before the statement. A callback that halts leaves the after
    /// halves of the arounds that began to run, innermost first, with no deleted row.
    pub(crate) fn begin_destroy(&self, row: &M, by_association: bool) -> Result<Staged<M>> {
        let mut pending = Staged::none();
        pending
            .write
            .resize_with(self.around_destroy.len(), || None);
        self.run_destroy_steps(&self.destroy_order, row, by_association, &mut pending)?;
        Ok(pending)
    }

    /// Where `dependents()` was written among the destroy callbacks, if it was.
    pub(crate) fn dependents_mark(&self) -> Option<usize> {
        self.destroy_order
            .iter()
            .position(|step| matches!(step, Step::Dependents))
    }

    /// The destroy callbacks before the `dependents()` marker at `at`; what they began is handed on.
    pub(crate) fn before_destroy_until(
        &self,
        row: &M,
        by_association: bool,
        at: usize,
    ) -> Result<Staged<M>> {
        let mut pending = Staged::none();
        pending
            .write
            .resize_with(self.around_destroy.len(), || None);
        self.run_destroy_steps(&self.destroy_order[..at], row, by_association, &mut pending)?;
        Ok(pending)
    }

    /// The destroy callbacks after the marker at `at`, continuing `pending` from [`before_destroy_until`](Self::before_destroy_until).
    pub(crate) fn begin_destroy_from(
        &self,
        row: &M,
        by_association: bool,
        at: usize,
        mut pending: Staged<M>,
    ) -> Result<Staged<M>> {
        self.run_destroy_steps(
            &self.destroy_order[at + 1..],
            row,
            by_association,
            &mut pending,
        )?;
        Ok(pending)
    }

    fn run_destroy_steps(
        &self,
        steps: &[Step],
        row: &M,
        by_association: bool,
        pending: &mut Staged<M>,
    ) -> Result<()> {
        for step in steps {
            let began = match *step {
                Step::Before(i) => self.before_destroy[i](row, by_association),
                Step::Around(i) => enter::<M>(self.around_destroy[i](row), |finish| {
                    pending.write[i] = Some(finish);
                })
                .map(|skipped| {
                    if skipped {
                        pending.skipped = Some(Skipped::Write);
                    }
                }),
                Step::Kids(_) | Step::After(_) | Step::Dependents => Ok(()),
            };
            if let Err(error) = began {
                self.unwind_destroy(pending);
                return Err(error);
            }
            if pending.skipped.is_some() {
                break;
            }
        }
        Ok(())
    }

    /// The after halves of the destroy arounds that began, innermost first, with no deleted row.
    pub(crate) fn unwind_destroy(&self, pending: &mut Staged<M>) {
        for step in self.destroy_order.iter().rev() {
            if let Step::Around(i) = *step
                && let Some(finish) = pending.write.get_mut(i).and_then(Option::take)
            {
                let _ = finish(None);
            }
        }
    }

    pub(crate) fn finish_destroy(&self, row: &M, pending: Staged<M>) -> Result<()> {
        let mut write = pending.write;
        for step in self.destroy_order.iter().rev() {
            match *step {
                Step::Around(i) => {
                    if let Some(finish) = write.get_mut(i).and_then(Option::take) {
                        finish(Some(row))?;
                    }
                }
                Step::After(i) => self.after_destroy[i](row)?,
                Step::Before(_) | Step::Kids(_) | Step::Dependents => {}
            }
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn __committed(&self, row: &M, op: Op, in_order: bool) -> Result<()> {
        self.settled(&self.after_commit, row, op, in_order)
    }

    #[doc(hidden)]
    pub fn __rolled_back(&self, row: &M, op: Op, in_order: bool) -> Result<()> {
        self.settled(&self.after_rollback, row, op, in_order)
    }

    #[doc(hidden)]
    pub fn __before_committed(&self, row: &M, op: Op) -> Result<()> {
        for (on, callback) in &self.before_commit {
            if on.is_empty() || on.contains(&op) {
                callback(row, op)?;
            }
        }
        Ok(())
    }

    /// Run the list in Rails' order. The first error stops the chain.
    fn settled(
        &self,
        list: &[(Vec<Op>, Settled<M>)],
        row: &M,
        op: Op,
        in_order: bool,
    ) -> Result<()> {
        let run = |(on, callback): &(Vec<Op>, Settled<M>)| {
            if on.is_empty() || on.contains(&op) {
                callback(row, op)
            } else {
                Ok(())
            }
        };
        if self.commit_in_order.unwrap_or(in_order) {
            list.iter().try_for_each(run)
        } else {
            list.iter().rev().try_for_each(run)
        }
    }
}

/// A `before_validation` / `after_validation` that throws `:abort` makes `valid?` false with no errors, so
/// `save!` raises `RecordInvalid` ("Validation failed: "), not `RecordNotSaved`.
fn halted_validation(error: Error) -> Error {
    match error {
        Error::Aborted { .. } => Error::Validation(ValidationErrors::default()),
        other => other,
    }
}
