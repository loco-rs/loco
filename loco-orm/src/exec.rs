//! Executors: the pool, a dedicated connection, transactions and savepoints
//! (SPEC §7). Every typed operation takes `&E where E: Executor`; nothing reads a
//! connection from ambient state.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use tokio::sync::Mutex;

use crate::ast::Statement;
use crate::driver::{self, PoolConfig, Row};
pub use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{truncate_micros, Timestamp};

/// Source of the timestamps Loco writes (`created_at`, `updated_at`).
pub trait Clock: Send + Sync + 'static {
    /// The current instant.
    fn now(&self) -> Timestamp;
}

/// The wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        chrono::Utc::now()
    }
}

/// A clock that always reports the same instant; for tests and replays.
#[derive(Clone, Copy, Debug)]
pub struct FixedClock(pub Timestamp);

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// How to open a database.
#[derive(Clone)]
pub struct ConnectOptions {
    url: String,
    max_connections: u32,
    min_connections: u32,
    acquire_timeout: Duration,
    idle_timeout: Option<Duration>,
    max_lifetime: Option<Duration>,
    lock_timeout: Option<Duration>,
    replica_url: Option<String>,
    clock: Arc<dyn Clock>,
}

impl ConnectOptions {
    /// Options for a URL (`sqlite:…` or `postgres://…`), with the defaults of §7.1.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            max_connections: 10,
            min_connections: 0,
            acquire_timeout: Duration::from_secs(5),
            idle_timeout: Some(Duration::from_secs(600)),
            max_lifetime: Some(Duration::from_mins(30)),
            lock_timeout: Some(Duration::from_secs(5)),
            replica_url: None,
            clock: Arc::new(SystemClock),
        }
    }

    /// Largest number of pooled connections.
    #[must_use]
    pub const fn max_connections(mut self, n: u32) -> Self {
        self.max_connections = n;
        self
    }

    /// Connections kept open while idle.
    #[must_use]
    pub const fn min_connections(mut self, n: u32) -> Self {
        self.min_connections = n;
        self
    }

    /// How long to wait for a free connection before `Error::PoolTimeout`.
    #[must_use]
    pub const fn acquire_timeout(mut self, d: Duration) -> Self {
        self.acquire_timeout = d;
        self
    }

    /// Close connections idle for longer than this.
    #[must_use]
    pub const fn idle_timeout(mut self, d: Option<Duration>) -> Self {
        self.idle_timeout = d;
        self
    }

    /// Retire connections older than this.
    #[must_use]
    pub const fn max_lifetime(mut self, d: Option<Duration>) -> Self {
        self.max_lifetime = d;
        self
    }

    /// How long a statement waits for a lock (SQLite `busy_timeout`).
    // TODO(spec §7.5): PostgreSQL `lock_timeout` and the statement timeout are not applied yet.
    #[must_use]
    pub const fn lock_timeout(mut self, d: Option<Duration>) -> Self {
        self.lock_timeout = d;
        self
    }

    /// Read `db.replica()` from this URL. Without it the replica reads the primary.
    #[must_use]
    pub fn replica_url(mut self, url: impl Into<String>) -> Self {
        self.replica_url = Some(url.into());
        self
    }

    /// Replace the clock.
    pub fn clock(mut self, clock: impl Clock) -> Self {
        self.clock = Arc::new(clock);
        self
    }
}

pub(crate) mod sealed {
    pub trait Sealed {}
}

/// Something statements can be run on. Sealed.
pub trait Executor: sealed::Sealed + Send + Sync {
    /// The dialect.
    fn dialect(&self) -> Dialect;
    /// The clock, truncated to microseconds.
    fn now(&self) -> Timestamp;
    /// Run a statement that returns rows.
    #[doc(hidden)]
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send;
    /// Run a statement and return the number of affected rows.
    #[doc(hidden)]
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send;
}

/// An executor on which several statements are one atomic unit. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not atomic; this operation sends several statements and needs a `Transaction` or a `Savepoint`",
    label = "run this inside `db.transaction(..)`"
)]
pub trait Atomic: Executor {}

/// An executor that reaches the primary database and may write through the typed
/// API (D54). `Replica` is the one executor that is not `Primary`. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a read-only executor; typed writes need the primary (`Db`, `Connection`, `Transaction` or `Savepoint`)",
    label = "this executor cannot write"
)]
pub trait Primary: Executor {}

/// An executor that can run a transaction block (SPEC §7.2). On a `Db` the block is a
/// transaction; on a `Transaction` or `Savepoint` it is a savepoint of the open one.
/// Sealed.
///
/// The concrete types have the same method inherently, and there the returned future
/// is `Send`. Through a generic `E: Transact` it is not known to be `Send`; generic
/// code that must be `Send` takes `&(impl Atomic + Primary)` and lets its caller open
/// the block.
pub trait Transact: Primary {
    /// What the block receives.
    type Tx<'a>: Atomic + Primary;

    /// Run `f` atomically: `Ok` keeps its writes, `Err` undoes them.
    fn transaction<F, T>(&self, f: F) -> impl Future<Output = Result<T>>
    where
        F: AsyncFnOnce(&Self::Tx<'_>) -> Result<T>;
}

impl Transact for Db {
    type Tx<'a> = Transaction<'a>;

    fn transaction<F, T>(&self, f: F) -> impl Future<Output = Result<T>>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T>,
    {
        self.transaction_as(f)
    }
}

impl Transact for Transaction<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T>(&self, f: F) -> impl Future<Output = Result<T>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
    {
        self.core.savepoint(f)
    }
}

impl Transact for Savepoint<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T>(&self, f: F) -> impl Future<Output = Result<T>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
    {
        self.core.savepoint(f)
    }
}

/// How many statements a write on a model sends (SPEC §6.6). Sealed.
pub trait WriteKind: sealed::Sealed + Send + Sync + 'static {}

/// The write is one statement; any primary executor suits it.
#[derive(Clone, Copy, Debug)]
pub struct SingleStatement;
/// The write is several statements; it needs an atomic executor.
#[derive(Clone, Copy, Debug)]
pub struct MultiStatement;

impl sealed::Sealed for SingleStatement {}
impl sealed::Sealed for MultiStatement {}
impl WriteKind for SingleStatement {}
impl WriteKind for MultiStatement {}

/// `E: Suits<W>`: executor `E` may run a write of kind `W`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot run this write",
    label = "writes need the primary: `Db`, `Connection`, `Transaction` or `Savepoint`",
    note = "a write that sends several statements also needs a transaction or savepoint"
)]
pub trait Suits<W> {}
impl<E: Executor + Primary> Suits<SingleStatement> for E {}
impl<E: Atomic + Primary> Suits<MultiStatement> for E {}

fn lock<T>(mutex: &StdMutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

struct DbInner {
    pool: driver::Pool,
    /// The pool `Replica` reads from; `None` reads the primary.
    replica: Option<driver::Pool>,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
}

/// A cloneable handle to a connection pool.
#[derive(Clone)]
pub struct Db {
    inner: Arc<DbInner>,
}

/// Pool counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolStatus {
    /// Connections currently open.
    pub size: u32,
    /// Open connections not in use.
    pub idle: usize,
}

/// A boxed, sendable future; the argument type of [`Db::transaction_boxed`].
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

impl Db {
    /// Open a pool with default options.
    pub async fn connect(url: &str) -> Result<Self> {
        Self::connect_with(ConnectOptions::new(url)).await
    }

    /// Open a pool.
    pub async fn connect_with(options: ConnectOptions) -> Result<Self> {
        let dialect = driver::dialect_of(&options.url)?;
        let mut config = PoolConfig {
            url: options.url,
            max_connections: options.max_connections,
            min_connections: options.min_connections,
            acquire_timeout: options.acquire_timeout,
            idle_timeout: options.idle_timeout,
            max_lifetime: options.max_lifetime,
            lock_timeout: options.lock_timeout,
        };
        let pool = driver::Pool::connect(&config).await?;
        let replica = match options.replica_url {
            Some(url) => {
                if driver::dialect_of(&url)? != dialect {
                    return Err(Error::Configuration(
                        "the replica URL names a different dialect than the primary".to_owned(),
                    ));
                }
                config.url = url;
                Some(driver::Pool::connect(&config).await?)
            }
            None => None,
        };
        Ok(Self {
            inner: Arc::new(DbInner {
                pool,
                replica,
                clock: options.clock,
                dialect,
            }),
        })
    }

    /// The dialect.
    #[must_use]
    pub fn dialect(&self) -> Dialect {
        self.inner.dialect
    }

    /// The clock, truncated to microseconds.
    #[must_use]
    pub fn now(&self) -> Timestamp {
        truncate_micros(self.inner.clock.now())
    }

    /// A read-only executor: the replica pool when `replica_url` was given, the
    /// primary otherwise. It never writes.
    #[must_use]
    pub fn replica(&self) -> Replica {
        Replica { db: self.clone() }
    }

    /// Take one dedicated connection out of the pool.
    pub async fn acquire(&self) -> Result<Connection> {
        let conn = self.inner.pool.acquire().await?;
        Ok(Connection {
            conn: Mutex::new(conn),
            clock: self.inner.clock.clone(),
            dialect: self.inner.dialect,
        })
    }

    /// Begin a transaction and return its guard. Dropping the guard rolls back.
    // TODO(spec §7.3): `begin_with(TxOptions)` (isolation, read-only, deferrable, retry).
    pub async fn begin(&self) -> Result<Transaction<'_>> {
        let tx = self.inner.pool.begin().await?;
        Ok(Transaction {
            core: TxCore {
                tx: Mutex::new(tx),
                pending: StdMutex::new(Vec::new()),
                counter: AtomicU64::new(0),
                rollback_only: AtomicBool::new(false),
                after_commit: StdMutex::new(Vec::new()),
                clock: self.inner.clock.clone(),
                dialect: self.inner.dialect,
            },
            _db: PhantomData,
        })
    }

    /// Run `f` in a transaction: `Ok` commits, `Err` rolls back.
    pub async fn transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T>,
    {
        self.transaction_as(f).await
    }

    /// [`Db::transaction`] for a block that fails with the application's own error type.
    pub async fn transaction_as<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        let tx = self.begin().await?;
        match f(&tx).await {
            Ok(value) => {
                tx.finish().await?;
                Ok(value)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    /// The same as [`Db::transaction`] with a boxed future. This is the fallback of
    /// SPEC §16.1 for callers that need the returned future to be `Send` on a
    /// toolchain where the async-closure form cannot prove it.
    #[doc(hidden)]
    pub async fn transaction_boxed<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: for<'t> FnOnce(&'t Transaction<'t>) -> BoxFuture<'t, Result<T, Er>>,
        Er: From<Error>,
    {
        let tx = self.begin().await?;
        let outcome = f(&tx).await;
        match outcome {
            Ok(value) => {
                tx.finish().await?;
                Ok(value)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    /// Check that the database answers.
    pub async fn ping(&self) -> Result<()> {
        let statement = Statement {
            sql: "SELECT 1".to_string(),
            binds: Vec::new(),
        };
        self.inner.pool.fetch(statement).await.map(|_| ())
    }

    /// Pool counters.
    #[must_use]
    pub fn pool_status(&self) -> PoolStatus {
        let (size, idle) = self.inner.pool.status();
        PoolStatus { size, idle }
    }

    /// Close the pool.
    pub async fn close(&self) {
        self.inner.pool.close().await;
        if let Some(replica) = &self.inner.replica {
            replica.close().await;
        }
    }
}

impl sealed::Sealed for Db {}
impl Executor for Db {
    fn dialect(&self) -> Dialect {
        self.inner.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.inner.clock.now())
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.inner.pool.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.inner.pool.execute(statement).await }
    }
}
impl Primary for Db {}

/// A read-only executor (SPEC §7.6). It is not `Primary`, so a typed write on it does
/// not compile.
#[derive(Clone)]
pub struct Replica {
    db: Db,
}

impl sealed::Sealed for Replica {}
impl Executor for Replica {
    fn dialect(&self) -> Dialect {
        self.db.inner.dialect
    }
    fn now(&self) -> Timestamp {
        self.db.now()
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let inner = &self.db.inner;
            inner
                .replica
                .as_ref()
                .unwrap_or(&inner.pool)
                .fetch(statement)
                .await
        }
    }
    fn __execute(&self, _statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        // Nothing that changes rows is sent through a replica.
        async move { Err(Error::ReadOnly) }
    }
}

/// One dedicated connection. Statements issued concurrently are serialised.
pub struct Connection {
    conn: Mutex<driver::Conn>,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
}

impl sealed::Sealed for Connection {}
impl Executor for Connection {
    fn dialect(&self) -> Dialect {
        self.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.clock.now())
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            conn.fetch(statement).await
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            conn.execute(statement).await
        }
    }
}
impl Primary for Connection {}

type AfterCommit = Box<dyn FnOnce() + Send>;

pub(crate) struct TxCore {
    tx: Mutex<driver::Tx>,
    /// SQL queued by savepoints that were dropped without being finished; it runs
    /// before the next statement.
    pending: StdMutex<Vec<String>>,
    counter: AtomicU64,
    rollback_only: AtomicBool,
    after_commit: StdMutex<Vec<AfterCommit>>,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
}

const fn bare(sql: String) -> Statement {
    Statement {
        sql,
        binds: Vec::new(),
    }
}

impl TxCore {
    /// Run the SQL queued by abandoned savepoints. An entry leaves the queue only
    /// after it has run, so a cancelled or failed call loses none.
    async fn run_pending(&self, tx: &mut driver::Tx) -> Result<()> {
        loop {
            let next = lock(&self.pending).first().cloned();
            let Some(sql) = next else {
                return Ok(());
            };
            tx.execute(bare(sql)).await?;
            let mut pending = lock(&self.pending);
            if !pending.is_empty() {
                pending.remove(0);
            }
        }
    }

    async fn fetch(&self, statement: Statement) -> Result<Vec<Row>> {
        let mut tx = self.tx.lock().await;
        self.run_pending(&mut tx).await?;
        tx.fetch(statement).await
    }

    async fn execute(&self, statement: Statement) -> Result<u64> {
        let mut tx = self.tx.lock().await;
        self.run_pending(&mut tx).await?;
        tx.execute(statement).await
    }

    async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        let name = format!("loco_sp_{n}");
        self.execute(bare(format!("SAVEPOINT {name}"))).await?;
        Ok(Savepoint {
            core: self,
            name,
            open: true,
            releasing: false,
            mark: lock(&self.after_commit).len(),
            rollback_only: AtomicBool::new(false),
        })
    }

    async fn savepoint<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        let savepoint = self.begin_savepoint().await?;
        match f(&savepoint).await {
            Ok(value) => {
                if savepoint.rollback_only.load(Ordering::Relaxed) {
                    savepoint.rollback().await?;
                } else {
                    savepoint.commit().await?;
                }
                Ok(value)
            }
            Err(error) => {
                let _ = savepoint.rollback().await;
                Err(error)
            }
        }
    }

    fn after_commit(&self, f: AfterCommit) {
        lock(&self.after_commit).push(f);
    }
}

/// An open transaction. Used through `&Transaction`; statements issued concurrently
/// are serialised in the order they are polled.
pub struct Transaction<'a> {
    core: TxCore,
    _db: PhantomData<&'a Db>,
}

impl Transaction<'_> {
    /// Run `f` in a savepoint: `Ok` releases it, `Err` rolls back to it.
    pub async fn savepoint<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f).await
    }

    /// Open a savepoint and return its guard. Dropping the guard rolls back to it.
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        self.core.begin_savepoint().await
    }

    /// Make the transaction block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        self.core.rollback_only.store(true, Ordering::Relaxed);
    }

    /// Run `f` after a successful commit.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.after_commit(Box::new(f));
    }

    /// Run `f` in a savepoint of this transaction: a transaction block inside a
    /// transaction never takes a second connection.
    pub async fn transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
    {
        self.core.savepoint(f).await
    }

    /// [`Transaction::transaction`] for a block that fails with the application's own
    /// error type.
    pub async fn transaction_as<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f).await
    }

    /// Commit. After `set_rollback_only` this rolls back instead and returns
    /// `Error::RolledBack`.
    pub async fn commit(self) -> Result<()> {
        if self.core.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await?;
            return Err(Error::RolledBack);
        }
        let TxCore {
            tx,
            pending,
            after_commit,
            ..
        } = self.core;
        let mut tx = tx.into_inner();
        let queued = match pending.into_inner() {
            Ok(queued) => queued,
            Err(poisoned) => poisoned.into_inner(),
        };
        for sql in queued {
            tx.execute(bare(sql)).await?;
        }
        tx.commit().await?;
        let callbacks = match after_commit.into_inner() {
            Ok(callbacks) => callbacks,
            Err(poisoned) => poisoned.into_inner(),
        };
        for callback in callbacks {
            callback();
        }
        Ok(())
    }

    /// Roll back.
    pub async fn rollback(self) -> Result<()> {
        let TxCore { tx, .. } = self.core;
        tx.into_inner().rollback().await
    }

    /// Commit, or roll back when `set_rollback_only` was called.
    async fn finish(self) -> Result<()> {
        if self.core.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await
        } else {
            self.commit().await
        }
    }
}

impl sealed::Sealed for Transaction<'_> {}
impl Executor for Transaction<'_> {
    fn dialect(&self) -> Dialect {
        self.core.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.core.clock.now())
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.core.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.core.execute(statement).await }
    }
}
impl Atomic for Transaction<'_> {}
impl Primary for Transaction<'_> {}

/// An open savepoint inside a transaction. Savepoints nest to any depth.
pub struct Savepoint<'a> {
    core: &'a TxCore,
    name: String,
    open: bool,
    /// A `RELEASE` was sent and its outcome is not known yet.
    releasing: bool,
    /// How many `after_commit` callbacks the transaction held when this opened.
    mark: usize,
    rollback_only: AtomicBool,
}

impl Savepoint<'_> {
    /// Run `f` in a nested savepoint.
    pub async fn savepoint<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f).await
    }

    /// Open a nested savepoint and return its guard.
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        self.core.begin_savepoint().await
    }

    /// Make the savepoint block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        self.rollback_only.store(true, Ordering::Relaxed);
    }

    /// Run `f` in a nested savepoint; the same as [`Savepoint::savepoint`].
    pub async fn transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
    {
        self.core.savepoint(f).await
    }

    /// [`Savepoint::transaction`] for a block that fails with the application's own
    /// error type.
    pub async fn transaction_as<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f).await
    }

    /// Run `f` after the enclosing transaction commits. The callback is dropped when
    /// this savepoint, or one around it, rolls back.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.after_commit(Box::new(f));
    }

    /// Forget the callbacks registered since this savepoint opened.
    fn discard_callbacks(&self) {
        lock(&self.core.after_commit).truncate(self.mark);
    }

    /// `RELEASE SAVEPOINT`. After `set_rollback_only` this rolls back instead and
    /// returns `Error::RolledBack`.
    ///
    /// The savepoint counts as open until the statement has succeeded. A call that
    /// fails or is cancelled part way leaves it unknown whether the release reached
    /// the database, so the whole transaction is then marked rollback-only.
    pub async fn commit(mut self) -> Result<()> {
        if self.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await?;
            return Err(Error::RolledBack);
        }
        let sql = format!("RELEASE SAVEPOINT {}", self.name);
        self.releasing = true;
        self.core.execute(bare(sql)).await?;
        self.open = false;
        Ok(())
    }

    /// `ROLLBACK TO SAVEPOINT`. A failed or cancelled call still rolls back: the
    /// drop queues the statement for the next one, and running it twice is harmless.
    /// The savepoint itself is released with the enclosing transaction.
    pub async fn rollback(mut self) -> Result<()> {
        let back = format!("ROLLBACK TO SAVEPOINT {}", self.name);
        self.core.execute(bare(back)).await?;
        self.discard_callbacks();
        self.open = false;
        Ok(())
    }
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        if !self.open {
            return;
        }
        self.discard_callbacks();
        if self.releasing {
            // The release may or may not have run; `ROLLBACK TO` a released
            // savepoint is an error, so nothing is queued and nothing commits.
            self.core.rollback_only.store(true, Ordering::Relaxed);
        } else {
            lock(&self.core.pending).push(format!("ROLLBACK TO SAVEPOINT {}", self.name));
        }
    }
}

impl sealed::Sealed for Savepoint<'_> {}
impl Executor for Savepoint<'_> {
    fn dialect(&self) -> Dialect {
        self.core.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.core.clock.now())
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.core.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.core.execute(statement).await }
    }
}
impl Atomic for Savepoint<'_> {}
impl Primary for Savepoint<'_> {}
