//! Which [`Db::begin`](super::Db::begin) guards are open in a scope, so that a statement that
//! names no executor fails instead of running outside the transaction its author opened.
//!
//! The record belongs to the scope the guard was opened in ([`TaskScope`](super::TaskScope)):
//! another request, job or spawned task runs in a scope of its own and never sees it, and so
//! does a statement that names its executor with `.on(..)`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};

use super::{lock, Db, Executor};
use crate::error::{Error, ScopeError};

/// The open guards of one scope. Empty, with nothing allocated, until the first `begin()`.
#[derive(Clone, Default)]
pub struct Begun(OnceLock<Arc<Open>>);

#[derive(Default)]
struct Open {
    /// How many guards are open: all a statement reads.
    count: AtomicUsize,
    /// The pool of each open guard, by address (the guard keeps its pool alive).
    pools: StdMutex<Vec<usize>>,
}

/// One open guard, held by its [`Transaction`](super::Transaction): dropping it, or ending the
/// transaction, takes it off the scope's record.
pub(super) struct Note {
    open: Arc<Open>,
    pool: usize,
}

fn address(db: &Db) -> usize {
    Arc::as_ptr(&db.inner) as usize
}

impl Begun {
    /// Record a guard opened on `db`.
    pub(super) fn note(&self, db: &Db) -> Note {
        let open = Arc::clone(self.0.get_or_init(Arc::default));
        let pool = address(db);
        lock(&open.pools).push(pool);
        open.count.fetch_add(1, Ordering::Relaxed);
        Note { open, pool }
    }

    /// This record, for its clones to share.
    pub(super) fn shared(self) -> Self {
        self.0.get_or_init(Arc::default);
        self
    }

    /// Whether any guard is open.
    #[inline]
    pub(super) fn any(&self) -> bool {
        self.0
            .get()
            .is_some_and(|open| open.count.load(Ordering::Relaxed) != 0)
    }

    /// Whether a statement running on `exec` would miss a guard open here: one on the same
    /// database, when `exec` is not a transaction block of its own.
    #[cold]
    pub(super) fn misses<E: Executor>(&self, exec: &E) -> bool {
        if exec.__in_transaction() && exec.__in_block() {
            return false;
        }
        let pool = exec
            .__pool()
            .map(address)
            .or_else(|| exec.__tx_ref().map(|at| address(&at.core().pool)));
        let (Some(open), Some(pool)) = (self.0.get(), pool) else {
            return false;
        };
        lock(&open.pools).contains(&pool)
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let mut pools = lock(&self.open.pools);
        if let Some(at) = pools.iter().position(|pool| *pool == self.pool) {
            pools.swap_remove(at);
            drop(pools);
            self.open.count.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// The error of a statement without `.on(..)` while a guard is open.
#[cold]
pub(super) fn outside_the_guard() -> Error {
    Error::Scope(ScopeError::new(
        "a transaction opened with `begin()` is open here, and this statement does not name it: \
         it would run on another connection, outside the transaction. Add `.on(&tx)`, or use \
         `db.transaction(..)`, whose block runs its statements in the transaction. To run it \
         outside on purpose, name the database: `.on(&db)`",
    ))
}
