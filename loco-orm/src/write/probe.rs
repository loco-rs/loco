//! Whether a hooked create or update can run without its own transaction (P9).
//!
//! A model with callbacks writes through a transaction because something after its statement
//! may fail the write or need a commit point: an `after_*` callback, an `around_*`, a commit or
//! rollback callback, or one of the executor-taking hooks of `Callbacks` (`before_write_in`,
//! `after_write`, `after_write_in`, `before_commit_in`, `after_commit_in`). When a model has
//! none of them (only sync `before_*` hooks and validations) the write is one statement and
//! atomic already, and `BEGIN`/`COMMIT` only cost two round trips.
//!
//! The registered chain says what it holds. Which `Callbacks` methods a model overrides cannot
//! be read from its type, so each default body reports here that it ran, for its model
//! ([`ran`]). Once every executor-taking hook of a write has reported its default, the model
//! overrides none of them, and its creates or updates skip the transaction. Until then they
//! keep it; a save that went through its transaction and succeeded without all of them
//! reporting proves an override, and that model keeps the transaction for good. A save that
//! stopped early decides nothing.
//!
//! Never skipped: inside an outer transaction (the executor is not the pool, or the pool's
//! connection is pinned), with dynamic callbacks on the pool, or for a model with query
//! validations, counter caches, touches, dependents or a lock version.

use std::any::TypeId;
use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

use crate::error::Op;
use crate::exec::{Db, Executor};
use crate::model::Model;

/// A `Callbacks` method whose default body reports to [`ran`].
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Hook {
    BeforeWriteIn = 1,
    BeforeDeleteIn = 2,
    AfterWrite = 4,
    AfterWriteIn = 8,
    BeforeCommitIn = 16,
    AfterCommitIn = 32,
}

/// The hooks a create or update calls: every one must be the default to skip.
const WRITE: u8 = Hook::BeforeWriteIn as u8
    | Hook::AfterWrite as u8
    | Hook::AfterWriteIn as u8
    | Hook::BeforeCommitIn as u8
    | Hook::AfterCommitIn as u8;

/// The defaults seen to run, per model, from any thread.
static SEEN: Mutex<Vec<(TypeId, u8)>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's copy of [`SEEN`] as last read: a default that ran before costs no lock.
    static KNOWN: RefCell<Vec<(TypeId, u8)>> = const { RefCell::new(Vec::new()) };
    /// Decided models: `(model, update, skip)`.
    static DECIDED: RefCell<Vec<(TypeId, bool, bool)>> = const { RefCell::new(Vec::new()) };
}

fn bits(list: &[(TypeId, u8)], id: TypeId) -> u8 {
    list.iter().find(|(t, _)| *t == id).map_or(0, |(_, b)| *b)
}

fn learn(id: TypeId, all: u8) {
    KNOWN.with_borrow_mut(|known| match known.iter_mut().find(|(t, _)| *t == id) {
        Some((_, b)) => *b = all,
        None => known.push((id, all)),
    });
}

/// The default body of `hook` ran for `M`: `M` does not override it.
pub(crate) fn ran<M: 'static>(hook: Hook) {
    let id = TypeId::of::<M>();
    let bit = hook as u8;
    if KNOWN.with_borrow(|known| bits(known, id) & bit != 0) {
        return;
    }
    let all = {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, b)) = seen.iter_mut().find(|(t, _)| *t == id) {
            *b |= bit;
            *b
        } else {
            seen.push((id, bit));
            bit
        }
    };
    learn(id, all);
}

/// Every executor-taking hook of a write has run its default for `M`.
fn defaults<M: 'static>() -> bool {
    let id = TypeId::of::<M>();
    if KNOWN.with_borrow(|known| bits(known, id) & WRITE == WRITE) {
        return true;
    }
    let all = bits(&SEEN.lock().unwrap_or_else(PoisonError::into_inner), id);
    learn(id, all);
    all & WRITE == WRITE
}

fn decided(id: TypeId, update: bool) -> Option<bool> {
    DECIDED.with_borrow(|list| {
        list.iter()
            .find(|(t, u, _)| *t == id && *u == update)
            .map(|(_, _, skip)| *skip)
    })
}

fn decide(id: TypeId, update: bool, skip: bool) -> bool {
    DECIDED.with_borrow_mut(|list| list.push((id, update, skip)));
    skip
}

/// The pool a hooked create or update (`op`) of `M` on `db` may write on without a
/// transaction, or `None` when it keeps one.
pub(super) fn bare<'a, M: Model, E: Executor>(db: &'a E, op: Op) -> Option<&'a Db> {
    if !M::HOOKED
        || M::QUERY_RULES
        || M::COUNTS
        || M::TOUCHES
        || M::DEPENDENTS
        || M::DEPENDENTS_AFTER
        || M::LOCK_VERSION.is_some()
    {
        return None;
    }
    let pool = db.__pool()?;
    if db.__in_transaction() || pool.pinned() || db.__hooks().is_some_and(|h| h.dynamic.any()) {
        return None;
    }
    let id = TypeId::of::<M>();
    let update = op == Op::Update;
    let skip = match decided(id, update) {
        Some(skip) => skip,
        None if !M::__chain().is_none_or(|chain| chain.only_before(op)) => {
            decide(id, update, false)
        }
        None if defaults::<M>() => decide(id, update, true),
        None => false,
    };
    skip.then_some(pool)
}

/// A create or update (`op`) of `M` went through its transaction and succeeded: every
/// executor-taking hook it calls ran. One that did not report its default is overridden.
pub(super) fn probed<M: Model>(op: Op) {
    let id = TypeId::of::<M>();
    let update = op == Op::Update;
    if M::HOOKED && decided(id, update).is_none() && !defaults::<M>() {
        decide(id, update, false);
    }
}
