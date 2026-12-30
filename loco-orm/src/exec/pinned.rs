//! A [`Db`] pinned to one connection inside an open transaction: Rails'
//! transactional tests (`use_transactional_tests`), where every statement of a
//! test, the app's and the test's own, runs on the same connection and nothing
//! is committed.
//!
//! A pinned handle is still a pool to the code that uses it. What changes is
//! what a transaction is made of: `begin` sends `SAVEPOINT`, a commit `RELEASE
//! SAVEPOINT`, a rollback `ROLLBACK TO SAVEPOINT` (Rails' `SavepointTransaction`
//! under the non-joinable fixture transaction). Its commit callbacks therefore run
//! when the savepoint is released.
//!
//! One connection holds one stack of savepoints, so a block has the connection to
//! itself until it ends, and other tasks wait for it (Rails `lock_threads`).

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin as Pinned;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use tokio::sync::Notify;

use super::statement_guard::{Protection, StatementGuard};
use super::tx_options::BeginPlan;
use super::{instrument, lock, plain, writes, DynExec, TxCore, TxOptions};
use super::{Db, DbInner, PoolConfig, Savepoint, TxFaults};
use super::{Transaction, TransactionOutcome, TransactionState};
use crate::ast::Statement;
use crate::driver::ControlText;
use crate::driver::{self, Row};
use crate::error::{Dialect, Error, Result};
use crate::hidden::Hidden;

/// How long a statement waits for another task's transaction block to end (Rails'
/// `checkout_timeout`).
const WAIT: Duration = Duration::from_secs(5);

type Boxed<'a, T> = Pinned<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The transaction a pinned [`Db`] and its clones run on. Dropping the last one drops the
/// transaction, which rolls back and hands the connection back to the pool.
pub struct Pin {
    /// Hidden: the transaction holds the [`Db`] it came from, which holds this pin.
    tx: Hidden<Transaction<'static>>,
    /// The savepoints open on the connection and the statements running on it, outermost first.
    open: StdMutex<Vec<Open>>,
    /// Woken when `open` shrinks or the pin ends.
    changed: Notify,
    ids: AtomicU64,
    /// Run when the pin ends.
    ending: StdMutex<Vec<Ending>>,
}

type Ending = Box<dyn FnOnce() + Send>;

impl Drop for Pin {
    fn drop(&mut self) {
        self.core().unseal();
        self.finish();
    }
}

/// One entry of [`Pin::open`].
struct Open {
    id: u64,
    /// The task that holds the guard, for a transaction begun without a block.
    owner: Option<Owner>,
    /// Committed while a later one was still open.
    finished: bool,
    /// An outer one rolled back, and this one with it.
    undone: bool,
}

/// A task. The future a runtime blocks on has no id, but stays on its thread.
#[derive(PartialEq, Eq)]
enum Owner {
    Task(tokio::task::Id),
    Thread(std::thread::ThreadId),
}

impl Owner {
    fn now() -> Self {
        tokio::task::try_id().map_or_else(|| Self::Thread(std::thread::current().id()), Self::Task)
    }
}

/// What a protected session answers to that.
const ONE_CONNECTION: &str = "this session has one connection, and nothing may take another";

/// What needs a connection of its own, asked of a pinned handle.
pub fn refused(what: &str) -> Error {
    Error::Configuration(format!(
        "{what} needs a database connection of its own, and a transactional test has only one; \
         use an isolated test"
    ))
}

fn undone() -> Error {
    Error::Configuration(
        "the transaction this one was begun inside has rolled back, and this one with it"
            .to_owned(),
    )
}

fn blocked() -> Error {
    Error::Configuration(format!(
        "waited {} seconds for the test's database connection: another task has a transaction \
         open on it. In a transactional test all tasks share one connection, so a transaction \
         block cannot wait for another task that uses the database; use an isolated test for \
         that",
        WAIT.as_secs()
    ))
}

impl Pin {
    /// The error of a statement sent after the end.
    fn ended(&self) -> Error {
        let what = "the test this database handle belongs to has ended, and its transaction was rolled back";
        match self.core().guard.get() {
            Some(guard) => {
                guard.refuse("this session has ended, and its transaction was rolled back")
            }
            None => Error::Configuration(what.to_owned()),
        }
    }

    fn live(&self) -> bool {
        self.tx.state() == TransactionState::Open
    }

    fn core(&self) -> &Arc<TxCore> {
        &self.tx.core
    }

    /// The guard of a protected pin, for the transactions begun on it: they send their
    /// statements to the connection themselves.
    pub(super) fn guard(&self) -> Option<Arc<StatementGuard>> {
        self.core().guard.get().cloned()
    }

    /// Take the state from open to rolled back; `false` when it had already ended.
    fn close(&self) -> bool {
        let closed = self
            .core()
            .state
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if closed {
            // The session is over, however the `ROLLBACK` goes.
            self.core().unseal();
            self.changed.notify_waiters();
            self.finish();
        }
        closed
    }

    fn finish(&self) {
        let ending = std::mem::take(&mut *lock(&self.ending));
        for run in ending {
            run();
        }
    }

    /// `ROLLBACK` now, whoever else holds the transaction. `false` when it had already ended.
    async fn rollback(&self) -> Result<bool> {
        if !self.close() {
            return Ok(false);
        }
        let core = self.core();
        let mut tx = std::mem::replace(&mut *core.tx.lock().await, driver::Tx::Gone);
        if let Some(guard) = core.guard.get() {
            guard.lift(&mut tx).await?;
        }
        if tx.is_pending() {
            tx.rollback().await?;
        } else {
            let text = core.open.control_text("ROLLBACK");
            core.open.open.store(false, Ordering::Relaxed);
            let traced = core.open.hooks.start_control(&text, core.dialect);
            instrument::finished(traced, tx.rollback_with(text).await)?;
        }
        core.events.close(0, TransactionOutcome::Rollback);
        Ok(true)
    }

    /// Drop the driver's transaction of an ended pin, which rolls it back, unless a statement is
    /// running on it: that statement's end does it.
    fn sweep(&self) {
        if !self.live()
            && let Ok(mut tx) = self.core().tx.try_lock()
        {
            drop(std::mem::replace(&mut *tx, driver::Tx::Gone));
        }
    }

    /// The open savepoint the caller runs in: of the transaction in scope, of the one a callback
    /// was called from, or of a guard this task holds.
    fn innermost(&self, open: &[Open]) -> Option<u64> {
        if open.is_empty() {
            return None;
        }
        let scope = super::scope_now();
        let id_of = |exec: &Option<Arc<dyn DynExec>>| {
            let at = exec.as_ref()?.dyn_tx_ref()?;
            let core = at.core();
            let here = core.pool.pin.as_deref()?;
            std::ptr::eq(here, self).then_some(core.open.under)?
        };
        let inside = [
            id_of(&scope.exec),
            id_of(&scope.caller.and_then(|caller| caller.exec)),
            id_of(&scope.over),
        ];
        let me = Owner::now();
        open.iter()
            .rev()
            .find(|o| inside.contains(&Some(o.id)) || o.owner.as_ref() == Some(&me))
            .map(|o| o.id)
    }

    /// Add an entry to the stack if the innermost open savepoint is the caller's own, or there is
    /// none.
    fn try_enter(self: &Arc<Self>, owned: bool) -> Result<Option<Entry>> {
        if !self.live() {
            return Err(self.ended());
        }
        let mut open = lock(&self.open);
        if open.last().map(|o| o.id) != self.innermost(&open) {
            return Ok(None);
        }
        let id = self.ids.fetch_add(1, Ordering::Relaxed) + 1;
        open.push(Open {
            id,
            owner: owned.then(Owner::now),
            finished: false,
            undone: false,
        });
        drop(open);
        Ok(Some(Entry {
            pin: Arc::clone(self),
            id,
            sent: Arc::default(),
            left: false,
        }))
    }

    /// [`Pin::try_enter`], waiting for the transactions of other tasks to end.
    async fn enter(self: &Arc<Self>, owned: bool) -> Result<Entry> {
        if let Some(entry) = self.try_enter(owned)? {
            return Ok(entry);
        }
        let waiting = async {
            loop {
                let mut changed = std::pin::pin!(self.changed.notified());
                changed.as_mut().enable();
                if let Some(entry) = self.try_enter(owned)? {
                    return Ok(entry);
                }
                changed.await;
            }
        };
        tokio::time::timeout(WAIT, waiting)
            .await
            .map_err(|_| blocked())?
    }

    /// The connection, for the next statement of savepoint `id`.
    async fn connection(&self, id: u64) -> Result<tokio::sync::MutexGuard<'_, driver::Tx>> {
        let core = self.core();
        let mut tx = core.tx.lock().await;
        if !self.live() {
            drop(std::mem::replace(&mut *tx, driver::Tx::Gone));
            return Err(self.ended());
        }
        let gone = lock(&self.open).iter().any(|o| o.id == id && o.undone);
        if gone {
            return Err(undone());
        }
        core.run_pending(&mut tx).await?;
        Ok(tx)
    }

    /// Run one statement. A write of the ORM gets a savepoint, as `save` and `destroy` do in Rails,
    /// so that a constraint it breaks does not abort the test's transaction; a statement the
    /// caller wrote gets none.
    async fn run<T>(
        self: &Arc<Self>,
        saved: bool,
        statement: impl Future<Output = Result<T>> + Send,
    ) -> Result<T> {
        let mut entry = self.enter(false).await?;
        let out = if saved {
            entry.savepoint().await?;
            match statement.await {
                Ok(value) => entry.release().await.map(|()| value),
                Err(error) => {
                    entry.undo().await.ok();
                    Err(error)
                }
            }
        } else {
            statement.await
        };
        drop(entry);
        if self.live() {
            return out;
        }
        self.sweep();
        out.map_err(|_| self.ended())
    }

    pub(crate) fn fetch(self: &Arc<Self>, statement: Statement) -> Boxed<'_, Vec<Row>> {
        let saved = !statement.raw && writes(&statement.sql);
        Box::pin(self.run(saved, self.core().fetch(statement)))
    }

    pub(crate) fn execute(self: &Arc<Self>, statement: Statement) -> Boxed<'_, u64> {
        let saved = !statement.raw && writes(&statement.sql);
        Box::pin(self.run(saved, self.core().execute(statement)))
    }

    /// Begin a transaction on the pin: `plan` with a `SAVEPOINT` in place of its `BEGIN`, and the
    /// id of that savepoint. As in Rails, an isolation level is checked and then has no effect:
    /// the connection's transaction is already open.
    pub(crate) async fn begin(
        self: &Arc<Self>,
        plan: &mut BeginPlan,
        options: &TxOptions,
        owned: bool,
    ) -> Result<(driver::Tx, u64)> {
        let entry = self.enter(owned).await?;
        plan.sql = format!("SAVEPOINT {}", entry.name()).into();
        if self.core().dialect == Dialect::Postgres {
            if options.is_read_only() {
                plan.setup
                    .insert(0, "SET LOCAL transaction_read_only = on".to_owned());
            }
            // A released savepoint hands its `SET LOCAL`s to the transaction around it.
            for name in ["lock_timeout", "statement_timeout"] {
                if plan.setup.iter().any(|sql| sql.contains(name)) {
                    plan.teardown.push(format!("SET LOCAL {name} TO DEFAULT"));
                }
            }
        }
        let id = entry.id;
        Ok((driver::Tx::Nested(Box::new(Nested(entry))), id))
    }
}

/// The name of the savepoint `id`.
fn name(id: u64) -> String {
    format!("loco_test_{id}")
}

/// `COMMIT` or `ROLLBACK` as the transaction with savepoint `under` sends it.
pub fn control(sql: &'static str, under: Option<u64>) -> ControlText {
    match under {
        Some(id) if sql == "COMMIT" => format!("RELEASE SAVEPOINT {}", name(id)).into(),
        Some(id) if sql == "ROLLBACK" => format!("ROLLBACK TO SAVEPOINT {}", name(id)).into(),
        _ => sql.into(),
    }
}

/// A statement that, once it has gone out, runs to its end also when its caller is dropped.
struct Whole {
    out: Arc<AtomicBool>,
    work: Option<Boxed<'static, ()>>,
}

impl Drop for Whole {
    fn drop(&mut self) {
        if let Some(work) = self.work.take()
            && self.out.load(Ordering::Relaxed)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(work);
        }
    }
}

/// A place on the pin's stack. Dropped before it ended, it takes its savepoint back.
struct Entry {
    pin: Arc<Pin>,
    id: u64,
    /// The `SAVEPOINT` went out and nothing ended it.
    sent: Arc<AtomicBool>,
    left: bool,
}

impl Entry {
    fn name(&self) -> String {
        name(self.id)
    }

    /// The connection, for the next statement of this savepoint.
    async fn connection(&self) -> Result<tokio::sync::MutexGuard<'_, driver::Tx>> {
        self.pin.connection(self.id).await
    }

    /// Send `sql`, one of the statements that control this savepoint, reported to the hooks when
    /// `traced`. `sent` is what [`Entry::sent`] becomes when the statement goes out, and not
    /// before: a call given up while it waited for the connection has sent nothing. One given up
    /// later runs to its end, or nobody would know which savepoints there are.
    async fn control(&self, sql: ControlText, traced: bool, sent: bool) -> Result<()> {
        let (pin, id, flag) = (Arc::clone(&self.pin), self.id, Arc::clone(&self.sent));
        let out = Arc::new(AtomicBool::new(false));
        let gone_out = Arc::clone(&out);
        let mut whole = Whole {
            out,
            work: Some(Box::pin(async move {
                let core = pin.core();
                let mut tx = pin.connection(id).await?;
                flag.store(sent, Ordering::Relaxed);
                gone_out.store(true, Ordering::Relaxed);
                if traced {
                    let statement = core.control(sql.into_owned());
                    core.traced_execute(&mut tx, statement).await
                } else {
                    tx.execute(plain(sql.into_owned())).await
                }
                .map(drop)
            })),
        };
        let result = match &mut whole.work {
            Some(work) => work.await,
            None => Ok(()),
        };
        whole.work = None;
        result
    }

    fn sent(&self) -> bool {
        self.sent.load(Ordering::Relaxed)
    }

    fn set_sent(&self, sent: bool) {
        self.sent.store(sent, Ordering::Relaxed);
    }

    async fn savepoint(&self) -> Result<()> {
        let out = self
            .control(format!("SAVEPOINT {}", self.name()).into(), true, true)
            .await;
        self.set_sent(out.is_ok());
        out
    }

    async fn release(&mut self) -> Result<()> {
        if self.is_innermost()
            && let Err(error) = self
                .control(
                    format!("RELEASE SAVEPOINT {}", self.name()).into(),
                    true,
                    false,
                )
                .await
        {
            self.set_sent(true);
            self.undo().await.ok();
            return Err(error);
        }
        self.leave(false);
        Ok(())
    }

    async fn undo(&mut self) -> Result<()> {
        if self.sent() {
            self.control(
                format!("ROLLBACK TO SAVEPOINT {}", self.name()).into(),
                true,
                true,
            )
            .await?;
        }
        self.set_sent(false);
        self.leave(true);
        Ok(())
    }

    fn is_innermost(&self) -> bool {
        lock(&self.pin.open).last().is_some_and(|o| o.id == self.id)
    }

    /// Leave the stack. Savepoints above this one go on when it committed and are undone with it
    /// when it did not.
    fn leave(&mut self, rolled_back: bool) {
        if std::mem::replace(&mut self.left, true) {
            return;
        }
        let mut open = lock(&self.pin.open);
        if let Some(at) = open.iter().position(|o| o.id == self.id) {
            open[at].finished = true;
            if rolled_back {
                for above in &mut open[at + 1..] {
                    above.undone = true;
                }
            }
            while open.last().is_some_and(|o| o.finished) {
                open.pop();
            }
        }
        drop(open);
        self.pin.changed.notify_waiters();
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if self.left {
            return;
        }
        let undone = lock(&self.pin.open)
            .iter()
            .any(|o| o.id == self.id && o.undone);
        if self.sent() && !undone {
            lock(&self.pin.core().pending).push(format!("ROLLBACK TO SAVEPOINT {}", self.name()));
        }
        self.leave(self.sent());
    }
}

/// The driver side of a transaction begun on a pin: its statements go to the pin's connection,
/// between a `SAVEPOINT` and its end. The transaction above it reports them to the hooks.
pub struct Nested(Entry);

impl Nested {
    pub(crate) fn is_pending(&self) -> bool {
        !self.0.sent()
    }

    pub(crate) fn slot_id(&self) -> u64 {
        self.0.pin.core().tx.try_lock().map_or(0, |tx| tx.slot_id())
    }

    /// Send the `SAVEPOINT`, as `sql` (with its query-log comment).
    pub(crate) fn open(&mut self, sql: ControlText) -> Boxed<'_, ()> {
        Box::pin(async move {
            let out = self.send(sql, true).await;
            self.0.set_sent(out.is_ok());
            out
        })
    }

    async fn send(&self, sql: ControlText, sent: bool) -> Result<()> {
        self.0.control(sql, false, sent).await
    }

    pub(crate) fn fetch(&mut self, statement: Statement) -> Boxed<'_, Vec<Row>> {
        Box::pin(async move { self.0.connection().await?.fetch(statement).await })
    }

    pub(crate) fn execute(&mut self, statement: Statement) -> Boxed<'_, u64> {
        Box::pin(async move { self.0.connection().await?.execute(statement).await })
    }

    pub(crate) fn commit(mut self, sql: ControlText) -> Boxed<'static, ()> {
        Box::pin(async move {
            if self.0.sent() && self.0.is_innermost() {
                if let Err(error) = self.send(sql, false).await {
                    self.0.set_sent(true);
                    self.0.undo().await.ok();
                    return Err(error);
                }
            } else {
                // Only checks that there is still something to keep.
                drop(self.0.connection().await?);
            }
            self.0.leave(false);
            Ok(())
        })
    }

    pub(crate) fn rollback(mut self, sql: ControlText) -> Boxed<'static, ()> {
        Box::pin(async move {
            if self.0.sent() {
                let sql = if sql == "ROLLBACK" {
                    control("ROLLBACK", Some(self.0.id))
                } else {
                    sql
                };
                match self.send(sql, true).await {
                    // Rolled back already, by the outer one or the end of the test.
                    Err(Error::Configuration(_)) => {}
                    out => out?,
                }
            }
            self.0.set_sent(false);
            self.0.leave(true);
            Ok(())
        })
    }
}

impl TxCore {
    /// The database this transaction is on: the pinned handle when it is a pin's own (whose pool
    /// has no slot of its own, see `pinned_with`).
    pub(super) fn home(&self) -> Db {
        let pin = self.pin.get().and_then(std::sync::Weak::upgrade);
        Db {
            pin: pin.or_else(|| self.pool.pin.clone()),
            ..self.pool.clone()
        }
    }

    /// Lets the pool of an ended protected session hand out connections again, where the
    /// session had no pool of its own.
    fn unseal(&self) {
        if self
            .guard
            .get()
            .is_some_and(|guard| guard.shares_its_pool())
        {
            self.pool.inner.seal(None);
        }
    }
}

impl DbInner {
    fn seal(&self, seal: Option<&driver::slots::Seal>) {
        for pool in std::iter::once(&self.pool).chain(&self.replica) {
            pool.seal(seal.cloned());
        }
    }
}

impl Db {
    /// The pin this handle runs on while its transaction is open.
    pub(crate) fn live_pin(&self) -> Option<&Arc<Pin>> {
        self.pin.as_ref().filter(|pin| pin.live())
    }

    /// The pinned transaction, while it is open.
    pub(crate) fn pin_tx(&self) -> Option<&Transaction<'static>> {
        self.live_pin().map(|pin| &*pin.tx)
    }

    /// `Err` on a pinned handle: `what` needs a connection of its own, which would not see the
    /// test's rows and would commit to the shared database.
    pub(crate) fn refuse_pinned(&self, what: &str) -> Result<()> {
        if self.pin.is_none() {
            return Ok(());
        }
        match self.guard() {
            Some(guard) => Err(guard.refuse(ONE_CONNECTION)),
            None => Err(refused(what)),
        }
    }
}

impl Db {
    /// A handle on this database pinned to one connection, inside a `BEGIN`
    /// that is never committed.
    ///
    /// Every clone of the returned handle runs its statements on that one
    /// connection, so a test, the handlers it calls and the jobs and tasks they
    /// start see each other's writes. A transaction opened on it (`transaction`,
    /// `begin`) is a savepoint. Committing it runs its `after_commit` callbacks
    /// and keeps its writes only until the outer transaction ends. When the last
    /// clone drops, the transaction is rolled back and the connection goes back
    /// to the pool unchanged.
    ///
    /// A write of the ORM takes a savepoint too, so on PostgreSQL a broken
    /// constraint undoes that write only. A raw statement takes none: when it
    /// fails, PostgreSQL refuses every later statement, as in Rails.
    ///
    /// While one task has a transaction open, statements of other tasks wait
    /// until it ends. After 5 seconds they fail: a transaction block that waits
    /// for a task that uses the database can never end.
    ///
    /// The isolation level of a transaction is checked and has no effect, and
    /// reads sent to a replica run on the pinned connection. What needs a
    /// second connection ([`Db::acquire`], migrations) is refused.
    ///
    /// Pinning a handle that is already pinned returns another handle on the
    /// same connection.
    ///
    /// # Errors
    /// Fails if no connection can be checked out or `BEGIN` fails.
    pub async fn pinned(&self) -> Result<Self> {
        if self.live_pin().is_some() {
            return Ok(self.clone());
        }
        self.pinned_with(&TxOptions::new(), None).await
    }

    /// [`Db::pinned`] for a session that must not change the database: a console or a
    /// one-off expression.
    ///
    /// Under [`Protection::ReadOnly`] the database refuses the writes. The handle gets a pool
    /// of its own whose SQLite connections are opened read-only and whose PostgreSQL sessions
    /// default to read-only transactions, and the pinned transaction is `READ ONLY`. An
    /// in-memory SQLite database has no other connection to open, so its own is made
    /// `query_only` until [`Db::unpin`].
    ///
    /// The transaction is the only way to the database, in a sandbox too: [`Db::begin`] on the
    /// handle is a savepoint of it, and anything that would take a second connection, such as
    /// [`Db::acquire`], is [`Error::Refused`], also after the transaction has ended.
    /// Nothing is committed, so `after_commit` callbacks do not run.
    ///
    /// Under both protections a statement runs only when its kind is known: reads, and in a
    /// sandbox also changes to rows, tables, indexes, views, types and sequences. One statement
    /// is sent at a time. Transaction control, `SET`, `PRAGMA` with a value, `DO`, `CALL`,
    /// `COPY`, `ATTACH` and all the rest is [`Error::Refused`], and so is a call to a function
    /// that is volatile (PostgreSQL) or not deterministic (SQLite) and not known to be
    /// harmless, also when a PostgreSQL view makes the call. After each statement the transaction is checked; once it is no longer the one
    /// that was opened, everything is refused ([`Db::protection_lost`]).
    ///
    /// Not covered: what a function, operator, cast or trigger defined in the database does
    /// when it is declared stable or immutable, or is not called by name. A role with few rights
    /// is the only guard against those.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is already pinned; else fails if no connection
    /// can be opened or the transaction does not start.
    pub async fn pinned_protected(&self, protection: Protection) -> Result<Self> {
        if self.is_pinned() {
            return Err(Error::Configuration(
                "pinned_protected: the database is already pinned".to_string(),
            ));
        }
        let in_memory =
            self.inner.dialect == Dialect::Sqlite && driver::is_in_memory(&self.inner.config.url);
        let options = TxOptions::new();
        if in_memory {
            return self.pinned_with(&options, Some((protection, true))).await;
        }
        let read_only = protection == Protection::ReadOnly;
        let options = if !read_only {
            options
        } else if self.inner.dialect == Dialect::Sqlite {
            // `BEGIN IMMEDIATE` asks for the write lock.
            options.deferred()
        } else {
            options.read_only()
        };
        self.session_copy(read_only)
            .await?
            .pinned_with(&options, Some((protection, false)))
            .await
    }

    /// The statements refused since the last call, each with its reason, whether the refusal
    /// came from the guard or from the database. Empty for a handle that is not protected.
    #[must_use]
    pub fn take_refusals(&self) -> Vec<String> {
        self.guard()
            .map(StatementGuard::take_refusals)
            .unwrap_or_default()
    }

    /// Why nothing more runs on this protected handle: its transaction ended or changed.
    #[must_use]
    pub fn protection_lost(&self) -> Option<String> {
        self.guard().and_then(StatementGuard::session_broken)
    }

    /// `other`, held as this protected handle is: a session that may not write one database of an
    /// app may not write another. Its refusals are told with those of this handle, and a lost
    /// transaction of it is a lost session. On a handle that is not protected, `other` as it is.
    #[doc(hidden)]
    pub async fn __protect(&self, other: Self) -> Result<Self> {
        let Some(guard) = self.guard() else {
            return Ok(other);
        };
        let held = other.pinned_protected(guard.protection()).await?;
        guard.watch(held.clone());
        Ok(held)
    }

    /// What protects this handle; `None` unless it came from [`Db::pinned_protected`].
    #[must_use]
    pub fn protection(&self) -> Option<Protection> {
        self.guard().map(StatementGuard::protection)
    }

    fn guard(&self) -> Option<&StatementGuard> {
        self.pin
            .as_deref()
            .and_then(|pin| pin.tx.core.guard.get())
            .map(|guard| &**guard)
    }

    /// A handle on the same database with a pool of its own, which cannot write when
    /// `read_only`.
    async fn session_copy(&self, read_only: bool) -> Result<Self> {
        let from = &*self.inner;
        let mut config = PoolConfig {
            read_only: read_only || from.config.read_only,
            lazy: true,
            min_connections: 0,
            journal_mode: None,
            ..from.config.clone()
        };
        // These write the file.
        config.pragmas.retain(|(name, _)| {
            !["journal_mode", "auto_vacuum", "page_size", "encoding"]
                .iter()
                .any(|writes| name.eq_ignore_ascii_case(writes))
        });
        if read_only && from.dialect == Dialect::Postgres {
            config
                .session_variables
                .push(("default_transaction_read_only".to_owned(), "on".to_owned()));
        }
        let pool = driver::Pool::connect(&config).await?;
        Ok(Self {
            pin: None,
            scoped: None,
            inner: Arc::new(DbInner {
                tx_faults: TxFaults::default(),
                carrying: super::carry::Carrying::default(),
                pool,
                replica: None,
                async_destroyer: from.async_destroyer.clone(),
                async_queries: from.async_queries,
                clock: from.clock.clone(),
                dialect: from.dialect,
                hooks: from.hooks.clone(),
                concurrent: false,
                shared_cache: from.shared_cache,
                read_uncommitted: from.read_uncommitted,
                min_connections: 0,
                waiting: std::sync::atomic::AtomicUsize::new(0),
                eager_transactions: std::sync::atomic::AtomicBool::new(false),
                advisory_locks: from.advisory_locks,
                foreign_keys: from.foreign_keys,
                schema_cache_lazy: from.schema_cache_lazy,
                session_variables: config.session_variables.clone(),
                query_cache: from.query_cache,
                config,
            }),
            ..self.clone()
        })
    }

    async fn pinned_with(
        &self,
        options: &TxOptions,
        protection: Option<(Protection, bool)>,
    ) -> Result<Self> {
        let base = Self {
            pin: None,
            scoped: None,
            ..self.clone()
        };
        let begun = base.begin_planned(options, false).await?;
        if let Some((protection, in_memory)) = protection {
            let guard = StatementGuard::install(
                &mut *begun.core.tx.lock().await,
                self.inner.dialect,
                protection,
                in_memory,
            )
            .await?;
            let _ = begun.core.guard.set(Arc::new(guard));
        }
        begun.__fixture();
        let tx = Transaction::<'static> {
            core: Arc::clone(&begun.core),
            _db: PhantomData,
            block: None,
            note: None,
        };
        drop(begun);
        let pin = Arc::new(Pin {
            tx: Hidden::new(tx),
            open: StdMutex::default(),
            changed: Notify::new(),
            ids: AtomicU64::new(0),
            ending: StdMutex::default(),
        });
        let core = &pin.tx.core;
        let _ = core.pin.set(Arc::downgrade(&pin));
        if core.guard.get().is_some() {
            // The session has its connection. Whatever asks the pool for another, now or after
            // the transaction has ended, would be outside it.
            let of = Arc::downgrade(core);
            let seal: driver::slots::Seal =
                Arc::new(
                    move || match of.upgrade().as_deref().and_then(|core| core.guard.get()) {
                        Some(guard) => guard.refuse(ONE_CONNECTION),
                        None => Error::Refused(ONE_CONNECTION.to_owned()),
                    },
                );
            self.inner.seal(Some(&seal));
        }
        Ok(Self {
            pin: Some(pin),
            scoped: None,
            ..self.clone()
        })
    }

    /// Takes the savepoint `name` in the pinned transaction (Rails
    /// `connection.create_savepoint(name)`). The guard's
    /// [`Savepoint::rollback_to`] undoes what ran after it, and
    /// [`Savepoint::release`] ends it.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is not pinned (a pool has no
    /// connection to hold the savepoint on); else the statement's error.
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        if !self.is_pinned() {
            return Err(Error::Configuration(format!(
                "savepoint `{name}`: the database is not pinned; call `Db::pinned` first"
            )));
        }
        match self.pin_tx() {
            Some(tx) => {
                // After every transaction another task has open.
                if let Some(pin) = self.live_pin() {
                    drop(pin.enter(false).await?);
                }
                tx.savepoint(name).await
            }
            None => Err(Error::Configuration(format!(
                "savepoint `{name}`: the pool is pinned, not this handle; call `Db::pinned`"
            ))),
        }
    }

    /// Rolls the pinned transaction back now and unpins the connection,
    /// instead of waiting for the last handle to drop. A statement sent on the
    /// handle or a clone afterwards fails: it does not go to the pool. Returns
    /// `false` when something already ended the transaction.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is not pinned; else the
    /// statement's error.
    pub async fn unpin(&self) -> Result<bool> {
        if !self.is_pinned() {
            return Err(Error::Configuration(
                "unpin: the database is not pinned".to_string(),
            ));
        }
        match self.live_pin() {
            Some(pin) => pin.rollback().await,
            None => self.connection_pool().unpin_connection().await,
        }
    }

    /// Run `end` when this handle's pin ends. `false`, and `end` is dropped, when it has none.
    #[doc(hidden)]
    pub fn __at_end(&self, end: impl FnOnce() + Send + 'static) -> bool {
        let Some(pin) = self.live_pin() else {
            return false;
        };
        lock(&pin.ending).push(Box::new(end));
        true
    }

    /// [`Db::unpin`] for a `Drop`: the rollback is left to the driver. Does nothing on a handle
    /// that is not pinned.
    #[doc(hidden)]
    pub fn __end_pin(&self) {
        if let Some(pin) = self.live_pin()
            && pin.close()
        {
            pin.core().open.open.store(false, Ordering::Relaxed);
            pin.sweep();
        }
    }
}

/// Stops the statements a [`Db`] is running, from another task: what Ctrl-C needs in a console.
/// Made by [`Db::canceller`].
#[derive(Clone)]
pub struct Canceller {
    db: Arc<DbInner>,
    /// The pinned connection.
    held: Option<i64>,
}

impl Canceller {
    /// Asks the database to stop what runs now (Rails `cancel_any_running_query`). Each stopped
    /// statement fails with its error; with nothing running nothing happens.
    pub async fn cancel(&self) {
        self.db.pool.cancel_running(self.held).await;
        if let Some(replica) = &self.db.replica {
            replica.cancel_running(None).await;
        }
    }
}

impl Db {
    /// A [`Canceller`] for this database. From here on every connection taken from the pool is
    /// first asked for its number, one short query, so this is for a console and not a server.
    ///
    /// # Errors
    /// The error of asking the pinned connection for its number.
    pub async fn canceller(&self) -> Result<Canceller> {
        let held = if let Some(pin) = self.live_pin() {
            let sql = match self.inner.dialect {
                Dialect::Postgres => "SELECT pg_backend_pid()::int8",
                Dialect::Sqlite => "SELECT loco_orm_interrupt_token()",
            };
            let mut tx = pin.tx.core.tx.lock().await;
            let rows = tx.fetch(plain(sql.to_owned())).await?;
            drop(tx);
            rows.first()
                .map(|row| row.get_i64(0))
                .transpose()?
                .flatten()
        } else {
            None
        };
        for pool in std::iter::once(&self.inner.pool).chain(&self.inner.replica) {
            pool.track();
        }
        Ok(Canceller {
            db: Arc::clone(&self.inner),
            held,
        })
    }
}
