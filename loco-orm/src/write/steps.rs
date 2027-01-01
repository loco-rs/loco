//! The optional steps of a write, each behind its constant.
//!
//! Code after an `.await` is compiled for every model even where a constant rules it out: the
//! coroutine keeps every state it was built with. A step here is a plain function, so a model
//! without the step gets the shared [`nothing`], and none of the step's own code.

use super::probe::{Hook, Idle};
use super::row::{own, Kind, Row};
use super::{callbacks, Op};
use crate::error::{Result, ValidationErrors};
use crate::exec::{AsPrimary, Erased, Executor};
use crate::model::{Bound, DraftCore, DraftSlot, Model};
use crate::prelude::Draft;

pub(super) type DynFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = crate::error::Result<T>> + Send + 'a>>;

pub(super) fn nothing<'a>() -> DynFuture<'a, ()> {
    Box::pin(std::future::ready(Ok(())))
}

/// Whether a write of the model has a validation phase.
pub(super) const fn validates<M: Model>() -> bool {
    M::HOOKED || M::DEFAULTS || M::VALIDATED || M::QUERY_RULES
}

/// How a write is checked: what it sets, and the record it updates.
pub(super) type Check = for<'a> fn(DraftCore<'a>, Option<&'a dyn Row>) -> Result<()>;

/// How a model takes a draft for the steps that see one.
pub(super) type Drafts = for<'a> fn(DraftCore<'a>) -> Result<Box<dyn Drafted + 'a>>;

/// Whether a write of the model has a step on a [`Drafted`]: the callbacks, the defaults, and the
/// rules that ask the database.
pub(super) const fn drafts<M: Model>() -> bool {
    M::HOOKED || M::DEFAULTS || M::QUERY_RULES
}

/// A draft of a model, without its type.
pub(super) trait Drafted: Send {
    fn core(&mut self) -> DraftCore<'_>;
    /// `before_save` and `before_create` or `before_update` of the model's `Callbacks`.
    fn before(&mut self, op: Op) -> Result<()>;
    fn before_write_in<'a>(
        &'a mut self,
        op: Op,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()>;
    /// `validate_in` of the model's `Callbacks`.
    fn validate_in<'a>(
        &'a self,
        errors: &'a mut ValidationErrors,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()>;
    /// `after_validation_in` of the model's `Callbacks`.
    fn after_validation_in<'a>(
        &'a mut self,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()>;
    fn defaults<'a>(&'a mut self, db: &'a Erased<'a>) -> DynFuture<'a, ()>;
    fn validate<'a>(
        &'a mut self,
        db: &'a Erased<'a>,
        errors: &'a mut ValidationErrors,
    ) -> DynFuture<'a, ()>;
}

/// A method is compiled in the unit of the first type its `Self` names. That is the model's own for
/// this pair, with an array that is always empty; `Draft` alone would send it to a unit that every
/// model of the application shares.
impl<M: Model> Drafted for ([M; 0], Draft<'_, M>) {
    fn core(&mut self) -> DraftCore<'_> {
        self.1.__core.lend()
    }
    fn before(&mut self, op: Op) -> Result<()> {
        match op {
            Op::Create => M::__before_create(&mut self.1),
            _ => M::__before_update(&mut self.1),
        }
    }
    fn before_write_in<'a>(
        &'a mut self,
        op: Op,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()> {
        Box::pin(M::__before_write_in(&mut self.1, op, db))
    }
    fn validate_in<'a>(
        &'a self,
        errors: &'a mut ValidationErrors,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()> {
        Box::pin(M::__validate_in(&self.1, errors, db))
    }
    fn after_validation_in<'a>(
        &'a mut self,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()> {
        Box::pin(M::__after_validation_in(&mut self.1, db))
    }
    fn defaults<'a>(&'a mut self, db: &'a Erased<'a>) -> DynFuture<'a, ()> {
        Box::pin(M::__defaults(&mut self.1, db))
    }
    fn validate<'a>(
        &'a mut self,
        db: &'a Erased<'a>,
        errors: &'a mut ValidationErrors,
    ) -> DynFuture<'a, ()> {
        Box::pin(M::__validate_ordered(&self.1, db, errors))
    }
}

/// The callbacks before the validation of a create or an update.
pub(super) fn before<'a>(
    kind: &'static Kind,
    slot: DraftSlot<'a>,
    stored: Option<&'a dyn Bound>,
    op: Op,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    let Some(drafted) = kind.drafted.filter(|_| kind.hooked) else {
        return nothing();
    };
    Box::pin(async move {
        let mut draft = drafted(DraftCore::new(slot, stored, kind.facts))?;
        draft.before(op)?;
        if Idle::of(kind).has(Hook::BeforeWriteIn) {
            return Ok(());
        }
        draft.before_write_in(op, &AsPrimary::over(&db)).await
    })
}

/// Run the checks of a model over what a write sets. Rules that need nothing but the values wait for nothing, so
/// they have no boxed future.
pub(super) async fn validation<'a>(
    kind: &'static Kind,
    core: DraftCore<'a>,
    record: Option<&'a dyn Row>,
    db: Erased<'a>,
) -> Result<()> {
    match (kind.drafted, kind.check) {
        (Some(drafted), _) => drafted_validation(kind, drafted, core, db).await,
        (None, Some(check)) => check(core, record),
        (None, None) => super::plain_validation(&core),
    }
}

fn drafted_validation<'a>(
    kind: &'static Kind,
    drafted: Drafts,
    core: DraftCore<'a>,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    Box::pin(async move {
        let mut draft = drafted(core)?;
        super::validation_phase(kind, &mut *draft, &db).await
    })
}

/// The steps a [`Kind`] names. They are methods of the model, so that each is compiled in the
/// model's own unit: a free function goes to a unit all models of the application share, and one
/// that is `#[inline]` to every unit that names the table.
pub(super) trait Steps: Model {
    fn drafted(core: DraftCore<'_>) -> Result<Box<dyn Drafted + '_>> {
        // `map` would be compiled for each model, in units that all models share.
        #[allow(clippy::manual_map)]
        let record = match core.stored() {
            Some(record) => Some(callbacks::own::<Self>(record)),
            None => None,
        };
        Ok(Box::new(([], Draft::over(core, record))))
    }

    /// Rules that need nothing but the values.
    fn own_rules<'a>(core: DraftCore<'a>, record: Option<&'a dyn Row>) -> Result<()> {
        let record = match record {
            Some(record) => Some(own(record)?),
            None => None,
        };
        let draft = Draft::<Self> {
            __core: core,
            record,
        };
        let mut errors = ValidationErrors::new();
        super::protected_encryption_rule(&draft.__core, &mut errors);
        Self::__validate(&draft, &mut errors);
        super::validation_checked(&draft.__core, errors)
    }

    fn count_parents<'a>(
        record: &'a dyn Row,
        was: Option<&'a dyn Row>,
        by: i8,
        touch: bool,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        Box::pin(async move {
            let was = was.map(own::<Self>).transpose()?;
            own::<Self>(record)?
                .__count_parents(was, by, touch, &db)
                .await
        })
    }

    fn touch_parents<'a>(
        record: &'a dyn Row,
        was: Option<&'a dyn Row>,
        counted: bool,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        Box::pin(async move {
            let was = was.map(own::<Self>).transpose()?;
            own::<Self>(record)?
                .__touch_parents(was, Some(counted), &db)
                .await
        })
    }

    fn dependents<'a>(record: &'a dyn Row, db: Erased<'a>, force: bool) -> DynFuture<'a, ()> {
        Box::pin(async move { own::<Self>(record)?.__dependents(&db, force).await })
    }

    fn dependents_after<'a>(record: &'a dyn Row, db: Erased<'a>) -> DynFuture<'a, ()> {
        Box::pin(async move { own::<Self>(record)?.__dependents_after(&db).await })
    }
}

impl<M: Model> Steps for M {}

/// Move the counters of the parents of a record, which was `was` before an update.
pub(super) type CountParents =
    for<'a> fn(&'a dyn Row, Option<&'a dyn Row>, i8, bool, Erased<'a>) -> DynFuture<'a, ()>;

/// Touch the parents of a record, which was `was` before an update.
pub(super) type TouchParents =
    for<'a> fn(&'a dyn Row, Option<&'a dyn Row>, bool, Erased<'a>) -> DynFuture<'a, ()>;

/// Touch what `record` points at, for a record that was touched itself. A model may point at itself:
/// the box ends the type of the future, which would otherwise contain itself.
pub(super) fn touch_on<'a, M: Model, E: Executor>(record: &'a M, db: &'a E) -> DynFuture<'a, ()> {
    Box::pin(record.__touch_parents(None, None, db))
}

/// [`touch_on`] for a record touched while a change of it is pending: what it points at as `stored`, and
/// what `pending` will.
pub(super) fn touch_moving<'a, M: Model, E: Executor>(
    pending: &'a M,
    stored: &'a M,
    db: &'a E,
) -> DynFuture<'a, ()> {
    Box::pin(pending.__touch_parents(Some(stored), None, db))
}

/// The after halves of a create or an update, with `kids` saved where the chain says.
pub(super) fn settle<'a, K: callbacks::Interleaved>(
    record: &'a dyn Row,
    op: Op,
    db: Erased<'a>,
    pending: callbacks::Staged,
    kids: &'a mut K,
) -> DynFuture<'a, ()> {
    let kind = record.kind();
    if !kind.hooked {
        return nothing();
    }
    Box::pin(async move {
        // Queued first: the statement has run, so a failing `after_write` still has the
        // write undone with the transaction and `after_rollback` reports it.
        super::defer_written(record, op, None, &db)?;
        committed_alone(record, op, &db).await?;
        if let Some(chain) = kind.chain() {
            chain.finish_with(record, op, pending, kids, &db).await?;
        }
        after_write(record, op, &db).await
    })
}

/// The after halves of a destroy. The commit and rollback callbacks are queued here, unless
/// `delete_body` queued them before the cascade (`deferred`).
pub(super) fn settle_deleted<'a>(
    record: &'a dyn Row,
    db: Erased<'a>,
    pending: callbacks::Staged,
    deferred: bool,
) -> DynFuture<'a, ()> {
    Box::pin(async move {
        if !deferred {
            super::defer_written(record, Op::Delete, None, &db)?;
        }
        committed_alone(record, Op::Delete, &db).await?;
        settle_gone(record, db, pending).await
    })
}

/// [`settle_deleted`] without the commit callbacks: the row was gone already.
pub(super) fn settle_gone<'a>(
    record: &'a dyn Row,
    db: Erased<'a>,
    pending: callbacks::Staged,
) -> DynFuture<'a, ()> {
    Box::pin(async move {
        if let Some(chain) = record.kind().chain() {
            chain.finish_destroy(record, pending)?;
        }
        after_write(record, Op::Delete, &db).await
    })
}

/// A write committed on its own: `after_commit_in` has nothing to wait for.
async fn committed_alone(record: &dyn Row, op: Op, db: &Erased<'_>) -> Result<()> {
    if !db.__in_transaction()
        && let Some(pool) = db.__pool()
        && !Idle::of(record.kind()).has(Hook::AfterCommitIn)
        && let Some(hooked) = record.kind().hooked_row(record)?
    {
        hooked.after_commit_in(op, pool).await?;
    }
    Ok(())
}

async fn after_write(record: &dyn Row, op: Op, db: &Erased<'_>) -> Result<()> {
    let idle = Idle::of(record.kind());
    if idle.has(Hook::AfterWrite) && idle.has(Hook::AfterWriteIn) {
        return Ok(());
    }
    if let Some(hooked) = record.kind().hooked_row(record)? {
        if !idle.has(Hook::AfterWrite) {
            hooked.after_write(op, db).await?;
        }
        if !idle.has(Hook::AfterWriteIn) {
            // Rails' next `after_save` sees what the one before it wrote.
            if let Some(refreshed) = super::watch::refreshed(record)
                && let Some(hooked) = record.kind().hooked_row(&*refreshed)?
            {
                return hooked.after_write_in(op, &AsPrimary::over(db)).await;
            }
            hooked.after_write_in(op, &AsPrimary::over(db)).await?;
        }
    }
    Ok(())
}
