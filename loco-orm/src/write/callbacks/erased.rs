//! Callbacks without their model's type: what [`ChainCore`](super::ChainCore) holds and runs.
//!
//! A chain is built and run by code compiled once, with this crate. For one callback an application compiles its
//! own function and one [`Typed`] method, which hands that function the row or the draft as its model's.
//!
//! These are traits and not `dyn Fn(..)`: the table of a `dyn Fn` holds a call shim, and the compiler keeps the
//! shims of a whole crate in one unit, so every callback added would compile that unit again.

use std::any::Any;
use std::marker::PhantomData;

use super::{Finish, Pending, PendingCore, Saved, SavedChanges, Yield};
use crate::error::{Op, Result, ValidationErrors};
use crate::model::{Bound, Draft, DraftCore, Model};
use crate::types::Bind;
use crate::write::graph::NewValues;

/// A callback that may read and change what a write sets.
pub(crate) trait OnDraft: Send + Sync {
    fn run(&self, draft: &mut DraftCore<'_>) -> Result<()>;
}
/// One that may build children too.
pub(crate) trait OnDraftKids: Send + Sync {
    fn run(&self, draft: &mut DraftCore<'_>, pending: &mut PendingCore) -> Result<()>;
}
/// A `validate` callback.
pub(crate) trait OnCheck: Send + Sync {
    fn run(&self, draft: &DraftCore<'_>, errors: &mut ValidationErrors);
}
/// The before half of an `around_save|create|update`.
pub(crate) trait OnAround: Send + Sync {
    fn run(&self, draft: &mut DraftCore<'_>) -> Result<Began>;
}
/// A callback that sees a row and may fail.
pub(crate) trait OnRow: Send + Sync {
    fn run(&self, row: &dyn Bound) -> Result<()>;
}
/// An `after_save|create|update` callback.
pub(crate) trait OnSaved: Send + Sync {
    fn run(&self, row: &dyn Bound, saved: &Saved<'_>) -> Result<()>;
}
/// A `before_destroy` callback.
pub(crate) trait OnGate: Send + Sync {
    fn run(&self, row: &dyn Bound, by_association: bool) -> Result<()>;
}
/// The before half of an `around_destroy`.
pub(crate) trait OnAroundRow: Send + Sync {
    fn run(&self, row: &dyn Bound) -> Result<Began>;
}
/// A commit or rollback callback.
pub(crate) trait OnSettled: Send + Sync {
    fn run(&self, row: &dyn Bound, op: Op) -> Result<()>;
}
/// A callback of a loaded row (`None`: a new record).
pub(crate) trait OnLoaded: Send + Sync {
    fn run(&self, row: Option<&dyn Bound>);
}
/// A callback of a row loaded through a relation, with the owner it was loaded through.
pub(crate) trait OnThrough: Send + Sync {
    fn run(&self, row: &dyn Bound, owner: &dyn Any);
}
/// An `after_initialize` of a record an association builds.
pub(crate) trait OnBuilt: Send + Sync {
    fn run(&self, values: &[(&'static str, Bind)]);
}
/// The after half of an `around_*`.
pub(crate) trait End: Send {
    fn end(self: Box<Self>, row: Option<&dyn Bound>) -> Result<()>;
}

/// What the before half of an `around_*` left: [`Yield`] without its model.
pub(crate) struct Began {
    pub(crate) skip: bool,
    pub(crate) end: Box<dyn End>,
}

/// The row as its model.
pub(crate) fn own<M: Model>(row: &dyn Bound) -> &M {
    let row: &dyn Any = row;
    match row.downcast_ref::<M>() {
        Some(row) => row,
        None => another_model(),
    }
}

/// The row as its model, when there is one.
fn own_or_none<M: Model>(row: Option<&dyn Bound>) -> Option<&M> {
    match row {
        Some(row) => Some(own(row)),
        None => None,
    }
}

#[cold]
#[inline(never)]
fn another_model() -> ! {
    unreachable!("a chain runs on the rows of its own model")
}

/// A callback `F` of the model `M`.
pub(crate) struct Typed<M, F>(F, PhantomData<fn() -> M>);

impl<M, F> Typed<M, F> {
    #[inline(always)]
    pub(crate) fn new(callback: F) -> Box<Self> {
        Box::new(Self(callback, PhantomData))
    }
}

/// An `after_save|create|update` callback that does not ask what changed.
pub(crate) struct Unchanged<M, F>(F, PhantomData<fn() -> M>);

impl<M, F> Unchanged<M, F> {
    #[inline(always)]
    pub(crate) fn new(callback: F) -> Box<Self> {
        Box::new(Self(callback, PhantomData))
    }
}

/// A callback that cannot fail, where the list holds ones that can.
pub(crate) struct Unfailing<M, F>(F, PhantomData<fn() -> M>);

impl<M, F> Unfailing<M, F> {
    #[inline(always)]
    pub(crate) fn new(callback: F) -> Box<Self> {
        Box::new(Self(callback, PhantomData))
    }
}

/// An `around_*` callback that always yields.
pub(crate) struct Yielding<M, F>(F, PhantomData<fn() -> M>);

impl<M, F> Yielding<M, F> {
    #[inline(always)]
    pub(crate) fn new(callback: F) -> Box<Self> {
        Box::new(Self(callback, PhantomData))
    }
}

/// A callback of rows loaded through the relation `I`.
pub(crate) struct ThroughOne<I, F>(F, PhantomData<fn() -> I>);

impl<I, F> ThroughOne<I, F> {
    #[inline(always)]
    pub(crate) fn new(callback: F) -> Box<Self> {
        Box::new(Self(callback, PhantomData))
    }
}

struct Ended<M: Model>(Finish<M>);

impl<M: Model> End for Ended<M> {
    fn end(self: Box<Self>, row: Option<&dyn Bound>) -> Result<()> {
        (self.0)(own_or_none(row))
    }
}

fn began<M: Model>(begun: Yield<M>) -> Began {
    let (skip, finish) = match begun {
        Yield::Run(finish) => (false, finish),
        Yield::Skip(finish) => (true, finish),
    };
    Began {
        skip,
        end: Box::new(Ended::<M>(finish)),
    }
}

impl<M: Model, F: Fn(&mut Draft<'_, M>) -> Result<()> + Send + Sync> OnDraft for Typed<M, F> {
    fn run(&self, draft: &mut DraftCore<'_>) -> Result<()> {
        let record = own_or_none(draft.stored());
        (self.0)(&mut Draft::over(draft.lend(), record))
    }
}

impl<M: Model, F: Fn(&mut Draft<'_, M>, &mut Pending<M>) -> Result<()> + Send + Sync> OnDraftKids
    for Typed<M, F>
{
    fn run(&self, draft: &mut DraftCore<'_>, pending: &mut PendingCore) -> Result<()> {
        let record = own_or_none(draft.stored());
        let mut typed = Pending::of(std::mem::take(pending));
        let ran = (self.0)(&mut Draft::over(draft.lend(), record), &mut typed);
        *pending = typed.core;
        ran
    }
}

impl<M: Model, F: Fn(&Draft<'_, M>, &mut ValidationErrors) + Send + Sync> OnCheck for Typed<M, F> {
    fn run(&self, draft: &DraftCore<'_>, errors: &mut ValidationErrors) {
        let record = own_or_none(draft.stored());
        (self.0)(&Draft::over(draft.lend_to_read(), record), errors);
    }
}

impl<M: Model, F: Fn(&mut Draft<'_, M>) -> Result<Yield<M>> + Send + Sync> OnAround
    for Typed<M, F>
{
    fn run(&self, draft: &mut DraftCore<'_>) -> Result<Began> {
        let record = own_or_none(draft.stored());
        match (self.0)(&mut Draft::over(draft.lend(), record)) {
            Ok(begun) => Ok(began(begun)),
            Err(error) => Err(error),
        }
    }
}

impl<M: Model, F: Fn(&mut Draft<'_, M>) -> Result<Finish<M>> + Send + Sync> OnAround
    for Yielding<M, F>
{
    fn run(&self, draft: &mut DraftCore<'_>) -> Result<Began> {
        let record = own_or_none(draft.stored());
        match (self.0)(&mut Draft::over(draft.lend(), record)) {
            Ok(finish) => Ok(began(Yield::Run(finish))),
            Err(error) => Err(error),
        }
    }
}

impl<M: Model, F: Fn(&M) -> Result<()> + Send + Sync> OnRow for Typed<M, F> {
    fn run(&self, row: &dyn Bound) -> Result<()> {
        (self.0)(own(row))
    }
}

impl<M: Model, F: Fn(&M, &SavedChanges<'_, M>) -> Result<()> + Send + Sync> OnSaved
    for Typed<M, F>
{
    fn run(&self, row: &dyn Bound, saved: &Saved<'_>) -> Result<()> {
        (self.0)(own(row), &SavedChanges::new(saved))
    }
}

impl<M: Model, F: Fn(&M) -> Result<()> + Send + Sync> OnSaved for Unchanged<M, F> {
    fn run(&self, row: &dyn Bound, _: &Saved<'_>) -> Result<()> {
        (self.0)(own(row))
    }
}

impl<M: Model, F: Fn(&M, bool) -> Result<()> + Send + Sync> OnGate for Typed<M, F> {
    fn run(&self, row: &dyn Bound, by_association: bool) -> Result<()> {
        (self.0)(own(row), by_association)
    }
}

impl<M: Model, F: Fn(&M) -> Result<()> + Send + Sync> OnGate for Unchanged<M, F> {
    fn run(&self, row: &dyn Bound, _: bool) -> Result<()> {
        (self.0)(own(row))
    }
}

impl<M: Model, F: Fn(&M) -> Result<Yield<M>> + Send + Sync> OnAroundRow for Typed<M, F> {
    fn run(&self, row: &dyn Bound) -> Result<Began> {
        match (self.0)(own(row)) {
            Ok(begun) => Ok(began(begun)),
            Err(error) => Err(error),
        }
    }
}

impl<M: Model, F: Fn(&M) -> Result<Finish<M>> + Send + Sync> OnAroundRow for Yielding<M, F> {
    fn run(&self, row: &dyn Bound) -> Result<Began> {
        match (self.0)(own(row)) {
            Ok(finish) => Ok(began(Yield::Run(finish))),
            Err(error) => Err(error),
        }
    }
}

impl<M: Model, F: Fn(&M, Op) -> Result<()> + Send + Sync> OnSettled for Typed<M, F> {
    fn run(&self, row: &dyn Bound, op: Op) -> Result<()> {
        (self.0)(own(row), op)
    }
}

impl<M: Model, F: Fn(&M, Op) + Send + Sync> OnSettled for Unfailing<M, F> {
    fn run(&self, row: &dyn Bound, op: Op) -> Result<()> {
        (self.0)(own(row), op);
        Ok(())
    }
}

impl<M: Model, F: Fn(Option<&M>) + Send + Sync> OnLoaded for Typed<M, F> {
    fn run(&self, row: Option<&dyn Bound>) {
        (self.0)(own_or_none(row));
    }
}

/// `after_find`, which runs on loaded rows alone.
impl<M: Model, F: Fn(&M) + Send + Sync> OnLoaded for Unfailing<M, F> {
    fn run(&self, row: Option<&dyn Bound>) {
        if let Some(row) = row {
            (self.0)(own(row));
        }
    }
}

impl<I: crate::load::Relation, F: Fn(&I::Source, &I::Target) + Send + Sync> OnThrough
    for ThroughOne<I, F>
{
    fn run(&self, row: &dyn Bound, owner: &dyn Any) {
        if let Some(owner) = owner.downcast_ref::<I::Target>() {
            (self.0)(own(row), owner);
        }
    }
}

impl<M: Model, F: for<'a> Fn(NewValues<'a, M>) + Send + Sync> OnBuilt for Typed<M, F> {
    fn run(&self, values: &[(&'static str, Bind)]) {
        (self.0)(NewValues::of(values));
    }
}
