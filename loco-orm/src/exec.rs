//! Executors: the pool, a dedicated connection, transactions and savepoints.
//! Every typed operation takes `&E where E: Executor`; nothing reads a
//! connection from ambient state.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use loco_orm_macros::boxed;
use tokio::sync::Mutex;

use crate::ast::Statement;
use crate::compiled_once::once;
use crate::driver::{self, ControlText, JournalMode, PoolConfig, Row, RowCursor, Synchronous};
pub use crate::error::Dialect;
use crate::error::{Error, Result, ScopeError};
use crate::types::{truncate_micros, Timestamp};

mod async_destroy;
mod begun;
mod cache;
pub(crate) mod carry;
mod erased;
mod explain;
mod guard;
pub(crate) mod pinned;
pub(crate) mod receive;
mod routing;
mod scoped;
mod statement_guard;
pub use explain::{
    exec_explain, exec_explain_with, explainable, inspect_binds, pretty_plan, ExplainBind,
    ExplainOptions, ExplainPayload, ExplainRegistry, IGNORED_NAMES,
};
pub(crate) mod instrument;
pub(crate) use instrument::SchemaDump as SchemaCacheDump;
mod log;
#[doc(hidden)]
pub use crate::error::{bind_mask_changed, set_bind_mask, set_text_mask};
pub use log::LOG_TARGET as SQL_LOG_TARGET;
pub use log::MASK as LOG_MASK;
pub use log::{
    benchmark, format_sql_log, set_verbose_query_logs, sql_log_lines, sql_log_lines_here,
    verbose_query_logs, SqlLogEntry,
};
pub(crate) use log::{Sent, Unsent};
mod signing;
pub use signing::{Expiry, MessageVerifier, MessageVerifiers, Purpose, SignedFamily, Signing};
mod tx_options;
pub(crate) use async_destroy::enqueue_after_commit;
#[doc(hidden)]
pub use async_destroy::{AsyncDestroyer, DestroyJob};
pub use cache::Skipping;
pub use cache::{CacheGroup, CacheHit, CacheStats, Cached, QueryCacheSetting, DEFAULT_CAPACITY};
pub use erased::{__listening, __source, AnyExec, Current, Lockable, Locking, PrimaryOnly, Run};
pub(crate) use erased::{track_sources, Erased};
use erased::{DynExec, Slot};
#[cfg(feature = "sqlite")]
pub(crate) use guard::counts_changes;
pub use guard::{is_read_statement, NoTouch, PreventWrites, Suppressed};
pub(crate) use guard::{AsPrimary, AsyncLoad};
pub use instrument::{
    CachedColumn, CallbackPhase, DeprecatedAssociations, DeprecationMode, InstantiationEvent,
    Operation, StatementEvent, StrictLoadingEvent, TransactionEvent, TransactionKind,
    TransactionOutcome,
};
pub(crate) use instrument::{DynamicRun, Hooks, TxEvents};
pub use pinned::Canceller;
pub use routing::{
    Base, ConnectEvent, DatabaseSelector, On, Registry, Resolver, RoleConfig, Routed, Scope,
    SelectorContext, Session, SessionStore, ShardKey, ShardSelector,
};
pub use statement_guard::Protection;
use tx_options::BeginPlan;
pub use tx_options::{AsDbError, Isolation, Retry, TxOptions};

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

/// The value of a PostgreSQL session variable (see [`ConnectOptions::session_variable`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionValue {
    /// `on`.
    On,
    /// `off`.
    Off,
    /// The server's own value (Rails' `:default`).
    Default,
    /// Not set at all (Rails' `nil`): a no-op.
    Unset,
    /// Any other value, sent as text.
    Text(String),
}

impl SessionValue {
    /// A text value.
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    /// The right-hand side of `SET name TO ..`; `None` for a no-op.
    fn into_rhs(self) -> Option<String> {
        match self {
            Self::On => Some("'on'".to_owned()),
            Self::Off => Some("'off'".to_owned()),
            Self::Text(t) => Some(crate::render::quote::text(&t)),
            Self::Default => Some("DEFAULT".to_owned()),
            Self::Unset => None,
        }
    }
}

impl From<bool> for SessionValue {
    fn from(on: bool) -> Self {
        if on {
            Self::On
        } else {
            Self::Off
        }
    }
}

static STRICT_STRINGS_BY_DEFAULT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The process-wide default for [`ConnectOptions::strict_strings`] (Rails
/// `SQLite3Adapter.strict_strings_by_default = true`). It applies to every connection opened
/// afterwards whose options do not set `strict_strings` themselves, so `strict_strings(false)`
/// still opts one out. Off by default.
pub fn set_strict_strings_by_default(on: bool) {
    STRICT_STRINGS_BY_DEFAULT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The current process-wide `strict_strings` default.
#[must_use]
pub(crate) fn strict_strings_by_default() -> bool {
    STRICT_STRINGS_BY_DEFAULT.load(std::sync::atomic::Ordering::Relaxed)
}

/// How `timestamp` values are spelled in the database (Rails `ActiveRecord.default_timezone`).
/// A per-connection option here, not process state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultTimezone {
    /// UTC wall time (the default).
    #[default]
    Utc,
    /// The process time zone (`TZ`): SQLite stores and reads local wall time, an inlined timestamp
    /// literal is local wall time, and PostgreSQL keeps the server's session `TimeZone` instead of
    /// forcing UTC (Rails' `variables["timezone"] = @local_tz`). `Timestamp` stays a UTC instant in Rust.
    Local,
}

/// How to open a database.
#[derive(Clone)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct ConnectOptions {
    default_timezone: DefaultTimezone,
    url: String,
    max_connections: u32,
    min_connections: u32,
    acquire_timeout: Duration,
    idle_timeout: Option<Duration>,
    max_lifetime: Option<Duration>,
    lock_timeout: Option<Duration>,
    #[allow(clippy::option_option, reason = "outer: not given; inner: value")]
    statement_timeout: Option<Option<Duration>>,
    default_isolation: Option<Isolation>,
    test_before_acquire: bool,
    keepalive_interval: Option<Duration>,
    preconnect: bool,
    advisory_locks: bool,
    ledger_table: Option<String>,
    internal_metadata: Option<crate::migrate::InternalMetadata>,
    environment: Option<String>,
    foreign_keys: bool,
    schema_cache_path: Option<std::path::PathBuf>,
    check_schema_cache_dump_version: bool,
    lazily_load_schema_cache: bool,
    max_age_jitter: f64,
    journal_mode: Option<JournalMode>,
    synchronous: Option<Synchronous>,
    pragmas: Vec<(String, String)>,
    session_variables: Vec<(String, String)>,
    configure_connection: Option<driver::ConfigureHook>,
    strict_strings: Option<bool>,
    read_only: bool,
    shared_cache: bool,
    statement_cache_capacity: usize,
    session_pooler: bool,
    row_buffer_size: Option<usize>,
    lazy_pool: bool,
    slot_keepalive: Option<Duration>,
    pool_identity: Option<(String, String, String)>,
    #[allow(clippy::option_option, reason = "outer: not given; inner: value")]
    reaping: Option<Option<Duration>>,
    unlimited: bool,
    #[allow(clippy::option_option, reason = "outer: not given; inner: value")]
    copy_threshold: Option<Option<usize>>,
    client_timeout: Option<Duration>,
    replica_url: Option<String>,
    async_destroyer: Option<Arc<dyn AsyncDestroyer>>,
    async_queries: bool,
    replica_max_connections: Option<u32>,
    clock: Arc<dyn Clock>,
    hooks: Vec<StatementHook>,
    query_logs: Option<crate::query_logs::QueryLogs>,
    verifiers: MessageVerifiers,
    commit_in_order: bool,
    commit_first: bool,
    query_cache: QueryCacheSetting,
}

/// The URL with its passwords replaced by `***` (Rails `HashConfig#inspect` does not show secrets): the one before the
/// `@`, and the query keys named like one. A password may hold a character it should have encoded, so in doubt more is
/// hidden.
#[must_use]
pub(crate) fn redact_url(url: &str) -> String {
    let (scheme, rest) = url
        .split_once("://")
        .map_or((None, url), |(scheme, rest)| (Some(scheme), rest));
    let (address, query) = split_query(rest);
    let mut out = scheme.map_or_else(String::new, |scheme| format!("{scheme}://"));
    if let Some((credentials, host)) = address.rsplit_once('@') {
        match credentials.split_once(':') {
            Some((user, _)) => out.extend([user, ":***@", host]),
            None if scheme.is_some() => out.push_str(address),
            None => out.extend(["***@", host]),
        }
    } else {
        let host = address.split('/').next().unwrap_or(address);
        match host.split_once(':') {
            // No port, so the start of a password.
            Some((user, after))
                if scheme.is_some()
                    && !host.starts_with('[')
                    && !after.bytes().all(|b| b.is_ascii_digit()) =>
            {
                out.extend([user, ":***"]);
            }
            _ => out.push_str(address),
        }
    }
    for (i, pair) in query.into_iter().flat_map(|q| q.split('&')).enumerate() {
        out.push(if i == 0 { '?' } else { '&' });
        match pair.split_once('=') {
            Some((key, _)) if names_secret(key) => out.extend([key, "=***"]),
            _ => out.push_str(pair),
        }
    }
    out
}

/// What is before the query of a URL, and the query: from the first `?` that a `key=` follows.
fn split_query(rest: &str) -> (&str, Option<&str>) {
    let named = |query: &str| {
        let key = query.split_once('=').map(|(key, _)| key);
        key.is_some_and(|key| {
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
    };
    rest.match_indices('?')
        .map(|(at, _)| (&rest[..at], &rest[at + 1..]))
        .find(|(_, query)| named(query))
        .map_or((rest, None), |(address, query)| (address, Some(query)))
}

/// Whether a setting of this name holds a password (`password`, `sslpassword`, `PGPASSWORD`).
pub(crate) fn names_secret(key: &str) -> bool {
    key.to_ascii_lowercase().contains("password")
}

/// Settings as `Debug` shows them: no password.
pub(crate) struct Settings<'a>(pub(crate) &'a [(String, String)]);

impl std::fmt::Debug for Settings<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = self.0.iter().map(|(key, value)| {
            let value = if names_secret(key) { "***" } else { value };
            (key, value)
        });
        f.debug_list().entries(shown).finish()
    }
}

impl std::fmt::Debug for ConnectOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectOptions")
            .field("url", &redact_url(&self.url))
            .field("replica_url", &self.replica_url.as_deref().map(redact_url))
            .finish_non_exhaustive()
    }
}

impl ConnectOptions {
    /// Options for a URL (`sqlite:…` or `postgres://…`), with a pool of up to ten
    /// connections and UTC as the default timezone.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            default_timezone: DefaultTimezone::Utc,
            url: url.into(),
            max_connections: 10,
            min_connections: 0,
            acquire_timeout: Duration::from_secs(5),
            idle_timeout: Some(Duration::from_secs(600)),
            max_lifetime: Some(Duration::from_mins(30)),
            lock_timeout: Some(Duration::from_secs(5)),
            statement_timeout: None,
            default_isolation: None,
            test_before_acquire: false,
            keepalive_interval: None,
            preconnect: false,
            advisory_locks: true,
            ledger_table: None,
            internal_metadata: None,
            environment: None,
            foreign_keys: true,
            schema_cache_path: None,
            check_schema_cache_dump_version: true,
            lazily_load_schema_cache: false,
            max_age_jitter: 0.2,
            journal_mode: None,
            synchronous: None,
            pragmas: Vec::new(),
            session_variables: Vec::new(),
            configure_connection: None,
            strict_strings: None,
            read_only: false,
            shared_cache: false,
            statement_cache_capacity: 100,
            session_pooler: false,
            row_buffer_size: None,
            lazy_pool: false,
            slot_keepalive: None,
            pool_identity: None,
            reaping: None,
            unlimited: false,
            copy_threshold: None,
            client_timeout: None,
            replica_url: None,
            async_destroyer: None,
            async_queries: true,
            replica_max_connections: None,
            clock: Arc::new(SystemClock),
            hooks: Vec::new(),
            query_logs: None,
            verifiers: MessageVerifiers::none(),
            commit_in_order: true,
            commit_first: false,
            query_cache: QueryCacheSetting::Default,
        }
    }

    /// An option that belongs to the other dialect is an error, not silently ignored
    /// (`Error::Unsupported`).
    fn check_dialect(&self, dialect: Dialect) -> Result<()> {
        let wrong = match dialect {
            Dialect::Postgres => {
                if self.journal_mode.is_some() {
                    Some("journal_mode")
                } else if self.synchronous.is_some() {
                    Some("synchronous")
                } else if !self.pragmas.is_empty() {
                    Some("pragma")
                } else if self.read_only {
                    Some("read_only")
                } else if self.shared_cache {
                    Some("shared_cache")
                } else if self.row_buffer_size.is_some() {
                    Some("row_buffer_size")
                } else {
                    None
                }
            }
            Dialect::Sqlite => {
                if !self.session_variables.is_empty() {
                    Some("session_variable")
                } else if self.client_timeout.is_some() {
                    Some("client_timeout")
                } else if self.copy_threshold.is_some() {
                    Some("copy_threshold")
                } else if self.statement_timeout.is_some() {
                    Some("statement_timeout")
                } else if self.default_isolation.is_some() {
                    Some("default_isolation")
                } else {
                    None
                }
            }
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

    /// How long a statement waits for a lock: SQLite `busy_timeout`, PostgreSQL
    /// `lock_timeout` (sent on every new connection; `None` waits for ever). Default 5 s.
    /// A wait that runs out is `Error::LockTimeout` on PostgreSQL, and on SQLite (as in Rails)
    /// `Error::StatementTimeout` by `TimeoutSource::DatabaseLocked`, with the time waited.
    #[must_use]
    pub const fn lock_timeout(mut self, d: Option<Duration>) -> Self {
        self.lock_timeout = d;
        self
    }

    /// PostgreSQL `statement_timeout`, sent on every new connection (`None` is no limit).
    /// Default 30 s. A statement that runs longer is `Error::StatementTimeout`.
    /// `Error::Unsupported` on SQLite, which has no server side to enforce it.
    #[must_use]
    pub const fn statement_timeout(mut self, d: Option<Duration>) -> Self {
        self.statement_timeout = Some(d);
        self
    }

    /// The isolation level of every transaction this pool begins without naming one (Rails
    /// `pool_transaction_isolation_level`). PostgreSQL only; `Error::Unsupported` on SQLite.
    #[must_use]
    pub const fn default_isolation(mut self, level: Isolation) -> Self {
        self.default_isolation = Some(level);
        self
    }

    /// Ping a pooled connection every time before handing it out, one extra round trip on every
    /// acquire (default `false`). With `false` only a connection that sat idle for more than a
    /// second is pinged; one that breaks sooner than that (server restart, network drop) surfaces
    /// as an `Error::ConnectionLost` on its first use. `idle_timeout` and `max_lifetime` bound how
    /// long a connection can sit broken.
    #[must_use]
    pub const fn test_before_acquire(mut self, on: bool) -> Self {
        self.test_before_acquire = on;
        self
    }

    /// Ping every idle connection each `every` and close the dead ones, on a task that ends
    /// with the pool (Rails `keepalive` with `reaping_frequency`). A connection a firewall
    /// dropped is replaced before a statement meets it. `None` (default): no timer.
    #[must_use]
    pub const fn keepalive_interval(mut self, every: Option<Duration>) -> Self {
        self.keepalive_interval = every;
        self
    }

    /// Open `min_connections` while connecting, so the first checkouts find them ready
    /// (Rails `preconnect: true`). Default off: the pool opens connections on demand.
    #[must_use]
    pub const fn preconnect(mut self, on: bool) -> Self {
        self.preconnect = on;
        self
    }

    /// Rails `advisory_locks: false`: the migration runner does not take the PostgreSQL advisory lock that keeps two
    /// processes from migrating at once. Default on.
    #[must_use]
    pub const fn advisory_locks(mut self, on: bool) -> Self {
        self.advisory_locks = on;
        self
    }

    /// The table that records the migrations, with its prefix and suffix, when it is not
    /// `schema_migrations` (Rails `schema_migrations_table_name`). Every
    /// [`Migrator`](crate::migrate::Migrator) on the database starts from it, and
    /// [`DatabaseTasks`](crate::migrate::DatabaseTasks) and the schema dump leave it alone.
    #[must_use]
    pub fn ledger_table(mut self, name: impl Into<String>) -> Self {
        self.ledger_table = Some(name.into());
        self
    }

    /// The environment this database is for (Rails `env_name`), which every
    /// [`Migrator`](crate::migrate::Migrator) on it stores in the internal metadata when it runs.
    /// [`DatabaseTasks`](crate::migrate::DatabaseTasks) reads it back before it destroys a database.
    #[must_use]
    pub fn environment(mut self, name: impl Into<String>) -> Self {
        self.environment = Some(name.into());
        self
    }

    /// Where the internal metadata is kept, when that is not `ar_internal_metadata` (Rails
    /// `internal_metadata_table_name`), or that it is not kept.
    #[must_use]
    pub fn internal_metadata(mut self, metadata: crate::migrate::InternalMetadata) -> Self {
        self.internal_metadata = Some(metadata);
        self
    }

    /// Rails `schema_cache_path` in the connection configuration: the dump ([`Db::dump_schema_cache`], kept in a
    /// file) the pool's schema cache is loaded from, when a table's schema is first needed. A dump of another
    /// schema version than the database's is ignored with a warning, and so is a file that is not a dump.
    #[must_use]
    pub fn schema_cache_path(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.schema_cache_path = Some(path.into());
        self
    }

    /// Rails `check_schema_cache_dump_version`: compare the version a schema cache dump was made at with the
    /// database's before using it (one or two small statements, once per pool). Default on. Turn it off only when
    /// the dump is known to be of the schema the app runs on: columns and defaults come from it unseen.
    #[must_use]
    pub const fn check_schema_cache_dump_version(mut self, on: bool) -> Self {
        self.check_schema_cache_dump_version = on;
        self
    }

    /// Rails `ActiveRecord.lazily_load_schema_cache`: load the schema cache file when a connection is made (verified),
    /// not when the cache is first read. Default off.
    #[must_use]
    pub const fn lazily_load_schema_cache(mut self, on: bool) -> Self {
        self.lazily_load_schema_cache = on;
        self
    }

    /// Rails `foreign_keys: false` in the connection configuration: `add_foreign_key` creates nothing on this
    /// database (`use_foreign_keys?`). Default on.
    #[must_use]
    pub const fn foreign_keys(mut self, on: bool) -> Self {
        self.foreign_keys = on;
        self
    }

    /// Shorten `max_lifetime` by a random share of up to `fraction` (clamped to `0..=1`),
    /// drawn for each connection, so connections opened together do not retire in the same
    /// instant (Rails `pool_jitter`). Default `0.2`; `0` is no jitter.
    #[must_use]
    pub const fn max_age_jitter(mut self, fraction: f64) -> Self {
        self.max_age_jitter = fraction;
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

    /// A PostgreSQL session variable every new connection starts with (Rails' `variables:`
    /// database option): `.session_variable("timezone", SessionValue::text("America/New_York"))`.
    /// It is `SET` on every new connection before the pool hands it out, so `SHOW` reads it
    /// back on every pooled connection. `SessionValue::Default` sends `SET .. TO DEFAULT`;
    /// `SessionValue::Unset` sends nothing. A name outside `[A-Za-z0-9_.]` is `Error::Configuration` at connect,
    /// and so is turning `standard_conforming_strings` off, which the quoting of values relies on.
    /// `Error::Unsupported` on SQLite.
    #[must_use]
    pub fn session_variable(mut self, name: impl Into<String>, value: SessionValue) -> Self {
        if let Some(rhs) = value.into_rhs() {
            self.session_variables.push((name.into(), rhs));
        }
        self
    }

    /// The schemas a PostgreSQL connection resolves unqualified names in (Rails'
    /// `schema_search_path:` database option): `SET search_path TO "a", "b"` on every new
    /// connection. Each name is quoted, so `"$user"` is the literal user schema. An empty
    /// list is ignored (Rails' `nil`). `Error::Unsupported` on SQLite.
    #[must_use]
    pub fn schema_search_path(mut self, schemas: &[&str]) -> Self {
        if !schemas.is_empty() {
            let rhs = schemas
                .iter()
                .map(|s| crate::render::ddl::quote(s))
                .collect::<Vec<_>>()
                .join(", ");
            self.session_variables.push(("search_path".to_owned(), rhs));
        }
        self
    }

    /// [`ConnectOptions::schema_search_path`] with the path as SQL text, written as given (Rails' `schema_search_path:`
    /// string): `SET search_path TO <path>`. The names are not quoted, so `"$user,public"` is a syntax error.
    #[must_use]
    pub fn schema_search_path_sql(mut self, path: &str) -> Self {
        self.session_variables
            .push(("search_path".to_owned(), path.to_owned()));
        self
    }

    /// Rails `configure_connection`: `hook` runs on every new connection once it is open, after the session settings.
    /// An error from it fails that checkout and the connection is not kept; the next checkout opens another.
    #[must_use]
    pub fn configure_connection<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<()>> + Send + 'static,
    {
        self.configure_connection = Some(driver::ConfigureHook(Arc::new(move || Box::pin(hook()))));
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

    /// The warnings connecting prints (Rails writes them to stderr and carries on): a
    /// pragma name SQLite does not define is `Unknown SQLite pragma: <name>`, and the pragma is
    /// not applied. Empty on PostgreSQL.
    #[must_use]
    pub fn warnings(&self) -> Vec<String> {
        self.pragmas
            .iter()
            .filter_map(|(name, _)| driver::sqlite_unknown_pragma_warning(name))
            .collect()
    }

    /// Open the SQLite database read only (Rails `readonly: true`): every write fails in the
    /// database itself. `Error::Unsupported` on PostgreSQL (use `Replica` or `preventing_writes()`).
    #[must_use]
    pub const fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
    }

    /// SQLite shared-cache mode (`cache=shared`): the pool's connections share one page cache
    /// and table-level locks, which is what `PRAGMA read_uncommitted` needs. Off by default
    /// (SQLite discourages it). `Error::Unsupported` on PostgreSQL. Rails: the `cache=shared`
    /// URI flag of `SQLite3Adapter`; read it back with [`Db::shared_cache`].
    #[must_use]
    pub const fn shared_cache(mut self, on: bool) -> Self {
        self.shared_cache = on;
        self
    }

    /// SQLite strict strings (Rails `strict: true`; an explicit value, either way, wins over
    /// [`set_strict_strings_by_default`]): a double-quoted token that names no
    /// column is an error (`no such column`) instead of a string literal, for DML and DDL, on
    /// every connection of the pool. Off by default, as in SQLite and Rails. A no-op on
    /// PostgreSQL, which never reads a double-quoted token as a string. Set through
    /// `sqlite3_db_config` in the `loco-orm-sqlite-ffi` crate.
    #[must_use]
    pub const fn strict_strings(mut self, on: bool) -> Self {
        self.strict_strings = Some(on);
        self
    }

    /// Whether the database file exists: `true` for an in-memory SQLite database (it exists
    /// once opened), the file's presence otherwise (Rails `database_exists?` for SQLite).
    /// The check reads no connection, so it works before the first [`Db::connect_with`].
    ///
    /// # Errors
    /// `Error::Unsupported` on PostgreSQL (asking the server needs a connection).
    pub fn database_exists(&self) -> Result<bool> {
        match driver::dialect_of(&self.url)? {
            Dialect::Sqlite => Ok(driver::sqlite_file_exists(&self.url)),
            dialect => Err(Error::Unsupported {
                feature: "database_exists",
                dialect,
            }),
        }
    }

    /// Rails `ActiveRecord.default_timezone`: [`DefaultTimezone::Local`] writes and reads `timestamp`
    /// text as local wall time (default [`DefaultTimezone::Utc`]).
    #[must_use]
    pub const fn default_timezone(mut self, zone: DefaultTimezone) -> Self {
        self.default_timezone = zone;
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

    /// Rails `prepared_statements: false` (`true`, the default, keeps the cache): `false` is
    /// `statement_cache_capacity(0)`, so every statement is sent unprepared-and-forgotten and
    /// the statement registry stays empty. `true` restores the default capacity of 100 when the
    /// cache was off.
    #[must_use]
    pub const fn prepared_statements(mut self, on: bool) -> Self {
        if !on {
            self.statement_cache_capacity = 0;
        } else if self.statement_cache_capacity == 0 {
            self.statement_cache_capacity = 100;
        }
        self
    }

    /// Whether the pooler (`PgBouncer`) in front of PostgreSQL runs in session mode, where a client
    /// keeps its server process. Loco sees a pooler by itself, and connects through one in
    /// transaction mode when it tracks prepared statements (`max_prepared_statements` above 0).
    /// One in session mode never does, and looks like one that would mix up the statements of its
    /// clients: without this option, connecting is `Error::Configuration`.
    ///
    /// Do not set it for a pooler in transaction mode: a query could then get the rows of another
    /// client. On SQLite, and with no pooler, it does nothing.
    #[must_use]
    pub const fn session_pooler(mut self, on: bool) -> Self {
        self.session_pooler = on;
        self
    }

    /// Rails `keepalive`: the reaper pings a slot silent this long (less its jitter) and disconnects it when it does not
    /// answer. `None` (the default) never does.
    #[must_use]
    pub(crate) const fn slot_keepalive(mut self, after: Option<Duration>) -> Self {
        self.slot_keepalive = after;
        self
    }

    /// Rails `reaping_frequency`: how often the pool's reaper runs; `None` is no reaper (`reaping_frequency: nil`).
    /// Unset, it is the least of 20 s, `idle_timeout`, `max_lifetime` and the pool's `keepalive`.
    #[must_use]
    pub const fn reaping_frequency(mut self, every: Option<Duration>) -> Self {
        self.reaping = Some(every);
        self
    }

    /// Rails `max_connections: nil` or `-1`: the pool opens as many connections as are asked for.
    #[must_use]
    pub(crate) const fn unlimited_connections(mut self, on: bool) -> Self {
        self.unlimited = on;
        self
    }

    /// Name the pool's environment, role and shard (Rails `PoolConfig`), as `connection_pool().inspect()` shows them.
    #[must_use]
    pub fn pool_identity(mut self, env_name: &str, role: &str, shard: &str) -> Self {
        self.pool_identity = Some((env_name.to_owned(), role.to_owned(), shard.to_owned()));
        self
    }

    /// Build the pool as Rails does: no connection is kept open after the first check and the pool
    /// is not active, so `min_connections` slots are made only by `connection_pool().prepopulate()`
    /// once it is (`activate`), as Rails' reaper does. Default off: connecting opens the minimum at once.
    #[must_use]
    pub const fn lazy_pool(mut self, on: bool) -> Self {
        self.lazy_pool = on;
        self
    }

    /// SQLite: how many rows a connection's worker thread may run ahead of the caller
    /// (default 50, sqlx's own). Each row crosses a bounded channel, so a larger buffer means fewer
    /// wake-ups on a wide result at the cost of memory held per in-flight query. `Error::Unsupported`
    /// on PostgreSQL.
    #[must_use]
    pub const fn row_buffer_size(mut self, n: usize) -> Self {
        self.row_buffer_size = Some(n);
        self
    }

    /// PostgreSQL: end any statement round-trip that takes longer than `d` with
    /// `Error::ConnectionLost` and discard its connection instead of returning it to the pool,
    /// so a blackholed network ends by this deadline and never by waiting for TCP.
    /// The phase says what is known: a read or a statement that never reached a transaction
    /// is `BeforeSend` (retryable), a statement inside a transaction is `InTransaction`
    /// (retry the block), an autocommit write is `AutocommitWrite` (outcome unknown). Off by
    /// default. Unlike `statement_timeout` (the server stops the statement) this also covers a
    /// server that cannot answer. `Error::Unsupported` on SQLite.
    #[must_use]
    pub const fn client_timeout(mut self, d: Duration) -> Self {
        self.client_timeout = Some(d);
        self
    }

    /// PostgreSQL: send a plain multi-row `INSERT` (`insert_all(..).run`, no `RETURNING`,
    /// no `ON CONFLICT`) of at least this many rows through `COPY FROM STDIN` (default
    /// 5000; `None` never). The stored rows, the row count and the constraint errors are
    /// the same; the statement event still reports the `INSERT`. `COPY` is refused by
    /// tables under row-level security, and PostgreSQL rules on `INSERT` do not run:
    /// turn it off for such tables. `Error::Unsupported` on SQLite.
    #[must_use]
    pub const fn copy_threshold(mut self, rows: Option<usize>) -> Self {
        self.copy_threshold = Some(rows);
        self
    }

    /// Write query-log comments from the first statement (see [`Db::set_query_logs`]).
    #[must_use]
    pub fn query_logs(mut self, logs: crate::query_logs::QueryLogs) -> Self {
        self.query_logs = Some(logs);
        self
    }

    /// The pool's `query_cache:` setting (Rails `database.yml`): [`Db::query_cache`] opens a cache
    /// that follows it.
    #[must_use]
    pub const fn query_cache(mut self, setting: QueryCacheSetting) -> Self {
        self.query_cache = setting;
        self
    }

    /// `ActiveRecord.run_after_transaction_callbacks_in_order_defined`: the `after_commit` and
    /// `after_rollback` callbacks of one event run in the order they were written (`true`, the
    /// default, as in every new Rails 8.1 app) or in reverse (`false`, `ActiveRecord`'s own default
    /// without `load_defaults 7.1`). A chain's `commit_in_definition_order()` or
    /// `commit_in_reverse_order()` wins over it.
    #[must_use]
    pub const fn run_after_transaction_callbacks_in_order_defined(mut self, on: bool) -> Self {
        self.commit_in_order = on;
        self
    }

    /// `ActiveRecord.run_commit_callbacks_on_first_saved_instances_in_transaction` (deprecated in Rails
    /// 8.1, default `false`): when several instances of one row are saved in a transaction, the
    /// commit callbacks run for the first instance (`true`) instead of the last (`false`).
    #[must_use]
    pub const fn run_commit_callbacks_on_first_saved_instances_in_transaction(
        mut self,
        on: bool,
    ) -> Self {
        self.commit_first = on;
        self
    }

    /// The verifiers `signed_id` and `generate_token_for` sign with. The secret is
    /// passed in here (the Loco seam reads it from `ctx.config`), never from the environment.
    #[must_use]
    pub fn message_verifiers(mut self, verifiers: MessageVerifiers) -> Self {
        self.verifiers = verifiers;
        self
    }

    /// Where `dependent: :destroy_async` jobs go once the owner's transaction commits (Rails' Active
    /// Job queue adapter). Without one the job runs at once, in process, after the commit.
    #[must_use]
    pub fn async_destroyer(mut self, destroyer: Arc<dyn AsyncDestroyer>) -> Self {
        self.async_destroyer = Some(destroyer);
        self
    }

    /// Whether `load_async` and the `*_async` calculations may run in the background (the default). With `false` they run
    /// at the call, in the foreground: Rails' `async_query_executor = nil`, or a pool configured with `max_threads: 0`.
    #[must_use]
    pub const fn async_queries(mut self, enabled: bool) -> Self {
        self.async_queries = enabled;
        self
    }

    /// Read `db.replica()` from this URL. Without it the replica reads the primary.
    #[must_use]
    pub fn replica_url(mut self, url: impl Into<String>) -> Self {
        self.replica_url = Some(url.into());
        self
    }

    /// Size of the replica pool (Rails per-role `max_connections`); the replica shares the
    /// primary's other pool settings. Default: the primary's `max_connections`.
    #[must_use]
    pub const fn replica_max_connections(mut self, n: u32) -> Self {
        self.replica_max_connections = Some(n);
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
    db.__pool().filter(|pool| pool.async_enabled()).cloned()
}

/// Whether an asynchronous query on `db` runs at the call: `Some(true)` in a joinable transaction (its rows are taken before
/// a later statement of the transaction changes them), `Some(false)` on a pool with asynchronous queries turned off.
pub(crate) fn runs_at_call(db: &impl Executor) -> Option<bool> {
    if let Some(tx) = db.__tx_ref() {
        if !tx.core().pool.inner.async_queries {
            return Some(false);
        }
        return tx.is_joinable().then_some(true);
    }
    db.__pool()
        .is_some_and(|pool| !pool.inner.async_queries)
        .then_some(false)
}

/// The executor scope the current task is in ([`Db::with_executor`]), for a query started in it.
pub(crate) fn session_of(db: &impl Executor) -> Option<Arc<AtomicBool>> {
    db.__hooks()?.current_session()
}

/// Rails `select(.., async: true)` raises `AsynchronousQueryInsideTransactionError` when
/// `async_enabled?` (the pool runs statements concurrently) and `current_transaction.joinable?`.
pub(crate) fn check_async_allowed(db: &impl Executor) -> Result<()> {
    let Some(tx) = db.__tx_ref() else {
        return Ok(());
    };
    if tx.is_joinable() && tx.core().pool.async_enabled() {
        return Err(Error::AsynchronousQueryInsideTransaction);
    }
    Ok(())
}

/// Something statements can be run on. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not something statements can run on",
    label = "not an executor",
    note = "pass the database (`&db`), a transaction (`&tx`) or a connection; if this is `db.begin()` or `db.transaction(..)`, it is a future: add `.await` first (`let tx = db.begin().await?;`)"
)]
pub trait Executor: sealed::Sealed + Send + Sync {
    /// The dialect.
    fn dialect(&self) -> Dialect;
    /// The clock, truncated to microseconds.
    fn now(&self) -> Timestamp;
    /// This executor in a form a statement's scope holds for its whole run ([`Run::on`]).
    #[doc(hidden)]
    fn __share(&self) -> erased::Slotted;
    /// [`__share`](Self::__share) for a scope that is entered later: a database stays itself, and joins the
    /// transaction block that is open on it then.
    #[doc(hidden)]
    fn __handle(&self) -> erased::Slotted {
        self.__share()
    }
    /// This executor's type for any lifetime, when it is a handle on a transaction: what a
    /// block over it names, so that the block's future is `Send`.
    #[doc(hidden)]
    type __At<'y>: Executor;
    /// This executor as an [`__At`](Self::__At).
    #[doc(hidden)]
    fn __at(&self) -> By<'_, Self::__At<'static>>;
    /// Run a statement that returns rows.
    #[doc(hidden)]
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send;
    /// Run a statement that returns rows and hand them over one at a time. A pool keeps a
    /// connection for the cursor; a transaction has one connection, so its rows are read first.
    #[doc(hidden)]
    fn __stream(&self, statement: Statement) -> impl Future<Output = Result<RowCursor>> + Send {
        async move { Ok(RowCursor::buffered(self.__fetch(statement).await?)) }
    }
    /// Run a statement that returns at most one row and hand that row back.
    #[doc(hidden)]
    fn __fetch_first(
        &self,
        statement: Statement,
    ) -> impl Future<Output = Result<Option<Row>>> + Send {
        async move { Ok(self.__fetch(statement).await?.into_iter().next()) }
    }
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
    /// The `(table, key)` rows deleted in this transaction (a rolled-back savepoint forgets its
    /// own): a `belongs_to .. touch` of a child finds the parent destroyed and sends nothing, as
    /// Rails' loaded, destroyed parent is not `persisted?`. `None` outside a transaction.
    #[doc(hidden)]
    fn __destroyed(&self) -> Option<&DeletingRows> {
        None
    }
    /// Queue a statement for the transaction's commit (`touch_later`). Repeated touches of one
    /// `key` OR their columns, as Rails does: a touch naming only columns already queued is
    /// covered and adds nothing, any other queues its own `UPDATE` with the same stamps. Without a
    /// transaction nothing is queued and the answer is `false`.
    /// `own`: a record's `touch_later`, not the touch a child sends its parent.
    #[doc(hidden)]
    fn __later(
        &self,
        _key: String,
        _columns: Vec<&'static str>,
        _own: bool,
        _statement: Statement,
    ) -> bool {
        false
    }
    /// Take back what `__later` queued for `key`: the columns it was to stamp. An immediate
    /// touch of the same record stamps them too and the queued statement is dropped.
    #[doc(hidden)]
    fn __take_later(&self, _key: &str, _for_good: bool) -> Option<Vec<&'static str>> {
        None
    }
    /// Whether the transaction already moved the lock version of the row `key` for a touch: Rails
    /// sends the touches of one row as one `UPDATE`. `note`: it does now.
    #[doc(hidden)]
    fn __lock_moved(&self, _key: &str, _note: bool) -> bool {
        false
    }
    /// Whether statements run inside a transaction or savepoint.
    #[doc(hidden)]
    fn __in_transaction(&self) -> bool {
        false
    }

    /// Rails `current_transaction.uuid`: the UUID of the transaction (or savepoint) statements run
    /// in, `None` outside one (Rails' `NULL_TRANSACTION.uuid` is `nil`).
    fn transaction_uuid(&self) -> Option<String> {
        None
    }

    /// Rails `current_transaction.isolation`: the isolation level of the transaction (or savepoint)
    /// statements run in, `None` outside one or when it was begun without one.
    fn transaction_isolation(&self) -> Option<Isolation> {
        None
    }
    /// The transaction or savepoint statements run in, for writes that must hold records
    /// of other types behind one erased handle (a hook's `Pending` children).
    #[doc(hidden)]
    fn __tx_ref(&self) -> Option<TxRef<'_>> {
        None
    }
    /// Whether a parent touch is queued for the end of the transaction (Rails `touch_later`):
    /// inside a savepoint block, and in a transaction that is not a harness's fixture
    /// transaction (which never commits, so a queued touch would never be sent).
    #[doc(hidden)]
    fn __in_block(&self) -> bool {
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
    /// Whether a [`PreventWrites`] guard is over this executor (Rails `preventing_writes?`).
    #[doc(hidden)]
    fn __preventing_writes(&self) -> bool {
        false
    }
    /// A held [`Connection`] with no transaction open on it: a write of several statements
    /// sent here could not be taken back.
    #[doc(hidden)]
    fn __bare_conn(&self) -> bool {
        false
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
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.__hooks().map_or(Ok(()), |hooks| hooks.report(uses))
    }
    /// Report that a result set became `count` records of `model` (see [`Db::on_instantiation`]).
    #[doc(hidden)]
    fn __instantiated(&self, model: &'static str, count: usize) {
        if let Some(hooks) = self.__hooks() {
            hooks.instantiated(model, count);
        }
    }
    /// Whether the upsert target `key` already passed its unique-index check on this pool;
    /// `verified` records it.
    #[doc(hidden)]
    fn __target_verified(&self, key: &str) -> bool {
        self.__hooks()
            .is_some_and(|hooks| hooks.target_verified(key))
    }
    #[doc(hidden)]
    fn __verified(&self, key: String) {
        if let Some(hooks) = self.__hooks() {
            hooks.verify_target(key);
        }
    }
    /// A statement that reads but is a write as far as the query cache goes
    /// (`exec_query`) is about to be sent: forget every cached read. Only a `Cached`
    /// executor has anything to forget.
    #[doc(hidden)]
    fn __dirty_cache(&self) {}
    /// The query cache of a `Cached` executor.
    #[doc(hidden)]
    fn __cache(&self) -> Option<cache::CacheHandle> {
        None
    }
    /// The hooks shared by every executor of this pool: the schema cache lives there.
    #[doc(hidden)]
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        None
    }
    /// The pool, when this executor is one: a hooked model's write on a pool opens its
    /// own transaction.
    #[doc(hidden)]
    fn __pool(&self) -> Option<&Db> {
        None
    }
    /// This executor when it is a bare [`Db`], never a wrapper around one.
    #[doc(hidden)]
    fn __as_db(&self) -> Option<&Db> {
        None
    }
    /// The executor this one only forwards to.
    #[doc(hidden)]
    fn __face(&self) -> Option<&dyn DynExec> {
        None
    }
    /// The pool a bulk write opens its own transaction on when it needs several statements.
    /// A query cache over a pool answers it too, and empties itself first.
    #[doc(hidden)]
    fn __bulk_pool(&self) -> Option<&Db> {
        self.__pool()
    }

    /// Run `f` with a query cache over this executor: repeated reads inside the
    /// block are answered from memory, and a write through it empties the cache. The
    /// cache lives only in the handle the block receives.
    fn cached<F, T>(&self, f: F) -> impl Future<Output = T>
    where
        Self: Sized,
        F: AsyncFnOnce(&Cached<'_, Self::__At<'_>>) -> T,
    {
        async move {
            let cache = Cached::over(self.__at());
            let out = scoped(&cache, async { f(&cache).await }).await;
            cache.clear();
            out
        }
    }
}

type Callback = Box<dyn FnOnce(crate::error::Op) -> Result<()> + Send>;

type BoxFuture<'a> = std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

/// A `before_commit_in` hook: runs inside the committing transaction and may write.
type BeforeIn =
    Box<dyn for<'a, 'b> FnOnce(crate::error::Op, &'a Transaction<'b>) -> BoxFuture<'a> + Send>;

/// An `after_commit_in` hook: runs after the `COMMIT`, on the pool, and may write.
type AfterIn = Box<dyn for<'a> FnOnce(crate::error::Op, &'a Db) -> BoxFuture<'a> + Send>;

/// Work queued on a transaction by a write: what to run when it commits and what to
/// run when the write is taken back. Not an API.
#[doc(hidden)]
pub struct Deferred {
    /// The row the write touched (model class and key), when it has a key: writes to one row
    /// from separate instances run their commit callbacks once, for the last instance.
    identity: Option<(std::any::TypeId, String)>,
    /// `run_commit_callbacks_on_first_saved_instances_in_transaction`: the first write's callbacks
    /// stand for the row, not the last write's.
    first_wins: bool,
    op: crate::error::Op,
    before_commit: Option<Callback>,
    on_commit: Option<Callback>,
    on_rollback: Option<Callback>,
    before_in: Option<BeforeIn>,
    after_in: Option<AfterIn>,
    /// It queues a job ([`Deferred::enqueue`]).
    enqueue: bool,
    /// Queued before its statement ran: whether the row was written since. A write that never
    /// was runs none of its callbacks.
    written: Option<Written>,
}

/// Set once the statement of a write queued ahead of it has run.
pub(crate) type Written = Arc<std::sync::atomic::AtomicBool>;

impl Deferred {
    /// `f` alone, run on commit (`commit`) or on rollback.
    fn plain(f: impl FnOnce() + Send + 'static, commit: bool) -> Self {
        let callback: Option<Callback> = Some(Box::new(move |_| {
            f();
            Ok(())
        }));
        let (on_commit, on_rollback) = if commit {
            (callback, None)
        } else {
            (None, callback)
        };
        Self {
            identity: None,
            first_wins: false,
            op: crate::error::Op::Update,
            before_commit: None,
            on_commit,
            on_rollback,
            before_in: None,
            after_in: None,
            enqueue: false,
            written: None,
        }
    }

    #[doc(hidden)]
    pub fn new(
        op: crate::error::Op,
        on_commit: impl FnOnce(crate::error::Op) -> Result<()> + Send + 'static,
        on_rollback: impl FnOnce(crate::error::Op) -> Result<()> + Send + 'static,
    ) -> Self {
        Self {
            identity: None,
            first_wins: false,
            op,
            before_commit: None,
            on_commit: Some(Box::new(on_commit)),
            on_rollback: Some(Box::new(on_rollback)),
            before_in: None,
            after_in: None,
            enqueue: false,
            written: None,
        }
    }

    /// Queue a job once the transaction has committed: `after` runs on the pool then. Under a
    /// test's fixture transaction it runs when the outermost block in it ends well.
    #[doc(hidden)]
    pub fn enqueue(
        after: impl for<'a> FnOnce(crate::error::Op, &'a Db) -> BoxFuture<'a> + Send + 'static,
    ) -> Self {
        let mut deferred = Self::plain(|| (), true);
        deferred.after_in = Some(Box::new(after));
        deferred.enqueue = true;
        deferred
    }

    /// The commit hooks that may write: `before` runs in the committing transaction ahead of
    /// the `COMMIT`, `after` runs on the pool once it went through.
    #[doc(hidden)]
    #[must_use]
    pub fn writing(
        mut self,
        before: impl for<'a, 'b> FnOnce(crate::error::Op, &'a Transaction<'b>) -> BoxFuture<'a>
            + Send
            + 'static,
        after: impl for<'a> FnOnce(crate::error::Op, &'a Db) -> BoxFuture<'a> + Send + 'static,
    ) -> Self {
        self.before_in = Some(Box::new(before));
        self.after_in = Some(Box::new(after));
        self
    }

    /// The `after_commit_in` hook alone, for a write that committed on its own.
    #[doc(hidden)]
    pub fn take_after_in(&mut self) -> Option<(crate::error::Op, AfterIn)> {
        let op = self.op;
        self.after_in.take().map(|f| (op, f))
    }

    /// Name the row this write touched.
    #[doc(hidden)]
    #[must_use]
    pub fn of(mut self, model: std::any::TypeId, key: String) -> Self {
        self.identity = Some((model, key));
        self
    }

    /// This write is queued before its statement: `written` says whether that ran.
    pub(crate) fn once(mut self, written: Written) -> Self {
        self.written = Some(written);
        self
    }

    /// The row's commit callbacks are the first instance's (`run_commit_callbacks_on_first_saved_instances_in_transaction`).
    #[doc(hidden)]
    #[must_use]
    pub const fn first(mut self, first_wins: bool) -> Self {
        self.first_wins = first_wins;
        self
    }

    /// What runs just before the `COMMIT` statement.
    #[doc(hidden)]
    #[must_use]
    pub fn before(
        mut self,
        before_commit: impl FnOnce(crate::error::Op) -> Result<()> + Send + 'static,
    ) -> Self {
        self.before_commit = Some(Box::new(before_commit));
        self
    }

    fn before_committing(&mut self) -> Result<()> {
        let op = self.op;
        self.before_commit.take().map_or(Ok(()), |f| f(op))
    }

    fn committed(self) -> Result<()> {
        let op = self.op;
        self.on_commit.map_or(Ok(()), |f| f(op))
    }

    fn rolled_back(self) -> Result<()> {
        let op = self.op;
        self.on_rollback.map_or(Ok(()), |f| f(op))
    }

    /// One entry per row: the last write's callbacks stand for all of them, with the
    /// operation the row went through (a create stays a create, a delete wins), as Rails
    /// runs a row's commit callbacks once.
    fn dedupe(mut queue: Vec<Self>) -> Vec<Self> {
        use crate::error::Op;
        queue.retain(|d| {
            d.written
                .as_ref()
                .is_none_or(|w| w.load(std::sync::atomic::Ordering::Acquire))
        });
        if queue.len() < 2 {
            return queue;
        }
        let mut out: Vec<Self> = Vec::with_capacity(queue.len());
        for mut d in queue {
            let Some(id) = d.identity.clone() else {
                out.push(d);
                continue;
            };
            match out.iter().position(|e| e.identity.as_ref() == Some(&id)) {
                Some(at) => {
                    // The row keeps the place it first had (Rails `unique_records`).
                    let first_op = out[at].op;
                    d.op = if first_op == Op::Delete || d.op == Op::Delete {
                        Op::Delete
                    } else if first_op == Op::Create {
                        Op::Create
                    } else {
                        Op::Update
                    };
                    if d.first_wins {
                        // The first instance's callbacks stand, with the operation it had.
                        continue;
                    }
                    out[at] = d;
                }
                None => out.push(d),
            }
        }
        out
    }
}

/// An executor inside a transaction: several statements are one atomic unit. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a transaction; this operation sends several statements and needs a `Transaction` or a `Savepoint`",
    label = "run this inside `db.transaction(..)`"
)]
pub trait InTransaction: Executor {}

/// An executor that reaches the primary database and may write through the typed
/// API. `Replica` is the one executor that is not `Primary`. Sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a read-only executor; typed writes need the primary (`Db`, `Connection`, `Transaction` or `Savepoint`)",
    label = "this executor cannot write"
)]
pub trait Primary: Executor {}

/// An executor that can run a transaction block. On a `Db` the block is a
/// transaction; on a `Transaction` or `Savepoint` it is a savepoint of the open one.
/// Sealed.
///
/// The concrete types have the same method inherently, and there the returned future
/// is `Send`. Through a generic `E: Transact` it is not known to be `Send`; generic
/// code that must be `Send` takes `&(impl InTransaction + Primary)` and lets its caller open
/// the block.
pub trait Transact: Primary + Suits<MultiStatement> {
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
        Self::transaction(self, f)
    }
}

impl Transact for Transaction<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, 1, true)
    }
}

impl Transact for Savepoint<'_> {
    type Tx<'a> = Savepoint<'a>;

    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, self.depth + 1, true)
    }
}

/// How many statements a write on a model sends. Sealed.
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
    note = "a write that sends several statements needs a pool, a transaction or a savepoint, not a `Connection`",
    note = "a helper that writes a model with children or callbacks declares `db: &impl Transact`, which a `Db`, a `Transaction` and a `Savepoint` all satisfy"
)]
#[doc(hidden)]
pub trait Suits<W>: Primary {}
impl<E: Executor + Primary> Suits<SingleStatement> for E {}
impl<E: InTransaction + Primary> Suits<MultiStatement> for E {}
/// A pool runs a multi-statement write in a transaction of its own.
impl Suits<MultiStatement> for Db {}
impl Suits<MultiStatement> for Current {}
/// So does a query cache over a pool.
impl Suits<MultiStatement> for Cached<'_, Db> {}

/// `%40` is `@`: a database name in a URL path.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&text[i + 1..i + 3], 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn plain(sql: String) -> Statement {
    Statement::new(sql, Vec::new())
}

fn lock<T>(mutex: &StdMutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The statement of a transaction a test makes fail.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TxStep {
    /// `BEGIN`, failing after it went out: the connection is discarded.
    Begin,
    /// `COMMIT`: the transaction is rolled back and the error raised.
    Commit,
    /// `ROLLBACK`: the connection is discarded.
    Rollback,
}

/// Armed failures and the pool slots they fired on.
#[derive(Default)]
struct TxFaults {
    armed: StdMutex<Vec<(TxStep, String)>>,
    fired: StdMutex<Vec<(TxStep, u64)>>,
    notify: tokio::sync::Notify,
}

impl TxFaults {
    fn take(&self, step: TxStep) -> Option<String> {
        let mut armed = lock(&self.armed);
        let at = armed.iter().position(|(s, _)| *s == step)?;
        Some(armed.remove(at).1)
    }

    fn fire(&self, step: TxStep, slot: u64) {
        lock(&self.fired).push((step, slot));
        self.notify.notify_waiters();
    }
}

#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
struct DbInner {
    /// One-shot failures armed by `Db::fail_next_tx` (Rails stubs `begin_db_transaction` and friends).
    tx_faults: TxFaults,
    /// The transactions that end on a task of their own, their caller gone.
    carrying: carry::Carrying,
    pool: driver::Pool,
    /// The pool `Replica` reads from; `None` reads the primary.
    replica: Option<driver::Pool>,
    /// Where `destroy_async` jobs go; `None` runs them in process after the commit.
    async_destroyer: Option<Arc<dyn AsyncDestroyer>>,
    /// [`ConnectOptions::async_queries`].
    async_queries: bool,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
    hooks: Arc<Hooks>,
    /// More than one connection can be open at once (not an in-memory SQLite database,
    /// not a pool of one): `load_async` can run in the background.
    concurrent: bool,
    shared_cache: bool,
    /// The `read_uncommitted` pragma the connections open with: an isolated SQLite transaction
    /// puts it back there (Rails `reset_isolation_level`).
    read_uncommitted: bool,
    /// The pool's `min_connections`, which [`Db::prepopulate`] opens.
    min_connections: u32,
    /// Callers blocked taking a connection (`acquire`, a transaction `BEGIN`).
    waiting: std::sync::atomic::AtomicUsize,
    /// `raw_connection` was taken: transactions send their `BEGIN` at once (Rails
    /// `disable_lazy_transactions!`).
    eager_transactions: std::sync::atomic::AtomicBool,
    /// `ConnectOptions::advisory_locks`.
    advisory_locks: bool,
    /// `ConnectOptions::foreign_keys`.
    foreign_keys: bool,
    /// `ConnectOptions::lazily_load_schema_cache`.
    schema_cache_lazy: bool,
    /// The `SET name TO value` every new connection runs (`schema_search_path`, `session_variable`):
    /// [`Connection::reset`] runs them again after `DISCARD ALL`.
    session_variables: Vec<(String, String)>,
    /// `ConnectOptions::query_cache`.
    query_cache: QueryCacheSetting,
    /// What the pool was opened with, to open a read-only one beside it.
    config: PoolConfig,
}

/// What `raw_connection` answers: the connection an executor runs on, as a handle that runs
/// a statement the ORM did not build (Rails `raw_connection.exec`).
pub struct RawConnection<'a, E> {
    on: &'a E,
}

impl<E: Primary> RawConnection<'_, E> {
    /// Run one statement on the connection; the number of rows it affected.
    ///
    /// Transaction control does not belong here: a `BEGIN`, `COMMIT` or `ROLLBACK` sent through it
    /// is not seen by the transaction the executor tracks, and desynchronises it. Use
    /// `transaction`, `set_rollback_only` and `finish` for that.
    pub async fn execute(&self, sql: &str) -> Result<u64> {
        let statement = Statement::raw(sql.to_owned(), Vec::new());
        self.on.__execute(statement).await
    }
}

/// What a task runs in: the executor of the enclosing [`Db::scope`] or transaction block,
/// and, inside a [`Run::on`] statement, the scope its caller had (for the caller's
/// callbacks; `None` once a callback runs back in that scope). One task-local, so a statement
/// adds one layer to its future.
#[derive(Clone, Default)]
#[doc(hidden)]
pub struct TaskScope {
    exec: Option<Arc<dyn DynExec>>,
    /// The `begin()` guards opened in this scope.
    begun: begun::Begun,
    caller: Option<Caller>,
    /// The query caches of the enclosing blocks.
    caches: cache::ScopeCaches,
    /// In a callback, the executor of the statement that runs it: what a pinned `Db` tells its
    /// own transaction from another task's by.
    over: Option<Arc<dyn DynExec>>,
}

impl TaskScope {
    /// `f` run in this scope, one of many calls: see [`Db::__task_scope`].
    pub fn __enter(&self, f: &mut dyn FnMut()) {
        SCOPED.sync_scope(self.clone(), f);
    }
}

/// The scope a [`Run::on`] statement was called in.
#[derive(Clone, Default)]
struct Caller {
    exec: Option<Arc<dyn DynExec>>,
    begun: begun::Begun,
}

static SCOPED: scoped::Scopes = scoped::Scopes;

/// The scope now: the defaults outside every block.
fn scope_now() -> TaskScope {
    SCOPED.with(Clone::clone).unwrap_or_default()
}

/// `fut` with `exec` as the executor in scope, the caller kept.
pub(crate) const fn enter_scope<F: Future>(
    exec: Option<Arc<dyn DynExec>>,
    fut: F,
) -> scoped::Scoped<F> {
    SCOPED.enter(exec, block_scope, fut)
}

/// The scope of a block on `exec`, inside the one now.
fn block_scope(exec: Option<Arc<dyn DynExec>>) -> TaskScope {
    let exec = exec.map(joined);
    let TaskScope {
        caller,
        over,
        caches,
        ..
    } = scope_now();
    let caches = caches.with(exec.as_ref().and_then(|exec| exec.dyn_cache()));
    TaskScope {
        exec,
        begun: begun::Begun::default(),
        caller,
        caches,
        over,
    }
}

/// `exec`, or the transaction block open now when `exec` is the database it is open on (Rails).
fn joined(exec: Arc<dyn DynExec>) -> Arc<dyn DynExec> {
    let open = exec.dyn_as_db().and_then(Db::open_block_here);
    open.unwrap_or(exec)
}

/// `f` run synchronously with `exec` as the executor in scope, the caller kept.
fn enter_scope_sync<R>(exec: Arc<dyn DynExec>, f: impl FnOnce() -> R) -> R {
    SCOPED.sync_scope(block_scope(Some(exec)), f)
}

/// `fut` with `on` as the executor in scope ([`Current`]): a block handed a handle runs its
/// unnamed statements on that handle, guards and cache included.
pub(crate) fn scoped<E: Executor, F: Future>(on: &E, fut: F) -> scoped::Scoped<F> {
    enter_scope(Some(on.__handle().0), fut)
}

/// The scope in effect now, to hand to a [`Run::on`] statement's callbacks.
pub(crate) fn caller_scope() -> Option<Arc<dyn DynExec>> {
    SCOPED.with(|s| s.exec.clone()).flatten()
}

/// `fut` run as `.on(&e)`'s statement: in `exec`'s scope, its callbacks ([`in_caller`]) in the
/// scope the caller had.
pub(crate) const fn on_scope<F: Future>(exec: Arc<dyn DynExec>, fut: F) -> scoped::Scoped<F> {
    SCOPED.enter(Some(exec), statement_scope, fut)
}

fn statement_scope(exec: Option<Arc<dyn DynExec>>) -> TaskScope {
    let exec = exec.map(joined);
    let TaskScope {
        exec: from,
        begun,
        over,
        caches,
        ..
    } = scope_now();
    TaskScope {
        exec,
        begun: begun::Begun::default(),
        caller: Some(Caller { exec: from, begun }),
        caches,
        over,
    }
}

/// The user callback of a statement that `make` calls: run in its caller's scope, not in the executor `.on(&e)`
/// named for the statement (a write in the callback without `.on` goes where the caller's do).
pub(crate) async fn in_caller<F: Future>(make: impl FnOnce() -> F) -> F::Output {
    let now = scope_now();
    match now.caller {
        Some(Caller { exec, begun }) => {
            let scope = TaskScope {
                exec,
                begun,
                caller: None,
                caches: now.caches,
                over: now.exec,
            };
            SCOPED.scope(scope, async move { make().await }).await
        }
        None => make().await,
    }
}

impl Current {
    /// The executor of the enclosing [`Db::scope`] or transaction block. There is no
    /// process-wide default: a statement outside every scope names its database with `.on(&db)`.
    ///
    /// # Errors
    /// `Error::Scope` when no scope is open, and while a [`Db::begin`] guard opened in
    /// this scope is open on the same database: a statement that does not name the guard would
    /// run on another connection, outside its transaction.
    pub fn get() -> Result<Self> {
        let current = SCOPED.with(|s| {
            let current = Self(Slot::Shared(s.exec.clone()?));
            if s.begun.any() && s.begun.misses(&current) {
                return Some(Err(begun::outside_the_guard()));
            }
            Some(Ok(current))
        });
        current.flatten().unwrap_or_else(|| {
            Err(Error::Scope(ScopeError::new(
                "no database in scope: run this inside db.scope(..) or name the database \
                 with .on(&db). A task started with `tokio::spawn` is outside the scope: \
                 start it with Loco's `spawn`",
            )))
        })
    }

    /// The executor in scope, to ask it something rather than to run a statement on it.
    #[doc(hidden)]
    #[must_use]
    pub fn __peek() -> Option<Self> {
        caller_scope().map(|scoped| Self(Slot::Shared(scoped)))
    }

    /// [`Db::scope_with`] on this executor: work that is not the caller's own (a job run in
    /// the foreground) gets a scope of its own, which no `begin()` guard of the caller is in.
    #[doc(hidden)]
    pub fn __scope_with<F: Future>(
        &self,
        make: impl FnOnce() -> F,
    ) -> impl Future<Output = F::Output> {
        let Slot::Shared(exec) = &self.0;
        enter_scope(Some(Arc::clone(exec)), async move { make().await })
    }

    /// The database [`Current::get`] resolves to; in a transaction scope, the pool behind it.
    #[must_use]
    pub fn db() -> Option<Db> {
        Self::__peek()?.pool_behind()
    }

    /// The pool this executor runs on, or the one behind its transaction.
    fn pool_behind(&self) -> Option<Db> {
        self.__pool()
            .cloned()
            .or_else(|| Some(self.__tx_ref()?.core().home()))
    }

    /// [`Transaction::after_commit`] of the transaction statements run in; with none open the
    /// work already is committed, so `f` runs at once (as [`Db::after_commit`]).
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        match self.__tx_ref() {
            Some(at) => at.view().after_commit(f),
            None => f(),
        }
    }

    /// [`Transaction::after_rollback`] of the transaction statements run in; with none open
    /// nothing can roll back, and `f` is dropped.
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F) {
        if let Some(at) = self.__tx_ref() {
            at.view().after_rollback(f);
        }
    }

    /// Whether a job queued now waits for a commit ([`Deferred::enqueue`]).
    #[doc(hidden)]
    #[must_use]
    pub fn __defers_enqueues(&self) -> bool {
        self.__tx_ref()
            .is_some_and(|at| at.core().defers_enqueues())
    }

    /// Whether statements that write are refused here: under a `preventing_writes` guard or in
    /// a read-only transaction.
    #[doc(hidden)]
    #[must_use]
    pub fn __refuses_writes(&self) -> bool {
        self.__preventing_writes()
            || self
                .__tx_ref()
                .is_some_and(|at| at.core().plan.sql.contains("READ ONLY"))
    }

    /// The pool behind this executor, to compare with another's.
    #[doc(hidden)]
    #[must_use]
    pub fn __pool_key(&self) -> Option<std::sync::Weak<dyn std::any::Any + Send + Sync>> {
        let pool: std::sync::Weak<DbInner> = Arc::downgrade(&self.pool_behind()?.inner);
        Some(pool)
    }

    /// [`Transaction::set_rollback_only`] of the block statements run in; nothing outside one.
    pub fn set_rollback_only(&self) {
        if let Some(at) = self.__tx_ref() {
            at.view().set_rollback_only();
        }
    }

    /// [`Transaction::transaction`]: inside a transaction, `f` runs in a savepoint of it (Rails
    /// `requires_new: true`); outside one, in a new transaction. `f` gets the block as a
    /// [`Current`], under the same write guard as this one.
    ///
    /// # Errors
    /// `f`'s error, or the commit's; `Error::Configuration` when there is no pool to open on.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Self) -> Result<T, Er>,
        Er: From<Error>,
    {
        let prevent = self.__preventing_writes();
        if let Some(at) = self.__tx_ref() {
            let view = at.view();
            return view
                .transaction(async |sp| enter(&Transaction::of_savepoint(sp), prevent, f).await)
                .await;
        }
        let Some(db) = self.pool_behind() else {
            return Err(no_pool().into());
        };
        db.transaction(async |tx| enter(tx, prevent, f).await).await
    }

    /// [`Transaction::transaction_with`]: [`Current::transaction`] with `options`.
    ///
    /// # Errors
    /// As [`Current::transaction`]; inside a transaction, as [`Transaction::transaction_with`],
    /// outside one as [`Db::transaction_with`] (whose `retry` runs `f` again, hence `Clone`).
    // Whether the future is `Send` is the caller's block's to say.
    #[allow(clippy::future_not_send)]
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Self) -> Result<T, Er> + Clone,
        Er: From<Error> + AsDbError,
    {
        let prevent = self.__preventing_writes();
        if let Some(at) = self.__tx_ref() {
            let view = at.view();
            return view
                .transaction_with(options, async |sp| {
                    enter(&Transaction::of_savepoint(sp), prevent, f).await
                })
                .await;
        }
        let Some(db) = self.pool_behind() else {
            return Err(no_pool().into());
        };
        db.transaction_with(options, async |tx| enter(tx, prevent, f).await)
            .await
    }
}

impl Current {
    /// [`Transaction::savepoint`] in the transaction statements run in (Rails
    /// `connection.create_savepoint(name)`): the guard's [`Savepoint::rollback_to`] goes back
    /// to it and [`Savepoint::release`] ends it.
    ///
    /// # Errors
    /// `Error::Configuration` outside a transaction (a pool has no connection to hold the
    /// savepoint on) or for a name `Transaction::savepoint` refuses; else the statement's error.
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        match self.__tx_ref() {
            Some(TxRef::Tx(t)) => t.savepoint(name).await,
            Some(TxRef::Savepoint(s)) => s.savepoint(name).await,
            None => Err(Error::Configuration(format!(
                "savepoint `{name}`: no transaction is open"
            ))),
        }
    }
}

fn no_pool() -> Error {
    Error::Configuration("the current executor has no pool to open a transaction on".into())
}

/// `f` run on `tx` as a [`Current`] that statements naming no executor use too; `prevent` keeps
/// a `preventing_writes` guard over it.
pub(crate) async fn enter<F, T, Er>(tx: &Transaction<'_>, prevent: bool, f: F) -> Result<T, Er>
where
    F: AsyncFnOnce(&Current) -> Result<T, Er>,
{
    let scope = if prevent {
        guard::PreventWrites::over(tx).__share().0
    } else {
        tx.shared()
    };
    let current = Current(Slot::Shared(Arc::clone(&scope)));
    enter_scope(Some(scope), async { f(&current).await }).await
}

/// `f` as one block of `db` (Rails `transaction(requires_new: true)`): in a transaction of its own,
/// or in a savepoint of the open one. A held connection has no savepoint to give: `f` runs in the
/// transaction open on it, and is refused without one.
pub(crate) async fn atomically<F, T>(db: Erased<'_>, f: F) -> Result<T>
where
    F: AsyncFnOnce(&Current) -> Result<T>,
{
    if db.__bare_conn() {
        return Err(Error::Configuration(
            "a held connection with no transaction open cannot take several statements back: call \
             conn.begin_transaction() first, or write through the pool"
                .into(),
        ));
    }
    let on = Current(Slot::Shared(db.__share().0));
    if on.__tx_ref().is_none() && on.__in_transaction() {
        return f(&on).await;
    }
    let done = on.transaction(f).await;
    // The writes went past a query cache over `db`.
    db.__dirty_cache();
    done
}

/// The clock time of the database statements run on when none is named ([`Current`]), as
/// `db.now()` gives it (Rails `Time.current`). An app reads `loco_rs::clock::now()`, the same clock.
///
/// # Errors
/// `Error::Scope` when no database resolves ([`Current::get`]).
#[doc(hidden)]
pub fn now() -> Result<Timestamp> {
    match Current::__peek() {
        Some(current) => Ok(current.now()),
        None => Current::get().map(|current| current.now()),
    }
}

/// Run `f` in a transaction on the database statements run on when none is named ([`Current`]):
/// `Ok` commits, `Err` rolls back (Rails `ActiveRecord::Base.transaction`). Inside a transaction
/// block it joins that transaction. The transaction scopes itself, as `db.transaction(..)` does.
///
/// # Errors
/// `Error::Scope` when no database resolves ([`Current::get`]); else `f`'s error, or the
/// commit's.
pub async fn transaction<F, T, Er>(f: F) -> Result<T, Er>
where
    F: AsyncFnOnce(&Current) -> Result<T, Er>,
    Er: From<Error>,
{
    let current = Current::get()?;
    // A `preventing_writes` guard over the current executor stays over the block's.
    let prevent = current.__preventing_writes();
    let Some(db) = current.pool_behind() else {
        // A transaction on a connection held outside any pool: the block joins it.
        if current.__in_transaction() {
            return f(&current).await;
        }
        return Err(no_pool().into());
    };
    drop(current);
    // `db.transaction` joins a block open here, or opens a savepoint of a non-joinable one.
    db.transaction(async |tx| enter(tx, prevent, f).await).await
}

/// [`transaction`] with `options` (Rails `transaction(isolation: ..)`): an isolation level,
/// `immediate()`, `retry(..)`. Inside a transaction block it joins that transaction, which
/// must already have what the options ask for.
///
/// # Errors
/// As [`transaction`]; `Error::TransactionIsolation` or `Error::Configuration` when the
/// transaction it would join cannot take `options`.
// Whether the future is `Send` is the caller's block's to say.
#[allow(clippy::future_not_send)]
pub async fn transaction_with<F, T, Er>(options: TxOptions, f: F) -> Result<T, Er>
where
    F: AsyncFn(&Current) -> Result<T, Er>,
    Er: From<Error> + AsDbError,
{
    let current = Current::get()?;
    let prevent = current.__preventing_writes();
    let Some(db) = current.pool_behind() else {
        if let Some(at) = current.__tx_ref() {
            at.core().check_nested(&options)?;
            return f(&current).await;
        }
        return Err(no_pool().into());
    };
    drop(current);
    db.transaction_with(options, async |tx| enter(tx, prevent, &f).await)
        .await
}

tokio::task_local! {
    static DEFAULT_LEVEL: Isolation;
}

/// The level [`with_transaction_isolation_level`] set here (Rails
/// `ActiveRecord.default_transaction_isolation_level`).
#[must_use]
pub fn default_transaction_isolation_level() -> Option<Isolation> {
    DEFAULT_LEVEL.try_with(|level| *level).ok()
}

/// Run `f` with `level` as the isolation level of every transaction begun in it, on any pool, also
/// of the one around a single write (Rails `ActiveRecord.with_transaction_isolation_level`). A
/// transaction that names a level of its own keeps it. For one pool there is
/// [`Db::with_default_isolation`]. A task spawned in `f` does not have the level, and a held
/// [`Connection`] begins its transactions without one.
///
/// ```no_run
/// # async fn run(db: loco_orm::Db) -> loco_orm::Result<()> {
/// use loco_orm::{with_transaction_isolation_level, Isolation};
///
/// with_transaction_isolation_level(Isolation::RepeatableRead, async {
///     db.transaction(async |_tx| Ok(())).await // BEGIN ISOLATION LEVEL REPEATABLE READ
/// })
/// .await
/// # }
/// ```
///
/// In a transaction that was open before, a write or a nested block in `f` is
/// [`Error::TransactionIsolation`]. So is every transaction and write on SQLite.
pub async fn with_transaction_isolation_level<F: Future>(level: Isolation, f: F) -> F::Output {
    DEFAULT_LEVEL.scope(level, f).await
}

/// `db.transaction(..)` inside a transaction block open on the same database: `f` joins that
/// block, as Rails' nested `transaction` does, or runs in a savepoint of it when the block is
/// not joinable (`TxOptions::joinable(false)`, a test's fixture transaction). Either way no
/// second connection is taken, and the block's outcome is the open transaction's.
async fn join_open<F, T, Er>(open: &Arc<dyn DynExec>, options: &TxOptions, f: F) -> Result<T, Er>
where
    F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er>,
    Er: From<Error>,
{
    let Some(at) = open.dyn_tx_ref() else {
        return Err(Error::Configuration("no transaction block is open".into()).into());
    };
    let (core, block, joinable) = match at {
        TxRef::Tx(t) => (Arc::clone(&t.core), t.block.clone(), t.is_joinable()),
        TxRef::Savepoint(s) => (
            Arc::clone(&s.core),
            Some((Arc::clone(&s.state), s.depth, Arc::clone(&s.uuid))),
            s.is_joinable(),
        ),
    };
    core.check_nested(options)?;
    let depth = block.as_ref().map_or(0, |(_, d, _)| *d);
    if joinable {
        let view = Transaction {
            core,
            _db: PhantomData,
            block,
            note: None,
        };
        return f(&view).await;
    }
    core.savepoint(
        async |sp: &Savepoint<'_>| f(&Transaction::of_savepoint(sp)).await,
        depth + 1,
        options.is_joinable(),
    )
    .await
}

/// `Error::ReadOnly` for a statement that writes or locks, when `prevented`.
fn refuse_write(prevented: bool, statement: &Statement) -> Result<()> {
    if prevented && (statement.locked || !guard::is_read_statement(statement.sql.as_str())) {
        return Err(Error::read_only(statement.sql.as_str()));
    }
    Ok(())
}

/// A cloneable handle to a connection pool.
#[derive(Clone)]
pub struct Db {
    inner: Arc<DbInner>,
    default_isolation: Option<Isolation>,
    /// The query-log context this handle carries; transactions, connections and
    /// replicas taken from it keep it.
    query_context: Option<Arc<crate::query_logs::ContextSlot>>,
    /// The `no_touching` / `suppress` guards this handle carries: a write that opens its own
    /// transaction on the pool keeps them (Rails' `no_touching` is class state, so it holds
    /// inside every transaction the save opens).
    guards: Option<Arc<Guards>>,
    scoped: Option<Arc<dyn DynExec>>, // this handle as a `Db::scope` slot; None if derived
    /// The transaction this handle is pinned to ([`Db::pinned`]); clones share it.
    pin: Option<Arc<pinned::Pin>>,
}

/// The tables a guard covers.
#[derive(Clone, Debug, Default)]
pub(crate) struct GuardSet {
    tables: Vec<&'static str>,
    all: bool,
}

impl GuardSet {
    fn covers(&self, table: &str) -> bool {
        self.all || self.tables.contains(&table)
    }

    pub(crate) fn add(&mut self, tables: &[&'static str], all: bool) {
        self.all |= all;
        self.tables.extend(tables.iter().copied());
    }
}

/// The guards of the executor a [`Savepoint`] was opened through: what the block writes goes past it.
#[derive(Clone, Default)]
pub(crate) struct Kept {
    pub(crate) no_touch: GuardSet,
    pub(crate) suppress: GuardSet,
    /// Under [`PreventWrites`].
    pub(crate) reads_only: bool,
}

/// What a [`Db`] handle carries of [`NoTouch`], [`Suppressed`] and [`PreventWrites`].
#[derive(Clone, Debug, Default)]
pub(crate) struct Guards {
    no_touch: GuardSet,
    suppress: GuardSet,
    /// Under [`PreventWrites`], or behind a [`Routed`] that refuses writes.
    reads_only: bool,
    /// The databases of the application ([`Db::routed_by`]): a polymorphic preload reads each
    /// target model from the database the model declares.
    routes: Routes,
}

/// A [`Registry`] a handle routes by (no `Debug` of its own). Hidden: a registry holds handles.
#[derive(Clone, Default)]
pub(crate) struct Routes(Option<Arc<crate::hidden::Hidden<Registry>>>);

impl std::fmt::Debug for Routes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Routes")
    }
}

/// One caller counted as waiting for a connection while it lives.
struct Waiting<'a>(&'a std::sync::atomic::AtomicUsize);

impl<'a> Waiting<'a> {
    fn enter(counter: &'a std::sync::atomic::AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Pool counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolStatus {
    /// Connections currently open.
    pub size: u32,
    /// Open connections not in use.
    pub idle: usize,
    /// Callers blocked in `Db::acquire` or a transaction's `BEGIN`, waiting for a free
    /// connection (Rails `stat[:waiting]`). A plain autocommit statement is not counted.
    pub waiting: usize,
}

impl PoolStatus {
    /// Open connections in use (`size - idle`; Rails' `busy`).
    #[must_use]
    pub const fn busy(&self) -> usize {
        (self.size as usize).saturating_sub(self.idle)
    }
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
pub(crate) fn sqlite_file(url: &str) -> Option<&str> {
    if driver::is_in_memory(url) {
        return None;
    }
    let rest = url.strip_prefix("sqlite:")?;
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let path = rest.split('?').next().unwrap_or(rest);
    (!path.is_empty()).then_some(path)
}

/// Split a PostgreSQL URL into the admin URL (database `postgres`) and the database name.
static DISABLE_PREPARED_STATEMENTS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Rails `ActiveRecord.disable_prepared_statements = true`: every pool opened afterwards sends unprepared
/// statements, whatever its own `prepared_statements` option says.
pub fn set_disable_prepared_statements(on: bool) {
    DISABLE_PREPARED_STATEMENTS.store(on, std::sync::atomic::Ordering::Release);
}

/// The `disable_prepared_statements` setting.
#[must_use]
pub fn disable_prepared_statements() -> bool {
    DISABLE_PREPARED_STATEMENTS.load(std::sync::atomic::Ordering::Acquire)
}

/// Rails' `SQLite3Adapter`: a configuration with no database is an `ArgumentError`.
fn require_sqlite_database(url: &str) -> Result<()> {
    let rest = url.trim_start_matches("sqlite:");
    let path = rest
        .trim_start_matches("//")
        .split('?')
        .next()
        .unwrap_or("");
    if path.is_empty() {
        return Err(Error::Configuration(
            "No database file specified. Missing argument: database".to_string(),
        ));
    }
    Ok(())
}

/// Ping the pool's idle connections every `every` until it closes (`keepalive_interval`).
fn spawn_keepalive(pool: driver::Pool, every: Duration) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.tick().await;
        while !pool.is_closed() {
            tick.tick().await;
            pool.ping_idle().await;
        }
    });
}

/// The pool reads go to (`replica_url`): the same settings against another URL, of the same dialect, with its own
/// connection cap when `replica_max_connections` is set.
async fn connect_replica(
    config: &mut PoolConfig,
    url: String,
    max_connections: Option<u32>,
    dialect: Dialect,
) -> Result<driver::Pool> {
    if driver::dialect_of(&url)? != dialect {
        return Err(Error::Configuration(
            "the replica URL names a different dialect than the primary".to_owned(),
        ));
    }
    config.url = url;
    if let Some(n) = max_connections {
        config.max_connections = n;
        config.min_connections = config.min_connections.min(n);
    }
    driver::Pool::connect(config).await
}

/// What opening the pool failed with, as Rails raises it: a missing database is `NoDatabase`; a server
/// that refuses the login or cannot be reached is `ConnectionNotEstablished`, which says where and why. A
/// connection that opened and then broke is `ConnectionLost` before anything was sent.
fn connect_error(e: Error, url: &str) -> Error {
    // Nothing was sent: the server was not reachable (refused, no socket) before the first connection opened.
    if matches!(e, Error::PoolTimeout { .. } | Error::ConnectionLost { .. }) {
        return Error::ConnectionLost {
            phase: crate::error::Phase::BeforeSend,
        };
    }
    if let Error::ConnectionNotEstablished(failure) = &e
        && failure.reason == crate::error::ConnectReason::UnknownDatabase
        && let Ok((_, name)) = postgres_admin(url)
        // Rails' `new_client`: without `postgres` there is nothing to create a database from.
        && name != "postgres"
    {
        return Error::NoDatabase {
            name,
            server: format!("{}:{}", failure.host, failure.port),
        };
    }
    let Error::Database(db) = &e else {
        return e;
    };
    let code = db.code.as_deref().unwrap_or_default();
    if code.starts_with("28") || code.starts_with("08") {
        return Error::ConnectionLost {
            phase: crate::error::Phase::BeforeSend,
        };
    }
    e
}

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

/// Typed options of `CREATE DATABASE` (Rails `create_database(name, encoding:, collation:,
/// ctype:, locale_provider:, locale:, ..)`); [`Db::create_database_options`] renders them.
/// SQLite ignores all of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateOptions {
    /// `ENCODING`; defaults to `UTF8` when nothing else is given.
    pub encoding: Option<String>,
    /// `LC_COLLATE`.
    pub collation: Option<String>,
    /// `LC_CTYPE`.
    pub ctype: Option<String>,
    /// `TEMPLATE`. A non-default collation needs `template0`, which is chosen when this is
    /// left unset and `collation` / `ctype` / `locale*` is given.
    pub template: Option<String>,
    /// `LOCALE_PROVIDER` (`libc`, `icu`, `builtin`); PostgreSQL 15+.
    pub locale_provider: Option<String>,
    /// `LOCALE` (sets both `LC_COLLATE` and `LC_CTYPE`, or the ICU / builtin locale).
    pub locale: Option<String>,
    /// `OWNER`.
    pub owner: Option<String>,
}

impl CreateOptions {
    /// The `WITH` clause (without the keyword): each given option as `NAME='value'`, values
    /// quoted as SQL literals, in Rails' order.
    #[must_use]
    pub fn render(&self) -> String {
        use crate::render::quote::text as lit;
        let custom_locale = self.collation.is_some()
            || self.ctype.is_some()
            || self.locale.is_some()
            || self.locale_provider.is_some();
        let template = self
            .template
            .as_deref()
            .or_else(|| custom_locale.then_some("template0"));
        let mut parts = vec![format!(
            "ENCODING={}",
            lit(self.encoding.as_deref().unwrap_or("UTF8"))
        )];
        if let Some(t) = template {
            parts.push(format!("TEMPLATE={}", crate::render::ddl::quote(t)));
        }
        for (name, value) in [
            ("LOCALE_PROVIDER", &self.locale_provider),
            ("LOCALE", &self.locale),
            ("LC_COLLATE", &self.collation),
            ("LC_CTYPE", &self.ctype),
        ] {
            if let Some(v) = value {
                parts.push(format!("{name}={}", lit(v)));
            }
        }
        if let Some(o) = &self.owner {
            parts.push(format!("OWNER={}", crate::render::ddl::quote(o)));
        }
        parts.join(" ")
    }
}

#[allow(clippy::inline_always, reason = "hot path; inlining is deliberate")]
impl Db {
    /// Rails `advisory_locks_enabled?`: whether the migration runner takes the advisory lock (PostgreSQL;
    /// `ConnectOptions::advisory_locks`, default on).
    #[must_use]
    pub fn advisory_locks_enabled(&self) -> bool {
        self.inner.advisory_locks && self.inner.dialect == Dialect::Postgres
    }

    pub(crate) fn own_tables(&self) -> &crate::migrate::OwnTables {
        &self.inner.hooks.own_tables
    }

    /// Rails `supports_extensions?`: `enable_extension` has an effect (PostgreSQL only).
    #[must_use]
    pub fn supports_extensions(&self) -> bool {
        self.inner.dialect == Dialect::Postgres
    }

    /// Rails `use_foreign_keys?`: whether `add_foreign_key` creates anything (`ConnectOptions::foreign_keys`, default on).
    #[must_use]
    pub(crate) fn foreign_keys_enabled(&self) -> bool {
        self.inner.foreign_keys
    }

    /// Rails `with_raw_connection(allow_retry: ..)`: run `f`, and run it again after the connection was lost.
    /// `retry` is `None` for a call that may not be retried (the error surfaces), else how many more
    /// attempts follow the first and the time budget of the whole sequence (`Retry::times(1).deadline(..)`,
    /// Rails `connection_retries` and `retry_deadline`): once the budget has passed, the failure surfaces
    /// instead of another attempt. Only [`Error::ConnectionLost`] is retried; any other error surfaces.
    ///
    /// # Errors
    /// What `f` returns when it is not retried.
    pub async fn with_raw_connection<T, F, Fut>(&self, retry: Option<Retry>, mut f: F) -> Result<T>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let started = std::time::Instant::now();
        let mut attempt = 0_u32;
        loop {
            match f().await {
                Err(Error::ConnectionLost { .. })
                    if retry.is_some_and(|r| {
                        attempt < r.attempts_after_first()
                            && r.deadline_budget().is_none_or(|d| started.elapsed() < d)
                    }) =>
                {
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    /// `database_exists?`: whether the database at `url` can be opened. A SQLite file that is
    /// not there answers `false` (it is not created); an in-memory database answers `true`;
    /// PostgreSQL asks the server.
    ///
    /// # Errors
    /// When the URL is unusable.
    #[boxed]
    pub async fn database_exists(url: &str) -> Result<bool> {
        match driver::dialect_of(url)? {
            Dialect::Sqlite => {
                Ok(sqlite_file(url).is_none_or(|p| std::path::Path::new(p).exists()))
            }
            Dialect::Postgres => Ok(Self::connect(url).await.is_ok_and(|_| true)),
        }
    }

    /// `rails db:create`: `true` when created, `false` when it already existed.
    /// PostgreSQL connects to the server's `postgres` database and runs
    /// `CREATE DATABASE .. WITH <options>` (`options` is raw SQL, written as given; it defaults to `ENCODING='UTF8'`);
    /// SQLite creates the file and ignores `options` (an in-memory URL has nothing to
    /// create and answers `true`).
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    #[boxed]
    pub async fn create_database(url: &str, options: Option<&str>) -> Result<bool> {
        let clause = options.unwrap_or("ENCODING='UTF8'");
        Self::create_database_sql(url, |name| {
            format!(
                "CREATE DATABASE {} WITH {clause}",
                crate::render::ddl::quote(name)
            )
        })
        .await
    }

    /// `create_database` with typed options (Rails' `create_database(name, encoding:,
    /// collation:, ctype:, locale_provider:, locale:, ..)`): `true` when created, `false`
    /// when it already existed. SQLite ignores the options.
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    #[boxed]
    pub async fn create_database_with(
        url: &str,
        options: &crate::ast::ddl::CreateDatabase,
    ) -> Result<bool> {
        Self::create_database_sql(url, |name| {
            crate::render::ddl::create_database(name, options)
        })
        .await
    }

    async fn create_database_sql(url: &str, sql: impl FnOnce(&str) -> String) -> Result<bool> {
        match driver::dialect_of(url)? {
            Dialect::Sqlite => {
                let Some(path) = sqlite_file(url) else {
                    return Ok(true);
                };
                if std::path::Path::new(path).exists() {
                    return Ok(false);
                }
                // Connecting creates the folder too.
                let db = Self::connect(url).await?;
                db.close().await;
                Ok(true)
            }
            Dialect::Postgres => {
                let (admin, name) = postgres_admin(url)?;
                let admin = Self::connect(&admin).await?;
                let outcome = admin.__execute(plain(sql(&name))).await.map(|_| true);
                admin.close().await;
                match outcome {
                    // 42P04: duplicate_database.
                    Err(Error::Database(error)) if error.code.as_deref() == Some("42P04") => {
                        Ok(false)
                    }
                    // Another session created it at the same moment.
                    Err(Error::UniqueViolation(violation))
                        if violation.constraint.as_deref() == Some("pg_database_datname_index") =>
                    {
                        Ok(false)
                    }
                    other => other,
                }
            }
        }
    }

    /// [`Db::create_database`] with the string-valued [`CreateOptions`] (see
    /// [`Db::create_database_with`] for the typed [`CreateDatabase`](crate::CreateDatabase)).
    ///
    /// # Errors
    /// As [`Db::create_database`].
    #[boxed]
    pub async fn create_database_options(url: &str, options: &CreateOptions) -> Result<bool> {
        Self::create_database(url, Some(&options.render())).await
    }

    /// `rails db:drop`: `true` when dropped, `false` when there was none. SQLite removes
    /// the file and its `-wal` / `-shm` files; PostgreSQL needs no other session on it.
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    #[boxed]
    pub async fn drop_database(url: &str) -> Result<bool> {
        Self::drop_database_inner(url, false).await
    }

    /// `drop_database` that first ends the other sessions on a PostgreSQL database
    /// (`DROP DATABASE .. WITH (FORCE)`), the way Rails' `purge` clears its active
    /// connections before it drops. `true` when dropped, `false` when there was none.
    ///
    /// # Errors
    ///
    /// When the URL is unusable or the server refuses.
    #[boxed]
    pub async fn drop_database_forced(url: &str) -> Result<bool> {
        Self::drop_database_inner(url, true).await
    }

    async fn drop_database_inner(url: &str, force: bool) -> Result<bool> {
        match driver::dialect_of(url)? {
            Dialect::Sqlite => {
                let Some(path) = sqlite_file(url) else {
                    return Ok(false);
                };
                let mut existed = false;
                for suffix in ["", "-wal", "-shm", "-journal"] {
                    match std::fs::remove_file(format!("{path}{suffix}")) {
                        Ok(()) => existed |= suffix.is_empty(),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            return Err(Error::DatabaseFile {
                                path: path.to_owned(),
                                message: format!("it cannot be removed: {e}"),
                            });
                        }
                    }
                }
                Ok(existed)
            }
            Dialect::Postgres => {
                let (admin, name) = postgres_admin(url)?;
                let admin = Self::connect(&admin).await?;
                let known = plain(format!(
                    "SELECT 1 FROM pg_database WHERE datname = {}",
                    crate::render::quote::text(&name)
                ));
                let outcome = async {
                    let existed = !admin.__fetch(known).await?.is_empty();
                    let drop = format!(
                        "DROP DATABASE IF EXISTS {}{}",
                        crate::render::ddl::quote(&name),
                        if force { " WITH (FORCE)" } else { "" }
                    );
                    admin.__execute(plain(drop)).await?;
                    Ok(existed)
                }
                .await;
                admin.close().await;
                outcome
            }
        }
    }

    /// Open a pool with default options.
    #[boxed]
    pub async fn connect(url: &str) -> Result<Self> {
        Self::connect_with(ConnectOptions::new(url)).await
    }

    /// Open a pool.
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    #[boxed]
    pub async fn connect_with(options: ConnectOptions) -> Result<Self> {
        let dialect = driver::dialect_of(&options.url)?;
        options.check_dialect(dialect)?;
        if dialect == Dialect::Sqlite {
            require_sqlite_database(&options.url)?;
        }
        let read_uncommitted = options
            .pragmas
            .iter()
            .any(|(n, v)| n == "read_uncommitted" && v == "1");
        let mut config = PoolConfig {
            url: options.url,
            max_connections: options.max_connections,
            min_connections: options.min_connections,
            acquire_timeout: options.acquire_timeout,
            idle_timeout: options.idle_timeout,
            max_lifetime: options.max_lifetime,
            lock_timeout: options.lock_timeout,
            // PostgreSQL's default is 30 s unless the options set it (or `None` for none); SQLite has no such setting.
            statement_timeout: match dialect {
                Dialect::Postgres => options
                    .statement_timeout
                    .unwrap_or(Some(Duration::from_secs(30))),
                Dialect::Sqlite => None,
            },
            test_before_acquire: options.test_before_acquire,
            journal_mode: options.journal_mode,
            synchronous: options.synchronous,
            pragmas: options.pragmas,
            configure_connection: options.configure_connection,
            session_variables: options.session_variables,
            strict_strings: options
                .strict_strings
                .unwrap_or_else(strict_strings_by_default),
            read_only: options.read_only,
            shared_cache: options.shared_cache,
            // None kept prepared when prepared statements are disabled for the process.
            statement_cache_capacity: if disable_prepared_statements() {
                0
            } else {
                options.statement_cache_capacity
            },
            session_pooler: options.session_pooler,
            local_timezone: options.default_timezone == DefaultTimezone::Local,
            row_buffer_size: options.row_buffer_size.unwrap_or(50),
            copy_threshold: options.copy_threshold.unwrap_or(Some(5000)),
            client_timeout: options.client_timeout,
            lazy: options.lazy_pool,
            keepalive: options.slot_keepalive,
            reaping: options.reaping,
            unlimited: options.unlimited,
            max_age_jitter: options.max_age_jitter,
        };
        let concurrent = config.max_connections > 1 && !driver::is_in_memory(&config.url);
        let pool = driver::Pool::connect(&config)
            .await
            .map_err(|e| connect_error(e, &config.url))?;
        if let Some((env, role, shard)) = &options.pool_identity {
            crate::connection_pool::PoolHandle::new(pool.share(), None, false)
                .set_identity(env, role, shard);
        }
        if options.preconnect {
            pool.prepopulate(config.min_connections).await?;
        }
        if let Some(every) = options.keepalive_interval {
            spawn_keepalive(pool.share(), every);
        }
        let replica = match options.replica_url {
            Some(url) => Some(
                connect_replica(&mut config, url, options.replica_max_connections, dialect).await?,
            ),
            None => None,
        };
        let hooks = Arc::new(Hooks::new(crate::migrate::OwnTables::new(
            options.ledger_table,
            options.internal_metadata,
            options.environment,
        )));
        hooks.set_prepared_capacity(config.statement_cache_capacity);
        hooks.set_dialect(dialect);
        hooks.set_local(options.default_timezone == DefaultTimezone::Local);
        for hook in options.hooks {
            hooks.add(hook);
        }
        hooks.set_query_logs(options.query_logs);
        hooks.set_verifiers(options.verifiers);
        hooks.set_commit_in_order(options.commit_in_order);
        hooks.set_commit_first(options.commit_first);
        hooks.schema_file.set(
            options.schema_cache_path,
            options.check_schema_cache_dump_version,
        );
        let mut db = Self {
            default_isolation: options.default_isolation,
            query_context: None,
            guards: None,
            scoped: None,
            pin: None,
            inner: Arc::new(DbInner {
                tx_faults: TxFaults::default(),
                carrying: carry::Carrying::default(),
                pool,
                replica,
                async_destroyer: options.async_destroyer,
                async_queries: options.async_queries,
                clock: options.clock,
                dialect,
                hooks,
                concurrent,
                shared_cache: options.shared_cache,
                read_uncommitted,
                min_connections: options.min_connections,
                waiting: std::sync::atomic::AtomicUsize::new(0),
                eager_transactions: std::sync::atomic::AtomicBool::new(false),
                advisory_locks: options.advisory_locks,
                foreign_keys: options.foreign_keys,
                schema_cache_lazy: options.lazily_load_schema_cache,
                session_variables: config.session_variables.clone(),
                query_cache: options.query_cache,
                config,
            }),
        };
        db.inner.hooks.set_pool(db.pool_id(Role::Writing));
        db.scoped = Some(Arc::new(db.clone()));
        Ok(db)
    }

    /// Run `fut` with this database as the one statements use when none is named ([`Current`]).
    /// A `transaction(..)` block inside scopes its own transaction.
    /// It takes a call as it is too: `db.scope(Post::count())`.
    #[inline(always)]
    pub fn scope<F: IntoFuture>(&self, fut: F) -> impl Future<Output = F::Output> + use<F> {
        enter_scope(Some(self.slot()), fut.into_future())
    }

    /// [`Db::scope`] for the future `make` returns, built in place inside the scope, so a large
    /// future is not moved in: `db.scope_with(|| handler(req))`.
    #[inline(always)]
    pub fn scope_with<F: Future>(
        &self,
        make: impl FnOnce() -> F,
    ) -> impl Future<Output = F::Output> {
        enter_scope(Some(self.slot()), async move { make().await })
    }

    /// The scope of [`Db::scope`], to enter at each poll of a future: a caller with many futures
    /// then compiles it once.
    #[doc(hidden)]
    #[must_use]
    pub fn __task_scope(&self) -> TaskScope {
        TaskScope {
            exec: Some(self.__share().0),
            begun: begun::Begun::default().shared(),
            ..scope_now()
        }
    }

    /// [`Db::scope`] for synchronous code: `f` runs with this database as the one statements
    /// use when none is named ([`Current`]); inside a transaction block open on it, the block.
    pub fn sync_scope<R>(&self, f: impl FnOnce() -> R) -> R {
        enter_scope_sync(self.slot(), f)
    }

    /// The executor of a transaction block open around this call on this database: a
    /// `transaction(..)`, `scope(..)` or `.on(&db)` here joins it (Rails).
    fn open_block_here(&self) -> Option<Arc<dyn DynExec>> {
        caller_scope().filter(|scope| {
            scope
                .dyn_tx_ref()
                .is_some_and(|at| at.core().pool.same_pool(self))
        })
    }

    fn same_pool(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// The scope slot: the one `connect` built, or a fresh one for a derived handle.
    fn slot(&self) -> Arc<dyn DynExec> {
        let slot = self.scoped.clone();
        slot.unwrap_or_else(|| Arc::new(self.clone()))
    }

    /// Make the next `step` of a transaction on this pool fail with `message`, once (Rails stubs the
    /// connection's `begin_db_transaction`, `commit_db_transaction` or `rollback_db_transaction` to
    /// raise). Armed faults that never fire stay for the next transaction.
    #[doc(hidden)]
    pub fn fail_next_tx(&self, step: TxStep, message: &str) {
        lock(&self.inner.tx_faults.armed).push((step, message.to_owned()));
    }

    /// The pool slot the fault of `step` fired on (waits until it has).
    #[doc(hidden)]
    pub async fn tx_fault_fired(&self, step: TxStep) -> u64 {
        loop {
            let waiting = self.inner.tx_faults.notify.notified();
            if let Some((_, slot)) = lock(&self.inner.tx_faults.fired)
                .iter()
                .find(|(s, _)| *s == step)
            {
                return *slot;
            }
            waiting.await;
        }
    }

    /// The connection itself (Rails `connection.raw_connection`): taking it hands the
    /// driver a way to write behind the ORM's back, so lazy transactions are switched off for
    /// every transaction this pool opens from now on (Rails `disable_lazy_transactions!`).
    /// [`Db::enable_lazy_transactions`] switches them back on. A pool is not given back: to have
    /// that happen by itself, as in Rails, ask one connection ([`Connection::raw_connection`]).
    #[must_use]
    pub fn raw_connection(&self) -> RawConnection<'_, Self> {
        self.inner.eager_transactions.store(true, Ordering::Relaxed);
        RawConnection { on: self }
    }

    /// Lazy transactions again (Rails `enable_lazy_transactions!`): a block that sends no
    /// statement sends no `BEGIN`.
    pub fn enable_lazy_transactions(&self) {
        self.inner
            .eager_transactions
            .store(false, Ordering::Relaxed);
    }

    /// Whether statements can run on more than one connection at once (Rails
    /// `supports_concurrent_connections?`): a pool of one, or an in-memory SQLite database,
    /// cannot, and [`Query::load_async`](crate::Query::load_async) then loads on first use.
    #[must_use]
    pub fn supports_concurrent_connections(&self) -> bool {
        self.inner.concurrent && self.pin.is_none()
    }

    /// Whether an asynchronous query runs in the background here (Rails `async_enabled?`): the pool can run statements
    /// concurrently and [`ConnectOptions::async_queries`] is on.
    #[must_use]
    pub fn async_enabled(&self) -> bool {
        self.inner.async_queries && self.supports_concurrent_connections()
    }

    /// Whether this pool opened SQLite in shared-cache mode ([`ConnectOptions::shared_cache`]).
    #[must_use]
    pub fn shared_cache(&self) -> bool {
        self.inner.shared_cache
    }

    /// Set what happens to server warnings (`RAISE WARNING`) raised while a statement runs,
    /// and return the previous policy. Pass a [`WarningAction`](crate::driver::warnings::WarningAction)
    /// or a [`WarningPolicy`](crate::driver::warnings::WarningPolicy) with allowlists. The default is
    /// `Ignore`, which captures nothing. SQLite has no server warnings, so this is a no-op there.
    pub fn warnings(
        &self,
        policy: impl Into<crate::driver::warnings::WarningPolicy>,
    ) -> crate::driver::warnings::WarningPolicy {
        self.inner.pool.set_warnings(policy.into())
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

    /// Like [`Db::on_statement`], for a subscriber that does not always need the details:
    /// `wants` is asked before each statement, on the task that sends it. Where it answers
    /// `false`, and no other subscriber needs them, they are not copied for the event:
    /// [`binds`](StatementEvent::binds) is empty and [`source`](StatementEvent::source) and
    /// [`lock_wait`](StatementEvent::lock_wait) are `None`. The SQL, the time taken and the
    /// outcome are always there.
    pub fn on_statement_when<W, F>(&self, wants: W, hook: F)
    where
        W: Fn() -> bool + Send + Sync + 'static,
        F: Fn(&StatementEvent<'_>) + Send + Sync + 'static,
    {
        self.inner.hooks.add_when(Arc::new(wants), Arc::new(hook));
    }

    /// Like [`Db::on_statement`], for a subscriber that can fail: the first `Err` a subscriber
    /// returns is the result of the statement it saw, as it came (Rails does not translate an
    /// exception raised inside a `sql.active_record` subscriber).
    pub fn on_statement_fallible<F>(&self, hook: F)
    where
        F: Fn(&StatementEvent<'_>) -> Result<()> + Send + Sync + 'static,
    {
        self.inner.hooks.add_fallible(Arc::new(hook));
    }

    /// Run `fut` with `hook` seeing every statement it sends, then take the hook off again
    /// (Rails `ActiveSupport::Notifications.subscribed(hook, "sql.active_record") { .. }`).
    pub(crate) async fn subscribed<F, T>(
        &self,
        hook: impl Fn(&StatementEvent<'_>) + Send + Sync + 'static,
        fut: F,
    ) -> T
    where
        F: std::future::Future<Output = T>,
    {
        let hook: Arc<dyn Fn(&StatementEvent<'_>) + Send + Sync> = Arc::new(hook);
        self.inner.hooks.add(Arc::clone(&hook));
        let out = fut.await;
        self.inner.hooks.remove(&hook);
        out
    }

    /// Log every statement as Rails does (`Book Load (0.3ms)  SELECT ...  [["id", 1]]`): a
    /// `tracing` debug event on the `loco_orm::sql` target, so the subscriber's level and
    /// filters decide whether anything is written. Binary binds show `<N bytes of binary
    /// data>`; query-cache answers start with `CACHE`; schema and explain statements are
    /// skipped.
    pub fn log_statements(&self) {
        self.inner.hooks.add_with_cached(Arc::new(log::log_event));
    }

    /// Like [`Db::on_statement`], but the hook also sees reads the query cache answered
    /// (`event.cached()` is true; Rails' `sql.active_record` with `cached: true`). Plain
    /// `on_statement` hooks never see those, so statement counters stay unchanged.
    pub fn on_statement_with_cached<F>(&self, hook: F)
    where
        F: Fn(&StatementEvent<'_>) + Send + Sync + 'static,
    {
        self.inner.hooks.add_with_cached(Arc::new(hook));
    }

    /// Call `hook` whenever a result set becomes records (Rails `instantiation.active_record`):
    /// the model and the number of rows instantiated.
    pub fn on_instantiation<F>(&self, hook: F)
    where
        F: Fn(&InstantiationEvent<'_>) + Send + Sync + 'static,
    {
        self.inner.hooks.add_instantiation(Arc::new(hook));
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

    /// `ActiveRecord.run_after_transaction_callbacks_in_order_defined =` (see
    /// [`ConnectOptions::run_after_transaction_callbacks_in_order_defined`]); every handle on the
    /// pool sees it.
    pub fn set_run_after_transaction_callbacks_in_order_defined(&self, on: bool) {
        self.inner.hooks.set_commit_in_order(on);
    }

    /// `ActiveRecord.run_commit_callbacks_on_first_saved_instances_in_transaction =` (see
    /// [`ConnectOptions::run_commit_callbacks_on_first_saved_instances_in_transaction`]).
    pub fn set_run_commit_callbacks_on_first_saved_instances_in_transaction(&self, on: bool) {
        self.inner.hooks.set_commit_first(on);
    }

    /// `ActiveRecord.action_on_strict_loading_violation =`: `Raise` (the default) makes a lazy
    /// read on a strict row `Error::StrictLoading`; `Log` runs it and reports it to
    /// [`on_strict_loading_violation`](Self::on_strict_loading_violation) instead.
    pub fn set_action_on_strict_loading_violation(&self, action: StrictLoadingAction) {
        self.inner
            .hooks
            .set_strict_log(action == StrictLoadingAction::Log);
    }

    /// `ActiveRecord.action_on_strict_loading_violation`.
    #[must_use]
    pub fn action_on_strict_loading_violation(&self) -> StrictLoadingAction {
        if self.inner.hooks.strict_log() {
            StrictLoadingAction::Log
        } else {
            StrictLoadingAction::Raise
        }
    }

    /// Call `hook` for every lazy read on a strict row that ran because the action is `Log`
    /// (Rails `strict_loading_violation.active_record`: `owner`, `reflection`).
    pub fn on_strict_loading_violation<F>(&self, hook: F)
    where
        F: Fn(&StrictLoadingEvent<'_>) + Send + Sync + 'static,
    {
        self.inner.hooks.add_strict(Arc::new(hook));
    }

    /// `ActiveRecord.error_on_ignored_order =`: a batch walk over a query that has an order
    /// fails with `Error::Configuration` instead of dropping the order with a warning. A
    /// walk's own `error_on_ignore(..)` wins. Off by default.
    pub fn set_error_on_ignored_order(&self, on: bool) {
        self.inner.hooks.set_error_on_ignored_order(on);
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

    /// Rails' `set_callback(:commit, :after, name, on: ..)` on `M`, at run time and for this pool: `run` is called
    /// with the record and the write's [`Op`](crate::Op) after a commit (or rollback, by `phase`), once the static
    /// [`Callbacks`](crate::Callbacks) have run. A callback is last in the chain; setting a name again replaces it
    /// (which also turns a skipped one back on). `on` limits it to one operation. Nothing is paid for until a
    /// callback is set: a write asks the registry once.
    pub fn set_callback<M: Send + Sync + 'static>(
        &self,
        phase: CallbackPhase,
        name: &str,
        on: Option<crate::error::Op>,
        run: impl Fn(&M, crate::error::Op) + Send + Sync + 'static,
    ) {
        self.inner.hooks.dynamic.set(
            std::any::TypeId::of::<M>(),
            phase,
            name,
            on,
            Arc::new(move |any, op| {
                if let Some(record) = any.downcast_ref::<M>() {
                    run(record, op);
                }
            }),
        );
    }

    /// Rails' `skip_callback(:commit, :after, name)`: the named runtime callback stays in the chain but does not
    /// run until [`set_callback`](Self::set_callback) names it again.
    pub fn skip_callback<M: 'static>(&self, phase: CallbackPhase, name: &str) {
        self.inner
            .hooks
            .dynamic
            .skip(std::any::TypeId::of::<M>(), phase, name);
    }

    /// Forget every runtime callback (Rails `reset_callbacks`).
    pub fn reset_callbacks(&self) {
        self.inner.hooks.dynamic.clear();
    }

    /// Replace the pool's verifiers (see [`ConnectOptions::message_verifiers`]); every handle,
    /// connection and transaction of this pool sees them.
    pub fn set_message_verifiers(&self, verifiers: MessageVerifiers) {
        self.inner.hooks.set_verifiers(verifiers);
    }

    /// The registered [`AsyncDestroyer`], if any.
    #[must_use]
    pub fn async_destroyer(&self) -> Option<Arc<dyn AsyncDestroyer>> {
        self.inner.async_destroyer.clone()
    }

    /// A read-only executor: the replica pool when `replica_url` was given, the
    /// primary otherwise. It never writes.
    #[must_use]
    pub fn replica(&self) -> Replica {
        Replica { db: self.clone() }
    }

    /// Rails `connected_to(role:)`: an executor bound to a role. `Role::Writing` is the
    /// primary; `Role::Reading` is the replica pool (the primary when no `replica_url` was
    /// given) and refuses every write, as a `connected_to(role: :reading)` block does.
    #[must_use]
    pub fn connected_to(&self, role: Role) -> RoleDb {
        RoleDb {
            db: self.clone(),
            role,
        }
    }

    /// Take one dedicated connection out of the pool.
    pub async fn acquire(&self) -> Result<Connection> {
        self.acquire_role(Role::Writing).await
    }

    /// [`Db::acquire`] from the pool `role` talks to: the replica pool for `Role::Reading` when there is one (the primary
    /// otherwise). Rails `retrieve_connection(name, role: :reading)`.
    pub async fn acquire_role(&self, role: Role) -> Result<Connection> {
        self.refuse_pinned("`acquire`")?;
        let replica = role == Role::Reading && self.inner.replica.is_some();
        let conn = {
            let _wait = Waiting::enter(&self.inner.waiting);
            self.pool_of(replica).acquire().await?
        };
        let id = crate::query_logs::ConnectionId::of(
            Arc::as_ptr(&self.inner) as usize,
            replica,
            conn.slot_id(),
        );
        Ok(Connection(Arc::new(HeldConn {
            replica,
            id,
            conn: Mutex::new(conn),
            clock: self.inner.clock.clone(),
            dialect: self.inner.dialect,
            hooks: self.inner.hooks.clone(),
            context: Some(Arc::new(crate::query_logs::ContextSlot::for_connection(
                self.query_context.as_deref(),
                id,
            ))),
            home: self.clone(),
            eager_transactions: AtomicBool::new(false),
            disconnected: std::sync::atomic::AtomicBool::new(false),
            tx: StdMutex::new(ConnTx::default()),
            events: StdMutex::new(None),
            health: StdMutex::new(Health::fresh()),
        })))
    }

    fn pool_of(&self, replica: bool) -> &driver::Pool {
        if replica {
            self.inner.replica.as_ref().unwrap_or(&self.inner.pool)
        } else {
            &self.inner.pool
        }
    }

    /// Begin a transaction and return its guard. Dropping the guard rolls back. The `BEGIN`
    /// is sent at once; [`Db::begin_with`] with `TxOptions::lazy()` waits for the first
    /// statement.
    ///
    /// The guard does not change where other statements run: each one names it, `.on(&tx)`.
    /// While it is open, a statement on this database that names no executor fails, so none
    /// runs outside the transaction unnoticed; `.on(&db)` runs one outside on purpose. In a
    /// [`Db::transaction`] block statements run in the transaction without naming it.
    pub async fn begin(&self) -> Result<Transaction<'_>> {
        self.begin_with(TxOptions::new()).await
    }

    /// Begin a transaction with options: isolation level, `read_only`,
    /// `deferrable`, per-transaction timeouts, lazy or eager `BEGIN`. `retry` is only
    /// honoured by [`Db::transaction_with`].
    pub async fn begin_with(&self, options: TxOptions) -> Result<Transaction<'_>> {
        let mut tx = self.begin_planned(&options, false).await?;
        tx.note = SCOPED.with(|s| s.begun.note(self));
        Ok(tx)
    }

    /// The isolation level this handle gives a transaction that names none (Rails
    /// `pool_transaction_isolation_level`).
    ///
    /// Inside [`with_transaction_isolation_level`] it is that level, on every pool.
    #[must_use]
    pub fn default_isolation(&self) -> Option<Isolation> {
        default_transaction_isolation_level().or(self.default_isolation)
    }

    /// A handle to the same pool whose transactions use `level` unless they name one (Rails
    /// `with_pool_transaction_isolation_level`). The handle is the scope: the original keeps
    /// its own default, and a transaction already open never changes level.
    /// `Error::TransactionIsolation` on SQLite.
    pub fn with_default_isolation(&self, level: Isolation) -> Result<Self> {
        TxOptions::new().plan(
            self.inner.dialect,
            Some(level),
            true,
            self.inner.shared_cache,
            self.inner.read_uncommitted,
        )?;
        Ok(Self {
            default_isolation: Some(level),
            scoped: None,
            ..self.clone()
        })
    }

    /// Configure query logs on this pool (Rails `ActiveRecord::QueryLogs`): every statement
    /// the pool, and every handle, transaction and connection taken from it, sends carries
    /// the comment [`QueryLogs::comment`](crate::query_logs::QueryLogs::comment) builds. It
    /// replaces an earlier configuration and empties the cached comments.
    pub fn set_query_logs(&self, logs: crate::query_logs::QueryLogs) {
        self.inner.hooks.set_query_logs(Some(logs));
    }

    /// Stop writing query-log comments.
    pub fn clear_query_logs(&self) {
        self.inner.hooks.set_query_logs(None);
    }

    /// A handle to the same pool that tells the query logs what it is running for (the
    /// controller and action of a request, or a job). The handle is the scope: the original
    /// keeps its own context, and a transaction, connection or replica taken from the new
    /// handle keeps this one. A context cached under `cache(true)` lives and dies with the
    /// handle (Rails clears the cache when the execution context changes).
    #[must_use]
    #[allow(clippy::use_self, reason = "signature quoted in tests/ui")]
    pub fn with_query_context(&self, context: crate::query_logs::QueryContext) -> Db {
        Self {
            query_context: Some(Arc::new(crate::query_logs::ContextSlot::new(context))),
            scoped: None,
            ..self.clone()
        }
    }

    /// A handle to the same pool that also carries a `no_touching` (or `suppress`) guard over
    /// `tables` (or all of them): the transactions it opens keep the guard.
    /// This handle, routing model reads that name another database (`#[model(database = "..")]`) by
    /// `registry`: a polymorphic `preload` reads each target from the database its model declares
    /// (Rails: each class has its own connection, so `Dog` and `OtherDog` are two queries).
    #[must_use]
    pub fn routed_by(&self, registry: Registry) -> Self {
        let mut guards = self.guards.as_deref().cloned().unwrap_or_default();
        guards.routes = Routes(Some(Arc::new(crate::hidden::Hidden::new(registry))));
        Self {
            guards: Some(Arc::new(guards)),
            scoped: None,
            ..self.clone()
        }
    }

    /// The database `M` is read from when this handle routes by a registry; `None` otherwise.
    pub(crate) fn routed_database(&self, base: Base) -> Option<Self> {
        let registry = self.guards.as_deref()?.routes.0.as_ref()?;
        registry
            .route(base, &Scope::new())
            .ok()
            .map(|routed| routed.db().clone())
    }

    pub(crate) fn guarded(&self, touch: bool, tables: &[&'static str], all: bool) -> Self {
        let mut guards = self.guards.as_deref().cloned().unwrap_or_default();
        let set = if touch {
            &mut guards.no_touch
        } else {
            &mut guards.suppress
        };
        set.add(tables, all);
        Self {
            guards: Some(Arc::new(guards)),
            scoped: None,
            ..self.clone()
        }
    }

    /// This pool, refusing writes: what a write under [`PreventWrites`] opens its own transaction on.
    pub(crate) fn refusing_writes(&self) -> Self {
        let mut guards = self.guards.as_deref().cloned().unwrap_or_default();
        guards.reads_only = true;
        Self {
            guards: Some(Arc::new(guards)),
            scoped: None,
            ..self.clone()
        }
    }

    fn reads_only(&self) -> bool {
        self.guards.as_ref().is_some_and(|g| g.reads_only)
    }

    fn refuses(&self, statement: &Statement) -> Result<()> {
        refuse_write(self.reads_only(), statement)
    }

    pub(crate) async fn begin_planned(
        &self,
        options: &TxOptions,
        lazy: bool,
    ) -> Result<Transaction<'_>> {
        self.begin_planned_on(options, lazy, false).await
    }

    /// [`Db::begin_planned`] on the replica pool when `replica` (the primary when there is none):
    /// the transaction of a reading role.
    pub(crate) async fn begin_planned_on(
        &self,
        options: &TxOptions,
        lazy: bool,
        replica: bool,
    ) -> Result<Transaction<'_>> {
        let inner = &self.inner;
        // `begin` and `begin_with` hand out a guard; the others run a block, and say `lazy`.
        let guard = !lazy;
        let lazy = lazy && !inner.eager_transactions.load(Ordering::Relaxed);
        let default_isolation = self.default_isolation();
        let mut plan = options.plan(
            inner.dialect,
            default_isolation,
            lazy,
            inner.shared_cache,
            inner.read_uncommitted,
        )?;
        let (tx, under) = if let Some(pin) = &self.pin {
            // Boxed: only tests come here, and every transaction's future would carry it.
            let (tx, id) = Box::pin(pin.begin(&mut plan, options, guard)).await?;
            (tx, Some(id))
        } else {
            let _wait = Waiting::enter(&inner.waiting);
            let pool = if replica {
                inner.replica.as_ref().unwrap_or(&inner.pool)
            } else {
                &inner.pool
            };
            (pool.begin_pending().await?, None)
        };
        let eager = !plan.lazy;
        let plan_isolation = plan.isolation;
        let tx = Transaction {
            core: Arc::new(TxCore {
                tx: Mutex::new(tx),
                guard: self
                    .pin
                    .as_ref()
                    .and_then(|pin| pin.guard())
                    .map_or_else(std::sync::OnceLock::new, std::sync::OnceLock::from),
                pin: std::sync::OnceLock::new(),
                plan,
                blocks: StdMutex::new(Blocks::default()),
                pending: StdMutex::new(Vec::new()),
                later: StdMutex::new(Vec::new()),
                later_taken: StdMutex::new(Vec::new()),
                locks_moved: StdMutex::new(Vec::new()),
                later_seq: AtomicU64::new(0),
                fixture: AtomicBool::new(false),
                joinable: options.is_joinable(),
                isolation: StdMutex::new(plan_isolation),
                default_isolation,
                counter: AtomicU64::new(0),
                rollback_only: AtomicBool::new(false),
                invalidated: AtomicBool::new(false),
                cache_expired: AtomicBool::new(false),
                state: Arc::new(AtomicU8::new(0)),
                deferred: StdMutex::new(Vec::new()),
                uuid: std::sync::OnceLock::new(),
                callback_error: StdMutex::new(None),
                deleting: StdMutex::new(Vec::new()),
                destroyed: StdMutex::new(Vec::new()),
                events: TxEvents::new(inner.hooks.clone()),
                clock: inner.clock.clone(),
                dialect: inner.dialect,
                pool: self.clone(),
                open: TxOpen {
                    hooks: inner.hooks.clone(),
                    context: self.query_context.clone(),
                    dialect: inner.dialect,
                    under,
                    open: AtomicBool::new(false),
                },
            }),
            _db: PhantomData,
            block: None,
            note: None,
        };
        self.inner
            .hooks
            .note_transaction(tx.core.state.clone(), tx.core.joinable);
        if eager {
            tx.core.send_pending().await?;
        }
        Ok(tx)
    }

    /// Rails `Executor.wrap` with the connection pool hooks: run `app`, then (success, error or panic alike) give the
    /// task's leased connection back to the pool unless the task has a joinable transaction open, and cancel every
    /// `load_async` query started inside. A nested call only runs its block.
    pub async fn with_executor<T, Er>(
        &self,
        app: impl AsyncFnOnce() -> Result<T, Er>,
    ) -> Result<T, Er> {
        let Some(flag) = self.inner.hooks.open_session() else {
            return app().await;
        };
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        struct Scope<'a> {
            db: &'a Db,
            flag: Arc<AtomicBool>,
        }
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                self.db.inner.hooks.close_session(&self.flag);
                let pool = self.db.connection_pool();
                if pool.active_connection() && !self.db.inner.hooks.task_open_joinable_txn() {
                    pool.release_connection();
                }
            }
        }
        let _scope = Scope { db: self, flag };
        app().await
    }

    /// Run `f` in a transaction: `Ok` commits, `Err` rolls back. The block's error type
    /// is the caller's own (`Er: From<Error>`); `Result<_>` infers `orm::Error`. The
    /// `BEGIN` goes out with the block's first statement: a block that runs none sends
    /// nothing (Rails' lazy transactions).
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        if let Some(open) = self.open_block_here() {
            return join_open(&open, &TxOptions::new(), f).await;
        }
        let tx = self.begin_planned(&TxOptions::new(), true).await?;
        let out = Box::pin(enter_scope(Some(tx.shared()), async { f(&tx).await })).await;
        self.end_block(tx, out.is_ok(), true).await?;
        out
    }

    /// End a transaction block: commit (or roll back after `set_rollback_only`) when it
    /// succeeded, roll back when it failed. A rollback's own error is dropped: the block's
    /// error is the one reported. Not generic, and boxed: every block shares one copy.
    ///
    /// What the block queued (`after_commit`, `after_rollback`) runs with this database in
    /// scope, as the block did, when the scope around the block is on another or there is none.
    pub(crate) fn end_block<'a>(
        &'a self,
        tx: Transaction<'a>,
        ok: bool,
        clear_expired: bool,
    ) -> BoxFuture<'a> {
        let end = async move {
            if ok {
                return tx.finish().await;
            }
            let expired = clear_expired && tx.core.cache_expired.load(Ordering::Relaxed);
            tx.rollback_quietly().await;
            if expired {
                self.clear_statement_cache().await;
            }
            Ok(())
        };
        if Current::db().is_some_and(|around| around.same_pool(self)) {
            Box::pin(end)
        } else {
            Box::pin(self.scope(end))
        }
    }

    /// [`Db::transaction`] with options.
    ///
    /// The block's error type says whether it carries a retryable database error by
    /// implementing [`AsDbError`]:
    ///
    /// ```no_run
    /// use std::time::Duration;
    /// use loco_orm::{AsDbError, Db, Error, Isolation, Retry, TxOptions};
    ///
    /// enum AppError { Db(Error), OutOfStock }
    /// impl From<Error> for AppError { fn from(e: Error) -> Self { Self::Db(e) } }
    /// impl AsDbError for AppError {
    ///     fn as_db_error(&self) -> Option<&Error> {
    ///         match self { Self::Db(e) => Some(e), Self::OutOfStock => None }
    ///     }
    /// }
    ///
    /// # async fn run(db: &Db) -> Result<(), AppError> {
    /// db.transaction_with(
    ///     TxOptions::new()
    ///         .isolation(Isolation::Serializable)
    ///         .retry(Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(200))),
    ///     async |_tx| Ok::<_, AppError>(()),   // re-run on a serialization failure, not on `OutOfStock`
    /// )
    /// .await
    /// # }
    /// ```
    ///
    /// With `TxOptions::retry` the whole block runs again, in a new transaction, when it fails with an error for which
    /// `Error::is_retryable()` holds (never after an outcome-unknown error), so it must
    /// not have effects outside the database that it cannot repeat.
    // Whether the future is `Send` is the caller's block's to say (`F`, `T`, `Er` are the caller's types).
    #[allow(clippy::future_not_send)]
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er> + Clone,
        Er: From<Error> + AsDbError,
    {
        if let Some(open) = self.open_block_here() {
            return join_open(&open, &options, f).await;
        }
        let mut attempt = 0u32;
        let started = std::time::Instant::now();
        loop {
            let outcome: Result<T, Er> = async {
                let tx = self.begin_planned(&options, true).await?;
                let block = f.clone();
                let out =
                    Box::pin(enter_scope(Some(tx.shared()), async { block(&tx).await })).await;
                self.end_block(tx, out.is_ok(), false).await?;
                out
            }
            .await;
            let policy = match &outcome {
                Ok(_) => None,
                Err(error) => {
                    let again = options.retry_policy().is_some_and(|r| {
                        attempt < r.attempts_after_first()
                            && r.deadline_budget().is_none_or(|d| started.elapsed() <= d)
                    }) && error
                        .as_db_error()
                        .is_some_and(|e| e.is_retryable() && !e.outcome_unknown());
                    options.retry_policy().filter(|_| again)
                }
            };
            let Some(policy) = policy else {
                return outcome;
            };
            // Nothing of the failed attempt is held across the pause (the future stays `Send` for any `T`, `Er`).
            drop(outcome);
            attempt += 1;
            tokio::time::sleep(policy.pause(attempt)).await;
        }
    }

    /// Run `f` after the work is committed. With no transaction open the work already is,
    /// so it runs at once (Rails: `Topic.current_transaction.after_commit` outside a
    /// transaction block). Inside a block use [`Transaction::after_commit`].
    pub fn after_commit<F: FnOnce()>(&self, f: F) {
        f();
    }

    /// Check that the database answers.
    #[boxed]
    pub async fn ping(&self) -> Result<()> {
        self.__fetch(plain("SELECT 1".to_owned())).await.map(|_| ())
    }

    /// The pool as Rails' `ConnectionPool` shows it: its slots, `stat` and maintenance.
    #[must_use]
    pub fn connection_pool(&self) -> crate::connection_pool::PoolHandle {
        crate::connection_pool::PoolHandle::new(
            self.inner.pool.share(),
            Some(self.pool_id(Role::Writing)),
            self.pin.is_some(),
        )
    }

    /// The pool's cached columns of `table`, if read (the schema cache).
    pub(crate) fn cached_table_columns(
        &self,
        table: &str,
    ) -> Option<Arc<Vec<instrument::CachedColumn>>> {
        self.inner.hooks.cached_columns(table)
    }

    /// Keep `columns` as the pool's read of `table`.
    pub(crate) fn store_table_columns(
        &self,
        table: &str,
        columns: Arc<Vec<instrument::CachedColumn>>,
    ) {
        self.inner.hooks.store_columns(table, columns);
    }

    /// Rails `Model.reset_column_information`: forget what the pool read of `table`, so the next
    /// [`Db::columns_hash`] reads it again.
    pub fn reset_column_information(&self, table: impl AsRef<str>) {
        self.inner.hooks.forget_table(table.as_ref());
    }

    /// Whether the pool has loaded its schema cache (Rails: the schema reflection's `@cache` is not nil).
    #[must_use]
    pub fn schema_cache_loaded(&self) -> bool {
        self.inner.hooks.schema_file.loaded()
    }

    /// Rails `schema_cache.size`: the entries the pool's schema cache holds (0 after
    /// [`clear_schema_cache`](Self::clear_schema_cache)).
    #[must_use]
    pub fn schema_cache_size(&self) -> usize {
        self.inner.hooks.schema_cache_size()
    }

    /// Forget the schema the pool has read for itself (Rails `schema_cache.clear!`): the
    /// indexes a uniqueness validation looks at are read again on the next check. Call it
    /// after changing an index outside a migration run.
    pub fn clear_schema_cache(&self) {
        self.inner.hooks.clear_schema_cache();
        self.inner.pool.clear_copy_types();
    }

    /// Rails `pool.schema_reflection = SchemaReflection.new(path)`: forget the schema the pool holds and
    /// load it from the dump at `path` when a table's schema is next needed, as
    /// [`ConnectOptions::schema_cache_path`] does for a new pool. With no file there, the pool reads the database.
    pub fn set_schema_cache_path(&self, path: impl Into<std::path::PathBuf>) {
        self.inner.hooks.set_schema_cache_path(path.into());
        self.inner.pool.clear_copy_types();
    }

    /// A fresh query cache over this pool, sized by its [`QueryCacheSetting`] (what Rails'
    /// `QueryCache` middleware turns on for a pool): a pool configured `Disabled` gives a handle
    /// that does not cache.
    #[must_use]
    pub fn query_cache(&self) -> Cached<'_, Self> {
        Cached::with_setting(self, self.inner.query_cache)
    }

    /// Rails `ActiveRecord.default_timezone` for this pool.
    #[must_use]
    pub fn default_timezone(&self) -> DefaultTimezone {
        if self.inner.hooks.local() {
            DefaultTimezone::Local
        } else {
            DefaultTimezone::Utc
        }
    }

    /// Rails' `connection.prepared_statements`: whether this pool prepares and caches the
    /// statements it sends (`false` after `ConnectOptions::prepared_statements(false)`).
    #[must_use]
    pub fn prepared_statements_enabled(&self) -> bool {
        self.inner.hooks.prepares_statements()
    }

    /// Rails `connection.unprepared_statement { .. }`: the statements `future` sends are not
    /// prepared (their values are written into the SQL, as with `prepared_statements(false)`),
    /// and `prepared_statements_enabled()` answers `false` inside it. Scopes nest.
    pub async fn unprepared_statement<F: std::future::Future>(&self, future: F) -> F::Output {
        crate::unprepared::scope(future).await
    }

    /// The statements this pool has sent, least recently used first (Rails'
    /// adapter statement registry: `connection.@statements`). The key is the SQL as sent,
    /// query-log comment included; the registry holds at most `statement_cache_capacity`.
    #[must_use]
    pub fn prepared_statements(&self) -> Vec<String> {
        self.inner.hooks.prepared()
    }

    /// Whether the pool is pinned ([`Db::pinned`]): its connection's transaction is the outer
    /// one of every write, which then takes a savepoint.
    #[must_use]
    pub fn is_pinned(&self) -> bool {
        self.live_pin().is_some() || self.inner.pool.ops().pinned()
    }

    /// Rails `connection.clear_cache!`: forget every prepared statement, in the registry and
    /// in the driver's cache of each idle connection.
    #[boxed]
    pub async fn clear_statement_cache(&self) {
        self.inner.hooks.clear_prepared();
        self.inner.pool.clear_statements().await;
        if let Some(replica) = &self.inner.replica {
            replica.clear_statements().await;
        }
    }

    /// Pool counters.
    #[must_use]
    pub fn pool_status(&self) -> PoolStatus {
        let (size, idle) = self.inner.pool.status();
        PoolStatus {
            size,
            idle,
            waiting: self.inner.waiting.load(Ordering::Relaxed),
        }
    }

    /// A stable identity of the pool `role` talks to: the same number for two roles that share one pool (a `Db` without a
    /// `replica_url` reads from its primary), two numbers when the reading role has a pool of its own.
    #[must_use]
    pub fn pool_id(&self, role: Role) -> u64 {
        let base = Arc::as_ptr(&self.inner) as usize as u64;
        if role == Role::Reading && self.inner.replica.is_some() {
            base + 1
        } else {
            base
        }
    }

    /// Rails `adapter.lease`: take the slot `id` for the caller. A slot somebody holds is `ActiveRecordError` ("Cannot lease
    /// connection, it is already leased"): a connection checked out of the pool is held already.
    ///
    /// # Errors
    /// The slot is in use.
    pub fn lease_slot(&self, id: u64) -> Result<()> {
        let busy = self
            .connection_pool()
            .connections()
            .into_iter()
            .any(|c| c.id == id && c.in_use);
        if busy {
            return Err(Error::Database(crate::error::DatabaseError {
                code: None,
                message: "Cannot lease connection, it is already leased".to_owned(),
                dialect: self.inner.dialect,
                statement: None,
                connection_pool: Some(self.pool_id(Role::Writing)),
                binds: None,
            }));
        }
        Ok(())
    }

    /// Counters of the replica pool; `None` without a `replica_url`. `waiting` is always 0.
    #[must_use]
    pub fn replica_pool_status(&self) -> Option<PoolStatus> {
        let (size, idle) = self.inner.replica.as_ref()?.status();
        Some(PoolStatus {
            size,
            idle,
            waiting: 0,
        })
    }

    /// Close idle connections down to `keep` open ones; connections in use stay (Rails
    /// `flush!`, which keeps `min_connections`). Returns how many it closed.
    #[boxed]
    pub async fn flush_idle(&self, keep: usize) -> usize {
        let mut closed = self.inner.pool.flush(keep).await;
        if let Some(replica) = &self.inner.replica {
            closed += replica.flush(keep).await;
        }
        closed
    }

    /// Open connections up to the pool's `min_connections` (Rails `prepopulate`) and return
    /// the pool size. A pool with no minimum stays as it is.
    ///
    /// # Errors
    /// The first connect failure.
    #[boxed]
    pub async fn prepopulate(&self) -> Result<u32> {
        self.inner
            .pool
            .prepopulate(self.inner.min_connections)
            .await
    }

    /// Close the pool, once the transactions whose caller went away have ended and their callbacks
    /// have run ([`Db::finish_callbacks`]).
    #[boxed]
    pub async fn close(&self) {
        self.finish_callbacks().await;
        self.inner.pool.close().await;
        if let Some(replica) = &self.inner.replica {
            replica.close().await;
        }
    }
}

impl sealed::Sealed for Db {}
impl Executor for Db {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> erased::Slotted {
        // `.on(&db)` inside a transaction block open on the same database joins that block.
        erased::Slotted(self.open_block_here().unwrap_or_else(|| self.slot()))
    }
    fn __handle(&self) -> erased::Slotted {
        erased::Slotted(self.slot())
    }
    fn dialect(&self) -> Dialect {
        self.inner.dialect
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.guards
            .as_ref()
            .is_some_and(|g| g.no_touch.covers(table))
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.guards
            .as_ref()
            .is_some_and(|g| g.suppress.covers(table))
    }
    fn __preventing_writes(&self) -> bool {
        self.reads_only()
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.inner.clock.now())
    }
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        Some(&self.inner.hooks)
    }
    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            self.refuses(&statement)?;
            if let Some(pin) = &self.pin {
                return pin.fetch(statement).await;
            }
            let pool = self.pool_id(Role::Writing);
            if self.default_isolation().is_some() && writes(&statement.sql) {
                // A handle with a default isolation level runs a write in a transaction at
                // that level, as Rails wraps `create!` (and so `with_transaction_isolation_level`
                // reaches implicit transactions).
                // Boxed: the transaction's futures are ~7 KB, and every write's own future
                // would carry them otherwise.
                return Box::pin(async move {
                    let tx = self.begin_planned(&TxOptions::new(), false).await?;
                    match tx.core.fetch(statement).await {
                        Ok(rows) => tx.commit().await.map(|()| rows),
                        Err(error) => {
                            tx.rollback().await.ok();
                            Err(error)
                        }
                    }
                })
                .await;
            }
            self.inner.hooks.report(&statement.reports)?;
            self.inner
                .hooks
                .tag(&mut statement, self.query_context.as_deref());
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            if traced
                .as_ref()
                .is_some_and(instrument::Pending::is_detailed)
            {
                // A listener wants the details: acquire first, so the event carries `lock_wait`.
                return match Box::pin(self.inner.pool.fetch_waited(statement))
                    .await
                    .map_err(|e| e.in_pool(pool))
                {
                    Ok((rows, waited)) => instrument::fetched(
                        traced.map(|pending| pending.with_lock_wait(waited)),
                        Ok(rows),
                    ),
                    Err(error) => instrument::fetched(traced, Err(error)),
                };
            }
            instrument::fetched(
                traced,
                once(self.inner.pool.fetch(statement))
                    .await
                    .map_err(|e| e.in_pool(pool)),
            )
        }
    }
    fn __fetch_first(
        &self,
        mut statement: Statement,
    ) -> impl Future<Output = Result<Option<Row>>> + Send {
        async move {
            self.refuses(&statement)?;
            if let Some(pin) = &self.pin {
                return Ok(pin.fetch(statement).await?.into_iter().next());
            }
            let pool = self.pool_id(Role::Writing);
            if self.default_isolation().is_some() {
                // Boxed so this rare path does not size every read.
                return Ok(Box::pin(self.__fetch(statement)).await?.into_iter().next());
            }
            self.inner.hooks.report(&statement.reports)?;
            self.inner
                .hooks
                .tag(&mut statement, self.query_context.as_deref());
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            instrument::fetched_first(
                traced,
                once(self.inner.pool.fetch_first(statement))
                    .await
                    .map_err(|e| e.in_pool(pool)),
            )
        }
    }
    fn __execute(&self, mut statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            self.refuses(&statement)?;
            if let Some(pin) = &self.pin {
                return pin.execute(statement).await;
            }
            let pool = self.pool_id(Role::Writing);
            if self.default_isolation().is_some() && writes(&statement.sql) {
                // Boxed, as in `__fetch`.
                return Box::pin(async move {
                    let tx = self.begin_planned(&TxOptions::new(), false).await?;
                    match tx.core.execute(statement).await {
                        Ok(n) => tx.commit().await.map(|()| n),
                        Err(error) => {
                            tx.rollback().await.ok();
                            Err(error)
                        }
                    }
                })
                .await;
            }
            self.inner.hooks.report(&statement.reports)?;
            self.inner
                .hooks
                .tag(&mut statement, self.query_context.as_deref());
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            instrument::executed(
                traced,
                once(self.inner.pool.execute(statement))
                    .await
                    .map_err(|e| e.in_pool(pool)),
            )
        }
    }
    fn __stream(&self, mut statement: Statement) -> impl Future<Output = Result<RowCursor>> + Send {
        async move {
            self.refuses(&statement)?;
            if let Some(pin) = &self.pin {
                return Ok(RowCursor::buffered(pin.fetch(statement).await?));
            }
            if self.default_isolation().is_some() && writes(&statement.sql) {
                return Ok(RowCursor::buffered(self.__fetch(statement).await?));
            }
            self.inner.hooks.report(&statement.reports)?;
            self.inner
                .hooks
                .tag(&mut statement, self.query_context.as_deref());
            let traced = self.inner.hooks.start(&statement, self.inner.dialect);
            let pool = self.pool_id(Role::Writing);
            instrument::streaming(
                traced,
                self.inner
                    .pool
                    .stream(statement)
                    .await
                    .map_err(|e| e.in_pool(pool)),
            )
        }
    }
    // A pinned handle answers as a pool: its transactions are savepoints (`exec/pinned.rs`).
    fn __pool(&self) -> Option<&Db> {
        Some(self)
    }
    fn __as_db(&self) -> Option<&Db> {
        Some(self)
    }
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        if self.protection().is_some() && !deferred.enqueue {
            return Ok(());
        }
        deferred.committed()
    }
    fn transaction_uuid(&self) -> Option<String> {
        self.pin_tx().and_then(Executor::transaction_uuid)
    }
    fn transaction_isolation(&self) -> Option<Isolation> {
        self.pin_tx().and_then(Executor::transaction_isolation)
    }
}
impl Primary for Db {}
impl Primary for Current {}

/// A read-only executor. It is not `Primary`, so a typed write on it does
/// not compile.
#[derive(Clone)]
pub struct Replica {
    db: Db,
}

impl sealed::Sealed for Replica {}
impl Executor for Replica {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> erased::Slotted {
        erased::Slotted::of(self.clone())
    }
    fn dialect(&self) -> Dialect {
        self.db.inner.dialect
    }
    fn now(&self) -> Timestamp {
        self.db.now()
    }
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        Some(&self.db.inner.hooks)
    }
    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            // `INSERT .. RETURNING` and the like come here too: nothing that changes rows
            // is sent through a replica.
            if statement.locked || !guard::is_read_statement(statement.sql.as_str()) {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            // Rails' tests use the writing pool for every role.
            if self.db.pin.is_some() {
                return self.db.__fetch(statement).await;
            }
            let inner = &self.db.inner;
            inner.hooks.report(&statement.reports)?;
            inner
                .hooks
                .tag(&mut statement, self.db.query_context.as_deref());
            let traced = inner.hooks.start(&statement, inner.dialect);
            let pool = inner.replica.as_ref().unwrap_or(&inner.pool);
            let result = pool.fetch(statement).await;
            instrument::fetched(
                traced,
                result.map_err(|e| e.in_pool(self.db.pool_id(Role::Reading))),
            )
        }
    }
    fn __stream(&self, mut statement: Statement) -> impl Future<Output = Result<RowCursor>> + Send {
        async move {
            // `INSERT .. RETURNING` and the like come here too: nothing that changes rows
            // is sent through a replica.
            if statement.locked || !guard::is_read_statement(statement.sql.as_str()) {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            if self.db.pin.is_some() {
                return self.db.__stream(statement).await;
            }
            let inner = &self.db.inner;
            inner.hooks.report(&statement.reports)?;
            inner
                .hooks
                .tag(&mut statement, self.db.query_context.as_deref());
            let traced = inner.hooks.start(&statement, inner.dialect);
            let pool = inner.replica.as_ref().unwrap_or(&inner.pool);
            instrument::streaming(traced, pool.stream(statement).await)
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        // Nothing that changes rows is sent through a replica.
        async move { Err(Error::read_only(statement.sql.as_str())) }
    }
}

/// A database role (Rails `connected_to(role:)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The primary: reads and writes.
    Writing,
    /// The replica: reads only.
    Reading,
    /// A role the application names (Rails `connected_to(role: :secondary)`): it is registered with a database of its own
    /// ([`Registry::connect_named`]), writes like the primary, and prevents writes only when asked to.
    Named(&'static str),
}

/// An executor bound to a [`Role`]; see [`Db::connected_to`]. It is not `Primary`, so a
/// typed write needs the plain `Db`; a statement that changes rows sent through the
/// `Reading` role is `Error::ReadOnly`.
#[derive(Clone)]
pub struct RoleDb {
    db: Db,
    role: Role,
}

impl RoleDb {
    /// The role this executor is bound to.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }
}

impl sealed::Sealed for RoleDb {}
impl Executor for RoleDb {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> erased::Slotted {
        erased::Slotted::of(self.clone())
    }
    fn dialect(&self) -> Dialect {
        self.db.inner.dialect
    }
    fn now(&self) -> Timestamp {
        self.db.now()
    }
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        Some(&self.db.inner.hooks)
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            match self.role {
                Role::Writing | Role::Named(_) => self.db.__fetch(statement).await,
                Role::Reading => self.db.replica().__fetch(statement).await,
            }
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            match self.role {
                Role::Writing | Role::Named(_) => self.db.__execute(statement).await,
                Role::Reading => Err(Error::read_only(statement.sql.as_str())),
            }
        }
    }
}

/// The executor a wrapper (a cache, a guard) wraps: borrowed, or held by the copy of the
/// wrapper a [`Run::on`] scope keeps.
#[doc(hidden)]
pub enum By<'a, E> {
    Ref(&'a E),
    Own(Arc<E>),
}

impl<E> Clone for By<'_, E> {
    fn clone(&self) -> Self {
        match self {
            Self::Ref(e) => Self::Ref(e),
            Self::Own(e) => Self::Own(Arc::clone(e)),
        }
    }
}

impl<E> std::ops::Deref for By<'_, E> {
    type Target = E;
    fn deref(&self) -> &E {
        match self {
            Self::Ref(e) => e,
            Self::Own(e) => e,
        }
    }
}

impl<E: Executor> By<'_, E> {
    /// The wrapped executor as a scope holds it.
    pub(crate) fn shared(&self) -> By<'static, Current> {
        By::Own(Arc::new(Current(Slot::Shared(self.__share().0))))
    }
}

/// One dedicated connection. Statements issued concurrently are serialised.
pub struct Connection(Arc<HeldConn>);

impl std::ops::Deref for Connection {
    type Target = HeldConn;
    fn deref(&self) -> &HeldConn {
        &self.0
    }
}

impl HeldConn {
    /// The pool this connection came from ([`Db::pool_id`]).
    fn pool_id(&self) -> u64 {
        self.home.pool_id(if self.replica {
            Role::Reading
        } else {
            Role::Writing
        })
    }
}

/// What a [`Connection`] holds; a [`Run::on`] scope shares it.
#[doc(hidden)]
pub struct HeldConn {
    id: crate::query_logs::ConnectionId,
    conn: Mutex<driver::Conn>,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
    hooks: Arc<Hooks>,
    context: Option<Arc<crate::query_logs::ContextSlot>>,
    /// The pool it came from, so `verify` can replace a dead connection.
    home: Db,
    /// It came from the replica pool.
    replica: bool,
    /// [`Connection::raw_connection`] was called: a transaction block sends its `BEGIN` at once.
    eager_transactions: AtomicBool,
    /// Set by [`Connection::disconnect`], cleared by [`Connection::reconnect`].
    disconnected: std::sync::atomic::AtomicBool,
    /// The transaction a [`Connection::begin_transaction`] opened (Rails' transaction manager on the connection).
    tx: StdMutex<ConnTx>,
    /// The `on_transaction` view of that transaction: a materialized transaction reports
    /// `Started`, and how it ends.
    events: StdMutex<Option<Arc<TxEvents>>>,
    /// What this connection knows about its own health (Rails `@verified`, `@last_activity`): a statement
    /// on a connection that is neither verified nor used within `VERIFY_TIMEOUT` is preceded by a check.
    health: StdMutex<Health>,
}

/// Rails `verify_timeout` (2 seconds): a connection used this recently is trusted without a check.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(2);

/// A held connection's own bookkeeping of whether it can be trusted.
#[derive(Clone, Copy, Debug)]
struct Health {
    verified: bool,
    last_activity: Option<Instant>,
}

impl Health {
    fn fresh() -> Self {
        Self {
            verified: true,
            last_activity: Some(Instant::now()),
        }
    }
}

/// One transaction on a held [`Connection`]: begun (`open`), its `BEGIN` sent (`materialized`), a write run in it (`dirty`).
#[derive(Clone, Copy, Debug, Default)]
struct ConnTx {
    open: bool,
    materialized: bool,
    dirty: bool,
}

impl Connection {
    /// This connection's identity: what a query-log tag sees as [`QueryContext::connection`] for the statements
    /// it runs (Rails compares connection objects).
    ///
    /// [`QueryContext::connection`]: crate::query_logs::QueryContext::connection
    #[must_use]
    pub fn id(&self) -> crate::query_logs::ConnectionId {
        self.id
    }

    /// Rails `connection.verify!`: ping the connection and, when it is dead (the server closed it,
    /// `pg_terminate_backend`), put a fresh one from the same pool in its place. The old one is
    /// closed, not returned to the pool. The next statement runs on the new connection.
    ///
    /// # Errors
    /// The new connection could not be taken (`PoolTimeout`, `ConnectionLost`).
    #[boxed]
    pub async fn verify(&self) -> Result<()> {
        let mut conn = self.conn.lock().await;
        self.revive(&mut conn).await?;
        self.verify_locked(&mut conn).await?;
        drop(conn);
        if self.home.inner.schema_cache_lazy && !self.hooks.schema_file.loaded() {
            // On this connection: the pool may have no other.
            Box::pin(crate::migrate::load_schema_file(&Erased::new(self))).await;
        }
        Ok(())
    }

    async fn verify_locked(&self, conn: &mut driver::Conn) -> Result<()> {
        if conn.fetch(plain("SELECT 1".to_owned())).await.is_ok() {
            self.trusted();
            return Ok(());
        }
        let was = *lock(&self.tx);
        conn.discard();
        let fresh = {
            let _wait = Waiting::enter(&self.home.inner.waiting);
            self.home.pool_of(self.replica).acquire().await?
        };
        *conn = fresh;
        if was.open {
            if was.dirty {
                // The writes went with the old connection: the transaction cannot be restored.
                *lock(&self.tx) = ConnTx::default();
                return Err(Error::ConnectionLost {
                    phase: crate::error::Phase::InTransaction,
                });
            }
            *lock(&self.tx) = ConnTx {
                open: true,
                ..ConnTx::default()
            };
            if was.materialized {
                self.materialize(conn).await?;
            }
        }
        self.trusted();
        Ok(())
    }

    /// The connection answered: it is verified and was just used (Rails `@verified = true`,
    /// `@last_activity = now`).
    fn trusted(&self) {
        *lock(&self.health) = Health::fresh();
    }

    /// A statement ran: the connection was just used (Rails `@last_activity = now`).
    fn touched(&self) {
        lock(&self.health).last_activity = Some(Instant::now());
    }

    /// Something went wrong that may have broken the connection (a failed statement that is not a
    /// query error, or a statement future dropped half way): it can no longer be trusted on the
    /// strength of recent use (Rails `@last_activity = nil; @verified = false`).
    fn distrust(&self) {
        *lock(&self.health) = Health {
            verified: false,
            last_activity: None,
        };
    }

    /// Rails `clean!`, what a pool does when it hands a connection out: nothing is known about it
    /// since it was last used.
    pub fn clean(&self) {
        lock(&self.health).verified = false;
    }

    /// Rails `verified?`: the connection answered since it was handed out.
    #[must_use]
    pub fn is_verified(&self) -> bool {
        lock(&self.health).verified
    }

    /// Rails `seconds_since_last_activity`: `None` when it never talked to the server or was distrusted.
    #[must_use]
    pub fn seconds_since_last_activity(&self) -> Option<f64> {
        lock(&self.health)
            .last_activity
            .map(|at| at.elapsed().as_secs_f64())
    }

    /// Rails `instance_variable_set(:@last_activity, now - ago)`: pretend the last statement ran `ago` ago.
    pub fn set_last_activity_ago(&self, ago: Duration) {
        lock(&self.health).last_activity = Instant::now().checked_sub(ago);
    }

    /// Before a statement (Rails `with_raw_connection`): a connection that is verified, or was used within
    /// the verify timeout, is trusted; otherwise it is checked first, and replaced when dead, because the
    /// statement cannot be retried safely.
    async fn ensure_trusted(&self, conn: &mut driver::Conn) -> Result<()> {
        let health = *lock(&self.health);
        let recent = health
            .last_activity
            .is_some_and(|at| at.elapsed() < VERIFY_TIMEOUT);
        if health.verified || recent || self.dialect == Dialect::Sqlite {
            return Ok(());
        }
        // A connection holding writes of an open transaction cannot be replaced, only run and hoped.
        if lock(&self.tx).dirty {
            return Ok(());
        }
        self.verify_locked(conn).await
    }

    /// Rails `connection.active?`: whether the server still answers on this connection. A
    /// connection the server closed (`pg_terminate_backend`) or that was [`disconnect`](Self::disconnect)ed
    /// is not active; asking does not reconnect it.
    #[boxed]
    pub async fn is_active(&self) -> bool {
        if self.disconnected.load(std::sync::atomic::Ordering::Acquire) {
            return false;
        }
        self.conn
            .lock()
            .await
            .fetch(plain("SELECT 1".to_owned()))
            .await
            .is_ok()
    }

    /// Rails `connection.disconnect!`: close the connection now. It is not active afterwards, until a
    /// statement or [`reconnect`](Self::reconnect) opens another one. An open transaction and what the
    /// session held (temporary tables, an in-memory SQLite database) go with it.
    #[boxed]
    #[allow(
        clippy::significant_drop_tightening,
        reason = "nobody else uses the connection until it is closed"
    )]
    pub async fn disconnect(&self) {
        let mut conn = self.conn.lock().await;
        self.disconnected
            .store(true, std::sync::atomic::Ordering::Release);
        *lock(&self.tx) = ConnTx::default();
        conn.close_now().await;
    }

    /// Rails `connection.reset!` on PostgreSQL: `ROLLBACK` (an open transaction is abandoned), then
    /// `DISCARD ALL`, which clears the session's settings (`SET geqo TO off`), prepared statements
    /// and temporary tables. SQLite has no session state; this is a no-op there.
    ///
    /// # Errors
    /// The connection is dead (`ConnectionLost`).
    #[boxed]
    pub async fn reset(&self) -> Result<()> {
        if self.dialect != Dialect::Postgres {
            return Ok(());
        }
        let mut conn = self.conn.lock().await;
        conn.fetch(plain("ROLLBACK".to_owned())).await?;
        conn.fetch(plain("DISCARD ALL".to_owned())).await?;
        for (name, rhs) in &self.home.inner.session_variables {
            conn.fetch(plain(format!(
                "SET {} TO {rhs}",
                crate::render::quote::setting(name)
            )))
            .await?;
        }
        drop(conn);
        Ok(())
    }

    /// Rails `connection.begin_transaction`: a transaction is begun, its `BEGIN` goes out with the first statement
    /// (or [`materialize_transactions`](Self::materialize_transactions)). One level; use savepoints on a
    /// [`Transaction`] for nesting.
    pub fn begin_transaction(&self) {
        *lock(&self.tx) = ConnTx {
            open: true,
            ..ConnTx::default()
        };
        *lock(&self.events) = Some(Arc::new(TxEvents::new(self.hooks.clone())));
    }

    /// Rails `connection.transaction_open?`: a transaction is begun here, sent to the server or not.
    #[must_use]
    pub fn transaction_open(&self) -> bool {
        lock(&self.tx).open
    }

    /// This connection as a handle for the caller's own statements (Rails
    /// `connection.raw_connection`): the `BEGIN` of an open transaction goes out first, and until the
    /// connection is given back a [`transaction`](Self::transaction) block on it sends its `BEGIN`
    /// at once. Other connections of the pool stay lazy.
    ///
    /// # Errors
    /// The connection is dead (`ConnectionLost`).
    pub async fn raw_connection(&self) -> Result<RawConnection<'_, Self>> {
        self.materialize_transactions().await?;
        self.eager_transactions.store(true, Ordering::Relaxed);
        Ok(RawConnection { on: self })
    }

    /// Rails `connection.materialize_transactions`: send the `BEGIN` a lazy transaction has not sent yet.
    ///
    /// # Errors
    /// The connection is dead (`ConnectionLost`).
    pub async fn materialize_transactions(&self) -> Result<()> {
        let mut conn = self.conn.lock().await;
        self.revive(&mut conn).await?;
        self.materialize(&mut conn).await
    }

    #[allow(clippy::significant_drop_in_scrutinee, reason = "guard spans the body")]
    async fn materialize(&self, conn: &mut driver::Conn) -> Result<()> {
        let pending = {
            let t = lock(&self.tx);
            t.open && !t.materialized
        };
        if pending {
            self.control(conn, "BEGIN").await?;
            lock(&self.tx).materialized = true;
            if let Some(events) = lock(&self.events).clone() {
                events.statement("MATERIALIZE");
            }
        }
        Ok(())
    }

    /// Send `sql`, which begins or ends this connection's transaction, and report it.
    async fn control(&self, conn: &mut driver::Conn, sql: &str) -> Result<()> {
        let traced = self.hooks.start_control(sql, self.dialect);
        let sent = conn.execute(plain(sql.to_owned())).await.map(drop);
        instrument::finished(traced, sent)
    }

    /// Rails `raw_transaction_open?`: whether the server has a transaction open on this connection, whatever the
    /// connection thinks.
    #[boxed]
    pub async fn raw_transaction_open(&self) -> bool {
        let mut conn = self.conn.lock().await;
        if self.disconnected.load(std::sync::atomic::Ordering::Acquire) {
            return false;
        }
        let open = match self.dialect {
            // `SAVEPOINT` is only allowed inside a transaction block; the server says which it is.
            Dialect::Postgres => {
                if conn
                    .execute(plain("SAVEPOINT loco_raw_tx_probe".to_owned()))
                    .await
                    .is_ok()
                {
                    conn.execute(plain("RELEASE SAVEPOINT loco_raw_tx_probe".to_owned()))
                        .await
                        .ok();
                    true
                } else {
                    false
                }
            }
            Dialect::Sqlite => {
                // `BEGIN` inside a transaction fails: that is how SQLite says one is open.
                match conn.execute(plain("BEGIN".to_owned())).await {
                    Ok(_) => {
                        conn.execute(plain("ROLLBACK".to_owned())).await.ok();
                        false
                    }
                    Err(_) => true,
                }
            }
        };
        drop(conn);
        open
    }

    /// Rails `commit_transaction`: end the transaction with `COMMIT` (nothing is sent when it never materialized).
    pub async fn commit_transaction(&self) -> Result<()> {
        self.end_transaction("COMMIT").await
    }

    /// Rails `rollback_transaction`.
    pub async fn rollback_transaction(&self) -> Result<()> {
        self.end_transaction("ROLLBACK").await
    }

    async fn end_transaction(&self, verb: &str) -> Result<()> {
        let mut conn = self.conn.lock().await;
        let t = std::mem::take(&mut *lock(&self.tx));
        let events = lock(&self.events).take();
        let sent = if t.materialized {
            Some(self.control(&mut conn, verb).await)
        } else {
            None
        };
        drop(conn);
        if let Some(sent) = sent {
            if let Some(events) = events {
                events.close(
                    0,
                    match (&sent, verb) {
                        (Err(_), _) => TransactionOutcome::Incomplete,
                        (Ok(()), "COMMIT") => TransactionOutcome::Commit,
                        (Ok(()), _) => TransactionOutcome::Rollback,
                    },
                );
            }
            sent?;
        }
        Ok(())
    }

    /// Rails `connection.transaction { .. }` on a held connection. The block runs in a transaction that commits on
    /// `Ok` and rolls back on `Err`. A connection the server closed before the block wrote anything is replaced
    /// and the block runs again; one closed after a write fails the block (`ConnectionLost`), is not retried, and
    /// reconnects on its next use.
    ///
    /// # Errors
    /// What the block returns, or `ConnectionLost`.
    pub async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Self) -> Result<T> + Clone,
    {
        let mut retried = false;
        loop {
            self.begin_transaction();
            let begun = if self.eager_transactions.load(Ordering::Relaxed) {
                self.materialize_transactions().await
            } else {
                Ok(())
            };
            let out = match begun {
                Ok(()) => f.clone()(self).await,
                Err(e) => Err(e),
            };
            match out {
                Err(Error::ConnectionLost { .. }) => {
                    let dirty = lock(&self.tx).dirty;
                    if !dirty && !retried {
                        retried = true;
                        self.reconnect().await?;
                        continue;
                    }
                    *lock(&self.tx) = ConnTx::default();
                    self.disconnected
                        .store(true, std::sync::atomic::Ordering::Release);
                    return Err(Error::ConnectionLost {
                        phase: crate::error::Phase::InTransaction,
                    });
                }
                Err(e) => {
                    self.rollback_transaction().await.ok();
                    if matches!(e, Error::PreparedStatementCacheExpired(_)) {
                        // The server's plan went stale under the statements: forget them all.
                        self.home.clear_statement_cache().await;
                    }
                    return Err(e);
                }
                Ok(v) => {
                    self.commit_transaction().await?;
                    return Ok(v);
                }
            }
        }
    }

    /// Open a disconnected SQLite connection again, in the slot it had: the pool may hold only this one. It stays
    /// disconnected when that fails.
    #[cfg(feature = "sqlite")]
    async fn reopen_sqlite(&self, conn: &mut driver::Conn) -> Result<()> {
        conn.reopen_sqlite().await.transpose()?;
        self.disconnected
            .store(false, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    /// A statement after [`disconnect`](Self::disconnect) opens a new connection first (Rails reconnects
    /// to execute statements when disconnected).
    async fn revive(&self, conn: &mut driver::Conn) -> Result<()> {
        if !self.disconnected.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(());
        }
        #[cfg(feature = "sqlite")]
        if self.dialect == Dialect::Sqlite {
            // A failed connect is tried once more (Rails `connection_retries`). On PostgreSQL the pool tries until
            // the checkout times out.
            if self.reopen_sqlite(conn).await.is_err() {
                self.reopen_sqlite(conn).await?;
            }
            return Ok(());
        }
        let fresh = {
            let _wait = Waiting::enter(&self.home.inner.waiting);
            self.home.pool_of(self.replica).acquire().await?
        };
        *conn = fresh;
        self.disconnected
            .store(false, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    /// Rails `connection.session_auth = user`: `SET SESSION AUTHORIZATION`, so the connection acts as
    /// `user` (`None` is `DEFAULT`, the role it logged in with). PostgreSQL only; SQLite has
    /// no roles, and nothing happens there.
    ///
    /// # Errors
    /// The role does not exist or the login role may not become it.
    #[boxed]
    pub async fn set_session_auth(&self, user: Option<&str>) -> Result<()> {
        if self.dialect != Dialect::Postgres {
            return Ok(());
        }
        let target = user.map_or_else(|| "DEFAULT".to_owned(), crate::render::ddl::quote);
        self.conn
            .lock()
            .await
            .fetch(plain(format!("SET SESSION AUTHORIZATION {target}")))
            .await?;
        Ok(())
    }

    /// Rails `connection.reconnect!`: close the connection, live or dead, and take a fresh one
    /// from the same pool in its place.
    ///
    /// # Errors
    /// The new connection could not be taken (`PoolTimeout`, `ConnectionLost`).
    #[boxed]
    pub async fn reconnect(&self) -> Result<()> {
        self.reconnect_with(false).await
    }

    /// Rails `reconnect!(restore_transactions: true)`: a new connection, with the open transaction begun again on it
    /// (sent at once when it had been sent, still lazy when it had not).
    ///
    /// # Errors
    /// The new connection could not be taken (`PoolTimeout`, `ConnectionLost`).
    #[boxed]
    pub async fn reconnect_restoring_transactions(&self) -> Result<()> {
        self.reconnect_with(true).await
    }

    async fn reconnect_with(&self, restore: bool) -> Result<()> {
        let mut conn = self.conn.lock().await;
        let was = std::mem::take(&mut *lock(&self.tx));
        // The old transaction's event ends as a restart and the restored one begins a new event.
        let old_events = lock(&self.events).take();
        let restoring = restore && was.open;
        if restoring
            && was.materialized
            && let Some(old) = &old_events
        {
            old.close(0, TransactionOutcome::Restart);
        }
        if restoring {
            *lock(&self.events) = Some(Arc::new(TxEvents::new(self.hooks.clone())));
        }
        let was_disconnected = self.disconnected.load(std::sync::atomic::Ordering::Acquire);
        if self.dialect == Dialect::Sqlite && !was_disconnected {
            self.reset_sqlite_transaction(&mut conn, was, restore).await;
            return Ok(());
        }
        #[cfg(feature = "sqlite")]
        if self.dialect == Dialect::Sqlite {
            return self.reopen_sqlite(&mut conn).await;
        }
        conn.discard();
        let fresh = {
            let _wait = Waiting::enter(&self.home.inner.waiting);
            let pool = self.home.pool_of(self.replica);
            // One attempt (Rails `reconnect!` raises what `configure_connection` raised).
            pool.acquire_once().await?
        };
        *conn = fresh;
        self.disconnected
            .store(false, std::sync::atomic::Ordering::Release);
        if restore && was.open {
            self.restore_transaction(&mut conn, was).await?;
        }
        drop(conn);
        Ok(())
    }

    /// `reconnect!` on a SQLite connection that is still open: a file handle nothing kills under the pool (which may
    /// hold only this one, so there is no second to swap in). Its transaction is what is reset.
    async fn reset_sqlite_transaction(&self, conn: &mut driver::Conn, was: ConnTx, restore: bool) {
        if was.materialized && !restore {
            conn.execute(plain("ROLLBACK".to_owned())).await.ok();
        } else if restore {
            *lock(&self.tx) = was;
            if was.materialized
                && let Some(events) = lock(&self.events).clone()
            {
                events.statement("MATERIALIZE");
            }
        }
        self.disconnected
            .store(false, std::sync::atomic::Ordering::Release);
    }

    /// `reconnect!(restore_transactions: true)` on a new connection: the open transaction begun again (sent at once
    /// when it had been sent, still lazy when it had not).
    async fn restore_transaction(&self, conn: &mut driver::Conn, was: ConnTx) -> Result<()> {
        *lock(&self.tx) = ConnTx {
            open: true,
            ..ConnTx::default()
        };
        if was.materialized {
            self.materialize(conn).await?;
        }
        Ok(())
    }

    /// Retire the connection: it is closed when dropped instead of returning to the pool
    /// (Rails `pool.recycle!` with `retire_old_connections`).
    #[boxed]
    pub async fn retire(&self) {
        self.conn.lock().await.retire(None);
    }

    pub(crate) async fn cancel_key(&self) -> Option<i64> {
        self.conn.lock().await.cancel_key().await
    }

    /// `retire` for a `Drop`; a connection still locked is left to the pool.
    pub(crate) fn cancel_now(&self, key: Option<i64>) {
        if let Ok(mut conn) = self.conn.try_lock() {
            conn.retire(key);
        }
    }
}

impl sealed::Sealed for Connection {}
impl Executor for Connection {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> erased::Slotted {
        erased::Slotted::of(Self(Arc::clone(&self.0)))
    }
    fn __bare_conn(&self) -> bool {
        !self.tx.lock().unwrap_or_else(PoisonError::into_inner).open
    }
    fn dialect(&self) -> Dialect {
        self.dialect
    }
    fn now(&self) -> Timestamp {
        truncate_micros(self.clock.now())
    }
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        Some(&self.hooks)
    }
    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            self.revive(&mut conn).await?;
            self.ensure_trusted(&mut conn).await?;
            self.materialize(&mut conn).await?;
            self.hooks.report(&statement.reports)?;
            self.hooks.tag(&mut statement, self.context.as_deref());
            let traced = self.hooks.start(&statement, self.dialect);
            let flight = InFlight::new(self);
            let result = conn.fetch(statement).await;
            let out = instrument::fetched(traced, result.map_err(|e| e.in_pool(self.pool_id())));
            drop(conn);
            flight.finish(&out);
            out
        }
    }
    fn __execute(&self, mut statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            let mut conn = self.conn.lock().await;
            self.revive(&mut conn).await?;
            self.ensure_trusted(&mut conn).await?;
            self.materialize(&mut conn).await?;
            {
                let mut t = lock(&self.tx);
                t.dirty = t.dirty || t.open;
            }
            self.hooks.report(&statement.reports)?;
            self.hooks.tag(&mut statement, self.context.as_deref());
            let traced = self.hooks.start(&statement, self.dialect);
            let flight = InFlight::new(self);
            let result = conn.execute(statement).await;
            let out = instrument::executed(traced, result.map_err(|e| e.in_pool(self.pool_id())));
            drop(conn);
            flight.finish(&out);
            out
        }
    }
}
impl Primary for Connection {}

/// Send what savepoints that were dropped unfinished queued; the first failure stops it.
async fn send_queued(
    tx: &mut driver::Tx,
    open: &TxOpen,
    dialect: Dialect,
    queued: Vec<String>,
) -> Result<()> {
    for sql in queued {
        let statement = plain(sql);
        let traced = open.hooks.start(&statement, dialect);
        instrument::executed(traced, tx.execute(statement).await)?;
    }
    Ok(())
}

/// Send the queued `touch_later` updates, once per record; the first failure stops it.
async fn send_later(
    tx: &mut driver::Tx,
    open: &TxOpen,
    dialect: Dialect,
    later: Vec<Later>,
) -> Result<()> {
    for entry in later {
        let mut statement = entry.statement;
        // Tagged like any statement: query logs and `default_timezone` apply.
        open.hooks.tag(&mut statement, open.context.as_deref());
        let traced = open.hooks.start(&statement, dialect);
        instrument::executed(traced, tx.execute(statement).await)?;
    }
    Ok(())
}

/// End the transaction: `COMMIT` when it began and nothing failed, else `ROLLBACK` (nothing when its `BEGIN` never
/// went out). Armed faults stand in for a `COMMIT` or `ROLLBACK` that raises.
async fn end_commit(
    mut tx: driver::Tx,
    open: &TxOpen,
    pool: &Db,
    sent: Result<()>,
    begun: bool,
) -> Result<()> {
    match sent {
        Ok(()) if begun => {
            let text = open.control_text("COMMIT");
            let faults = &pool.inner.tx_faults;
            let committed = if let Some(message) = faults.take(TxStep::Commit) {
                // A `COMMIT` that raises is followed by a `ROLLBACK`, which may raise too.
                if let Some(rolled) = faults.take(TxStep::Rollback) {
                    faults.fire(TxStep::Rollback, tx.slot_id());
                    tx.throw_away();
                    Err(Error::Configuration(rolled))
                } else {
                    tx.rollback().await.ok();
                    Err(Error::Configuration(message))
                }
            } else {
                open.close(tx, text, true).await
            };
            if committed.is_err()
                && let Some(p) = open
                    .hooks
                    .start_control(&open.control_text("ROLLBACK"), open.dialect)
            {
                // The driver rolled the failed commit back; the log sees that statement too
                // (Rails calls `rollback_db_transaction` after a `COMMIT` that raised).
                let _ = p.finished(&Ok(()));
            }
            committed
        }
        Ok(()) => tx.commit().await,
        Err(e) => {
            if begun {
                let text = open.control_text("ROLLBACK");
                if pool.inner.tx_faults.take(TxStep::Rollback).is_some() {
                    pool.inner.tx_faults.fire(TxStep::Rollback, tx.slot_id());
                    tx.throw_away();
                } else {
                    open.close(tx, text, false).await.ok();
                }
            }
            Err(e)
        }
    }
}

/// The `after_commit` callbacks of each row, in order. The first error is the error of the commit; the callbacks after
/// it do not run (Rails: the raise unwinds the chain). Then the error a rolled-back savepoint's callbacks left.
async fn after_commit_callbacks(
    deferred: Vec<Deferred>,
    pool: &Db,
    left: Option<Error>,
) -> Result<()> {
    for mut d in deferred {
        let after = d.take_after_in();
        let done = d.committed();
        let done = match (done, after) {
            (Ok(()), Some((op, f))) => f(op, pool).await,
            (done, _) => done,
        };
        if let Err(e) = done {
            if let Some(left) = left {
                pool.callback_failed(&left);
            }
            return Err(e);
        }
    }
    left.map_or(Ok(()), Err)
}

/// A statement on a held connection that has not finished: dropped before it does (a cancelled
/// future, Rails' non-`StandardError` interrupt), the connection is distrusted and checked before its
/// next statement.
struct InFlight<'a> {
    on: &'a Connection,
    armed: bool,
}

impl<'a> InFlight<'a> {
    const fn new(on: &'a Connection) -> Self {
        Self { on, armed: true }
    }

    /// The statement finished: a connection-level failure distrusts the connection, anything else
    /// (a query error) is a statement that talked to the server.
    fn finish<T>(mut self, out: &Result<T>) {
        self.armed = false;
        match out {
            Err(Error::ConnectionLost { .. }) => self.on.distrust(),
            _ => self.on.touched(),
        }
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.on.distrust();
        }
    }
}

/// The rows a delete call chain is deleting: `(table, key)`.
pub(crate) type DeletingRows = StdMutex<Vec<(&'static str, String)>>;

/// A `touch_later` waiting for the end of its transaction or savepoint.
struct Later {
    seq: u64,
    key: String,
    columns: Vec<&'static str>,
    /// A record queued it for itself.
    own: bool,
    statement: Statement,
}

pub(crate) struct TxCore {
    tx: Mutex<driver::Tx>,
    /// What a protected pinned transaction accepts; every statement passes it.
    guard: std::sync::OnceLock<Arc<statement_guard::StatementGuard>>,
    /// The pin whose transaction this is ([`Db::pinned`]).
    pin: std::sync::OnceLock<std::sync::Weak<pinned::Pin>>,
    /// The `BEGIN` text, the `SET LOCAL`s after it, the isolation level, lazy or eager.
    plan: BeginPlan,
    /// The open blocks and which of them sent their `SAVEPOINT`.
    blocks: StdMutex<Blocks>,
    /// SQL queued by savepoints that were dropped without being finished; it runs
    /// before the next statement.
    pending: StdMutex<Vec<String>>,
    /// `touch_later`: the `UPDATE`s queued by record, sent once just before the commit.
    later: StdMutex<Vec<Later>>,
    /// The updates taken back from the queue, each with the number of the taking: a savepoint that is rolled back
    /// puts back what it took and did not queue itself.
    later_taken: StdMutex<Vec<(u64, Later)>>,
    /// The rows with callbacks whose lock version a touch moved, each with its number from `later_seq`: the next touch
    /// of the row leaves it alone.
    locks_moved: StdMutex<Vec<(u64, String)>>,
    /// The sequence number the next queued touch takes; a savepoint remembers it when it opens.
    later_seq: AtomicU64,
    /// A test harness's transaction (Rails' non-joinable fixture transaction): a savepoint opened
    /// directly on it is a user-level transaction and flushes `touch_later`s when it ends.
    fixture: AtomicBool,
    /// `TxOptions::joinable`, for the transaction itself.
    joinable: bool,
    /// The level it was begun with, or the one the first block of a test's transaction named.
    isolation: StdMutex<Option<Isolation>>,
    /// The default level in force where it was begun: what a write in it may still find.
    default_isolation: Option<Isolation>,
    counter: AtomicU64,
    rollback_only: AtomicBool,
    /// A transaction-rollback error (deadlock, serialization failure) ended a statement on PostgreSQL: the
    /// transaction cannot go on (Rails `Transaction#invalidated?`).
    invalidated: AtomicBool,
    /// A statement failed with "cached plan must not change result type" (Rails `PreparedStatementCacheExpired`): when
    /// the outermost transaction rolls back, the connection's statement cache is cleared (`after_failure_actions`).
    cache_expired: AtomicBool,
    /// `Open` until the transaction ends; shared with every [`TransactionHandle`].
    state: Arc<AtomicU8>,
    deferred: StdMutex<Vec<Deferred>>,
    /// The first error an `after_rollback` callback of a rolled-back savepoint returned; the
    /// transaction's own end returns it (nothing else can: the savepoint's callbacks are gone).
    callback_error: StdMutex<Option<Error>>,
    /// The `(table, key)` rows a delete is working on (see [`Executor::__deleting`]).
    deleting: DeletingRows,
    /// The rows deleted so far (see [`Executor::__destroyed`]).
    destroyed: DeletingRows,
    events: TxEvents,
    clock: Arc<dyn Clock>,
    dialect: Dialect,
    open: TxOpen,
    /// The pool this transaction came from: an `after_commit_in` hook writes on it.
    pool: Db,
    /// Rails `Transaction#uuid`: made the first time it is asked for, then kept.
    uuid: std::sync::OnceLock<String>,
}

/// What every handle on one savepoint shares, and a [`Within`] of a write made in it keeps.
#[derive(Debug, Default)]
pub(crate) struct BlockState {
    /// `set_rollback_only` was called on it.
    rollback_only: AtomicBool,
    /// It was rolled back.
    undone: AtomicBool,
}

/// The transaction and the savepoints open around a write: rolling back any of them undoes it.
#[derive(Clone, Debug)]
pub(crate) struct Within {
    transaction: Option<TransactionHandle>,
    savepoints: Vec<Arc<BlockState>>,
}

impl Within {
    pub(crate) const fn none() -> Self {
        Self {
            transaction: None,
            savepoints: Vec::new(),
        }
    }

    /// What is open on `db` now.
    pub(crate) fn of<E: Executor>(db: &E) -> Self {
        db.__tx_ref()
            .map_or_else(Self::none, |at| at.core().within())
    }

    pub(crate) fn undone(&self) -> bool {
        (self.transaction.as_ref()).is_some_and(|t| t.state() == TransactionState::RolledBack)
            || (self.savepoints.iter()).any(|sp| sp.undone.load(Ordering::Relaxed))
    }
}

/// A nested block of a transaction (`Savepoint`), as far as the real SQL goes.
#[derive(Debug)]
struct Block {
    name: String,
    state: Arc<BlockState>,
    /// Opened while its parent had written nothing: it sends no `SAVEPOINT`; if it rolls
    /// back after the parent began, the parent restarts instead (Rails
    /// `RestartParentTransaction`).
    restart: bool,
    /// The `SAVEPOINT` went out.
    sent: bool,
    /// A write ran in it, or in a block that committed inside it.
    dirty: bool,
}

#[derive(Debug, Default)]
struct Blocks {
    /// A write ran in the transaction itself, or in a block that committed inside it.
    root_dirty: bool,
    stack: Vec<Block>,
}

impl Blocks {
    /// Mark the innermost open block, or the transaction, written.
    fn dirty_top(&mut self) {
        match self.stack.last_mut() {
            Some(block) => block.dirty = true,
            None => self.root_dirty = true,
        }
    }
}

/// When a block sends its `SAVEPOINT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// At once.
    Now,
    /// Before the first statement inside it.
    Lazily,
    /// As `Lazily` in a lazy transaction, else at once. A block opened before its parent sent anything sends none, and
    /// restarts the parent instead.
    OrRestarts,
}

/// What undoing a block takes: nothing, a `ROLLBACK TO` its savepoint, or a restart of
/// the transaction.
enum Undo {
    Nothing,
    To(String),
    Restart,
}

/// A savepoint's name as SQL: one that is a keyword (`order`) is quoted.
fn savepoint_sql(name: &str) -> std::borrow::Cow<'_, str> {
    if name.starts_with("loco_sp_") {
        name.into()
    } else {
        crate::render::quote::bare_column(name).into()
    }
}

/// Whether a statement writes: `INSERT`, `UPDATE`, `DELETE`, `REPLACE`, `MERGE`, also behind
/// leading comments and as the body of a `WITH ..` (CTE) statement. A restartable parent may
/// have run reads only, and a handle with a default isolation level wraps writes in a
/// transaction.
pub(crate) fn writes(sql: &str) -> bool {
    // The texts written here start with the word itself.
    match sql.as_bytes() {
        [b'S', b'E', b'L', b'E', b'C', b'T', b' ', ..] => return false,
        [b'I', b'N', b'S', b'E', b'R', b'T', b' ', ..]
        | [b'U', b'P', b'D', b'A', b'T', b'E', b' ', ..]
        | [b'D', b'E', b'L', b'E', b'T', b'E', b' ', ..] => return true,
        _ => {}
    }
    let is_write = |word: &str| {
        ["INSERT", "UPDATE", "DELETE", "REPLACE", "MERGE"]
            .iter()
            .any(|k| word.eq_ignore_ascii_case(k))
    };
    // The databases do not agree where a comment in a comment ends.
    [Dialect::Postgres, Dialect::Sqlite]
        .into_iter()
        .any(|dialect| {
            let mut words = crate::render::lex::after_comments(sql, dialect)
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .filter(|w| !w.is_empty());
            match words.next() {
                Some(first) if first.eq_ignore_ascii_case("WITH") => words.any(is_write),
                Some(first) => is_write(first),
                None => false,
            }
        })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod savepoint_view_tests {
    /// A savepoint's view shares its rollback-only flag: set on the view, the block rolls back.
    #[tokio::test]
    async fn a_view_marks_its_savepoint_rollback_only() {
        let db = super::Db::connect("sqlite::memory:").await.unwrap();
        let tx = db.begin().await.unwrap();
        let sp = tx.savepoint("sp_view").await.unwrap();
        sp.view().set_rollback_only();
        assert!(matches!(sp.commit().await, Err(super::Error::RolledBack)));
    }
}

#[cfg(test)]
mod classifier_tests {
    use super::writes;

    #[test]
    fn a_missing_database_is_named_unless_it_is_postgres() {
        use crate::error::{ConnectFailure, ConnectReason, Error};
        let failed = |database: &str| {
            let failure = ConnectFailure {
                reason: ConnectReason::UnknownDatabase,
                host: "db".to_owned(),
                port: 5432,
                database: database.to_owned(),
                message: "no such database".to_owned(),
            };
            let error = Error::ConnectionNotEstablished(Box::new(failure));
            super::connect_error(error, &format!("postgres://db/{database}"))
        };
        assert!(matches!(failed("app"), Error::NoDatabase { name, .. } if name == "app"));
        let postgres = failed("postgres");
        assert!(matches!(postgres, Error::ConnectionNotEstablished(_)));
    }

    #[test]
    fn what_writes() {
        for sql in [
            "INSERT INTO t VALUES (1)",
            "  update t set a = 1",
            "DELETE FROM t",
            "REPLACE INTO t VALUES (1)",
            "MERGE INTO t USING s ON t.id = s.id WHEN MATCHED THEN DELETE",
            "-- note\nINSERT INTO t VALUES (1)",
            "/* hint */ /* more */ UPDATE t SET a = 1",
            "-- a\n-- b\n  /* c */ delete from t",
            "WITH moved AS (DELETE FROM t RETURNING *) SELECT * FROM moved",
            "with x as (select 1) insert into t select * from x",
            "WITH x AS (SELECT 1) UPDATE t SET a = 1",
        ] {
            assert!(writes(sql), "{sql}");
        }
        for sql in [
            "SELECT * FROM t",
            "-- INSERT\nSELECT 1",
            "/* DELETE */ SELECT 1",
            "WITH x AS (SELECT 1) SELECT * FROM x",
            "SAVEPOINT s",
            "SET LOCAL lock_timeout = '1s'",
            "",
            "-- only a comment",
        ] {
            assert!(!writes(sql), "{sql}");
        }
    }
}

/// Reports the transaction's end: the `COMMIT` or `ROLLBACK` the driver sends, or
/// the `ROLLBACK` it sends when an open transaction is dropped. Nothing is reported
/// for a transaction whose `BEGIN` was never sent.
struct TxOpen {
    hooks: Arc<Hooks>,
    context: Option<Arc<crate::query_logs::ContextSlot>>,
    dialect: Dialect,
    /// Its savepoint, when it was begun on a pinned `Db`.
    under: Option<u64>,
    open: AtomicBool,
}

impl TxOpen {
    /// `COMMIT` or `ROLLBACK` with the query-log comment, as Rails tags every statement of a
    /// transaction.
    fn control_text(&self, sql: &'static str) -> ControlText {
        self.tagged(pinned::control(sql, self.under))
    }

    /// `sql`, a statement without values, with the query-log comment when logs are on.
    fn tagged(&self, sql: ControlText) -> ControlText {
        if !self.hooks.query_logs_on() {
            return sql;
        }
        let mut statement = plain(sql.into_owned());
        self.hooks.tag(&mut statement, self.context.as_deref());
        String::from(statement.sql).into()
    }

    /// Send `sql`, the `COMMIT` (or the `ROLLBACK`) that ends `tx`, and report it.
    async fn close(&self, tx: driver::Tx, sql: ControlText, commit: bool) -> Result<()> {
        self.open.store(false, Ordering::Relaxed);
        let traced = self.hooks.start_control(&sql, self.dialect);
        let out = if commit {
            once(tx.commit_with(sql)).await
        } else {
            once(tx.rollback_with(sql)).await
        };
        instrument::finished(traced, out)
    }
}

impl Drop for TxOpen {
    fn drop(&mut self) {
        // A savepoint's `ROLLBACK TO` is reported when it is sent.
        if self.open.load(Ordering::Relaxed)
            && self.under.is_none()
            && let Some(p) = self.hooks.start_control("ROLLBACK", self.dialect)
        {
            let _ = p.finished(&Ok(()));
        }
    }
}

impl Drop for TxCore {
    /// A transaction dropped open (a panic, a cancelled future, a guard nobody ended) rolls back, and
    /// what was queued for a rollback runs after the `ROLLBACK`, as Rails does when an exception or a
    /// killed thread unwinds the block.
    fn drop(&mut self) {
        let open = self
            .state
            .compare_exchange(0, 2, Ordering::Relaxed, Ordering::Relaxed);
        if open.is_err() {
            return;
        }
        // A test harness's transaction is not one the app opened. With nothing queued the driver
        // rolls back when `tx` drops.
        if *self.fixture.get_mut()
            || (lock(&self.deferred).is_empty() && lock(&self.callback_error).is_none())
        {
            return;
        }
        let tx = std::mem::replace(self.tx.get_mut(), driver::Tx::Gone);
        carry::abandoned(tx, self.undone());
    }
}

impl TxCore {
    fn queue_later(
        &self,
        key: String,
        columns: Vec<&'static str>,
        own: bool,
        statement: Statement,
    ) {
        let mut later = lock(&self.later);
        // Rails ORs the attributes of repeated `touch_later`s: a touch that names nothing new is
        // already covered, any other adds its own `UPDATE` (the same stamps, one more column).
        let covered = later
            .iter()
            .any(|queued| queued.key == key && columns.iter().all(|c| queued.columns.contains(c)));
        if !covered {
            let seq = self.later_seq.fetch_add(1, Ordering::Relaxed);
            later.push(Later {
                seq,
                key,
                columns,
                own,
                statement,
            });
        }
    }

    /// Take the waiting updates of `key`: a savepoint that is rolled back puts them back, unless they are taken
    /// `for_good` (a record's `touch`) and the record had queued them itself.
    fn take_later(&self, key: &str, for_good: bool) -> Option<Vec<&'static str>> {
        let taken: Vec<_> = {
            let mut later = lock(&self.later);
            let (taken, kept) = std::mem::take(&mut *later)
                .into_iter()
                .partition(|queued| queued.key == key);
            *later = kept;
            taken
        };
        if taken.is_empty() {
            return None;
        }
        let mut columns: Vec<&'static str> = Vec::new();
        for c in taken.iter().flat_map(|queued| &queued.columns) {
            if !columns.contains(c) {
                columns.push(c);
            }
        }
        let at = self.later_seq.fetch_add(1, Ordering::Relaxed);
        let back = taken.into_iter().filter(|queued| !(for_good && queued.own));
        lock(&self.later_taken).extend(back.map(|queued| (at, queued)));
        Some(columns)
    }

    /// See [`Executor::__lock_moved`].
    fn lock_moved(&self, key: &str, note: bool) -> bool {
        let mut moved = lock(&self.locks_moved);
        let before = moved.iter().any(|(_, row)| row == key);
        if note && !before {
            let seq = self.later_seq.fetch_add(1, Ordering::Relaxed);
            moved.push((seq, key.to_owned()));
        }
        before
    }

    /// Send what a savepoint's block queued with `touch_later`, once the block ends well.
    async fn flush_later(&self, from: u64) -> Result<()> {
        lock(&self.locks_moved).retain(|(seq, _)| *seq < from);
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

    /// Drop what a rolled-back savepoint's block queued, and queue again what it took.
    fn drop_later(&self, from: u64) {
        lock(&self.locks_moved).retain(|(seq, _)| *seq < from);
        let (back, taken): (Vec<_>, Vec<_>) = std::mem::take(&mut *lock(&self.later_taken))
            .into_iter()
            .partition(|(at, _)| *at >= from);
        *lock(&self.later_taken) = taken;
        let mut later = lock(&self.later);
        later.extend(back.into_iter().map(|(_, queued)| queued));
        later.retain(|queued| queued.seq < from);
        later.sort_by_key(|queued| queued.seq);
    }

    /// Run the SQL queued by abandoned savepoints. An entry leaves the queue only
    /// after it has run, so a cancelled or failed call loses none.
    async fn run_pending(&self, tx: &mut driver::Tx) -> Result<()> {
        loop {
            let next = lock(&self.pending).first().cloned();
            let Some(sql) = next else {
                return Ok(());
            };
            // Boxed, as below: these rare statements keep the driver's execute out of the
            // layout of every read's future (see `load::erased`).
            Box::pin(self.traced_execute(tx, plain(sql))).await?;
            let mut pending = lock(&self.pending);
            if !pending.is_empty() {
                pending.remove(0);
            }
        }
    }

    /// A transaction-control statement of ours (`SAVEPOINT`, `ROLLBACK TO`, `BEGIN`), with the
    /// query-log comment when logs are on.
    fn control(&self, sql: String) -> Statement {
        let mut statement = plain(sql);
        self.open
            .hooks
            .tag(&mut statement, self.open.context.as_deref());
        statement
    }

    /// [`end_committing`](Self::end_committing), boxed in one place, so compiled in one.
    #[inline(never)]
    fn committed(self: Arc<Self>, sent: Result<()>, begun: bool) -> BoxFuture<'static> {
        Box::pin(self.end_committing(sent, begun))
    }

    /// [`end_rolling_back`](Self::end_rolling_back), as [`committed`](Self::committed).
    #[inline(never)]
    fn rolled_back(self: Arc<Self>, quiet: bool) -> BoxFuture<'static> {
        Box::pin(self.end_rolling_back(quiet))
    }

    /// The `COMMIT` (or the `ROLLBACK`, when what came before it failed) and the callbacks after it.
    async fn end_committing(self: Arc<Self>, sent: Result<()>, begun: bool) -> Result<()> {
        let tx = std::mem::replace(&mut *self.tx.lock().await, driver::Tx::Gone);
        // Out of `core` before the `COMMIT` goes: its drop would run the rollback callbacks of a
        // transaction that may have committed.
        let mut deferred = if sent.is_ok() {
            std::mem::take(&mut *lock(&self.deferred))
        } else {
            Vec::new()
        };
        let outcome = end_commit(tx, &self.open, &self.pool, sent, begun).await;
        self.state
            .store(if outcome.is_ok() { 1 } else { 2 }, Ordering::Relaxed);
        self.events.close(
            0,
            if outcome.is_ok() {
                TransactionOutcome::Commit
            } else {
                TransactionOutcome::Incomplete
            },
        );
        let left = lock(&self.callback_error).take();
        deferred.append(&mut lock(&self.deferred));
        if outcome.is_ok() && self.pool.protection().is_some() {
            // Nothing is ever committed in a protected session. A job goes to its queue, which
            // knows what to do with it there.
            deferred.retain(|d| d.enqueue);
        }
        match outcome {
            Ok(()) => after_commit_callbacks(Deferred::dedupe(deferred), &self.pool, left).await,
            // Nobody knows whether it committed: neither kind of callback would be right (Rails
            // `commit_transaction`: `rescue ConnectionFailed` invalidates the transaction and runs none).
            Err(error) if error.outcome_unknown() => {
                if let Some(left) = left {
                    self.pool.callback_failed(&left);
                }
                Err(error)
            }
            Err(error) => {
                if let Err(e) = carry::Undone::new(deferred, left, self.pool.clone()).run() {
                    self.pool.callback_failed(&e);
                }
                Err(error)
            }
        }
    }

    /// The `ROLLBACK` and the callbacks after it. `quiet`: nobody reads the result, report a
    /// callback's error.
    async fn end_rolling_back(self: Arc<Self>, quiet: bool) -> Result<()> {
        let mut tx = std::mem::replace(&mut *self.tx.lock().await, driver::Tx::Gone);
        self.state.store(2, Ordering::Relaxed);
        let undone = self.undone();
        if !tx.is_pending() {
            for sql in &self.plan.teardown {
                tx.execute(plain(sql.clone())).await.ok();
            }
        }
        let faults = &self.pool.inner.tx_faults;
        let outcome = if tx.is_pending() {
            tx.rollback().await
        } else {
            let text = self.open.control_text("ROLLBACK");
            if let Some(message) = faults.take(TxStep::Rollback) {
                faults.fire(TxStep::Rollback, tx.slot_id());
                tx.throw_away();
                Err(Error::Configuration(message))
            } else {
                self.open.close(tx, text, false).await
            }
        };
        self.events.close(
            0,
            if outcome.is_ok() {
                TransactionOutcome::Rollback
            } else {
                TransactionOutcome::Incomplete
            },
        );
        let called = undone.run();
        if let Err(e) = &called
            && (quiet || outcome.is_err())
        {
            self.pool.callback_failed(e);
        }
        outcome?;
        called
    }

    /// Run the `before_commit` callbacks, once per row, up to the first error. They leave the queue
    /// first: if one panics, the rollback callbacks beside them still run.
    fn before_committing(&self) -> Result<()> {
        let hooks: Vec<_> = {
            let mut queue = lock(&self.deferred);
            *queue = Deferred::dedupe(std::mem::take(&mut *queue));
            queue
                .iter_mut()
                .filter_map(|d| d.before_commit.take().map(|f| (d.op, f)))
                .collect()
        };
        hooks.into_iter().try_for_each(|(op, f)| f(op))
    }

    /// Take what the transaction owes when it is undone.
    fn undone(&self) -> carry::Undone {
        let queue = std::mem::take(&mut *lock(&self.deferred));
        let left = lock(&self.callback_error).take();
        carry::Undone::new(queue, left, self.pool.clone())
    }

    async fn traced_execute(&self, tx: &mut driver::Tx, statement: Statement) -> Result<u64> {
        let traced = self
            .open
            .hooks
            .start(&statement, self.dialect)
            .map(|p| p.in_transaction(self.events.current()));
        let result = tx.execute(statement).await;
        instrument::executed(traced, result.map_err(|e| self.named(e)))
    }

    async fn fetch(&self, mut statement: Statement) -> Result<Vec<Row>> {
        self.pool.refuses(&statement)?;
        let mut tx = self.tx.lock().await;
        self.open.hooks.report(&statement.reports)?;
        self.run_pending(&mut tx).await?;
        once(self.materialize(&mut tx)).await?;
        if let Some(guard) = self.guard.get() {
            Box::pin(guard.before(&mut tx, &statement)).await?;
        }
        self.note_write(&statement.sql)?;
        self.events.statement(&statement.sql);
        self.open
            .hooks
            .tag(&mut statement, self.open.context.as_deref());
        let traced = self
            .open
            .hooks
            .start(&statement, self.dialect)
            .map(|p| p.in_transaction(self.events.current()));
        let mut result = tx.fetch(statement).await;
        if let Some(guard) = self.guard.get() {
            result = Box::pin(guard.after(&mut tx, result)).await;
        }
        drop(tx);
        if matches!(result, Err(Error::PreparedStatementCacheExpired(_))) {
            self.cache_expired.store(true, Ordering::Relaxed);
            self.pool.inner.hooks.clear_prepared();
        }
        instrument::fetched(traced, result.map_err(|e| self.named(e)))
    }

    /// `error` with the pool this transaction runs on.
    fn named(&self, error: Error) -> Error {
        error.in_pool(self.open.hooks.pool())
    }

    async fn execute(&self, statement: Statement) -> Result<u64> {
        once(self.execute_from(statement, false)).await
    }

    /// `ours` for the end of a savepoint: the guard judges what others send, and refuses that.
    async fn execute_from(&self, mut statement: Statement, ours: bool) -> Result<u64> {
        if !ours {
            self.pool.refuses(&statement)?;
        }
        let mut tx = self.tx.lock().await;
        self.open.hooks.report(&statement.reports)?;
        self.run_pending(&mut tx).await?;
        once(self.materialize(&mut tx)).await?;
        if !ours && let Some(guard) = self.guard.get() {
            Box::pin(guard.before(&mut tx, &statement)).await?;
        }
        self.note_write(&statement.sql)?;
        self.events.statement(&statement.sql);
        self.open
            .hooks
            .tag(&mut statement, self.open.context.as_deref());
        let result = self.traced_execute(&mut tx, statement).await;
        let result = match self.guard.get() {
            Some(guard) => Box::pin(guard.after(&mut tx, result)).await,
            None => result,
        };
        drop(tx);
        result
    }

    async fn begin_savepoint(self: &Arc<Self>, depth: u32) -> Result<Savepoint<'static>> {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        self.open_block(format!("loco_sp_{n}"), Opens::Now, depth, true)
            .await
    }

    /// The savepoint of one write (Rails `save`): it is sent before the first statement of the write, so a write that
    /// sends nothing sends no savepoint either.
    async fn write_block(self: &Arc<Self>, depth: u32) -> Result<Savepoint<'static>> {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        self.open_block(format!("loco_sp_{n}"), Opens::Lazily, depth, true)
            .await
    }

    /// A savepoint under a name the caller chose. The name is a plain identifier, and it stays out of the `loco_sp_` names the blocks use.
    async fn begin_named(
        self: &Arc<Self>,
        name: &'static str,
        depth: u32,
    ) -> Result<Savepoint<'_>> {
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
        self.open_block(name.to_owned(), Opens::Now, depth, true)
            .await
    }

    /// Send what has not gone out: the `BEGIN` and its `SET LOCAL`s, then the `SAVEPOINT` of
    /// every open block that needs one, outermost first.
    async fn materialize(&self, tx: &mut driver::Tx) -> Result<()> {
        if tx.is_pending() {
            // The `BEGIN` carries the query-log comment, as Rails comments it.
            let begin = self.open.tagged(self.plan.sql.clone());
            let traced = self.open.hooks.start_control(&begin, self.dialect);
            instrument::opened(traced, once(tx.materialize(begin)).await)?;
            if let Some(message) = self.pool.inner.tx_faults.take(TxStep::Begin) {
                self.pool.inner.tx_faults.fire(TxStep::Begin, tx.slot_id());
                tx.throw_away();
                return Err(Error::Configuration(message));
            }
            self.open.open.store(true, Ordering::Relaxed);
            for sql in &self.plan.setup {
                Box::pin(self.traced_execute(tx, plain(sql.clone()))).await?;
            }
        }
        loop {
            let next = lock(&self.blocks)
                .stack
                .iter()
                .find(|b| !b.restart && !b.sent)
                .map(|b| b.name.clone());
            let Some(name) = next else {
                return Ok(());
            };
            Box::pin(self.traced_execute(
                tx,
                self.control(format!("SAVEPOINT {}", savepoint_sql(&name))),
            ))
            .await?;
            if let Some(block) = lock(&self.blocks).stack.iter_mut().find(|b| b.name == name) {
                block.sent = true;
            }
        }
    }

    /// Send the `BEGIN` and every `SAVEPOINT` now (`materialize_transactions`).
    async fn send_pending(&self) -> Result<()> {
        let mut tx = self.tx.lock().await;
        self.run_pending(&mut tx).await?;
        once(self.materialize(&mut tx)).await
    }

    fn note_write(&self, sql: &str) -> Result<()> {
        if writes(sql) {
            self.same_default()?;
            lock(&self.blocks).dirty_top();
        }
        Ok(())
    }

    /// Open a block. A guard (`explicit`) sends its `SAVEPOINT` at once; a block closure
    /// sends it with its first statement, and none at all when its parent has written
    /// nothing (it restarts the parent if it rolls back).
    async fn open_block(
        self: &Arc<Self>,
        name: String,
        opens: Opens,
        depth: u32,
        joinable: bool,
    ) -> Result<Savepoint<'static>> {
        let state = Arc::<BlockState>::default();
        {
            let mut blocks = lock(&self.blocks);
            let parent_dirty = blocks.stack.last().map_or(blocks.root_dirty, |b| b.dirty);
            blocks.stack.push(Block {
                name: name.clone(),
                state: Arc::clone(&state),
                restart: opens == Opens::OrRestarts
                    && !parent_dirty
                    && self.open.under.is_none()
                    && !self.fixture.load(Ordering::Relaxed),
                sent: false,
                dirty: false,
            });
        }
        let savepoint = Savepoint {
            frame: self
                .events
                .open_savepoint(!self.fixture.load(Ordering::Relaxed)),
            core: Arc::clone(self),
            _life: PhantomData,
            name,
            open: true,
            releasing: false,
            mark: lock(&self.deferred).len(),
            later_mark: self.later_seq.load(Ordering::Relaxed),
            destroyed_mark: lock(&self.destroyed).len(),
            depth,
            joinable,
            state,
            uuid: Arc::default(),
            kept: None,
        };
        // A harness's fixture transaction is eager itself; the blocks it nests stay lazy (Rails
        // `begin_transaction(_lazy: false)` is the outer one only).
        let sends = match opens {
            Opens::Now => true,
            Opens::Lazily => false,
            Opens::OrRestarts => !self.plan.lazy && !self.fixture.load(Ordering::Relaxed),
        };
        let restart = lock(&self.blocks).stack.last().is_some_and(|b| b.restart);
        if sends && !restart {
            // On failure the guard is dropped and takes its block off the stack.
            self.send_pending().await?;
        }
        Ok(savepoint)
    }

    /// What it takes to undo the work of block `name`.
    fn undo_plan(&self, name: &str, tx_pending: bool) -> Undo {
        let blocks = lock(&self.blocks);
        let Some(at) = blocks.stack.iter().rposition(|b| b.name == name) else {
            return Undo::Nothing;
        };
        let mut at = at;
        // A restart block shares its parent's savepoint: undoing it is undoing the parent.
        while blocks.stack[at].restart {
            if at == 0 {
                return if tx_pending {
                    Undo::Nothing
                } else {
                    Undo::Restart
                };
            }
            at -= 1;
        }
        let block = &blocks.stack[at];
        let plan = if block.sent {
            Undo::To(block.name.clone())
        } else {
            Undo::Nothing
        };
        drop(blocks);
        plan
    }

    /// Undo the work of block `name`, leaving it open.
    async fn undo(&self, name: &str) -> Result<()> {
        let mut tx = self.tx.lock().await;
        self.run_pending(&mut tx).await?;
        match self.undo_plan(name, tx.is_pending()) {
            Undo::Nothing => Ok(()),
            Undo::To(sp) => self
                .traced_execute(
                    &mut tx,
                    self.control(format!("ROLLBACK TO SAVEPOINT {}", savepoint_sql(&sp))),
                )
                .await
                .map(|_| ()),
            Undo::Restart => {
                // `ROLLBACK` and `BEGIN` again: the transaction had written nothing before
                // the block, so this is the state it started the block in.
                self.traced_execute(&mut tx, plain("ROLLBACK".to_owned()))
                    .await?;
                self.traced_execute(&mut tx, plain(self.plan.sql.clone().into_owned()))
                    .await?;
                for sql in &self.plan.setup {
                    self.traced_execute(&mut tx, plain(sql.clone())).await?;
                }
                Ok(())
            }
        }
    }

    /// The transaction with the savepoints open in it.
    fn within(&self) -> Within {
        Within {
            transaction: Some(TransactionHandle(Arc::clone(&self.state))),
            savepoints: (lock(&self.blocks).stack.iter())
                .map(|block| Arc::clone(&block.state))
                .collect(),
        }
    }

    /// Take block `name` off the stack; the parent learns of its writes when it committed.
    fn close_block(&self, name: &str, committed: bool) -> Option<Block> {
        let mut blocks = lock(&self.blocks);
        let at = blocks.stack.iter().rposition(|b| b.name == name)?;
        if !committed {
            // What was opened inside it goes with it.
            for block in &blocks.stack[at..] {
                block.state.undone.store(true, Ordering::Relaxed);
            }
        }
        let mine = blocks.stack.remove(at);
        blocks.stack.truncate(at);
        if committed && mine.dirty {
            blocks.dirty_top();
        }
        drop(blocks);
        Some(mine)
    }

    /// A block inside the transaction. The future is boxed: a block nested in a block would
    /// otherwise hold every level's state inline, and a debug build's stack (a 2 MB test
    /// thread) overflows at a nesting depth of five.
    pub(crate) async fn savepoint<F, T, Er>(
        self: &Arc<Self>,
        f: F,
        depth: u32,
        joinable: bool,
    ) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        Box::pin(self.savepoint_inline(f, depth, joinable)).await
    }

    async fn savepoint_inline<F, T, Er>(
        self: &Arc<Self>,
        f: F,
        depth: u32,
        joinable: bool,
    ) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.same_default()?;
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        let savepoint = self
            .open_block(format!("loco_sp_{n}"), Opens::OrRestarts, depth, joinable)
            .await?;
        let out = Box::pin(scoped(&savepoint, async { f(&savepoint).await })).await;
        end_savepoint(savepoint, out.is_ok()).await?;
        out
    }

    /// The level statements in it see (Rails `current_transaction.isolation`).
    fn isolation(&self) -> Option<Isolation> {
        *lock(&self.isolation)
    }

    /// Whether the app waits for its commit: not for that of a test's fixture transaction or of
    /// one that is not joinable.
    fn waited_for(&self) -> bool {
        self.joinable && !self.fixture.load(Ordering::Relaxed)
    }

    /// Rails refuses a write or a block under a default level that is not the one the open
    /// transaction was begun under. A test's transaction is open around everything, so it has no say.
    fn same_default(&self) -> Result<()> {
        match default_transaction_isolation_level() {
            Some(level)
                if Some(level) != self.default_isolation
                    && !self.fixture.load(Ordering::Relaxed) =>
            {
                Err(Error::TransactionIsolation(
                    "cannot set default isolation level while transaction is open",
                ))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn check_nested(&self, options: &TxOptions) -> Result<()> {
        self.same_default()?;
        if let Some(level) = options.requested_isolation()
            && Some(level) != self.isolation()
        {
            // Rails: a block straight in the test's transaction has its level checked and noted.
            if !self.waited_for() && lock(&self.blocks).stack.is_empty() {
                let inner = &self.pool.inner;
                let (cache, dirty) = (inner.shared_cache, inner.read_uncommitted);
                options.plan(self.dialect, None, true, cache, dirty)?;
                *lock(&self.isolation) = Some(level);
                return Ok(());
            }
            return Err(Error::TransactionIsolation(
                "cannot set transaction isolation in a nested transaction",
            ));
        }
        if options.has_session_options() {
            return Err(Error::Configuration(
                "a nested transaction block takes no read_only, deferrable, timeout or retry option"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    fn defer(&self, mut deferred: Deferred) {
        // Rails `begin_transaction`: a transaction begun under a non-joinable one runs its own
        // commit callbacks (`run_commit_callbacks = !current_transaction.joinable?`). A write
        // made straight on a `joinable(false)` transaction is wrapped in such a savepoint by
        // `save`, so its callbacks run as the write ends.
        if !self.joinable && lock(&self.blocks).stack.is_empty() {
            let result = deferred
                .before_committing()
                .and_then(|()| deferred.committed());
            if let Err(e) = result {
                self.keep_error(e);
            }
            return;
        }
        lock(&self.deferred).push(deferred);
    }

    /// The outermost block of a `joinable(false)` transaction ends well: its writes' commit
    /// callbacks run now, as for any transaction begun under a non-joinable one (Rails
    /// `run_commit_callbacks`), instead of waiting for the outermost commit.
    fn commit_since(&self, mark: usize) {
        let taken: Vec<Deferred> = {
            let mut queue = lock(&self.deferred);
            let at = mark.min(queue.len());
            queue.split_off(at)
        };
        for mut deferred in taken {
            let result = deferred
                .before_committing()
                .and_then(|()| deferred.committed());
            if let Err(e) = result {
                self.keep_error(e);
            }
        }
    }

    /// Whether a job queued now waits for a commit: always, except straight on a transaction
    /// that is not joinable or is a test's fixture, whose commit nobody waits for.
    fn defers_enqueues(&self) -> bool {
        self.waited_for() || !lock(&self.blocks).stack.is_empty()
    }

    /// The outermost block under a transaction whose commit nobody waits for ends well: the
    /// jobs queued since `mark` are sent now.
    async fn enqueue_since(&self, mark: usize) -> Result<()> {
        let taken: Vec<Deferred> = {
            let mut queue = lock(&self.deferred);
            let at = mark.min(queue.len());
            let (jobs, kept) = queue.split_off(at).into_iter().partition(|d| d.enqueue);
            queue.extend::<Vec<_>>(kept);
            jobs
        };
        for mut deferred in taken {
            if let Some((op, f)) = deferred.take_after_in() {
                f(op, &self.pool).await?;
            }
        }
        Ok(())
    }

    /// Take back what was queued since `mark`: the rollback work runs, the commit work
    /// is dropped.
    fn discard_since(&self, mark: usize) {
        let taken: Vec<Deferred> = {
            let mut queue = lock(&self.deferred);
            let at = mark.min(queue.len());
            queue.split_off(at)
        };
        // Once per row; the first error is kept for the end of the transaction, and the rows after
        // it run no callback (Rails `rollback_records`: the exception unwinds `run_action_on_records`).
        for deferred in Deferred::dedupe(taken) {
            if let Err(e) = deferred.rolled_back() {
                self.keep_error(e);
                break;
            }
        }
    }

    /// Keep the first error of a callback for the end of the transaction; report any other.
    fn keep_error(&self, error: Error) {
        let mut kept = lock(&self.callback_error);
        if kept.is_none() {
            *kept = Some(error);
        } else {
            drop(kept);
            self.pool.callback_failed(&error);
        }
    }
}

/// An open transaction. Used through `&Transaction`; statements issued concurrently
/// are serialised in the order they are polled.
pub struct Transaction<'a> {
    pub(crate) core: Arc<TxCore>,
    _db: PhantomData<&'a Db>,
    /// A nested `db.transaction(..)` block joined into an open savepoint: that savepoint's
    /// state, depth and UUID (`None` for the transaction itself).
    block: Option<(Arc<BlockState>, u32, Arc<std::sync::OnceLock<String>>)>,
    /// A [`Db::begin`] guard's entry in the scope it was opened in, gone when the guard is.
    note: Option<begun::Note>,
}

/// Where a transaction is in its life (Rails `TransactionState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionState {
    /// Still open: statements can run on it.
    Open,
    /// `COMMIT` went out.
    Committed,
    /// Rolled back, by choice or because the commit failed.
    RolledBack,
}

/// A cheap, cloneable view of one transaction's [`TransactionState`] that outlives the
/// transaction: `commit` and `rollback` consume it, the handle still reads the end state.
#[derive(Clone, Debug)]
pub struct TransactionHandle(Arc<AtomicU8>);

impl TransactionHandle {
    /// The state now.
    #[must_use]
    pub fn state(&self) -> TransactionState {
        match self.0.load(Ordering::Relaxed) {
            0 => TransactionState::Open,
            1 => TransactionState::Committed,
            _ => TransactionState::RolledBack,
        }
    }
}

impl Transaction<'_> {
    /// `sp` as a [`Transaction`] view of its block.
    pub(crate) fn of_savepoint(sp: &Savepoint<'_>) -> Transaction<'static> {
        Transaction {
            core: Arc::clone(&sp.core),
            _db: PhantomData,
            block: Some((Arc::clone(&sp.state), sp.depth, Arc::clone(&sp.uuid))),
            note: None,
        }
    }

    /// This transaction for a [`Db::scope`] slot.
    fn shared(&self) -> Arc<dyn DynExec> {
        Arc::new(Transaction::<'static> {
            core: Arc::clone(&self.core),
            _db: PhantomData,
            block: self.block.clone(),
            note: None,
        })
    }

    /// The transaction can end only when nothing else holds it: a [`Current`] kept past its block does.
    fn sole(&self) -> Result<()> {
        if Arc::strong_count(&self.core) == 1 {
            Ok(())
        } else {
            Err(Self::outlived())
        }
    }

    fn outlived() -> Error {
        Error::Configuration("a `Current` taken inside the transaction block outlived it".into())
    }

    /// [`Db::with_raw_connection`] inside this transaction. An error that is a transaction rollback (a deadlock or a
    /// serialization failure) invalidates it on PostgreSQL, whose server has rolled the transaction back (Rails
    /// `invalidate_transaction`, `savepoint_errors_invalidate_transactions?`).
    ///
    /// # Errors
    /// What `f` returns when it is not retried.
    pub async fn with_raw_connection<T, F, Fut>(&self, f: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let out = f().await;
        if matches!(out, Err(Error::Deadlock | Error::SerializationFailure))
            && Executor::dialect(self) == Dialect::Postgres
        {
            self.core.invalidated.store(true, Ordering::Relaxed);
        }
        out
    }

    /// Rails `Transaction#uuid`: a random (v4) UUID naming this transaction, made the first time it
    /// is asked for and the same for every later call. A statement outside a transaction has none
    /// (Rails' `NULL_TRANSACTION.uuid` is `nil`): see [`Executor::transaction_uuid`].
    #[must_use]
    pub fn uuid(&self) -> &str {
        self.uuid_cell()
            .get_or_init(|| uuid::Uuid::new_v4().to_string())
    }

    /// The transaction's UUID cell, or the savepoint's when this is a view of one's block.
    fn uuid_cell(&self) -> &std::sync::OnceLock<String> {
        self.block
            .as_ref()
            .map_or(&self.core.uuid, |(.., uuid)| uuid)
    }

    /// The UUID if [`uuid`](Self::uuid) has already made it, `None` before (what Rails reads as the
    /// transaction's `@uuid`: a transaction that was never asked has none, nothing makes it eagerly).
    #[must_use]
    pub fn uuid_if_computed(&self) -> Option<&str> {
        self.uuid_cell().get().map(String::as_str)
    }

    /// Whether the transaction was invalidated (Rails `Transaction#invalidated?`).
    #[must_use]
    pub fn is_invalidated(&self) -> bool {
        self.core.invalidated.load(Ordering::Relaxed)
    }

    /// The state of this transaction: always `Open` while you hold it.
    #[must_use]
    pub fn state(&self) -> TransactionState {
        self.handle().state()
    }

    /// A handle that keeps reading the state after `commit` / `rollback` consumed the
    /// transaction.
    #[must_use]
    pub fn handle(&self) -> TransactionHandle {
        TransactionHandle(Arc::clone(&self.core.state))
    }

    /// Rails `current_transaction.joinable?`: `false` for a transaction begun with
    /// `TxOptions::joinable(false)` and for a harness's fixture transaction.
    #[must_use]
    pub fn is_joinable(&self) -> bool {
        self.core.joinable && !self.core.fixture.load(Ordering::Relaxed)
    }

    /// Mark this transaction as a harness's fixture transaction (Rails' non-joinable test
    /// transaction): a savepoint opened directly on it flushes its `touch_later`s when it is
    /// released. Any other transaction flushes them when it commits.
    #[doc(hidden)]
    pub fn __fixture(&self) {
        self.core.fixture.store(true, Ordering::Relaxed);
    }

    /// Run `fut` with this transaction as the one statements use when none is named
    /// ([`Current`]), as inside a `transaction(..)` block. A guard taken with [`Db::begin`]
    /// is not in scope by itself: `tx.scope(async { Post::create(..).await }).await`.
    pub fn scope<F: IntoFuture>(&self, fut: F) -> impl Future<Output = F::Output> {
        scoped(self, fut.into_future())
    }

    /// Open a savepoint and return its guard. Dropping the guard rolls back to it.
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>> {
        self.core.begin_savepoint(self.depth() + 1).await
    }

    /// Open a savepoint under a name (Rails `create_savepoint("first")`). The guard's
    /// [`Savepoint::rollback_to`] goes back to it and keeps it open, and
    /// [`Savepoint::release`] ends it.
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        self.core.begin_named(name, self.depth() + 1).await
    }

    /// The isolation level this transaction was begun with: the one `TxOptions` named, else
    /// the pool's default, else `None` (Rails `current_transaction.isolation`).
    #[must_use]
    pub fn isolation(&self) -> Option<Isolation> {
        self.core.isolation()
    }

    /// Send the `BEGIN` now if it has not gone out (Rails `materialize_transactions`), and
    /// the `SAVEPOINT` of every open nested block.
    pub async fn materialize(&self) -> Result<()> {
        self.core.send_pending().await
    }

    /// The connection of this transaction (Rails `connection.raw_connection` inside a
    /// block): whatever the driver does next must see the transaction, so the `BEGIN` and
    /// every `SAVEPOINT` go out first.
    pub async fn raw_connection(&self) -> Result<RawConnection<'_, Self>> {
        self.materialize().await?;
        Ok(RawConnection { on: self })
    }

    /// A savepoint block with options. Rails refuses an isolation level inside a
    /// transaction (`TransactionIsolationError`): `isolation(x)` is accepted only when `x` is
    /// the level this transaction already has, and then it is the plain block. Any other
    /// option is `Error::Configuration`: a nested block cannot narrow `read_only` or a
    /// timeout and give it back.
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.check_nested(&options)?;
        self.core
            .savepoint(f, self.depth() + 1, options.is_joinable())
            .await
    }

    /// 0 for the transaction, a savepoint's depth for a block joined into it.
    fn depth(&self) -> u32 {
        self.block.as_ref().map_or(0, |(_, depth, _)| *depth)
    }

    /// Make the transaction block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        match &self.block {
            Some((state, ..)) => state.rollback_only.store(true, Ordering::Relaxed),
            None => self.core.rollback_only.store(true, Ordering::Relaxed),
        }
    }

    /// Run `f` after a successful commit.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred::plain(f, true));
    }

    /// Run `f` after the transaction rolled back, or failed to commit.
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred::plain(f, false));
    }

    /// Run `f` in a savepoint of this transaction: a transaction block inside a
    /// transaction never takes a second connection.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, self.depth() + 1, true).await
    }

    /// Commit. After `set_rollback_only` this rolls back instead and returns
    /// `Error::RolledBack`. An error of a `try_before_commit` callback rolls back and is
    /// returned; an error of a `try_after_commit` callback (or of a rolled-back savepoint's
    /// `try_after_rollback`) is returned after the commit.
    ///
    /// Once the `COMMIT` is sent the commit no longer depends on the caller: if this future is
    /// dropped, the reply is still waited for and the callbacks run, on a task of their own.
    /// Dropped before that, the transaction rolls back. A connection lost during the `COMMIT` leaves
    /// the outcome unknown ([`Error::outcome_unknown`]): neither the `after_commit` nor the
    /// `after_rollback` callbacks run, as in Rails.
    pub async fn commit(self) -> Result<()> {
        // A `Current` kept past the block still holds the transaction: fail before any callback runs.
        self.sole()?;
        if self.core.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await?;
            return Err(Error::RolledBack);
        }
        let mut sent = self.begin_for_touch_later().await;
        if sent.is_ok() {
            sent = self.run_before_commit_in().await;
        }
        self.sole()?;
        // Dropped up to here, the transaction rolls back: everything it owes is still in `core`.
        let core = &*self.core;
        let begun = {
            let mut tx = core.tx.lock().await;
            let queued = std::mem::take(&mut *lock(&core.pending));
            let queued = if tx.is_pending() { Vec::new() } else { queued };
            if let Err(e) = send_queued(&mut tx, &core.open, core.dialect, queued).await {
                sent = Err(e);
            }
            // `touch_later`: the queued touches go out now, once per record (Rails
            // `before_committed!`).
            if sent.is_ok() {
                let later = std::mem::take(&mut *lock(&core.later));
                sent = send_later(&mut tx, &core.open, core.dialect, later).await;
            }
            // `before_commit` runs ahead of the `COMMIT`; an error of one takes the
            // transaction back and is the error of the commit (Rails: the exception rolls
            // the transaction back and propagates).
            if sent.is_ok() {
                sent = core.before_committing();
            }
            // A transaction whose `BEGIN` never went out ends without a word.
            let begun = !tx.is_pending();
            if begun {
                for sql in &core.plan.teardown {
                    tx.execute(plain(sql.clone())).await.ok();
                }
            }
            drop(tx);
            begun
        };
        let pool = core.pool.clone();
        carry::Carried::new(pool, self.core.committed(sent, begun)).await
    }

    /// A queued `touch_later` is a write: the transaction begins for it even though nothing else was sent.
    async fn begin_for_touch_later(&self) -> Result<()> {
        if !lock(&self.core.later).is_empty() {
            let mut guard = self.core.tx.lock().await;
            if guard.is_pending() {
                once(self.core.materialize(&mut guard)).await?;
            }
        }
        Ok(())
    }

    /// `before_commit_in` hooks write inside this transaction, once per row; what they queue does not run its own.
    /// The first error is the one returned; the rest do not run.
    async fn run_before_commit_in(&self) -> Result<()> {
        let mut hooked = Ok(());
        let taken = std::mem::take(&mut *lock(&self.core.deferred));
        let mut taken = Deferred::dedupe(taken);
        let hooks: Vec<_> = taken
            .iter_mut()
            .filter_map(|d| d.before_in.take().map(|f| (d.op, f)))
            .collect();
        lock(&self.core.deferred).extend(taken);
        for (op, f) in hooks {
            if let Err(e) = f(op, self).await {
                hooked = Err(e);
                break;
            }
        }
        lock(&self.core.deferred)
            .iter_mut()
            .for_each(|d| d.before_in = None);
        hooked
    }

    /// Roll back. What the writes queued for a rollback runs after the `ROLLBACK`; the first
    /// error of a `try_after_rollback` callback is returned.
    ///
    /// Dropped while it runs, the rollback and its callbacks go on without the caller.
    pub async fn rollback(self) -> Result<()> {
        self.sole()?;
        let pool = self.core.pool.clone();
        carry::Carried::new(pool, self.core.rolled_back(false)).await
    }

    /// Roll back for a block that failed: its error is the one returned, so the error of a rollback
    /// callback goes to [`Db::on_callback_error`], and the error of the `ROLLBACK` is dropped.
    pub(crate) async fn rollback_quietly(self) {
        if self.sole().is_ok() {
            let pool = self.core.pool.clone();
            let end = self.core.rolled_back(true);
            carry::Carried::new(pool, end).await.ok();
        }
    }

    /// Commit, or roll back when `set_rollback_only` was called.
    pub(crate) async fn finish(self) -> Result<()> {
        let rollback_only = match &self.block {
            Some((state, ..)) => &state.rollback_only,
            None => &self.core.rollback_only,
        };
        if rollback_only.load(Ordering::Relaxed) {
            self.rollback().await
        } else {
            self.commit().await
        }
    }
}

/// The two kinds of open transaction an [`Executor`] can stand on.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum TxRef<'a> {
    /// A transaction.
    Tx(&'a Transaction<'a>),
    /// A savepoint inside one.
    Savepoint(&'a Savepoint<'a>),
}

impl TxRef<'_> {
    /// Run `f` after the transaction (or the one around the savepoint) commits.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        match self {
            Self::Tx(t) => t.after_commit(f),
            Self::Savepoint(s) => s.after_commit(f),
        }
    }

    /// Rails `current_transaction.joinable?` of the transaction or savepoint this is.
    #[must_use]
    pub fn is_joinable(&self) -> bool {
        match self {
            Self::Tx(t) => t.is_joinable(),
            Self::Savepoint(s) => s.is_joinable(),
        }
    }
    fn core(&self) -> &TxCore {
        match self {
            Self::Tx(t) => &t.core,
            Self::Savepoint(s) => &s.core,
        }
    }

    /// The block this is, as a [`Transaction`] view: its callbacks, rollback flag and depth.
    pub(crate) fn view(&self) -> Transaction<'static> {
        match self {
            Self::Tx(t) => t.view(),
            Self::Savepoint(s) => Transaction::of_savepoint(s),
        }
    }
}

impl sealed::Sealed for Transaction<'_> {}
/// The `Executor` methods a transaction and a savepoint answer alike, from their shared core.
macro_rules! core_executor {
    () => {
        fn transaction_isolation(&self) -> Option<Isolation> {
            self.isolation()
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
        fn __hooks(&self) -> Option<&Arc<Hooks>> {
            Some(&self.core.open.hooks)
        }
        fn __defer(&self, deferred: Deferred) -> Result<()> {
            self.core.defer(deferred);
            Ok(())
        }
        fn __deleting(&self) -> Option<&DeletingRows> {
            Some(&self.core.deleting)
        }
        fn __destroyed(&self) -> Option<&DeletingRows> {
            Some(&self.core.destroyed)
        }
        fn __later(
            &self,
            key: String,
            columns: Vec<&'static str>,
            own: bool,
            statement: Statement,
        ) -> bool {
            self.core.queue_later(key, columns, own, statement);
            true
        }
        fn __take_later(&self, key: &str, for_good: bool) -> Option<Vec<&'static str>> {
            self.core.take_later(key, for_good)
        }
        fn __lock_moved(&self, key: &str, note: bool) -> bool {
            self.core.lock_moved(key, note)
        }
    };
}

impl Executor for Transaction<'_> {
    type __At<'y> = Transaction<'y>;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Own(Arc::new(self.view()))
    }
    fn __share(&self) -> erased::Slotted {
        erased::Slotted(self.shared())
    }
    core_executor!();
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async { self.core.write_block(self.depth() + 1).await.map(Some) }
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move { self.core.fetch(statement).await }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move { self.core.execute(statement).await }
    }
    fn __preventing_writes(&self) -> bool {
        self.core.pool.reads_only()
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.core.pool.__no_touch(table)
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.core.pool.__suppressed(table)
    }
    fn __tx_ref(&self) -> Option<TxRef<'_>> {
        Some(TxRef::Tx(self))
    }
    fn transaction_uuid(&self) -> Option<String> {
        Some(self.uuid().to_owned())
    }
    fn __in_block(&self) -> bool {
        !self.core.fixture.load(Ordering::Relaxed) || !lock(&self.core.blocks).stack.is_empty()
    }
}
impl InTransaction for Transaction<'_> {}
impl Primary for Transaction<'_> {}

/// An open savepoint inside a transaction. Savepoints nest to any depth.
pub struct Savepoint<'a> {
    pub(crate) core: Arc<TxCore>,
    _life: PhantomData<&'a TxCore>,
    /// Rails `SavepointTransaction#uuid`: its own, made when first asked for, and shared with
    /// its views so every handle on the block reports the same one.
    uuid: Arc<std::sync::OnceLock<String>>,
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
    /// How many rows were destroyed when this opened.
    destroyed_mark: usize,
    /// 1 for a savepoint opened on the transaction itself, one more for each level inside it.
    pub(crate) depth: u32,
    /// Rails `joinable?`: false for a block opened with `TxOptions::joinable(false)`.
    joinable: bool,
    /// Shared with this savepoint's views, so `set_rollback_only` on one reaches the block.
    state: Arc<BlockState>,
    kept: Option<Arc<Kept>>,
}

impl Transaction<'_> {
    /// This transaction for a scope: the same block, which the view does not end.
    fn view(&self) -> Transaction<'static> {
        Transaction {
            core: Arc::clone(&self.core),
            _db: PhantomData,
            block: self.block.clone(),
            note: None,
        }
    }
}

impl Savepoint<'_> {
    /// This savepoint for a [`Run::on`] scope: the same block, which the view neither
    /// releases nor rolls back.
    fn view(&self) -> Savepoint<'static> {
        Savepoint {
            core: Arc::clone(&self.core),
            _life: PhantomData,
            uuid: Arc::clone(&self.uuid),
            frame: self.frame,
            name: self.name.clone(),
            open: false,
            releasing: self.releasing,
            mark: self.mark,
            later_mark: self.later_mark,
            destroyed_mark: self.destroyed_mark,
            depth: self.depth,
            joinable: self.joinable,
            state: Arc::clone(&self.state),
            kept: self.kept.clone(),
        }
    }

    /// This savepoint under one more guard of the executor it was opened through.
    pub(crate) fn keep(mut self, add: impl FnOnce(&mut Kept)) -> Self {
        add(Arc::make_mut(self.kept.get_or_insert_default()));
        self
    }

    fn refuses(&self, statement: &Statement) -> Result<()> {
        refuse_write(self.__preventing_writes(), statement)
    }

    /// The savepoint's name as Rails reports it (`current_transaction.savepoint_name`): a
    /// block savepoint is `active_record_<depth>`, 1 for the first inside the transaction; a
    /// savepoint opened with a name keeps that name. The `SAVEPOINT` the driver sends uses
    /// its own unique identifier.
    #[must_use]
    pub fn savepoint_name(&self) -> String {
        if self.name.starts_with("loco_sp_") {
            format!("active_record_{}", self.depth)
        } else {
            self.name.clone()
        }
    }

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
    /// still `release` it. Like Rails' raw `rollback_to_savepoint` this is invisible to the
    /// transaction manager: the rows are undone, but a write inside still gets its
    /// `after_commit` when the transaction commits and no `after_rollback`. A block opened with
    /// `transaction(..)` (Rails `requires_new: true`) does track its writes.
    pub async fn rollback_to(&self) -> Result<()> {
        self.core.undo(&self.name).await
    }

    /// Rails `current_transaction.joinable?` for this block: `false` when it was opened with
    /// `TxOptions::joinable(false)`.
    #[must_use]
    pub const fn is_joinable(&self) -> bool {
        self.joinable
    }

    /// The isolation level of the transaction this savepoint is in (a savepoint has none of
    /// its own).
    #[must_use]
    pub fn isolation(&self) -> Option<Isolation> {
        self.core.isolation()
    }

    /// A nested block with options, see [`Transaction::transaction_with`].
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.check_nested(&options)?;
        self.core
            .savepoint(f, self.depth + 1, options.is_joinable())
            .await
    }

    /// `RELEASE SAVEPOINT` (Rails `release_savepoint`): what was written since stays,
    /// as part of the enclosing transaction. The guard is consumed, so releasing twice
    /// does not compile. The same as [`Savepoint::commit`].
    pub async fn release(self) -> Result<()> {
        self.commit().await
    }

    /// [`Transaction::scope`]: run `fut` with this savepoint as the executor statements use
    /// when none is named.
    pub fn scope<F: IntoFuture>(&self, fut: F) -> impl Future<Output = F::Output> {
        scoped(self, fut.into_future())
    }

    /// Make the savepoint block roll back while still returning its `Ok` value.
    pub fn set_rollback_only(&self) {
        self.state.rollback_only.store(true, Ordering::Relaxed);
    }

    /// Run `f` in a nested savepoint: `Ok` releases it, `Err` rolls back to it.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>,
        Er: From<Error>,
    {
        self.core.savepoint(f, self.depth + 1, true).await
    }

    /// Run `f` after the enclosing transaction commits. The callback is dropped when
    /// this savepoint, or one around it, rolls back.
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred::plain(f, true));
    }

    /// Run `f` when this savepoint, or the transaction around it, rolls back.
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F) {
        self.core.defer(Deferred::plain(f, false));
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
        if self.state.rollback_only.load(Ordering::Relaxed) {
            self.rollback().await?;
            return Err(Error::RolledBack);
        }
        let sent = lock(&self.core.blocks)
            .stack
            .iter()
            .rfind(|b| b.name == self.name)
            .is_some_and(|b| b.sent && !b.restart);
        if sent {
            let sql = format!("RELEASE SAVEPOINT {}", savepoint_sql(&self.name));
            self.releasing = true;
            once(self.core.execute_from(plain(sql), true)).await?;
        }
        self.core.close_block(&self.name, true);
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
        let outermost = self.depth == 1 && !self.core.defers_enqueues();
        let queued = if outermost {
            self.core.enqueue_since(self.mark).await
        } else {
            Ok(())
        };
        if self.depth == 1 && !self.core.joinable {
            self.core.commit_since(self.mark);
        }
        queued
    }

    /// `ROLLBACK TO SAVEPOINT`. A failed or cancelled call still rolls back: the
    /// drop queues the statement for the next one, and running it twice is harmless.
    /// The savepoint itself is released with the enclosing transaction.
    pub async fn rollback(mut self) -> Result<()> {
        self.core.undo(&self.name).await?;
        self.core.close_block(&self.name, false);
        self.discard_callbacks();
        self.core.drop_later(self.later_mark);
        lock(&self.core.destroyed).truncate(self.destroyed_mark);
        self.open = false;
        self.core
            .events
            .close(self.frame, TransactionOutcome::Rollback);
        Ok(())
    }
}

/// A transaction block that can queue a commit callback: [`Transaction`] and [`Savepoint`].
#[doc(hidden)]
pub trait QueuesCommit {
    /// Run `f` after the work of this block is committed (dropped on a rollback).
    #[doc(hidden)]
    fn queue_after_commit(&self, f: Box<dyn FnOnce() + Send + 'static>);
    /// Whether the server has already ended it ([`Transaction::is_invalidated`]).
    #[doc(hidden)]
    fn invalidated(&self) -> bool;
}

impl QueuesCommit for Transaction<'_> {
    fn queue_after_commit(&self, f: Box<dyn FnOnce() + Send + 'static>) {
        self.after_commit(f);
    }
    fn invalidated(&self) -> bool {
        self.core.invalidated.load(Ordering::Relaxed)
    }
}

impl QueuesCommit for Savepoint<'_> {
    fn queue_after_commit(&self, f: Box<dyn FnOnce() + Send + 'static>) {
        self.after_commit(f);
    }
    fn invalidated(&self) -> bool {
        self.core.invalidated.load(Ordering::Relaxed)
    }
}

/// Run `f` once every one of `blocks` has committed (Rails `ActiveRecord.after_all_transactions_commit`,
/// which waits for the open transactions of every connection). The blocks are named, as there is no
/// ambient connection to ask: they may belong to different [`Db`]s. A rollback of any of them drops `f`.
/// An invalidated transaction is not waited for; with none left, `f` runs at once.
#[allow(clippy::significant_drop_in_scrutinee, reason = "guard spans the body")]
pub fn after_all_commit<F: FnOnce() + Send + 'static>(blocks: &[&dyn QueuesCommit], f: F) {
    use std::sync::atomic::AtomicUsize;
    let blocks: Vec<_> = blocks.iter().filter(|b| !b.invalidated()).collect();
    let waiting = std::sync::Arc::new((
        AtomicUsize::new(blocks.len()),
        std::sync::Mutex::new(Some(f)),
    ));
    if blocks.is_empty() {
        if let Some(f) = waiting
            .1
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            f();
        }
        return;
    }
    for block in blocks {
        let waiting = std::sync::Arc::clone(&waiting);
        block.queue_after_commit(Box::new(move || {
            if waiting.0.fetch_sub(1, Ordering::SeqCst) == 1
                && let Some(f) = waiting
                    .1
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
            {
                f();
            }
        }));
    }
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        if !self.open {
            return;
        }
        // A panic may be unwinding here: one of a callback must not leave this drop.
        if let Err(e) = carry::caught_sync(|| {
            self.discard_callbacks();
            Ok(())
        }) {
            self.core.keep_error(e);
        }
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
            let pending = self.core.tx.try_lock().is_ok_and(|t| t.is_pending());
            match self.core.undo_plan(&self.name, pending) {
                Undo::Nothing => {}
                Undo::To(sp) => {
                    lock(&self.core.pending)
                        .push(format!("ROLLBACK TO SAVEPOINT {}", savepoint_sql(&sp)));
                }
                Undo::Restart => {
                    let mut queue = lock(&self.core.pending);
                    queue.push("ROLLBACK".to_owned());
                    queue.push(self.core.plan.sql.clone().into_owned());
                    queue.extend(self.core.plan.setup.iter().cloned());
                }
            }
        }
        self.core.close_block(&self.name, false);
    }
}

impl sealed::Sealed for Savepoint<'_> {}
impl Executor for Savepoint<'_> {
    type __At<'y> = Savepoint<'y>;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Own(Arc::new(self.view()))
    }
    fn __share(&self) -> erased::Slotted {
        erased::Slotted::of(self.view())
    }
    core_executor!();
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async {
            let mut nested = self.core.write_block(self.depth + 1).await?;
            nested.kept.clone_from(&self.kept);
            Ok(Some(nested))
        }
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            self.refuses(&statement)?;
            self.core.fetch(statement).await
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            self.refuses(&statement)?;
            self.core.execute(statement).await
        }
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.core.pool.__no_touch(table)
            || self.kept.as_ref().is_some_and(|k| k.no_touch.covers(table))
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.core.pool.__suppressed(table)
            || self.kept.as_ref().is_some_and(|k| k.suppress.covers(table))
    }
    fn __preventing_writes(&self) -> bool {
        self.core.pool.reads_only() || self.kept.as_ref().is_some_and(|k| k.reads_only)
    }
    fn __tx_ref(&self) -> Option<TxRef<'_>> {
        Some(TxRef::Savepoint(self))
    }
    fn transaction_uuid(&self) -> Option<String> {
        Some(
            self.uuid
                .get_or_init(|| uuid::Uuid::new_v4().to_string())
                .clone(),
        )
    }
    fn __in_block(&self) -> bool {
        true
    }
}
impl InTransaction for Savepoint<'_> {}
impl Primary for Savepoint<'_> {}

/// What a lazy association read on a strict-loading row does (Rails
/// `ActiveRecord.action_on_strict_loading_violation`): fail with `Error::StrictLoading`
/// (`:raise`, the default) or run and be reported (`:log`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrictLoadingAction {
    /// Fail with `Error::StrictLoading`.
    #[default]
    Raise,
    /// Run the read and report it to `Db::on_strict_loading_violation`.
    Log,
}

/// The select to render for a query that may carry a strict-loading violation: under
/// `StrictLoadingAction::Log` the violation is reported and dropped, so the read runs.
pub(crate) fn strict_checked<'a, E: Executor>(
    ast: &'a crate::ast::SelectAst,
    db: &E,
) -> std::borrow::Cow<'a, crate::ast::SelectAst> {
    if let (Some((owner, association, target)), Some(hooks)) = (ast.strict_violation, db.__hooks())
        && hooks.strict_log()
    {
        hooks.strict_violated(owner, association, target);
        let mut quiet = ast.clone();
        quiet.strict_violation = None;
        return std::borrow::Cow::Owned(quiet);
    }
    std::borrow::Cow::Borrowed(ast)
}

/// End a savepoint block: release it (or roll back to it after `set_rollback_only`) when it
/// succeeded, roll back to it when it failed, dropping that rollback's own error. Not
/// generic, and boxed: every block shares one copy.
fn end_savepoint(savepoint: Savepoint<'_>, ok: bool) -> BoxFuture<'_> {
    Box::pin(async move {
        if !ok {
            savepoint.rollback().await.ok();
            return Ok(());
        }
        if savepoint.state.rollback_only.load(Ordering::Relaxed) {
            savepoint.rollback().await
        } else {
            savepoint.commit().await
        }
    })
}

/// What an executor that only reads is asked, however the rows are read: nothing that writes or locks is sent.
#[cfg(all(test, feature = "sqlite"))]
#[allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod read_only {
    use std::sync::{Arc, Mutex};

    use super::{Db, Erased, Executor, Role, Statement};
    use crate::error::Error;

    /// `on` refuses `statement` through every way to send one.
    async fn refused(on: Erased<'_>, statement: Statement, name: &str) {
        let of = || statement.clone();
        let answers = [
            on.__fetch(of()).await.map(drop),
            on.__fetch_first(of()).await.map(drop),
            on.__stream(of()).await.map(drop),
            on.__execute(of()).await.map(drop),
        ];
        for (answer, way) in answers
            .into_iter()
            .zip(["fetch", "first", "stream", "execute"])
        {
            let sql = &*of().sql;
            assert!(
                matches!(answer, Err(Error::ReadOnly { .. })),
                "{name}, {way}, {sql}: {answer:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_replica_sends_no_write_and_no_lock() {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        let of = |sql: &str| Statement::new(sql.to_owned(), Vec::new());
        db.__execute(of("CREATE TABLE a (id integer)"))
            .await
            .unwrap();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&sent);
        db.on_statement(move |event| log.lock().unwrap().push(event.sql().to_owned()));
        // SQLite has no `FOR UPDATE`: the statement says that it locks, as for PostgreSQL.
        let lock = Statement {
            locked: true,
            ..of("SELECT id FROM a")
        };
        let (replica, reading) = (db.replica(), db.connected_to(Role::Reading));
        let guard = super::guard::PreventWrites::over(&db);
        let read_only: [(&str, Erased<'_>); 3] = [
            ("replica", Erased::new(&replica)),
            ("role", Erased::new(&reading)),
            ("guard", Erased::new(&guard)),
        ];
        for (name, on) in read_only {
            refused(on, of("INSERT INTO a VALUES (1) RETURNING id"), name).await;
            refused(on, lock.clone(), name).await;
            assert_eq!(*sent.lock().unwrap(), Vec::<String>::new(), "{name}");
            // A read goes out, each way that gives rows.
            on.__fetch(of("SELECT 1")).await.unwrap();
            assert!(on.__fetch_first(of("SELECT 1")).await.unwrap().is_some());
            let mut rows = on.__stream(of("SELECT 1")).await.unwrap();
            assert!(rows.next().await.unwrap().is_some());
            drop(rows);
            assert_eq!(
                std::mem::take(&mut *sent.lock().unwrap()).len(),
                3,
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod redacted {
    use super::redact_url;

    #[test]
    fn no_password_of_a_url_shows() {
        for (url, shown) in [
            ("postgres://me:s3cret@db/app", "postgres://me:***@db/app"),
            ("postgres://me@db/app", "postgres://me@db/app"),
            ("postgres://db:5432/app", "postgres://db:5432/app"),
            ("postgres://[::1]:5432/app", "postgres://[::1]:5432/app"),
            ("postgres://me:s3/cr?e@t@db/app", "postgres://me:***@db/app"),
            ("postgres://me:s3cret", "postgres://me:***"),
            (
                "postgres://me:s3?a=t@db/app",
                "postgres://me:***?a=t@db/app",
            ),
            (
                "postgres://db/app?user=me&password=s3@cret&sslmode=require",
                "postgres://db/app?user=me&password=***&sslmode=require",
            ),
            ("me:s3cret@db/app", "me:***@db/app"),
            ("s3cret@db/app", "***@db/app"),
            ("postgres://me:s3?a!=t@db/app", "postgres://me:***@db/app"),
            ("sqlite://app.db?mode=rwc", "sqlite://app.db?mode=rwc"),
            ("sqlite::memory:", "sqlite::memory:"),
            ("app", "app"),
        ] {
            assert_eq!(redact_url(url), shown, "{url}");
        }
    }

    #[test]
    fn no_password_of_the_settings_shows() {
        let set = [("sslpassword", "s3cret"), ("sslmode", "require")];
        let set = set.map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(
            format!("{:?}", super::Settings(&set)),
            r#"[("sslpassword", "***"), ("sslmode", "require")]"#
        );
    }

    /// A login the server refuses (28) and a connection that broke (08) are lost connections; nothing was sent.
    #[test]
    fn a_connection_the_server_refuses_is_lost() {
        use crate::error::{DatabaseError, Dialect, Error, Phase};
        let lost = |code: &str| {
            let refused = Error::Database(DatabaseError {
                code: Some(code.to_owned()),
                message: "no".to_owned(),
                dialect: Dialect::Postgres,
                statement: None,
                connection_pool: None,
                binds: None,
            });
            let error = super::connect_error(refused, "postgres://db/app");
            matches!(
                error,
                Error::ConnectionLost {
                    phase: Phase::BeforeSend
                }
            )
        };
        assert!(lost("28P01"));
        assert!(lost("08006"));
        assert!(!lost("53300"));
    }
}
