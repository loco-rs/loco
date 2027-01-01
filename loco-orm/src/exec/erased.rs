//! Executor erasure: one copy of a write path for every executor.
//!
//! The write and load paths are generic over [`Executor`], so each executor type a program
//! uses (a pool, a transaction, a savepoint, a guard over any of them) gets its own copy of
//! every function on the path, per model. [`DynExec`] is the object-safe face of an
//! executor and [`Erased`] puts it back behind [`Executor`]: a path that takes `Erased` is
//! compiled once per model, whatever it runs on. The price is a boxed future per statement
//! and an indirect call per question asked of the executor.

use std::cell::Cell;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::panic::Location;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use super::TxRef;
use super::{sealed, Db, Deferred, DeletingRows, Dialect, Executor, Hooks, Isolation, Savepoint};
use crate::ast::{AssociationUse, Statement};
use crate::driver::{Row, RowCursor};
use crate::error::Result;
use crate::types::Timestamp;

/// A boxed future borrowing the executor.
pub type DynFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// An executor behind [`DynExec`]: answers every call as the executor it was made from.
/// It carries none of the marker traits (`Primary`, `InTransaction`, ..): a path takes it
/// only after those were checked on the executor it was handed.
#[derive(Clone, Copy)]
#[allow(clippy::redundant_pub_crate, reason = "`pub` would show in tests/ui")]
pub(crate) struct Erased<'a> {
    inner: &'a dyn DynExec,
}

impl<'a> Erased<'a> {
    /// The executor behind `inner` when that is itself a face ([`Current`], another `Erased`): each
    /// face boxes the future of every statement that goes through it.
    pub(crate) fn new(inner: &'a dyn DynExec) -> Self {
        Self {
            inner: inner.dyn_face().unwrap_or(inner),
        }
    }

    fn exec(&self) -> &dyn DynExec {
        self.inner
    }
}

impl sealed::Sealed for Erased<'_> {}

/// The executor statements run on when none is named: the transaction or database of the
/// enclosing [`Db::scope`]; there is no process-wide default. Resolved once, by [`Current::get`]; answers every call as that
/// executor does.
#[derive(Clone)]
pub struct Current(pub(crate) Slot);

/// The executor a scope holds.
#[derive(Clone)]
pub enum Slot {
    Shared(Arc<dyn DynExec>),
}

impl Current {
    fn exec(&self) -> &dyn DynExec {
        let Slot::Shared(inner) = &self.0;
        &**inner
    }
}

impl sealed::Sealed for Current {}

/// Declares [`DynExec`] (the object-safe face of an [`Executor`]: every method of the
/// trait, futures boxed), implements it for every executor, and implements [`Executor`] for
/// each listed type by forwarding to its `inner` [`DynExec`] (a reference or an `Arc`).
/// `async` methods return a boxed future of the listed type.
macro_rules! dyn_exec {
    (for [$($ty:ty),*]; $methods:tt) => {
        dyn_exec!(@trait $methods);
        $(impl Executor for $ty {
            type __At<'y> = Self;
            fn __at(&self) -> crate::exec::By<'_, Self> {
                crate::exec::By::Ref(self)
            }
            dyn_exec!(@forward $methods);
        })*
    };
    (@trait {$($kind:ident $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty;)*}) => {
        /// [`Executor`] made object-safe: what a [`Run::on`] scope holds.
        #[doc(hidden)]
        #[allow(private_interfaces)]
        pub trait DynExec: Send + Sync {
            $(dyn_exec!(@sig $kind $dyn ($($arg: $t),*) -> $ret);)*
        }
        impl<E: Executor> DynExec for E {
            $(dyn_exec!(@blanket $kind $name $dyn ($($arg: $t),*) -> $ret);)*
        }
    };
    (@forward {$($kind:ident $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty;)*}) => {
        $(dyn_exec!(@to_dyn $kind $name $dyn ($($arg: $t),*) -> $ret);)*
    };
    (@sig share $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self) -> $ret;
    };
    (@blanket share $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self) -> $ret {
            self.$name()
        }
    };
    (@to_dyn share $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $name(&self) -> $ret {
            self.slotted()
        }
    };
    (@sig face $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self) -> $ret;
    };
    (@blanket face $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self) -> $ret {
            self.$name()
        }
    };
    (@to_dyn face $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $name(&self) -> $ret {
            let inner = self.exec();
            Some(inner.$dyn().unwrap_or(inner))
        }
    };
    (@sig sync $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self, $($arg: $t),*) -> $ret;
    };
    (@sig async $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self, $($arg: $t),*) -> DynFuture<'_, $ret>;
    };
    (@blanket sync $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self, $($arg: $t),*) -> $ret {
            self.$name($($arg),*)
        }
    };
    (@blanket async $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $dyn(&self, $($arg: $t),*) -> DynFuture<'_, $ret> {
            Box::pin(self.$name($($arg),*))
        }
    };
    (@to_dyn sync $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $name(&self, $($arg: $t),*) -> $ret {
            self.exec().$dyn($($arg),*)
        }
    };
    // Boxed for a bare database as well: a caller's future ends here, instead of holding (and
    // proving `Send` for) the pool, the transaction and the driver.
    (@to_dyn async $name:ident $dyn:ident ($($arg:ident: $t:ty),*) -> $ret:ty) => {
        fn $name(&self, $($arg: $t),*) -> impl Future<Output = Result<$ret>> + Send {
            self.exec().$dyn($($arg),*)
        }
    };
}

dyn_exec!(for [Erased<'_>, Current]; {
    sync dialect dyn_dialect() -> Dialect;
    sync now dyn_now() -> Timestamp;
    share __share dyn_share() -> Slotted;
    face __face dyn_face() -> Option<&dyn DynExec>;
    async __fetch dyn_fetch(statement: Statement) -> Vec<Row>;
    async __stream dyn_stream(statement: Statement) -> RowCursor;
    async __fetch_first dyn_fetch_first(statement: Statement) -> Option<Row>;
    async __execute dyn_execute(statement: Statement) -> u64;
    sync __defer dyn_defer(deferred: Deferred) -> Result<()>;
    sync __deleting dyn_deleting() -> Option<&DeletingRows>;
    sync __destroyed dyn_destroyed() -> Option<&DeletingRows>;
    sync __later dyn_later(key: String, columns: Vec<&'static str>, own: bool, statement: Statement) -> bool;
    sync __take_later dyn_take_later(key: &str, for_good: bool) -> Option<Vec<&'static str>>;
    sync __lock_moved dyn_lock_moved(key: &str, note: bool) -> bool;
    sync __in_transaction dyn_in_transaction() -> bool;
    sync __cache dyn_cache() -> Option<super::cache::CacheHandle>;
    sync transaction_uuid dyn_transaction_uuid() -> Option<String>;
    sync transaction_isolation dyn_transaction_isolation() -> Option<Isolation>;
    sync __tx_ref dyn_tx_ref() -> Option<TxRef<'_>>;
    sync __in_block dyn_in_block() -> bool;
    sync __no_touch dyn_no_touch(table: &str) -> bool;
    sync __suppressed dyn_suppressed(table: &str) -> bool;
    sync __preventing_writes dyn_preventing_writes() -> bool;
    sync __bare_conn dyn_bare_conn() -> bool;
    async __savepoint dyn_savepoint() -> Option<Savepoint<'_>>;
    sync __report dyn_report(uses: &[AssociationUse]) -> Result<()>;
    sync __instantiated dyn_instantiated(model: &'static str, count: usize) -> ();
    sync __target_verified dyn_target_verified(key: &str) -> bool;
    sync __verified dyn_verified(key: String) -> ();
    sync __dirty_cache dyn_dirty_cache() -> ();
    sync __hooks dyn_hooks() -> Option<&Arc<Hooks>>;
    sync __pool dyn_pool() -> Option<&Db>;
    sync __as_db dyn_as_db() -> Option<&Db>;
    sync __bulk_pool dyn_bulk_pool() -> Option<&Db>;
});

thread_local! {
    /// Where in the program the terminal now being polled was called (the `↳` line of the SQL
    /// log).
    static SOURCE: Cell<Option<&'static Location<'static>>> = const { Cell::new(None) };
}

/// Set once a statement hook is registered anywhere, or a deprecated association used: until then no terminal tracks its call
/// site, which keeps the cost of this to one load and one branch.
static LISTENING: AtomicBool = AtomicBool::new(false);

/// Whether any statement hook was ever registered.
#[doc(hidden)]
#[inline]
pub fn __listening() -> bool {
    LISTENING.load(Ordering::Relaxed)
}

/// A statement hook was registered, or a deprecated association is about to be used.
pub fn track_sources() {
    LISTENING.store(true, Ordering::Relaxed);
}

pin_project_lite::pin_project! {
    /// A terminal's future, with its call site in scope while it is polled.
    #[doc(hidden)]
    pub struct Sourced<F> {
        #[pin]
        fut: F,
        at: Option<&'static Location<'static>>,
    }
}

/// Puts the previous call site back, also when the poll panics.
struct Restore(Option<&'static Location<'static>>);

impl Drop for Restore {
    fn drop(&mut self) {
        SOURCE.set(self.0);
    }
}

impl<F: Future> Future for Sourced<F> {
    type Output = F::Output;

    #[inline]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let this = self.project();
        let _restore = this.at.map(|at| Restore(SOURCE.replace(Some(at))));
        this.fut.poll(cx)
    }
}

/// `fut` with `at` as the call site its statements report, once anything listens. No
/// allocation: a thread-local swap around each poll.
#[doc(hidden)]
#[allow(
    clippy::inline_always,
    reason = "a call here copies the whole future twice more"
)]
#[inline(always)]
pub fn __source<F: Future>(at: &'static Location<'static>, fut: F) -> Sourced<F> {
    Sourced {
        fut,
        at: tracked(at),
    }
}

/// The call site to track: none until something listens.
fn tracked(at: &'static Location<'static>) -> Option<&'static Location<'static>> {
    __listening().then(|| reported_source(at))
}

/// A terminal the ORM calls on the program's behalf (`find_or_create_by` reading first) reports
/// the program's call, not its own.
#[cold]
fn reported_source(at: &'static Location<'static>) -> &'static Location<'static> {
    if at.file().starts_with(orm_source_dir()) {
        current_source().unwrap_or(at)
    } else {
        at
    }
}

/// This crate's `src/` as [`Location::file`] spells it.
fn orm_source_dir() -> &'static str {
    let here = Location::caller().file();
    here.strip_suffix("exec/erased.rs")
        .or_else(|| here.strip_suffix("exec\\erased.rs"))
        .unwrap_or(here)
}

/// The call site of the terminal now running, if any.
pub(super) fn current_source() -> Option<&'static Location<'static>> {
    SOURCE.get()
}

/// A statement waiting to run: `.await` runs it on the executor in scope ([`Current`]: the
/// enclosing transaction or [`Db::scope`]); `.on(&e)` runs it on `e`
/// (Rails `Post.connected_to(..)`). `K` is [`AnyExec`] for a read, [`PrimaryOnly`] for a write.
///
/// A write that is dropped without having been awaited did not run; a debug build says so in the
/// log (`let _ = post.destroy();` silences the compiler's warning).
#[must_use = "a statement does nothing until it is awaited: add `.await`"]
pub struct Run<F, K = AnyExec>(F, Unawaited, PhantomData<K>);

/// The markers of [`Run`].
#[doc(hidden)]
pub trait RunKind {
    /// Whether the statement writes.
    const WRITES: bool;
}
impl RunKind for AnyExec {
    const WRITES: bool = false;
}
impl<W> RunKind for PrimaryOnly<W> {
    const WRITES: bool = true;
}
impl RunKind for Locking {
    const WRITES: bool = false;
}

/// Reports a write that is dropped before it is awaited. Empty in a release build.
struct Unawaited {
    /// Where the write was built; `None` for a read, and once the write is handed on.
    #[cfg(debug_assertions)]
    built: Option<&'static Location<'static>>,
}

impl Unawaited {
    #[track_caller]
    const fn new(writes: bool) -> Self {
        #[cfg(not(debug_assertions))]
        let _ = writes;
        Self {
            #[cfg(debug_assertions)]
            built: if writes {
                Some(Location::caller())
            } else {
                None
            },
        }
    }

    const fn awaited(self) {
        std::mem::forget(self);
    }
}

#[cfg(debug_assertions)]
impl Drop for Unawaited {
    fn drop(&mut self) {
        // A panic drops whatever it finds; what it says is enough.
        if let Some(built) = self.built.filter(|_| !std::thread::panicking()) {
            tracing::warn!(
                target: "loco_orm::unawaited",
                place = %built,
                "a write was built and never awaited, so it did not run: add `.await`"
            );
        }
    }
}

/// [`Run`]'s marker for a read: any executor runs it.
pub struct AnyExec;
/// [`Run`]'s marker for a write of kind `W`: only an executor that [`Suits`](super::Suits) it
/// runs it (a `Connection` takes only one-statement writes).
pub struct PrimaryOnly<W = super::SingleStatement>(PhantomData<W>);
/// [`Run`]'s marker for a row-locking read: only a [`Lockable`](Lockable) executor runs it.
pub struct Locking;

impl<F: IntoFuture, K> Run<F, K> {
    fn scoped(self, slot: Slotted) -> Run<On<F>, K> {
        Run(On(self.0, slot), self.1, PhantomData)
    }
}

impl<F: IntoFuture, K: RunKind> Run<F, K> {
    #[doc(hidden)]
    #[track_caller]
    pub const fn __new(fut: F) -> Self {
        Self(fut, Unawaited::new(K::WRITES), PhantomData)
    }
}

impl<C: FnOnce() -> T, T: Future, K: RunKind> Run<Lazy<C>, K> {
    /// A statement whose body `start` builds only when it is awaited, so the statement holds
    /// its arguments, not the whole future, until then (debug builds copy it at every move).
    #[doc(hidden)]
    #[track_caller]
    pub const fn __lazy(start: C) -> Self {
        Self(
            Lazy { start, at: None },
            Unawaited::new(K::WRITES),
            PhantomData,
        )
    }

    /// [`__lazy`](Self::__lazy) for a terminal called at `at`, which its statements report.
    #[doc(hidden)]
    #[track_caller]
    pub const fn __terminal(at: &'static Location<'static>, start: C) -> Self {
        Self(
            Lazy {
                start,
                at: Some(at),
            },
            Unawaited::new(K::WRITES),
            PhantomData,
        )
    }
}

impl<F: IntoFuture> Run<F, AnyExec> {
    /// Run on `on` instead of the executor in scope. A database whose transaction block is open
    /// where the statement is awaited runs in that transaction (Rails).
    pub fn on<E: Executor>(self, on: &E) -> Run<On<F>> {
        self.scoped(on.__handle())
    }
}

impl<F: IntoFuture, W> Run<F, PrimaryOnly<W>> {
    /// Run on `on` instead of the executor in scope. A database whose transaction block is open
    /// where the statement is awaited runs in that transaction (Rails).
    pub fn on<E: super::Suits<W>>(self, on: &E) -> Run<On<F>, PrimaryOnly<W>> {
        self.scoped(on.__handle())
    }
}

impl<F: IntoFuture> Run<F, Locking> {
    /// Run on `on` instead of the executor in scope; `on` must be able to take row locks.
    pub fn on<E: Lockable>(self, on: &E) -> Run<On<F>, Locking> {
        self.scoped(on.__handle())
    }
}

impl<F: IntoFuture, K> IntoFuture for Run<F, K> {
    type Output = F::Output;
    type IntoFuture = F::IntoFuture;
    fn into_future(self) -> F::IntoFuture {
        self.1.awaited();
        self.0.into_future()
    }
}

/// A [`Run`] body built when awaited.
#[doc(hidden)]
pub struct Lazy<C> {
    start: C,
    at: Option<&'static Location<'static>>,
}

impl<C: FnOnce() -> T, T: Future> IntoFuture for Lazy<C> {
    type Output = T::Output;
    type IntoFuture = Sourced<T>;
    fn into_future(self) -> Sourced<T> {
        Sourced {
            fut: (self.start)(),
            at: self.at.and_then(tracked),
        }
    }
}

/// A [`Run`] body and the executor [`Run::on`] named: awaited, the body runs in its scope.
#[doc(hidden)]
pub struct On<F>(F, Slotted);

impl<F: IntoFuture> IntoFuture for On<F> {
    type Output = F::Output;
    type IntoFuture = super::scoped::Scoped<F::IntoFuture>;
    fn into_future(self) -> Self::IntoFuture {
        super::on_scope((self.1).0, self.0.into_future())
    }
}

/// An executor as a statement's scope holds it: owned, so it outlives the borrow [`Run::on`]
/// was given.
#[doc(hidden)]
pub struct Slotted(pub(crate) Arc<dyn DynExec>);

impl Slotted {
    pub(crate) fn of<E: Executor + 'static>(e: E) -> Self {
        Self(Arc::new(e))
    }
}

impl Current {
    fn slotted(&self) -> Slotted {
        let Slot::Shared(inner) = &self.0;
        Slotted(Arc::clone(inner))
    }
}

impl Erased<'_> {
    fn slotted(&self) -> Slotted {
        self.exec().dyn_share()
    }
}

/// An executor that can take row locks: the primary, not a `Replica`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot take row locks; `lock` and `for_share` run on the primary (`Db`, `Connection`, `Transaction` or `Savepoint`)",
    label = "this executor reads a replica"
)]
pub trait Lockable: super::Executor {}

impl Lockable for super::Db {}
impl Lockable for super::Connection {}
impl Lockable for super::Transaction<'_> {}
impl Lockable for super::Savepoint<'_> {}
impl<E: Lockable> Lockable for super::Cached<'_, E> {}
impl<E: super::Executor> Lockable for super::AsPrimary<'_, E> {}
impl<E: Lockable> Lockable for super::PreventWrites<'_, E> {}
impl Lockable for super::Current {}
