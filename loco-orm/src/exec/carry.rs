//! What a transaction still owes when the code that opened it is gone.
//!
//! A future can be dropped at any `.await`: the client hung up, a timeout fired, a `select!` took
//! the other branch, a panic unwound the block. Two things must happen all the same. A `COMMIT` that
//! was sent is waited for and its callbacks run ([`Carried`]). A transaction that never got that far
//! is rolled back and its `after_rollback` callbacks run ([`abandoned`]). Neither can be awaited in a
//! `Drop`, so both go on a task of their own, which runs in the context of the code that was dropped
//! ([`Ambient`]). [`Db::finish_callbacks`] waits for these tasks.

use std::cell::Cell;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use super::{BoxFuture, Current, Db, Deferred, DynExec, Executor, TaskScope, SCOPED};
use crate::driver;
use crate::error::{Error, Result};

tokio::task_local! {
    /// Set in a task of [`Db::carry_on`]: waiting for those tasks from inside one would never end.
    static CARRYING: ();
}

thread_local! {
    /// Raised while a [`Write`] is polled and gets a connection: from then on it may commit.
    static REACHED: Cell<bool> = const { Cell::new(false) };
}

/// The driver has a connection for the statement being run.
pub fn reached() {
    REACHED.set(true);
}

/// Run a write that commits on its own and then calls the row's `after_commit`: the statement is
/// its `COMMIT`, so a caller dropped once it may have been sent does not stop it. Dropped while it
/// waits for a connection, it is not sent.
pub fn write<T: Send + 'static>(
    pool: &Db,
    write: impl Future<Output = Result<T>> + Send + 'static,
) -> impl Future<Output = Result<T>> + Send + 'static {
    Write {
        run: Some(Box::pin(write)),
        db: pool.clone(),
        reached: false,
    }
}

struct Write<T: Send + 'static> {
    run: Option<Pin<Box<dyn Future<Output = Result<T>> + Send>>>,
    db: Db,
    reached: bool,
}

impl<T: Send + 'static> Future for Write<T> {
    type Output = Result<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<T>> {
        // Out of its place while it runs: one that panics is over, and is not carried on.
        let Some(mut run) = self.run.take() else {
            return Poll::Pending;
        };
        let outer = REACHED.replace(false);
        let polled = run.as_mut().poll(cx);
        self.reached |= REACHED.replace(outer);
        if polled.is_pending() {
            self.run = Some(run);
        }
        polled
    }
}

impl<T: Send + 'static> Drop for Write<T> {
    fn drop(&mut self) {
        if let Some(run) = self.run.take()
            && self.reached
        {
            // Its result was for the caller alone: a write that failed saved nothing, and has no
            // callback to report. One that panics is reported.
            self.db.carry_on(Box::pin(async move {
                run.await.ok();
                Ok(())
            }));
        }
    }
}

/// Puts a future back in the context of the code that made it.
pub type Carrier = Box<dyn FnOnce(Work) -> Work + Send>;
/// The future a [`Carrier`] wraps.
pub type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// How many tasks of [`Db::carry_on`] are running.
#[derive(Default)]
pub(super) struct Carrying {
    running: AtomicUsize,
    idle: tokio::sync::Notify,
}

/// One running task, counted until it is dropped.
struct Counted(Db);

impl Counted {
    fn new(db: &Db) -> Self {
        db.inner.carrying.running.fetch_add(1, Ordering::SeqCst);
        Self(db.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let carrying = &self.0.inner.carrying;
        if carrying.running.fetch_sub(1, Ordering::SeqCst) == 1 {
            carrying.idle.notify_waiters();
        }
    }
}

/// The task-local context the dropped code ran in, for its callbacks.
struct Ambient {
    scope: Option<Arc<dyn DynExec>>,
    zone: crate::zone::TimeZone,
    locale: Option<String>,
    encryption: crate::encryption_context::EncryptionContext,
    unprepared: bool,
    span: tracing::Span,
    carrier: Option<Carrier>,
}

impl Ambient {
    /// The context now. The database in scope is the pool behind an open transaction, never the
    /// transaction: that one is going away too. With none in scope it is `db`.
    fn capture(db: &Db) -> Self {
        let scope = Current::__peek().and_then(|current| {
            let pinned = current
                .__tx_ref()
                .is_some_and(|at| at.core().fixture.load(Ordering::Relaxed));
            if pinned {
                super::caller_scope()
            } else {
                current.pool_behind().map(|pool| pool.slot())
            }
        });
        Self {
            scope: Some(scope.unwrap_or_else(|| db.slot())),
            zone: crate::zone::current(),
            locale: crate::locale::scoped_locale(),
            encryption: crate::encryption_context::current(),
            unprepared: crate::unprepared::active(),
            span: tracing::Span::current(),
            carrier: db.inner.hooks.carrier(),
        }
    }

    /// `work` in this context.
    fn over(self, work: Work) -> Work {
        use tracing::Instrument;
        let mut work = work;
        if let Some(carrier) = self.carrier {
            work = carrier(work);
        }
        if let Some(locale) = self.locale {
            work = Box::pin(crate::locale::with_locale(locale, work));
        }
        if self.unprepared {
            work = Box::pin(crate::unprepared::scope(work));
        }
        let scope = TaskScope {
            exec: self.scope,
            begun: super::begun::Begun::default(),
            caller: None,
            caches: super::cache::ScopeCaches::default(),
            over: None,
        };
        Box::pin(
            CARRYING
                .scope(
                    (),
                    SCOPED.scope(
                        scope,
                        crate::zone::with_zone(
                            self.zone,
                            crate::encryption_context::with_encryption_context(
                                self.encryption,
                                work,
                            ),
                        ),
                    ),
                )
                .instrument(self.span),
        )
    }
}

/// What a panic said.
fn panicked(payload: &(dyn std::any::Any + Send)) -> Error {
    let said = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned());
    Error::Configuration(format!("a transaction callback panicked: {said}"))
}

/// `fut`'s result, or its panic as an error.
async fn caught(mut fut: BoxFuture<'static>) -> Result<()> {
    std::future::poll_fn(move |cx| {
        catch_unwind(AssertUnwindSafe(|| fut.as_mut().poll(cx)))
            .unwrap_or_else(|payload| Poll::Ready(Err(panicked(&*payload))))
    })
    .await
}

/// The end of a transaction, run by its caller for as long as the caller is there. Dropped before
/// it is done, the rest goes on a task of its own.
pub(super) struct Carried {
    end: Option<BoxFuture<'static>>,
    db: Db,
}

impl Carried {
    pub(super) const fn new(db: Db, end: BoxFuture<'static>) -> Self {
        Self { end: Some(end), db }
    }
}

impl Future for Carried {
    type Output = Result<()>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<()>> {
        // Out of its place while it runs: one that panics is over, and is not carried on.
        let Some(mut end) = self.end.take() else {
            return Poll::Pending;
        };
        let polled = end.as_mut().poll(cx);
        if polled.is_pending() {
            self.end = Some(end);
        }
        polled
    }
}

impl Drop for Carried {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            self.db.carry_on(end);
        }
    }
}

/// The rollback callbacks of a transaction, run when this is dropped if they have not run before:
/// a runtime that is shutting down drops a task it never started.
pub(super) struct Undone {
    queue: Vec<Deferred>,
    /// The first error a rolled-back savepoint's callbacks left.
    first: Option<Error>,
    db: Db,
}

impl Undone {
    pub(super) const fn new(queue: Vec<Deferred>, first: Option<Error>, db: Db) -> Self {
        Self { queue, first, db }
    }

    /// Run them, once per row. The first error is returned and the rows after it run no callback
    /// (Rails `rollback_records`); the error a savepoint left comes before it, and is then the one returned.
    pub(super) fn run(mut self) -> Result<()> {
        for d in Deferred::dedupe(std::mem::take(&mut self.queue)) {
            if let Err(e) = d.rolled_back() {
                match self.first {
                    Some(_) => self.db.callback_failed(&e),
                    None => self.first = Some(e),
                }
                break;
            }
        }
        self.first.take().map_or(Ok(()), Err)
    }
}

impl Drop for Undone {
    fn drop(&mut self) {
        if self.queue.is_empty() && self.first.is_none() {
            return;
        }
        let rest = Self {
            queue: std::mem::take(&mut self.queue),
            first: self.first.take(),
            db: self.db.clone(),
        };
        self.db.unwound(|| rest.run());
    }
}

/// The transaction was dropped open: roll it back, then run its rollback callbacks.
pub(super) fn abandoned(tx: driver::Tx, undone: Undone) {
    let db = undone.db.clone();
    if tokio::runtime::Handle::try_current().is_err() {
        // Nothing to run the `ROLLBACK` on: the connection is closed, which rolls it back.
        drop(tx);
        return;
    }
    db.carry_on(Box::pin(async move {
        tx.abandon().await;
        undone.run()
    }));
}

impl Db {
    /// Run `end` on a task of its own, in the context of the code running now. Its error or panic
    /// goes to [`Db::on_callback_error`], as nobody waits for it.
    fn carry_on(&self, end: BoxFuture<'static>) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            // Nothing can run it, and the connection cannot be waited for.
            self.callback_failed(&Error::Configuration(
                "a transaction was dropped while it ended, with no runtime to finish it".into(),
            ));
            return;
        };
        let counted = Counted::new(self);
        let work = Ambient::capture(self).over(Box::pin(async move {
            if let Err(e) = caught(end).await {
                counted.0.callback_failed(&e);
            }
            drop(counted);
        }));
        drop(runtime.spawn(work));
    }

    /// `run` where a panic must not get out (in a `Drop`, maybe one a panic is unwinding).
    pub(super) fn unwound(&self, run: impl FnOnce() -> Result<()>) {
        if let Err(e) = caught_sync(run) {
            self.callback_failed(&e);
        }
    }

    /// Report the error of a callback that no caller gets.
    pub(super) fn callback_failed(&self, error: &Error) {
        // An observer that panics does not take the task, or the unwinding thread, with it.
        let told = catch_unwind(AssertUnwindSafe(|| self.inner.hooks.callback_failed(error)));
        if !told.unwrap_or(false) {
            tracing::error!(error = %error, "a transaction callback failed");
        }
    }

    /// Call `observer` with every error of a transaction's end that no caller gets: an
    /// `after_commit` or `after_rollback` callback that failed or panicked after the code that opened the
    /// transaction was dropped, a `COMMIT` that failed then, and an `after_rollback` that failed while the
    /// block's own error was returned. Without an observer they are logged at `error`.
    ///
    /// ```no_run
    /// # use loco_orm::Db;
    /// # fn run(db: &Db) {
    /// db.on_callback_error(|error| eprintln!("callback failed: {error}"));
    /// # }
    /// ```
    pub fn on_callback_error<F>(&self, observer: F)
    where
        F: Fn(&Error) + Send + Sync + 'static,
    {
        self.inner.hooks.add_callback_error(Arc::new(observer));
    }

    /// Wait for the transactions whose caller went away while they ended: their `COMMIT` or
    /// `ROLLBACK`, and the callbacks after it. Call it before the process exits; [`Db::close`] does. Called
    /// from such a callback it returns at once.
    pub async fn finish_callbacks(&self) {
        if CARRYING.try_with(|()| ()).is_ok() {
            return;
        }
        let carrying = &self.inner.carrying;
        loop {
            let idle = carrying.idle.notified();
            tokio::pin!(idle);
            idle.as_mut().enable();
            if carrying.running.load(Ordering::SeqCst) == 0 {
                return;
            }
            idle.await;
        }
    }

    /// Have `capture` called where a transaction is dropped before it ended; what it returns puts the
    /// callbacks back in the caller's context (the framework's own task-locals).
    #[doc(hidden)]
    pub fn __carry_context<F>(&self, capture: F)
    where
        F: Fn() -> Carrier + Send + Sync + 'static,
    {
        self.inner.hooks.set_carrier(Arc::new(capture));
    }
}

/// `run`'s result, or its panic as an error.
pub(super) fn caught_sync(run: impl FnOnce() -> Result<()>) -> Result<()> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|payload| Err(panicked(&*payload)))
}
