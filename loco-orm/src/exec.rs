//! Executors: the pool, a dedicated connection, transactions and savepoints
//! (SPEC §7). Every typed operation takes `&E where E: Executor`; nothing reads a
//! connection from ambient state.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use tokio::sync::Mutex;

use crate::ast::Statement;
use crate::driver::{self, JournalMode, PoolConfig, Row, Synchronous};
pub use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{truncate_micros, Timestamp};

mod cache;
mod guard;
mod explain;
pub use explain::{explainable, ExplainPayload, ExplainRegistry, IGNORED_NAMES};
mod instrument;
#[doc(hidden)]
pub use cache::Skipping;
pub use cache::{CacheHit, CacheStats, Cached, DEFAULT_CAPACITY};
pub use guard::{NoTouch, Suppressed};
pub use instrument::{
    DeprecatedAssociations, DeprecationMode, StatementEvent, TransactionEvent, TransactionKind,
    TransactionOutcome,
};
use instrument::{Hooks, TxEvents};

type StatementHook = Arc<dyn Fn(&StatementEvent<'_>) + Send + Sync>;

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
    test_before_acquire: bool,
    journal_mode: Option<JournalMode>,
    synchronous: Option<Synchronous>,
    pragmas: Vec<(String, String)>,
    statement_cache_capacity: usize,
    row_buffer_size: Option<usize>,
    copy_threshold: Option<Option<usize>>,
    replica_url: Option<String>,
    clock: Arc<dyn Clock>,
    hooks: Vec<StatementHook>,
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
            test_before_acquire: false,
            journal_mode: None,
            synchronous: None,
            pragmas: Vec::new(),
            statement_cache_capacity: 100,
            row_buffer_size: None,
            copy_threshold: None,
            replica_url: None,
            clock: Arc::new(SystemClock),
            hooks: Vec::new(),
        }
    }

    /// An option that belongs to the other dialect is an error, not silently ignored
    /// (SPEC §7.1: `Error::Unsupported`).
    fn check_dialect(&self, dialect: Dialect) -> Result<()> {
        let wrong = match dialect {
            Dialect::Postgres => {
                if self.journal_mode.is_some() {
                    Some("journal_mode")
                } else if self.synchronous.is_some() {
                    Some("synchronous")
                } else if !self.pragmas.is_empty() {
                    Some("pragma")
                } else if self.row_buffer_size.is_some() {
                    Some("row_buffer_size")
                } else {
                    None
                }
            }
            Dialect::Sqlite => self.copy_threshold.is_some().then_some("copy_threshold"),
        };
        wrong.map_or(Ok(()), |feature| {
            Err(Error::Unsupported { feature, dialect })
        })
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

    /// Ping a pooled connection before handing it out (default `false`). sqlx pings by
    /// default, which costs one extra round trip on every acquire; with `false` a connection
    /// that broke while idle (server restart, network drop, `idle_in_transaction` kill)
    /// surfaces as an `Error::ConnectionLost` on its first use instead. `idle_timeout` and
    /// `max_lifetime` bound how long a connection can sit broken. Turn it on when the
    /// network between app and database drops idle connections silently.
    #[must_use]
    pub const fn test_before_acquire(mut self, on: bool) -> Self {
        self.test_before_acquire = on;
        self
    }

    /// SQLite `journal_mode`. File databases default to WAL (Rails 8); in-memory databases
    /// are left alone. `Error::Unsupported` on PostgreSQL. WAL is unsafe on a network
    /// filesystem (it needs shared memory), and the `-wal` / `-shm` files are part of the
    /// database: copy or move them with the database file, or checkpoint first.
    #[must_use]
    pub const fn journal_mode(mut self, mode: JournalMode) -> Self {
        self.journal_mode = Some(mode);
        self
    }

    /// SQLite `synchronous`. File databases default to `Normal` (Rails 8; safe with WAL,
    /// the last commits can be lost on power failure, not on a crash of the process). Use
    /// `Full` for durability of every commit. `Error::Unsupported` on PostgreSQL.
    #[must_use]
    pub const fn synchronous(mut self, mode: Synchronous) -> Self {
        self.synchronous = Some(mode);
        self
    }

    /// An extra SQLite pragma, run on every new connection after the defaults
    /// (`.pragma("mmap_size", "0")`). Names and values are plain words.
    /// `Error::Unsupported` on PostgreSQL.
    #[must_use]
    pub fn pragma(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.pragmas.push((name.into(), value.into()));
        self
    }

    /// Prepared statements each connection keeps (least recently used out; default 100).
    /// Every statement the ORM sends is prepared once per connection and reused, so the
    /// cache should hold the app's distinct statements: a smaller one re-prepares on every
    /// miss. `0` disables caching.
    #[must_use]
    pub const fn statement_cache_capacity(mut self, n: usize) -> Self {
        self.statement_cache_capacity = n;
        self
    }

    /// SQLite: how many rows a connection's worker thread may run ahead of the caller
    /// (default 50, sqlx's own; 512 measured no faster). Each row crosses a bounded channel, so a larger buffer means fewer
    /// wake-ups on a wide result at the cost of memory held per in-flight query. `Error::Unsupported`
    /// on PostgreSQL.
    #[must_use]
    pub const fn row_buffer_size(mut self, n: usize) -> Self {
        self.row_buffer_size = Some(n);
        self
    }

    /// PostgreSQL: send a plain multi-row `INSERT` (`insert_many(..).run`, no `RETURNING`,
    /// no `ON CONFLICT`) of at least this many rows through `COPY FROM STDIN` (default
    /// 1000; `None` never). The stored rows, the row count and the constraint errors are
    /// the same; the statement event still reports the `INSERT`. `COPY` is refused by
    /// tables under row-level security, and PostgreSQL rules on `INSERT` do not run:
    /// turn it off for such tables. `Error::Unsupported` on SQLite.
    #[must_use]
    pub const fn copy_threshold(mut self, rows: Option<usize>) -> Self {
        self.copy_threshold = Some(rows);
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

    /// Call `hook` after every statement the pool runs, from the first one; the same
    /// as [`Db::on_statement`] right after connecting.
    pub fn on_statement<F>(mut self, hook: F) -> Self
    where
        F: Fn(&StatementEvent<'_>) + Send + Sync + 'static,
    {
        self.hooks.push(Arc::new(hook));
        self
    }
}

pub(crate) mod sealed {
    pub trait Sealed {}
}

/// An owned handle to the pool behind `db` when statements can run on it in the background
/// (`load_async`): a pool that can open more than one connection at a time.
pub(crate) fn background_pool(db: &impl Executor) -> Option<impl Executor + Clone + 'static> {
    db.__pool()
        .filter(|pool| pool.supports_concurrent_connections())
        .cloned()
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
    /// Register what a write wants done once the surrounding transaction ends. With no
    /// transaction the write has already committed, so it runs at once.
    #[doc(hidden)]
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        deferred.committed()
    }
    /// The rows a delete is working on, for an executor that is one transaction: a cascade
    /// that reaches a row again leaves it to the delete that began it. `None` elsewhere.
    #[doc(hidden)]
    fn __deleting(&self) -> Option<&DeletingRows> {
        None
    }
    /// Queue a statement for the transaction's commit (`touch_later`): one per `key`, the
    /// first queued wins. Without a transaction nothing is queued and the answer is `false`.
    #[doc(hidden)]
    fn __later(&self, _key: String, _columns: Vec<&'static str>, _statement: Statement) -> bool {
        false
    }
    /// Take back what `__later` queued for `key`: the columns it was to stamp. An immediate
    /// touch of the same record stamps them too and the queued statement is dropped.
    #[doc(hidden)]
    fn __take_later(&self, _key: &str) -> Option<Vec<&'static str>> {
        None
    }
    /// Whether statements run inside a transaction or savepoint.
    #[doc(hidden)]
    fn __in_transaction(&self) -> bool {
        false
    }
    /// Whether a [`NoTouch`] guard over this executor covers `table`.
    #[doc(hidden)]
    fn __no_touch(&self, _table: &str) -> bool {
        false
    }
    /// Whether a [`Suppressed`] guard over this executor covers `table`.
    #[doc(hidden)]
    fn __suppressed(&self, _table: &str) -> bool {
        false
    }

    /// Rails `Model.no_touching { .. }` as a value (D219): an executor on which `touch`,
    /// `touch_later` and `belongs_to(.., touch)` leave `M`'s table alone. Nothing else about
    /// writing changes, and executors that do not go through the guard are not affected.
    fn no_touching<M: crate::model::Model>(&self) -> NoTouch<'_, Self>
    where
        Self: Sized,
    {
        NoTouch::over(self, vec![M::TABLE], false)
    }

    /// `ActiveRecord::Base.no_touching { .. }`: no table is touched through the guard.
    fn no_touching_all(&self) -> NoTouch<'_, Self>
    where
        Self: Sized,
    {
        NoTouch::over(self, Vec::new(), true)
    }

    /// Rails `Model.no_touching?`: whether a guard on this executor covers `M`.
    fn no_touching_for<M: crate::model::Model>(&self) -> bool {
        self.__no_touch(M::TABLE)
    }

    /// Rails `Model.suppress { .. }` as a value (D219): `create` and `update` of `M` through
    /// the returned executor write nothing and answer `Error::Suppressed`.
    fn suppress<M: crate::model::Model>(&self) -> Suppressed<'_, Self>
    where
        Self: Sized,
    {
        Suppressed::over(self, vec![M::TABLE], false)
    }
    /// A savepoint of the open transaction, for a statement that may fail without ending
    /// the transaction (`create_or_find_by`); `None` when no transaction is open (a failed
    /// statement then ends nothing). The guard rolls back on drop and reports its events
    /// like any other savepoint.
    #[doc(hidden)]
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async { Ok(None) }
    }
    /// Report the deprecated associations a load used (see [`Db::set_deprecated_associations`]).
    #[doc(hidden)]
    fn __report(&self, _uses: &[crate::ast::AssociationUse]) -> Result<()> {
        Ok(())
    }
    /// The pool, when this executor is one: a hooked model's write on a pool opens its
    /// own transaction (SPEC §6.9).
    #[doc(hidden)]
    fn __pool(&self) -> Option<&Db> {
        None
    }
    /// The pool a bulk write opens its own transaction on when it needs several statements
    /// (D157). A query cache over a pool answers it too, and empties itself first.
    #[doc(hidden)]
    fn __bulk_pool(&self) -> Option<&Db> {
        self.__pool()
    }

    /// Run `f` with a query cache over this executor (SPEC §7.9): repeated reads inside the
    /// block are answered from memory, and a write through it empties the cache. The
    /// cache lives only in the handle the block receives.
    fn cached<F, T>(&self, f: F) -> impl Future<Output = T>
    where
        Self: Sized,
        F: AsyncFnOnce(&Cached<'_, Self>) -> T,
    {
        async move {
            let cache = Cached::new(self);
            let out = f(&cache).await;
            cache.clear();
            out
        }
    }
}

type Callback = Box<dyn FnOnce() -> Result<()> + Send>;

/// Work queued on a transaction by a write: what to run when it commits and what to
/// run when the write is taken back. Not an API.
#[doc(hidden)]
#[derive(Default)]
pub struct Deferred {
    before_commit: Option<Callback>,
    on_commit: Option<Callback>,
    on_rollback: Option<Callback>,
}

impl Deferred {
    #[doc(hidden)]
    pub fn new(
        on_commit: impl FnOnce() -> Result<()> + Send + 'static,
        on_rollback: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Self {
        Self {
            before_commit: None,
            on_commit: Some(Box::new(on_commit)),
            on_rollback: Some(Box::new(on_rollback)),
        }
    }

    /// What runs just before the `COMMIT` statement.
    #[doc(hidden)]
    #[must_use]
    pub fn before(mut self, before_commit: impl FnOnce() -> Result<()> + Send + 'static) -> Self {
        self.before_commit = Some(Box::new(before_commit));
        self
    }

    fn before_committing(&mut self) -> Result<()> {
        self.before_commit.take().map_or(Ok(()), |f| f())
    }

    fn committed(self) -> Result<()> {
        self.on_commit.map_or(Ok(()), |f| f())
    }

    fn rolled_back(self) -> Result<()> {
        self.on_rollback.map_or(Ok(()), |f| f())
    }
}

/// An executor inside a transaction: several statements are one atomic unit. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a transaction; this operation sends several statements and needs a `Transaction` or a `Savepoint`",
    label = "run this inside `db.transaction(..)`"
)]
pub trait InTransaction: Executor {}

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
/// code that must be `Send` takes `&(impl InTransaction + Primary)` and lets its caller open
/// the block.
pub trait Transact: Primary {
    /// What the block receives.
    type Tx<'a>: InTransaction + Primary;

    /// Run `f` atomically: `Ok` keeps its writes, `Err` undoes them.
    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Self::Tx<'_>) -> Result<T, Er>,
        Er: From<Error>;
}

impl Transact for Db {
    type Tx<'a> = Transaction<'a>;

    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        Db::transaction(self, f)
    }
}

impl Transact for Transaction<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, 1)
    }
}

impl Transact for Savepoint<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, self.depth + 1)
    }
}

/// How many statements a write on a model sends (SPEC §6.6). Sealed.
#[doc(hidden)]
pub trait WriteKind: sealed::Sealed + Send + Sync + 'static {
    /// The write sends several statements.
    const MULTI: bool;
}

/// The write is one statement; any primary executor suits it.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct SingleStatement;
/// The write is several statements; it needs an atomic executor.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct MultiStatement;

impl sealed::Sealed for SingleStatement {}
impl sealed::Sealed for MultiStatement {}
impl WriteKind for SingleStatement {
    const MULTI: bool = false;
}
impl WriteKind for MultiStatement {
    const MULTI: bool = true;
}

/// `E: Suits<W>`: executor `E` may run a write of kind `W`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot run this write",
    label = "writes need the primary: a `Db`, `Transaction` or `Savepoint` (a `Connection` takes only one-statement writes)",
    note = "a write that sends several statements needs a pool, a transaction or a savepoint, not a `Connection`"
)]
#[doc(hidden)]
pub trait Suits<W> {}
impl<E: Executor + Primary> Suits<SingleStatement> for E {}
impl<E: InTransaction + Primary> Suits<MultiStatement> for E {}
/// A pool runs a multi-statement write in a transaction of its own (D87).
impl Suits<MultiStatement> for Db {}
/// So does a query cache over a pool.
impl Suits<MultiStatement> for Cached<'_, Db> {}

/// `%40` is `@`: a database name in a URL path.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn plain(sql: String) -> Statement {
    Statement {
        reports: Vec::new(),
        skip_cache: false,
        sql: sql.into(),
        binds: Vec::new(),
    }
}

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
    hooks: Arc<Hooks>,
    /// More than one connection can be open at once (not an in-memory SQLite database,
    /// not a pool of one): `load_async` can run in the background.
    concurrent: bool,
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

impl fmt::Debug for Db {
    /// The dialect and the pool counters; never the URL.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Db")
            .field("dialect", &self.inner.dialect)
            .field("pool", &self.pool_status())
            .finish_non_exhaustive()
    }
}

/// The part of a SQLite URL that names the file (`sqlite://x.db?mode=rwc` → `x.db`);
/// `None` for an in-memory database.
fn sqlite_file(url: &str) -> Option<&str> {
    if driver::is_in_memory(url) {
        return None;
    }
    let rest = url.strip_prefix("sqlite:")?;
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let path = rest.split('?').next().unwrap_or(rest);
    (!path.is_empty()).then_some(path)
}

/// Split a PostgreSQL URL into the admin URL (database `postgres`) and the database name.
fn postgres_admin(url: &str) -> Result<(String, String)> {
    let (base, query) = url
        .split_once('?')
        .map_or((url, None), |(b, q)| (b, Some(q)));
    let scheme_end = base.find("://").map_or(0, |i| i + 3);
    let slash = base[scheme_end..]
        .find('/')
        .map(|i| i + scheme_end)
        .ok_or_else(|| Error::Configuration("the URL names no database".to_string()))?;
    let name = &base[slash + 1..];
    if name.is_empty() {
        return Err(Error::Configuration(
            "the URL names no database".to_string(),
        ));
    }
    let mut admin = format!("{}/postgres", &base[..slash]);
    if let Some(query) = query {
        admin.push('?');
        admin.push_str(query);
    }
    Ok((admin, percent_decode(name)))
}

impl Db {
    /// `rails db:create`: `true` when created, `false` when it already existed.
    /// PostgreSQL connects to the server's `postgres` database and runs
    /// `CREATE DATABASE .. WITH <options>` (`options` defaults to `ENCODING='UTF8'`);
    /// SQLite creates the file and ignores `options` (an in-memory URL has nothing to
    /// create and answers `true`).
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    pub async fn create_database(url: &str, options: Option<&str>) -> Result<bool> {
        match driver::dialect_of(url)? {
            Dialect::Sqlite => {
                let Some(path) = sqlite_file(url) else {
                    return Ok(true);
                };
                if std::path::Path::new(path).exists() {
                    return Ok(false);
                }
                if let Some(parent) = std::path::Path::new(path).parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| Error::Configuration(e.to_string()))?;
                    }
                }
                let db = Self::connect(url).await?;
                db.close().await;
                Ok(true)
            }
            Dialect::Postgres => {
                let (admin, name) = postgres_admin(url)?;
                let admin = Self::connect(&admin).await?;
                let outcome = admin
                    .__execute(plain(format!(
                        "CREATE DATABASE {} WITH {}",
                        crate::render::ddl::quote(&name),
                        options.unwrap_or("ENCODING='UTF8'")
                    )))
                    .await
                    .map(|_| true);
                admin.close().await;
                match outcome {
                    // 42P04: duplicate_database.
                    Err(Error::Database(error)) if error.code.as_deref() == Some("42P04") => {
                        Ok(false)
                    }
                    other => other,
                }
            }
        }
    }

    /// `rails db:drop`: `true` when dropped, `false` when there was none. SQLite removes
    /// the file and its `-wal` / `-shm` files; PostgreSQL needs no other session on it.
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    pub async fn drop_database(url: &str) -> Result<bool> {
        match driver::dialect_of(url)? {
            Dialect::Sqlite => {
                let Some(path) = sqlite_file(url) else {
                    return Ok(false);
                };
                let mut existed = false;
                for suffix in ["", "-wal", "-shm"] {
                    match std::fs::remove_file(format!("{path}{suffix}")) {
                        Ok(()) => existed |= suffix.is_empty(),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(Error::Configuration(e.to_string())),
                    }
                }
                Ok(existed)
            }
            Dialect::Postgres => {
                let (admin, name) = postgres_admin(url)?;
                let admin = Self::connect(&admin).await?;
                let outcome = admin
                    .__execute(plain(format!(
                        "DROP DATABASE {}",
                        crate::render::ddl::quote(&name)
                    )))
                    .await
                    .map(|_| true);
                admin.close().await;
                match outcome {
                    // 3D000: invalid_catalog_name, there was no such database.
                    Err(Error::Database(error)) if error.code.as_deref() == Some("3D000") => {
                        Ok(false)
                    }
                    other => other,
                }
            }
        }
    }

    /// Open a pool with default options.
    pub async fn connect(url: &str) -> Result<Self> {
        Self::connect_with(ConnectOptions::new(url)).await
    }

    /// Open a pool.
    pub async fn connect_with(options: ConnectOptions) -> Result<Self> {
        let dialect = driver::dialect_of(&options.url)?;
        options.check_dialect(dialect)?;
        let mut config = PoolConfig {
            url: options.url,
            max_connections: options.max_connections,
            min_connections: options.min_connections,
            acquire_timeout: options.acquire_timeout,
            idle_timeout: options.idle_timeout,
            max_lifetime: options.max_lifetime,
            lock_timeout: options.lock_timeout,
            test_before_acquire: options.test_before_acquire,
            journal_mode: options.journal_mode,
            synchronous: options.synchronous,
            pragmas: options.pragmas,
            statement_cache_capacity: options.statement_cache_capacity,
            row_buffer_size: options.row_buffer_size.unwrap_or(50),
            copy_threshold: options.copy_threshold.unwrap_or(Some(1000)),
        };
        let concurrent = config.max_connections > 1 && !driver::is_in_memory(&config.url);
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
        let hooks = Arc::new(Hooks::default());
        for hook in options.hooks {
            hooks.add(hook);
        }
        Ok(Self {
            inner: Arc::new(DbInner {
                pool,
                replica,
                clock: options.clock,
                dialect,
                hooks,
                concurrent,
            }),
        })
    }

    /// Whether statements can run on more than one connection at once (Rails
    /// `supports_concurrent_connections?`): a pool of one, or an in-memory SQLite database,
    /// cannot, and [`Query::load_async`](crate::Query::load_async) then loads on first use.
    #[must_use]
    pub fn supports_concurrent_connections(&self) -> bool {
        self.inner.concurrent
    }

    /// The dialect.
    #[must_use]
    pub fn dialect(&self) -> Dialect {
        self.inner.dialect
    }

    /// Call `hook` after every statement this pool runs: reads, writes, migrations,
    /// raw SQL, and the transaction control around them (`BEGIN`, `COMMIT`,
    /// `ROLLBACK`, savepoints), through the `Db`, its replica, and every
    /// `Connection`, `Transaction` and `Savepoint` it hands out, including those
    /// already open. The [`StatementEvent`] carries the SQL, the bound values, the
    /// time taken and the outcome.
    ///
    /// Hooks run synchronously on the task that ran the statement, in the order they
    /// were added, and stay for the life of the pool: keep them cheap and hand slow
    /// work to a channel. A statement refused before it is sent (a value that cannot
    /// be encoded) is not reported.
    ///
    /// ```no_run
    /// # use loco_orm::prelude::*;
    /// # async fn run(db: &Db) -> Result<()> {
    /// db.on_statement(|event| {
    ///     if event.elapsed() > std::time::Duration::from_millis(100) {
    ///         eprintln!("slow: {} {:?}", event.sql(), event.binds());
    ///     }
    /// });
    /// # Ok(()) }
    /// ```
    pub fn on_statement<F>(&self, hook: F)
    where
        F: Fn(&StatementEvent<'_>) + Send + Sync + 'static,
    {
        self.inner.hooks.add(Arc::new(hook));
    }

    /// Feed `registry` every statement this pool runs; the registry keeps those it is
    /// collecting (see [`ExplainRegistry`]).
    pub fn collect_explainable(&self, registry: &Arc<ExplainRegistry>) {
        let registry = Arc::clone(registry);
        self.on_statement(move |event| registry.finish_event(event));
    }

    /// Call `hook` for every use of a `deprecated` association this pool sees, with
    /// the typed use and Rails' message. In `DeprecationMode::Notify` (and `Warn`, when
    /// a hook exists) this is where reports go; see [`Db::set_deprecated_associations`].
    pub fn on_deprecated_association<F>(&self, hook: F)
    where
        F: Fn(&crate::ast::AssociationUse, &str) + Send + Sync + 'static,
    {
        self.inner.hooks.add_deprecation(Arc::new(hook));
    }

    /// What a use of a deprecated association does (Rails
    /// `ActiveRecord.deprecated_associations_options =`). The default is
    /// `Warn` without a backtrace.
    pub fn set_deprecated_associations(&self, config: DeprecatedAssociations) {
        self.inner.hooks.set_deprecation_config(config);
    }

    /// The current `deprecated_associations_options`.
    #[must_use]
    pub fn deprecated_associations(&self) -> DeprecatedAssociations {
        self.inner.hooks.deprecation_config()
    }

    /// Call `hook` for the transactions this pool runs: when one materializes (its
    /// first statement) and when it ends, with how it ended. See [`TransactionEvent`].
    /// A block that sent no statement is never reported. The end is reported before
    /// the transaction's `after_commit` and `after_rollback` callbacks run.
    pub fn on_transaction<F>(&self, hook: F)
    where
        F: Fn(&TransactionEvent) + Send + Sync + 'static,
    {
        self.inner.hooks.add_transaction(Arc::new(hook));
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
            hooks: self.inner.hooks.clone(),
        })
    }

    /// Begin a transaction and return its guard. Dropping the guard rolls back.
    // TODO(spec §7.3): `begin_with(TxOptions)` (isolation, read-only, deferrable, retry).
    pub async fn begin(&self) -> Result<Transaction<'_>> {
        let inner = &self.inner;
        let traced = inner
            .hooks
            .start_control(driver::begin_statement(inner.dialect), inner.dialect);
        let tx = instrument::opened(traced, inner.pool.begin().await)?;
        Ok(Transaction {
            core: TxCore {
                tx: Mutex::new(tx),
                pending: StdMutex::new(Vec::new()),
                later: StdMutex::new(Vec::new()),
                later_seq: AtomicU64::new(0),
                fixture: AtomicBool::new(false),
                counter: AtomicU64::new(0),
                rollback_only: AtomicBool::new(false),
                deferred: StdMutex::new(Vec::new()),
                callback_error: StdMutex::new(None),
                deleting: StdMutex::new(Vec::new()),
                events: TxEvents::new(inner.hooks.clone()),
                clock: inner.clock.clone(),
                dialect: inner.dialect,
                open: TxOpen {
                    hooks: inner.hooks.clone(),
                    dialect: inner.dialect,
                    open: true,
                },
            },
            _db: PhantomData,
        })
    }

    /// Run `f` in a transaction: `Ok` commits, `Err` rolls back. The block's error type
    /// is the caller's own (`Er: From<Error>`); `Result<_>` infers `orm::Error`.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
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

    /// Run `f` after the work is committed. With no transaction open the work already is,
    /// so it runs at once (Rails: `Topic.current_transaction.after_commit` outside a
    /// transaction block). Inside a block use [`Transaction::after_commit`].
    pub fn after_commit<F: FnOnce()>(&self, f: F) {
        f();
    }

    /// Check that the database answers.
    pub async fn ping(&self) -> Result<()> {
        let statement = Statement {
            reports: Vec::new(),
            skip_cache: false,
            sql: "SELECT 1".into(),
            binds: Vec::new(),
        };
        self.__fetch(statement).await.map(|_| ())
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
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.inner.hooks.report(uses)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            self.inner.hooks.report(&statement.reports)?;
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            instrument::fetched(traced, self.inner.pool.fetch(statement).await)
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            self.inner.hooks.report(&statement.reports)?;
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            instrument::executed(traced, self.inner.pool.execute(statement).await)
        }
    }
    fn __pool(&self) -> Option<&Db> {
        Some(self)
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
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.db.inner.hooks.report(uses)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let inner = &self.db.inner;
            inner.hooks.report(&statement.reports)?;
            let traced = inner.hooks.start(&statement, inner.dialect);
            let pool = inner.replica.as_ref().unwrap_or(&inner.pool);
            instrument::fetched(traced, pool.fetch(statement).await)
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
    hooks: Arc<Hooks>,
}

impl sealed::Sealed for Connection {}
impl Executor for Connection {
    fn dialect(&self) -> Dialect {
        self.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.clock.now())
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.hooks.report(uses)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            self.hooks.report(&statement.reports)?;
            let traced = self.hooks.start(&statement, self.dialect);
            instrument::fetched(traced, conn.fetch(statement).await)
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            self.hooks.report(&statement.reports)?;
            let traced = self.hooks.start(&statement, self.dialect);
            instrument::executed(traced, conn.execute(statement).await)
        }
    }
}
impl Primary for Connection {}

/// The rows a delete call chain is deleting: `(table, key)`.
pub(crate) type DeletingRows = StdMutex<Vec<(&'static str, String)>>;

/// A `touch_later` (D219) waiting for the end of its transaction or savepoint.
struct Later {
    seq: u64,
    key: String,
    columns: Vec<&'static str>,
    statement: Statement,
}

pub(crate) struct TxCore {
    tx: Mutex<driver::Tx>,
    /// SQL queued by savepoints that were dropped without being finished; it runs
    /// before the next statement.
    pending: StdMutex<Vec<String>>,
    /// `touch_later` (D219): the `UPDATE`s queued by record, sent once just before the commit.
    later: StdMutex<Vec<Later>>,
    /// The sequence number the next queued touch takes; a savepoint remembers it when it opens.
    later_seq: AtomicU64,
    /// A test harness's transaction (Rails' non-joinable fixture transaction): a savepoint opened
    /// directly on it is a user-level transaction and flushes `touch_later`s when it ends.
    fixture: AtomicBool,
    counter: AtomicU64,
    rollback_only: AtomicBool,
    deferred: StdMutex<Vec<Deferred>>,
    /// The first error an `after_rollback` callback of a rolled-back savepoint returned; the
    /// transaction's own end returns it (nothing else can: the savepoint's callbacks are gone).
    callback_error: StdMutex<Option<Error>>,
    /// The `(table, key)` rows a delete is working on (see [`Executor::__deleting`]).
    deleting: DeletingRows,
    events: TxEvents,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
    open: TxOpen,
}

/// Reports the transaction's end: the `COMMIT` or `ROLLBACK` the driver sends, or
/// the `ROLLBACK` it sends when an open transaction is dropped.
struct TxOpen {
    hooks: Arc<Hooks>,
    dialect: Dialect,
    open: bool,
}

impl TxOpen {
    /// Run the driver's `COMMIT` or `ROLLBACK` and report it.
    async fn close(mut self, sql: &str, run: impl Future<Output = Result<()>>) -> Result<()> {
        self.open = false;
        let traced = self.hooks.start_control(sql, self.dialect);
        instrument::finished(traced, run.await)
    }
}

impl Drop for TxOpen {
    fn drop(&mut self) {
        if self.open
            && let Some(p) = self.hooks.start_control("ROLLBACK", self.dialect)
        {
            p.finished(&Ok(()));
        }
    }
}

fn bare(sql: String) -> Statement {
    Statement {
        reports: Vec::new(),
        skip_cache: false,
        sql: sql.into(),
        binds: Vec::new(),
    }
}

impl TxCore {
    fn queue_later(&self, key: String, columns: Vec<&'static str>, statement: Statement) {
        let mut later = lock(&self.later);
        // Rails ORs the attributes of repeated `touch_later`s: a touch that names nothing new is
        // already covered, any other adds its own `UPDATE` (the same stamps, one more column).
        let covered = later.iter().any(|queued| {
            queued.key == key && columns.iter().all(|c| queued.columns.contains(c))
        });
        if !covered {
            let seq = self.later_seq.fetch_add(1, Ordering::Relaxed);
            later.push(Later {
                seq,
                key,
                columns,
                statement,
            });
        }
    }

    fn take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        let mut later = lock(&self.later);
        let mut columns: Vec<&'static str> = Vec::new();
        let mut found = false;
        later.retain(|queued| {
            if queued.key != key {
                return true;
            }
            found = true;
            for c in &queued.columns {
                if !columns.contains(c) {
                    columns.push(c);
                }
            }
            false
        });
        found.then_some(columns)
    }

    /// Send what a savepoint's block queued with `touch_later`, once the block ends well.
    async fn flush_later(&self, from: u64) -> Result<()> {
        let queued: Vec<Later> = {
            let mut later = lock(&self.later);
            let (flush, keep) = std::mem::take(&mut *later)
                .into_iter()
                .partition(|queued| queued.seq >= from);
            *later = keep;
            flush
        };
        for entry in queued {
            self.execute(entry.statement).await?;
        }
        Ok(())
    }

    /// Drop what a rolled-back savepoint's block queued.
    fn drop_later(&self, from: u64) {
        lock(&self.later).retain(|queued| queued.seq < from);
    }

    /// Run the SQL queued by abandoned savepoints. An entry leaves the queue only
    /// after it has run, so a cancelled or failed call loses none.
    async fn run_pending(&self, tx: &mut driver::Tx) -> Result<()> {
        loop {
            let next = lock(&self.pending).first().cloned();
            let Some(sql) = next else {
                return Ok(());
            };
            self.traced_execute(tx, bare(sql)).await?;
            let mut pending = lock(&self.pending);
            if !pending.is_empty() {
                pending.remove(0);
            }
        }
    }

    async fn traced_execute(&self, tx: &mut driver::Tx, statement: Statement) -> Result<u64> {
        let traced = self.open.hooks.start(&statement, self.dialect);
        instrument::executed(traced, tx.execute(statement).await)
    }

    async fn fetch(&self, statement: Statement) -> Result<Vec<Row>> {
        let mut tx = self.tx.lock().await;
        self.open.hooks.report(&statement.reports)?;
        self.run_pending(&mut tx).await?;
        self.events.statement(&statement.sql);
        let traced = self.open.hooks.start(&statement, self.dialect);
        instrument::fetched(traced, tx.fetch(statement).await)
    }

    async fn execute(&self, statement: Statement) -> Result<u64> {
        let mut tx = self.tx.lock().await;
        self.open.hooks.report(&statement.reports)?;
        self.run_pending(&mut tx).await?;
        self.events.statement(&statement.sql);
        self.traced_execute(&mut tx, statement).await
    }

    async fn begin_savepoint(&self, depth: u32) -> Result<Savepoint<'_>> {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        self.open_savepoint(format!("loco_sp_{n}"), depth).await
    }

    /// A savepoint under a name the caller chose. The name is a plain identifier, so it
    /// is written without quoting, and it stays out of the `loco_sp_` names the blocks use.
    async fn begin_named(&self, name: &'static str, depth: u32) -> Result<Savepoint<'_>> {
        let mut chars = name.chars();
        let plain = chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
            && name.len() <= 63;
        if !plain || name.starts_with("loco_sp_") {
            return Err(Error::Configuration(format!(
                "savepoint name `{name}`: use letters, digits and `_` (at most 63, not starting \
                 with a digit or `loco_sp_`)"
            )));
        }
        self.open_savepoint(name.to_owned(), depth).await
    }

    async fn open_savepoint(&self, name: String, depth: u32) -> Result<Savepoint<'_>> {
        self.execute(bare(format!("SAVEPOINT {name}"))).await?;
        Ok(Savepoint {
            frame: self.events.open_savepoint(),
            core: self,
            name,
            open: true,
            releasing: false,
            mark: lock(&self.deferred).len(),
            later_mark: self.later_seq.load(Ordering::Relaxed),
            depth,
            rollback_only: AtomicBool::new(false),
        })
    }

    async fn savepoint<F, T, Er>(&self, f: F, depth: u32) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        let savepoint = self.begin_savepoint(depth).await?;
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

    fn defer(&self, deferred: Deferred) {
        lock(&self.deferred).push(deferred);
    }

    /// Take back what was queued since `mark`: the rollback work runs, the commit work
    /// is dropped.
    fn discard_since(&self, mark: usize) {
        let taken: Vec<Deferred> = {
            let mut queue = lock(&self.deferred);
            let at = mark.min(queue.len());
            queue.split_off(at)
        };
        // Every callback runs; the first error is kept for the end of the transaction.
        for deferred in taken {
            if let Err(e) = deferred.rolled_back() {
                lock(&self.callback_error).get_or_insert(e);
            }
        }
    }
}

/// An open transaction. Used through `&Transaction`; statements issued concurrently
/// are serialised in the order they are polled.
pub struct Transaction<'a> {
    core: TxCore,
    _db: PhantomData<&'a Db>,
}

impl Transaction<'_> {
    /// Mark this transaction as a harness's fixture transaction (Rails' non-joinable test
    /// transaction): a savepoint opened directly on it flushes its `touch_later`s when it is
    /// released. Any other transaction flushes them when it commits.
    #[doc(hidden)]
    pub fn __fixture(&self) {
        self.core.fixture.store(true, Ordering::Relaxed);
    }

    /// Open a savepoint and return its guard. Dropping the guard rolls back to it.
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        self.core.begin_savepoint(1).await
    }

    /// Open a savepoint under a name (Rails `create_savepoint("first")`). The guard's
    /// [`Savepoint::rollback_to`] goes back to it and keeps it open, and
    /// [`Savepoint::release`] ends it.
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        self.core.begin_named(name, 1).await
    }

    /// Make the transaction block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        self.core.rollback_only.store(true, Ordering::Relaxed);
    }

    /// Run `f` after a successful commit.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred {
            before_commit: None,
            on_commit: Some(Box::new(move || {
                f();
                Ok(())
            })),
            on_rollback: None,
        });
    }

    /// Run `f` after the transaction rolled back, or failed to commit.
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred {
            before_commit: None,
            on_commit: None,
            on_rollback: Some(Box::new(move || {
                f();
                Ok(())
            })),
        });
    }

    /// Run `f` in a savepoint of this transaction: a transaction block inside a
    /// transaction never takes a second connection.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, 1).await
    }

    /// Commit. After `set_rollback_only` this rolls back instead and returns
    /// `Error::RolledBack`. An error of a `try_before_commit` callback rolls back and is
    /// returned; an error of a `try_after_commit` callback (or of a rolled-back savepoint's
    /// `try_after_rollback`) is returned after the commit.
    pub async fn commit(self) -> Result<()> {
        if self.core.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await?;
            return Err(Error::RolledBack);
        }
        let TxCore {
            tx,
            pending,
            later,
            deferred,
            callback_error,
            open,
            events,
            dialect,
            ..
        } = self.core;
        let mut tx = tx.into_inner();
        let queued = match pending.into_inner() {
            Ok(queued) => queued,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut deferred = match deferred.into_inner() {
            Ok(deferred) => deferred,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut sent = Ok(());
        for sql in queued {
            let statement = bare(sql);
            let traced = open.hooks.start(&statement, dialect);
            if let Err(e) = instrument::executed(traced, tx.execute(statement).await) {
                sent = Err(e);
                break;
            }
        }
        // `touch_later`: the queued touches go out now, once per record (Rails
        // `before_committed!`).
        if sent.is_ok() {
            let later = match later.into_inner() {
                Ok(later) => later,
                Err(poisoned) => poisoned.into_inner(),
            };
            for entry in later {
                let statement = entry.statement;
                let traced = open.hooks.start(&statement, dialect);
                if let Err(e) = instrument::executed(traced, tx.execute(statement).await) {
                    sent = Err(e);
                    break;
                }
            }
        }
        // `before_commit` runs ahead of the `COMMIT`; an error of one takes the
        // transaction back and is the error of the commit (Rails: the exception rolls
        // the transaction back and propagates).
        if sent.is_ok() {
            for d in &mut deferred {
                if let Err(e) = d.before_committing() {
                    sent = Err(e);
                    break;
                }
            }
        }
        let outcome = match sent {
            Ok(()) => open.close("COMMIT", tx.commit()).await,
            Err(e) => {
                open.close("ROLLBACK", tx.rollback()).await.ok();
                Err(e)
            }
        };
        events.close(
            0,
            if outcome.is_ok() {
                TransactionOutcome::Commit
            } else {
                TransactionOutcome::Incomplete
            },
        );
        match outcome {
            // The first `after_commit` error is the error of the commit; the
            // callbacks after it do not run (Rails: the raise unwinds the chain).
            Ok(()) => deferred
                .into_iter()
                .try_for_each(Deferred::committed)
                .and_then(|()| match callback_error.into_inner().unwrap_or_else(|p| p.into_inner()) {
                    Some(e) => Err(e),
                    None => Ok(()),
                }),
            Err(error) => {
                deferred.into_iter().for_each(|d| {
                    d.rolled_back().ok();
                });
                Err(error)
            }
        }
    }

    /// Roll back. What the writes queued for a rollback runs after the `ROLLBACK`; the first
    /// error of a `try_after_rollback` callback is returned.
    pub async fn rollback(self) -> Result<()> {
        let TxCore {
            tx,
            open,
            deferred,
            callback_error,
            events,
            ..
        } = self.core;
        let outcome = open.close("ROLLBACK", tx.into_inner().rollback()).await;
        events.close(
            0,
            if outcome.is_ok() {
                TransactionOutcome::Rollback
            } else {
                TransactionOutcome::Incomplete
            },
        );
        let deferred = match deferred.into_inner() {
            Ok(deferred) => deferred,
            Err(poisoned) => poisoned.into_inner(),
        };
        // Every `after_rollback` runs; the first error is the error of the rollback.
        let mut first = callback_error.into_inner().unwrap_or_else(|p| p.into_inner());
        for d in deferred {
            if let Err(e) = d.rolled_back() {
                first.get_or_insert(e);
            }
        }
        outcome?;
        first.map_or(Ok(()), Err)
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
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async { self.begin_savepoint().await.map(Some) }
    }
    fn __in_transaction(&self) -> bool {
        true
    }
    fn dialect(&self) -> Dialect {
        self.core.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.core.clock.now())
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.core.open.hooks.report(uses)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.core.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.core.execute(statement).await }
    }
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.core.defer(deferred);
        Ok(())
    }
    fn __deleting(&self) -> Option<&DeletingRows> {
        Some(&self.core.deleting)
    }
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.core.queue_later(key, columns, statement);
        true
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.core.take_later(key)
    }
}
impl InTransaction for Transaction<'_> {}
impl Primary for Transaction<'_> {}

/// An open savepoint inside a transaction. Savepoints nest to any depth.
pub struct Savepoint<'a> {
    core: &'a TxCore,
    /// The id this savepoint's block has in the transaction events.
    frame: u64,
    name: String,
    open: bool,
    /// A `RELEASE` was sent and its outcome is not known yet.
    releasing: bool,
    /// How many `after_commit` callbacks the transaction held when this opened.
    mark: usize,
    /// How many `touch_later`s were queued when this opened.
    later_mark: u64,
    /// 1 for a savepoint opened on the transaction itself, one more for each level inside it.
    depth: u32,
    rollback_only: AtomicBool,
}

impl Savepoint<'_> {
    /// Open a nested savepoint and return its guard.
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        self.core.begin_savepoint(self.depth + 1).await
    }

    /// Open a nested savepoint under a name, see [`Transaction::savepoint`].
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        self.core.begin_named(name, self.depth + 1).await
    }

    /// `ROLLBACK TO SAVEPOINT`: undo what was written since this savepoint opened and
    /// keep it open (Rails `rollback_to_savepoint`), so the block can try again and
    /// still `release` it. The `after_commit` callbacks of the undone writes are
    /// dropped and their `after_rollback` callbacks run.
    pub async fn rollback_to(&self) -> Result<()> {
        let back = format!("ROLLBACK TO SAVEPOINT {}", self.name);
        self.core.execute(bare(back)).await?;
        self.discard_callbacks();
        self.core.drop_later(self.later_mark);
        Ok(())
    }

    /// `RELEASE SAVEPOINT` (Rails `release_savepoint`): what was written since stays,
    /// as part of the enclosing transaction. The guard is consumed, so releasing twice
    /// does not compile. The same as [`Savepoint::commit`].
    pub async fn release(self) -> Result<()> {
        self.commit().await
    }

    /// Make the savepoint block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        self.rollback_only.store(true, Ordering::Relaxed);
    }

    /// Run `f` in a nested savepoint: `Ok` releases it, `Err` rolls back to it.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, self.depth + 1).await
    }

    /// Run `f` after the enclosing transaction commits. The callback is dropped when
    /// this savepoint, or one around it, rolls back.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred {
            before_commit: None,
            on_commit: Some(Box::new(move || {
                f();
                Ok(())
            })),
            on_rollback: None,
        });
    }

    /// Run `f` when this savepoint, or the transaction around it, rolls back.
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred {
            before_commit: None,
            on_commit: None,
            on_rollback: Some(Box::new(move || {
                f();
                Ok(())
            })),
        });
    }

    /// Take back what was queued since this savepoint opened: the commit callbacks
    /// are dropped, the rollback callbacks run.
    fn discard_callbacks(&self) {
        self.core.discard_since(self.mark);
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
        self.core
            .events
            .close(self.frame, TransactionOutcome::Commit);
        // A user-level transaction under a harness's fixture transaction ends here, and its
        // `touch_later`s go out (Rails `before_committed!`); any other savepoint leaves them
        // for the outermost commit.
        if self.depth == 1 && self.core.fixture.load(Ordering::Relaxed) {
            self.core.flush_later(self.later_mark).await?;
        }
        Ok(())
    }

    /// `ROLLBACK TO SAVEPOINT`. A failed or cancelled call still rolls back: the
    /// drop queues the statement for the next one, and running it twice is harmless.
    /// The savepoint itself is released with the enclosing transaction.
    pub async fn rollback(mut self) -> Result<()> {
        let back = format!("ROLLBACK TO SAVEPOINT {}", self.name);
        self.core.execute(bare(back)).await?;
        self.discard_callbacks();
        self.core.drop_later(self.later_mark);
        self.open = false;
        self.core
            .events
            .close(self.frame, TransactionOutcome::Rollback);
        Ok(())
    }
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        if !self.open {
            return;
        }
        self.discard_callbacks();
        self.core.drop_later(self.later_mark);
        self.core.events.close(
            self.frame,
            if self.releasing {
                TransactionOutcome::Incomplete
            } else {
                TransactionOutcome::Rollback
            },
        );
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
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async { self.begin_savepoint().await.map(Some) }
    }
    fn __in_transaction(&self) -> bool {
        true
    }
    fn dialect(&self) -> Dialect {
        self.core.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.core.clock.now())
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.core.open.hooks.report(uses)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.core.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.core.execute(statement).await }
    }
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.core.defer(deferred);
        Ok(())
    }
    fn __deleting(&self) -> Option<&DeletingRows> {
        Some(&self.core.deleting)
    }
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.core.queue_later(key, columns, statement);
        true
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.core.take_later(key)
    }
}
impl InTransaction for Savepoint<'_> {}
impl Primary for Savepoint<'_> {}
