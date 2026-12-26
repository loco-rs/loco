//! The optional steps of a write, each behind its constant.
//!
//! Code after an `.await` is compiled for every model even where a constant rules it out: the
//! coroutine keeps every state it was built with. A step here is a plain function, so a model
//! without the step gets the shared [`nothing`], and none of the step's own code.

use super::row::{own, Kind, Row};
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

/// How a write is checked: what it sets, and the record it updates.
pub(super) type Check =
    for<'a> fn(DraftCore<'a>, Option<&'a dyn Row>, Erased<'a>) -> DynFuture<'a, ()>;

/// The checks of a model. Which of them it needs is settled by its constants, so the others are
/// not compiled for it.
pub(super) const fn check_of<M: Model>() -> Option<Check> {
    if M::HOOKED || M::DEFAULTS || M::QUERY_RULES {
        Some(M::every_phase)
    } else if M::VALIDATED {
        Some(M::own_rules)
    } else {
        None
    }
}

/// Run the checks of a model over what a write sets.
pub(super) fn validation<'a>(
    kind: &Kind,
    core: DraftCore<'a>,
    record: Option<&'a dyn Row>,
    db: Erased<'a>,
) -> DynFuture<'a, ()> {
    match kind.check {
        Some(check) => check(core, record, db),
        None => Box::pin(std::future::ready(super::plain_validation(&core))),
    }
}

/// The steps a [`Kind`] names. They are methods of the model, so that each is compiled in the
/// model's own unit: a free function goes to a unit all models of the application share, and one
/// that is `#[inline]` to every unit that names the table.
pub(super) trait Steps: Model {
    /// The callbacks, the defaults, and the rules that ask the database.
    fn every_phase<'a>(
        core: DraftCore<'a>,
        record: Option<&'a dyn Row>,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        Box::pin(async move {
            let mut draft = Draft::over(core, record.map(own).transpose()?);
            validation_phase::<Self, _>(&mut draft, &db).await
        })
    }

    /// Rules that need nothing but the values.
    fn own_rules<'a>(
        core: DraftCore<'a>,
        record: Option<&'a dyn Row>,
        _db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        let record = match record {
            Some(record) => match own(record) {
                Ok(record) => Some(record),
                Err(other) => return Box::pin(std::future::ready(Err(other))),
            },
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

/// The after halves of a create or an update, of a model with callbacks.
pub(super) fn settle<'a, M: Model, K: callbacks::Interleaved<M>>(
    record: &'a M,
    op: Op,
    db: Erased<'a>,
    pending: callbacks::Staged<M>,
    kids: &'a mut K,
) -> DynFuture<'a, ()> {
    if !M::HOOKED {
        return nothing();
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
    Box::pin(async move { settle_destroyed::<M, _>(record, &db, pending, deferred).await })
}
