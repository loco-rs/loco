//! The optional steps of a write, each behind its constant.
//!
//! Code after an `.await` is compiled for every model even where a constant rules it out: the
//! coroutine keeps every state it was built with. A step here is a plain function, so a model
//! without the step gets the shared [`nothing`], and none of the step's own code.

use super::{callbacks, settle_deleted as settle_destroyed, settle_with, validation_phase, Op};
use crate::error::ValidationErrors;
use crate::exec::{AsPrimary, Erased, Executor};
use crate::model::{DraftCore, Model};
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

/// How a write of `M` is checked.
type Check<M> = for<'a> fn(DraftCore<'a>, Option<&'a M>, Erased<'a>) -> DynFuture<'a, ()>;

/// Run the model's checks over what a write sets. Which of them a model needs is settled by its
/// constants, so the others are not compiled for it.
pub(super) fn validation<'a, M: Model>(
    core: DraftCore<'a>,
    record: Option<&'a M>,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    let check: Option<Check<M>> = const {
        if M::HOOKED || M::DEFAULTS || M::QUERY_RULES {
            Some(every_phase::<M>)
        } else if M::VALIDATED {
            Some(own_rules::<M>)
        } else {
            None
        }
    };
    match check {
        Some(check) => check(core, record, db),
        None => Box::pin(std::future::ready(super::plain_validation(&core))),
    }
}

/// The callbacks, the defaults, and the rules that ask the database.
fn every_phase<'a, M: Model>(
    core: DraftCore<'a>,
    record: Option<&'a M>,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    let mut draft = Draft::over(core, record);
    Box::pin(async move { validation_phase::<M, _>(&mut draft, &db).await })
}

/// Rules that need nothing but the values.
fn own_rules<'a, M: Model>(
    core: DraftCore<'a>,
    record: Option<&'a M>,
    _db: Erased<'a>,
) -> DynFuture<'a, ()> {
    let draft = Draft {
        __core: core,
        record,
    };
    let mut errors = ValidationErrors::new();
    super::protected_encryption_rule(&draft.__core, &mut errors);
    M::__validate(&draft, &mut errors);
    super::validation_checked(&draft.__core, errors)
}

pub(super) fn before_write_in<'a, M: Model>(
    draft: &'a mut Draft<'_, M>,
    op: Op,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    if !M::HOOKED {
        return nothing();
    }
    Box::pin(async move { M::__before_write_in(draft, op, &AsPrimary::over(&db)).await })
}

pub(super) fn before_delete_in<'a, M: Model>(record: &'a M, db: Erased<'a>) -> DynFuture<'a, ()> {
    if !M::HOOKED {
        return nothing();
    }
    Box::pin(async move { record.__before_delete_in(&AsPrimary::over(&db)).await })
}

pub(super) fn count_parents<'a, M: Model>(
    record: &'a M,
    was: Option<&'a M>,
    by: i8,
    touch: bool,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    if !M::COUNTS {
        return nothing();
    }
    Box::pin(async move { record.__count_parents(was, by, touch, &db).await })
}

pub(super) fn touch_parents<'a, M: Model>(
    record: &'a M,
    was: Option<&'a M>,
    counted: bool,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    if !M::TOUCHES {
        return nothing();
    }
    Box::pin(async move { record.__touch_parents(was, counted, &db).await })
}

/// Touch what `record` points at, for a record that was touched itself. A model may point at itself:
/// the box ends the type of the future, which would otherwise contain itself.
pub(super) fn touch_on<'a, M: Model, E: Executor>(record: &'a M, db: &'a E) -> DynFuture<'a, ()> {
    Box::pin(record.__touch_parents(None, false, db))
}

pub(super) fn dependents<'a, M: Model>(
    record: &'a M,
    db: Erased<'a>,
    force: bool,
) -> DynFuture<'a, ()> {
    if !M::DEPENDENTS {
        return nothing();
    }
    Box::pin(async move { record.__dependents(&db, force).await })
}

pub(super) fn dependents_after<'a, M: Model>(record: &'a M, db: Erased<'a>) -> DynFuture<'a, ()> {
    if !M::DEPENDENTS_AFTER {
        return nothing();
    }
    Box::pin(async move { record.__dependents_after(&db).await })
}

/// The after halves of a create or an update. A model with no callbacks of its own only queues
/// the runtime ones.
pub(super) fn settle<'a, M: Model, K: callbacks::Interleaved<M>>(
    record: &'a M,
    op: Op,
    db: Erased<'a>,
    pending: callbacks::Staged<M>,
    kids: &'a mut K,
) -> DynFuture<'a, ()> {
    if !M::HOOKED {
        return runtime_only(record, op, db);
    }
    Box::pin(async move { settle_with::<M, _, K>(record, op, &db, pending, kids).await })
}

/// The after halves of a destroy.
pub(super) fn settle_deleted<'a, M: Model>(
    record: &'a M,
    db: Erased<'a>,
    pending: callbacks::Staged<M>,
    deferred: bool,
) -> DynFuture<'a, ()> {
    if !M::HOOKED {
        return if deferred {
            nothing()
        } else {
            runtime_only(record, Op::Delete, db)
        };
    }
    Box::pin(async move { settle_destroyed::<M, _>(record, &db, pending, deferred).await })
}

fn runtime_only<'a, M: Model>(record: &M, op: Op, db: Erased<'_>) -> DynFuture<'a, ()> {
    use crate::exec::Executor;
    if !db.__hooks().is_some_and(|hooks| hooks.dynamic.any()) {
        return nothing();
    }
    Box::pin(std::future::ready(super::defer_settled::<M, _>(
        record, op, &db,
    )))
}
