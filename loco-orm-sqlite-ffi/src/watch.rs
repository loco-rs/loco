//! How long a statement may hold the thread that steps it.
//!
//! SQLite calls [`on_progress`] every [`STEPS`] instructions of a statement. Most statements end
//! before the first call, so the clock starts with it: a short statement never reads a clock.

use libsqlite3_sys as ffi;
use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Instructions between two looks at the clock: some tens of microseconds.
const STEPS: c_int = 4000;
/// A read that has worked this long gives the thread back at its next row. Not much less: going
/// on elsewhere costs a tenth of a millisecond or two, which a read of 2 ms would notice.
const SLICE: Duration = Duration::from_millis(3);
/// A statement that has worked this long without an end or a row to stop at is interrupted.
const BUDGET: Duration = Duration::from_millis(5);

/// What the callbacks of one connection share with it. Only the thread that uses the connection
/// touches it; `stop` alone is set from elsewhere.
#[derive(Default)]
pub struct Watch {
    /// When the statement was first seen working.
    since: Cell<Option<Instant>>,
    tired: Cell<bool>,
    interrupted: Cell<bool>,
    /// The commit has begun. SQLite calls the progress handler once more after it, and an
    /// interrupt then reports a statement as failed that is stored.
    committing: Cell<bool>,
    /// Set for a statement with a thread of its own: it has no budget, but can be stopped.
    stop: RefCell<Option<Arc<AtomicBool>>>,
}

/// Stops the statement it was made for ([`crate::direct::ReadConn::unhurried`]) when dropped.
#[derive(Debug)]
pub struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Watch {
    /// A statement begins, on a thread it may hold for the budget only.
    #[inline]
    pub fn begin(&self) {
        self.rest();
        self.interrupted.set(false);
        self.committing.set(false);
        if self.stop.borrow().is_some() {
            self.stop.replace(None);
        }
    }

    /// The thread was given back: the time counts anew.
    #[inline]
    pub fn rest(&self) {
        self.since.set(None);
        self.tired.set(false);
    }

    /// The statement is not to be interrupted at all, as if its commit had begun: it is short, and
    /// SQLite would roll back the transaction it is part of.
    #[inline]
    pub fn whole(&self) {
        self.committing.set(true);
    }

    /// The statement goes on without a budget, until the returned guard is dropped.
    pub fn unhurried(&self) -> StopOnDrop {
        let stop = Arc::new(AtomicBool::new(false));
        self.rest();
        self.stop.replace(Some(Arc::clone(&stop)));
        StopOnDrop(stop)
    }

    /// Whether the thread was held for a [`SLICE`].
    #[inline]
    pub const fn is_tired(&self) -> bool {
        self.tired.get()
    }

    /// Whether the statement was interrupted for its budget.
    pub const fn is_interrupted(&self) -> bool {
        self.interrupted.get()
    }

    /// Whether to interrupt the statement now.
    fn look(&self) -> bool {
        let Some(since) = self.since.get() else {
            self.since.set(Some(Instant::now()));
            return self.stopped().unwrap_or(false);
        };
        let spent = since.elapsed();
        let was_tired = self.tired.replace(spent >= SLICE);
        self.stopped().unwrap_or_else(|| {
            // Not at the first look that finds it tired: the system may have stopped this thread
            // for longer than the budget, and the next row may be near.
            let over = was_tired && spent >= BUDGET && !self.committing.get();
            self.interrupted.set(over);
            over
        })
    }

    fn stopped(&self) -> Option<bool> {
        let stop = self.stop.borrow();
        stop.as_ref().map(|stop| stop.load(Ordering::Relaxed))
    }
}

/// Have `watch` look after the statements of `db`.
///
/// # Safety
/// `db` is an open connection used by this thread only, and `watch` stays valid until it is closed.
pub unsafe fn install(db: *mut ffi::sqlite3, watch: *const Watch) {
    let arg = watch.cast_mut().cast::<c_void>();
    // SAFETY: this function's contract; the callbacks match SQLite's signatures and read `arg` as
    // the `Watch` it is.
    unsafe {
        ffi::sqlite3_progress_handler(db, STEPS, Some(on_progress), arg);
        ffi::sqlite3_commit_hook(db, Some(on_commit), arg);
    }
}

/// # Safety
/// Only SQLite may call it, as [`install`] set it up: `arg` is a live `Watch` of this thread.
unsafe extern "C" fn on_progress(arg: *mut c_void) -> c_int {
    // SAFETY: this function's contract; only shared references to the `Watch` are ever made.
    // Nothing below panics: no borrow of `stop` is held while SQLite runs.
    c_int::from(unsafe { &*arg.cast::<Watch>() }.look())
}

/// # Safety
/// As for [`on_progress`].
unsafe extern "C" fn on_commit(arg: *mut c_void) -> c_int {
    // SAFETY: as in `on_progress`.
    unsafe { &*arg.cast::<Watch>() }.committing.set(true);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// # Safety
    /// As for [`on_commit`].
    unsafe extern "C" fn on_slow_commit(arg: *mut c_void) -> c_int {
        std::thread::sleep(BUDGET * 2);
        // SAFETY: this function's contract.
        unsafe { on_commit(arg) }
    }

    /// SQLite asks once more after the commit whether to go on. The time is up by then, but a
    /// write reported as interrupted would be run again.
    #[test]
    fn a_write_that_is_committed_is_not_interrupted() {
        let watch = Watch::default();
        let mut db = std::ptr::null_mut();
        // SAFETY: the connection is used by this thread only, with NUL-terminated strings, and is
        // closed before `watch` goes. Null callbacks and out pointers are allowed.
        unsafe {
            assert_eq!(
                ffi::sqlite3_open(c":memory:".as_ptr(), &raw mut db),
                ffi::SQLITE_OK
            );
            let run = |sql: &std::ffi::CStr| {
                watch.begin();
                ffi::sqlite3_exec(
                    db,
                    sql.as_ptr(),
                    None,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(run(c"CREATE TABLE t(v)"), ffi::SQLITE_OK);
            install(db, &raw const watch);
            let arg = (&raw const watch).cast_mut().cast::<c_void>();
            // After every instruction, so that the last look comes after the commit.
            ffi::sqlite3_progress_handler(db, 1, Some(on_progress), arg);
            ffi::sqlite3_commit_hook(db, Some(on_slow_commit), arg);
            let done = run(c"INSERT INTO t VALUES(1)");
            let stored = ffi::sqlite3_total_changes(db);
            ffi::sqlite3_close(db);
            assert_eq!((done, stored), (ffi::SQLITE_OK, 1));
        }
        assert!(watch.is_tired(), "nothing looked after the commit");
    }

    /// The system may stop the thread for longer than the budget between two looks.
    #[test]
    fn a_statement_may_stop_at_a_row_before_it_is_interrupted() {
        let watch = Watch::default();
        watch.begin();
        watch.since.set(Instant::now().checked_sub(BUDGET * 4));
        assert!(!watch.look(), "interrupted without a chance to stop");
        assert!(watch.is_tired());
        assert!(watch.look());
        assert!(watch.is_interrupted());
    }
}
