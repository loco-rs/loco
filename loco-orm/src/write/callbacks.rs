//! Callback chains (SPEC §6.9, D127): several callbacks per point, in Rails' order.
//!
//! A model that declares `#[model(callbacks)]` may also register a chain from
//! [`Callbacks::callbacks`](crate::model::Callbacks::callbacks). Every point takes any number of
//! callbacks; they run in the order they were registered, except `after_commit` /
//! `after_rollback`, which run in reverse (Rails' default; [`Chain::commit_in_definition_order`]
//! turns that off). A callback halts the write by returning `Err` (`Error::aborted` is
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

use crate::error::{Op, Result, ValidationErrors};
use crate::exec::Executor;
use crate::model::{Draft, Model};

/// A callback that may read and change what a write sets.
pub type Before<M> = Box<dyn Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync>;
/// A callback that sees the stored row.
pub type After<M> = Box<dyn Fn(&M) -> Result<()> + Send + Sync>;
/// A callback that sees a row loaded by a query (it cannot fail the load).
pub type Fetched<M> = Box<dyn Fn(&M) + Send + Sync>;
/// `after_initialize`: `None` for a new record, the row for a loaded one.
pub type Initialized<M> = Box<dyn Fn(Option<&M>) + Send + Sync>;
/// A `validate` callback: it adds to the errors.
pub type Check<M> = Box<dyn Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync>;
/// The after half of an `around_*` callback.
pub type Finish<M> = Box<dyn FnOnce(&M) -> Result<()> + Send>;
/// An `around_save` / `around_create` / `around_update` callback.
pub type AroundWrite<M> = Box<dyn Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync>;
/// A `before_destroy` callback.
/// It also gets whether the row is destroyed by an owner's `dependent: :destroy` (D392).
pub type Gate<M> = Box<dyn Fn(&M, bool) -> Result<()> + Send + Sync>;
/// An `around_destroy` callback.
pub type AroundDestroy<M> = Box<dyn Fn(&M) -> Result<Finish<M>> + Send + Sync>;
/// An `after_commit` / `after_rollback` callback.
pub type Settled<M> = Box<dyn Fn(&M, Op) -> Result<()> + Send + Sync>;

/// The callbacks of one model, built once by [`Callbacks::callbacks`](crate::model::Callbacks::callbacks).
pub struct Chain<M: Model> {
    after_initialize: Vec<Initialized<M>>,
    after_find: Vec<Fetched<M>>,
    before_validation: Vec<(Option<Op>, Before<M>)>,
    validate: Vec<(Option<Op>, Check<M>)>,
    after_validation: Vec<(Option<Op>, Before<M>)>,
    before_save: Vec<Before<M>>,
    around_save: Vec<AroundWrite<M>>,
    before_create: Vec<Before<M>>,
    around_create: Vec<AroundWrite<M>>,
    after_create: Vec<After<M>>,
    before_update: Vec<Before<M>>,
    around_update: Vec<AroundWrite<M>>,
    after_update: Vec<After<M>>,
    after_save: Vec<After<M>>,
    after_touch: Vec<After<M>>,
    before_destroy: Vec<Gate<M>>,
    around_destroy: Vec<AroundDestroy<M>>,
    after_destroy: Vec<After<M>>,
    before_commit: Vec<(Vec<Op>, Settled<M>)>,
    after_commit: Vec<(Vec<Op>, Settled<M>)>,
    after_rollback: Vec<(Vec<Op>, Settled<M>)>,
    commit_in_order: bool,
    /// Where `autosave(relation)` was written: the number of callbacks registered before it.
    marks_create: Vec<(usize, &'static str)>,
    marks_update: Vec<(usize, &'static str)>,
}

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
    async fn __at<E: Executor>(&mut self, _: &'static str, _: &M, _: &E) -> Result<()> {
        Ok(())
    }
}

impl<M: Model> Default for Chain<M> {
    fn default() -> Self {
        Self {
            after_initialize: Vec::new(),
            after_find: Vec::new(),
            before_validation: Vec::new(),
            validate: Vec::new(),
            after_validation: Vec::new(),
            before_save: Vec::new(),
            around_save: Vec::new(),
            before_create: Vec::new(),
            around_create: Vec::new(),
            after_create: Vec::new(),
            before_update: Vec::new(),
            around_update: Vec::new(),
            after_update: Vec::new(),
            after_save: Vec::new(),
            after_touch: Vec::new(),
            before_destroy: Vec::new(),
            around_destroy: Vec::new(),
            after_destroy: Vec::new(),
            before_commit: Vec::new(),
            after_commit: Vec::new(),
            after_rollback: Vec::new(),
            commit_in_order: false,
            marks_create: Vec::new(),
            marks_update: Vec::new(),
        }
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

    /// Where the autosave of a `has_one` / `has_many` runs among the callbacks (D209).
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

    /// `after_initialize`: after a record is built (`None`) and after a row is loaded.
    pub fn after_initialize(
        &mut self,
        callback: impl Fn(Option<&M>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_initialize.push(Box::new(callback));
        self
    }

    /// `after_find`: after a query loaded a row, before `after_initialize`.
    pub fn after_find(&mut self, callback: impl Fn(&M) + Send + Sync + 'static) -> &mut Self {
        self.after_find.push(Box::new(callback));
        self
    }

    /// `before_validation`, for every write.
    pub fn before_validation(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_validation.push((None, Box::new(callback)));
        self
    }

    /// `before_validation(on: op)`: only when the write is a create (or an update).
    pub fn before_validation_on(
        &mut self,
        op: Op,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_validation.push((Some(op), Box::new(callback)));
        self
    }

    /// `validate { .. }`: add errors after the declared rules.
    pub fn validate(
        &mut self,
        callback: impl Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync + 'static,
    ) -> &mut Self {
        self.validate.push((None, Box::new(callback)));
        self
    }

    /// `validate(on: op)`.
    pub fn validate_on(
        &mut self,
        op: Op,
        callback: impl Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync + 'static,
    ) -> &mut Self {
        self.validate.push((Some(op), Box::new(callback)));
        self
    }

    /// `after_validation`, for every write.
    pub fn after_validation(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_validation.push((None, Box::new(callback)));
        self
    }

    /// `after_validation(on: op)`.
    pub fn after_validation_on(
        &mut self,
        op: Op,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_validation.push((Some(op), Box::new(callback)));
        self
    }

    register! {
        /// `before_save`: a create and an update, before `before_create` / `before_update`.
        before_save: before_save, &mut Draft<'_, M>;
        /// `before_create`.
        before_create: before_create, &mut Draft<'_, M>;
        /// `before_update`.
        before_update: before_update, &mut Draft<'_, M>;
        /// `after_create`: the row as stored.
        after_create: after_create, &M;
        /// `after_update`.
        after_update: after_update, &M;
        /// `after_save`: after `after_create` / `after_update`.
        after_save: after_save, &M;
        /// `after_touch`: after `touch` wrote the timestamps.
        after_touch: after_touch, &M;
        /// `after_destroy`: the row that was deleted.
        after_destroy: after_destroy, &M;
    }

    /// `before_destroy`.
    pub fn before_destroy(
        &mut self,
        callback: impl Fn(&M) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_destroy
            .push(Box::new(move |row, _| callback(row)));
        self
    }

    /// `before_destroy` that also learns `destroyed_by_association`: `true` when the row is
    /// destroyed by an owner's `dependent: :destroy` (owner delete cascade, has_one/has_many
    /// replace or clear), `false` for a destroy called directly. A hook has no record handle,
    /// so the answer is an argument, not ambient state (D392).
    pub fn before_destroy_by(
        &mut self,
        callback: impl Fn(&M, bool) -> Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.before_destroy.push(Box::new(callback));
        self
    }

    /// `around_save`: run the before half, return the after half.
    pub fn around_save(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_save.push(Box::new(callback));
        self
    }

    /// `around_create`.
    pub fn around_create(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_create.push(Box::new(callback));
        self
    }

    /// `around_update`.
    pub fn around_update(
        &mut self,
        callback: impl Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_update.push(Box::new(callback));
        self
    }

    /// `around_destroy`.
    pub fn around_destroy(
        &mut self,
        callback: impl Fn(&M) -> Result<Finish<M>> + Send + Sync + 'static,
    ) -> &mut Self {
        self.around_destroy.push(Box::new(callback));
        self
    }

    /// `before_commit`: just before the transaction's `COMMIT`, in registration order.
    pub fn before_commit(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.try_before_commit(move |row, op| {
            callback(row, op);
            Ok(())
        })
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
        self.before_commit.push((
            on.to_vec(),
            Box::new(move |row, op| {
                callback(row, op);
                Ok(())
            }),
        ));
        self
    }

    /// `after_commit`, for every write: the order is the reverse of the registration.
    pub fn after_commit(&mut self, callback: impl Fn(&M, Op) + Send + Sync + 'static) -> &mut Self {
        self.try_after_commit(move |row, op| {
            callback(row, op);
            Ok(())
        })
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
        self.after_commit.push((
            on.to_vec(),
            Box::new(move |row, op| {
                callback(row, op);
                Ok(())
            }),
        ));
        self
    }

    /// `after_commit(prepend: true)`: first in the list, ahead of everything registered so far.
    pub fn after_commit_prepend(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.after_commit.insert(
            0,
            (
                Vec::new(),
                Box::new(move |row, op| {
                    callback(row, op);
                    Ok(())
                }),
            ),
        );
        self
    }

    /// `after_rollback`, for every write.
    pub fn after_rollback(
        &mut self,
        callback: impl Fn(&M, Op) + Send + Sync + 'static,
    ) -> &mut Self {
        self.try_after_rollback(move |row, op| {
            callback(row, op);
            Ok(())
        })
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
        self.after_rollback.push((
            on.to_vec(),
            Box::new(move |row, op| {
                callback(row, op);
                Ok(())
            }),
        ));
        self
    }

    /// Rails' `run_after_transaction_callbacks_in_order_defined`: commit and rollback
    /// callbacks run in the order they were registered instead of the reverse.
    pub const fn commit_in_definition_order(&mut self) -> &mut Self {
        self.commit_in_order = true;
        self
    }
}

fn applies(on: Option<Op>, op: Op) -> bool {
    on.is_none_or(|on| on == op)
}

/// The after halves of the around callbacks of one write, innermost first at the end.
pub(crate) struct Staged<M: Model> {
    save: Vec<Finish<M>>,
    write: Vec<Finish<M>>,
}

impl<M: Model> Staged<M> {
    pub(crate) const fn none() -> Self {
        Self {
            save: Vec::new(),
            write: Vec::new(),
        }
    }
}

impl<M: Model> Chain<M> {
    #[doc(hidden)]
    pub fn __initialized(&self, row: Option<&M>) {
        for callback in &self.after_initialize {
            callback(row);
        }
    }

    #[doc(hidden)]
    pub fn __found(&self, row: &M) {
        for callback in &self.after_find {
            callback(row);
        }
        self.__initialized(Some(row));
    }

    pub(crate) fn run_before_validation(&self, draft: &mut Draft<'_, M>, op: Op) -> Result<()> {
        for (on, callback) in &self.before_validation {
            if applies(*on, op) {
                callback(draft)?;
            }
        }
        Ok(())
    }

    pub(crate) fn validate_all(&self, draft: &Draft<'_, M>, op: Op, errors: &mut ValidationErrors) {
        for (on, callback) in &self.validate {
            if applies(*on, op) {
                callback(draft, errors);
            }
        }
    }

    pub(crate) fn run_after_validation(&self, draft: &mut Draft<'_, M>, op: Op) -> Result<()> {
        for (on, callback) in &self.after_validation {
            if applies(*on, op) {
                callback(draft)?;
            }
        }
        Ok(())
    }

    /// `before_save`, `around_save`, `before_create|update`, `around_create|update`.
    pub(crate) fn begin(&self, draft: &mut Draft<'_, M>, op: Op) -> Result<Staged<M>> {
        let mut pending = Staged::none();
        for callback in &self.before_save {
            callback(draft)?;
        }
        for callback in &self.around_save {
            pending.save.push(callback(draft)?);
        }
        let (before, around) = match op {
            Op::Create => (&self.before_create, &self.around_create),
            _ => (&self.before_update, &self.around_update),
        };
        for callback in before {
            callback(draft)?;
        }
        for callback in around {
            pending.write.push(callback(draft)?);
        }
        Ok(pending)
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
        let Staged { save, write } = pending;
        for finish in write.into_iter().rev() {
            finish(row)?;
        }
        let (after, marks) = match op {
            Op::Create => (&self.after_create, &self.marks_create),
            _ => (&self.after_update, &self.marks_update),
        };
        let mut done = 0;
        for (at, relation) in marks {
            for callback in &after[done..*at] {
                callback(row)?;
            }
            done = *at;
            kids.__at(relation, row, db).await?;
        }
        for callback in &after[done..] {
            callback(row)?;
        }
        for finish in save.into_iter().rev() {
            finish(row)?;
        }
        for callback in &self.after_save {
            callback(row)?;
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

    /// `before_destroy` and `around_destroy` before the statement.
    pub(crate) fn begin_destroy(&self, row: &M, by_association: bool) -> Result<Staged<M>> {
        let mut pending = Staged::none();
        for callback in &self.before_destroy {
            callback(row, by_association)?;
        }
        for callback in &self.around_destroy {
            pending.write.push(callback(row)?);
        }
        Ok(pending)
    }

    pub(crate) fn finish_destroy(&self, row: &M, pending: Staged<M>) -> Result<()> {
        for finish in pending.write.into_iter().rev() {
            finish(row)?;
        }
        for callback in &self.after_destroy {
            callback(row)?;
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn __committed(&self, row: &M, op: Op) -> Result<()> {
        self.settled(&self.after_commit, row, op)
    }

    #[doc(hidden)]
    pub fn __rolled_back(&self, row: &M, op: Op) -> Result<()> {
        self.settled(&self.after_rollback, row, op)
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
    fn settled(&self, list: &[(Vec<Op>, Settled<M>)], row: &M, op: Op) -> Result<()> {
        let run = |(on, callback): &(Vec<Op>, Settled<M>)| {
            if on.is_empty() || on.contains(&op) {
                callback(row, op)
            } else {
                Ok(())
            }
        };
        if self.commit_in_order {
            list.iter().try_for_each(run)
        } else {
            list.iter().rev().try_for_each(run)
        }
    }
}
