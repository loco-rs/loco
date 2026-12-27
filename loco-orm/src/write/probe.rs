//! Whether a create or update can run without its own transaction.
//!
//! A create or update of one statement is atomic already: `BEGIN` and `COMMIT` around it only cost
//! two round trips. The model's [`WriteKind`](crate::exec::WriteKind) speaks for all its writes, the
//! delete that takes `dependent` rows with it included, so what this one write sends is asked here:
//! counter caches, touches, validations that query, key cascades and callbacks.
//!
//! A model with callbacks writes through a transaction because something after its statement
//! may fail the write or need a commit point: an `after_*` callback, an `around_*`, a commit or
//! rollback callback, or one of the executor-taking hooks of `Callbacks` (`before_save_in`,
//! `validate_in`, `after_validation_in`, `after_write`, `after_write_in`, `before_commit_in`, `after_commit_in`). When a model has
//! none of them (only sync `before_*` hooks and validations) the write is one statement and
//! atomic already.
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
//! validations, counter caches or touches. A handle with a default isolation level still runs the
//! statement in a transaction at that level ([`Db::with_default_isolation`]).

use std::any::TypeId;
use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

use crate::error::Op;
use crate::exec::{Db, Erased, Executor};

use super::row::Kind;

/// A `Callbacks` method whose default body reports to [`ran`].
#[derive(Clone, Copy)]
#[repr(u16)]
pub enum Hook {
    BeforeWriteIn = 1,
    BeforeDeleteIn = 2,
    AfterWrite = 4,
    AfterWriteIn = 8,
    BeforeCommitIn = 16,
    AfterCommitIn = 32,
    /// Does not decide on the transaction, only on [`Bare::carried`].
    AfterCommit = 64,
    ValidateIn = 128,
    AfterValidationIn = 256,
    /// No hook: a write called the two above. One that skips the validation does not.
    Validated = 512,
}

/// The hooks a create or update calls: every one must be the default to skip.
const WRITE: u16 = Hook::BeforeWriteIn as u16
    | Hook::AfterWrite as u16
    | Hook::AfterWriteIn as u16
    | Hook::BeforeCommitIn as u16
    | Hook::AfterCommitIn as u16
    | VALIDATION;

/// Those of them that only a write with its validation calls.
const VALIDATION: u16 = Hook::ValidateIn as u16 | Hook::AfterValidationIn as u16;

/// The defaults seen to run, per model, from any thread.
static SEEN: Mutex<Vec<(TypeId, u16)>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's copy of [`SEEN`] as last read: a default that ran before costs no lock.
    static KNOWN: RefCell<Vec<(TypeId, u16)>> = const { RefCell::new(Vec::new()) };
    /// Decided models: `(model, update, skip, carried)`.
    static DECIDED: RefCell<Vec<(TypeId, bool, bool, bool)>> = const { RefCell::new(Vec::new()) };
}

fn bits(list: &[(TypeId, u16)], id: TypeId) -> u16 {
    list.iter().find(|(t, _)| *t == id).map_or(0, |(_, b)| *b)
}

fn learn(id: TypeId, all: u16) {
    KNOWN.with_borrow_mut(|known| match known.iter_mut().find(|(t, _)| *t == id) {
        Some((_, b)) => *b = all,
        None => known.push((id, all)),
    });
}

/// The default body of `hook` ran for `M`: `M` does not override it.
#[inline(always)]
pub fn ran<M: 'static>(hook: Hook) {
    reported(TypeId::of::<M>(), hook);
}

/// [`ran`], compiled once.
pub fn reported(id: TypeId, hook: Hook) {
    let bit = hook as u16;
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

/// The hooks of a model known to be the default, which does nothing: a write need not call them.
#[derive(Clone, Copy)]
pub(super) struct Idle(u16);

impl Idle {
    pub(super) fn of(kind: &Kind) -> Self {
        Self(KNOWN.with_borrow(|known| bits(known, kind.facts.type_id)))
    }

    pub(super) const fn has(self, hook: Hook) -> bool {
        self.0 & hook as u16 != 0
    }
}

/// Every executor-taking hook of a write has run its default for the model `id`.
fn defaults(id: TypeId) -> bool {
    if KNOWN.with_borrow(|known| bits(known, id) & WRITE == WRITE) {
        return true;
    }
    let all = bits(&SEEN.lock().unwrap_or_else(PoisonError::into_inner), id);
    learn(id, all);
    all & WRITE == WRITE
}

fn decided(id: TypeId, update: bool) -> Option<(bool, bool)> {
    DECIDED.with_borrow(|list| {
        list.iter()
            .find(|(t, u, ..)| *t == id && *u == update)
            .map(|(_, _, skip, carried)| (*skip, *carried))
    })
}

fn decide(id: TypeId, update: bool, skip: bool) -> (bool, bool) {
    // `after_commit` is called before `after_commit_in`, whose default has run by now if `skip`: the
    // default of `after_commit` has reported too, or the model overrides it.
    let carried = KNOWN.with_borrow(|known| bits(known, id) & Hook::AfterCommit as u16 == 0);
    DECIDED.with_borrow_mut(|list| list.push((id, update, skip, carried)));
    (skip, carried)
}

/// A write that needs no transaction of its own.
pub(super) struct Bare<'a> {
    pub pool: &'a Db,
    /// The model has an `after_commit`: the statement commits it, so the write is carried through
    /// when its caller goes away ([`crate::exec::carry::write`]).
    pub carried: bool,
}

/// The pool a write of a model with no hooks of its own runs on when a runtime callback
/// (`Db::set_callback`) waits for its commit.
pub(super) fn listened<'a>(kind: &Kind, db: &'a Erased<'_>) -> Option<&'a Db> {
    let hooks = db.__hooks().filter(|h| h.dynamic.any())?;
    let pool = db.__pool()?;
    if db.__in_transaction() || pool.is_pinned() {
        return None;
    }
    let commit = crate::exec::CallbackPhase::AfterCommit;
    let waiting = !hooks
        .dynamic
        .resolve(kind.facts.type_id, commit, true)
        .is_empty();
    waiting.then_some(pool)
}

/// The pool a create or update (`op`) of the model on `db` may write on without a transaction, or
/// `None` when it keeps one.
pub(super) fn bare<'a>(kind: &Kind, db: &'a Erased<'_>, op: Op) -> Option<Bare<'a>> {
    if kind.query_rules || kind.counts || kind.touches {
        return None;
    }
    let pool = db.__pool()?;
    if db.__in_transaction() || pool.is_pinned() || db.__hooks().is_some_and(|h| h.dynamic.any()) {
        return None;
    }
    if !kind.hooked {
        return Some(Bare {
            pool,
            carried: false,
        });
    }
    let id = kind.facts.type_id;
    let update = op == Op::Update;
    let (skip, carried) = match decided(id, update) {
        Some(known) => known,
        None if !kind.only_before(op) => decide(id, update, false),
        None if defaults(id) => decide(id, update, true),
        None => return None,
    };
    skip.then_some(Bare { pool, carried })
}

/// A create or update (`op`) of the model went through its transaction and succeeded: every
/// executor-taking hook it calls ran. One that did not report its default is overridden, but the
/// validation hooks of a model whose writes all skipped the validation are not known yet.
pub(super) fn probed(kind: &Kind, op: Op) {
    let id = kind.facts.type_id;
    let update = op == Op::Update;
    if kind.hooked && decided(id, update).is_none() && !defaults(id) {
        let seen = KNOWN.with_borrow(|known| bits(known, id));
        let unknown = if seen & Hook::Validated as u16 == 0 {
            VALIDATION
        } else {
            0
        };
        if (seen | unknown) & WRITE != WRITE {
            decide(id, update, false);
        }
    }
}
