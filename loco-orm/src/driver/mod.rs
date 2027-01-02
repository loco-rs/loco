//! Pools, connections, statement execution, row access and error translation. The
//! only module that names `sqlx`.

#[cfg(feature = "postgres")]
use std::pin::pin;
use std::time::Duration;

use crate::ast::Statement;
use crate::compiled_once::once;
use crate::error::Dialect;
use crate::error::{DatabaseError, Error, Phase, Result, TimeoutSource, Violation};
use crate::types::{Date, Decimal, NaiveDateTime, Time, Timestamp, Uuid};

/// Hands the getters of arrays read only from their own type to a getter macro.
macro_rules! arrays {
    ($m:ident) => {
        $m! {
            get_array_bool -> Vec<bool>;
            get_array_i16 -> Vec<i16>;
            get_array_f64 -> Vec<f64>;
            get_array_date -> Vec<Date>;
            get_array_time -> Vec<Time>;
            get_array_bytes -> Vec<Vec<u8>>;
            get_array_string -> Vec<String>;
            get_array_uuid -> Vec<Uuid>;
            get_array_naive_datetime -> Vec<NaiveDateTime>;
            get_array_decimal -> Vec<Decimal>;
            get_array_json -> Vec<serde_json::Value>;
            get_array_opt_bool -> Vec<Option<bool>>;
            get_array_opt_i16 -> Vec<Option<i16>>;
            get_array_opt_f64 -> Vec<Option<f64>>;
            get_array_opt_date -> Vec<Option<Date>>;
            get_array_opt_time -> Vec<Option<Time>>;
            get_array_opt_bytes -> Vec<Option<Vec<u8>>>;
            get_array_opt_string -> Vec<Option<String>>;
            get_array_opt_uuid -> Vec<Option<Uuid>>;
            get_array_opt_naive_datetime -> Vec<Option<NaiveDateTime>>;
            get_array_opt_decimal -> Vec<Option<Decimal>>;
            get_array_opt_json -> Vec<Option<serde_json::Value>>;
        }
    };
}

/// Hands the getters of arrays that a narrower or wider array converts to, to a getter macro.
macro_rules! number_arrays {
    ($m:ident) => {
        $m! {
            get_array_i32 -> Vec<i32>;
            get_array_i64 -> Vec<i64>;
            get_array_f32 -> Vec<f32>;
            get_array_opt_i32 -> Vec<Option<i32>>;
            get_array_opt_i64 -> Vec<Option<i64>>;
            get_array_opt_f32 -> Vec<Option<f32>>;
        }
    };
}

pub mod bind_names;
#[cfg(feature = "postgres")]
mod copy;
pub mod literals;
mod opentx;
#[cfg(feature = "postgres")]
pub mod pooler;
#[cfg(feature = "postgres")]
mod postgres;
pub mod reaper;
pub mod slots;
#[cfg(feature = "sqlite")]
mod sqlite;
pub mod sqlite_decimal;
#[cfg(feature = "sqlite")]
pub mod sqlite_link;
mod stored;
pub mod warnings;
#[cfg(feature = "sqlite")]
mod write_queue;

/// Whether the URL names an in-memory SQLite database (one connection only).
/// A plain string check, so it builds without the `sqlite` feature (a postgres-only build calls it too).
pub fn is_in_memory(url: &str) -> bool {
    url.contains(":memory:") || url.contains("mode=memory")
}

/// Whether the file a `sqlite:` URL names exists (in-memory: always).
pub fn sqlite_file_exists(url: &str) -> bool {
    #[cfg(feature = "sqlite")]
    {
        sqlite::file_exists(url)
    }
    #[cfg(not(feature = "sqlite"))]
    {
        let _ = url;
        false
    }
}

/// Rails' warning for a SQLite pragma name SQLite does not define.
pub fn sqlite_unknown_pragma_warning(name: &str) -> Option<String> {
    #[cfg(feature = "sqlite")]
    {
        sqlite::unknown_pragma_warning(name)
    }
    #[cfg(not(feature = "sqlite"))]
    {
        let _ = name;
        None
    }
}

#[cfg(feature = "sqlite")]
pub type SqlitePool = sqlite::Handle;
#[cfg(feature = "sqlite")]
pub type SqliteLease = slots::Lease<SqliteLink>;
#[cfg(feature = "sqlite")]
pub use sqlite_link::SqliteLink;
#[cfg(feature = "postgres")]
pub type PgPool = slots::SlotPool<PgLink>;
#[cfg(feature = "postgres")]
pub type PgLease = slots::Lease<PgLink>;

/// A PostgreSQL connection and the number of the server process behind it, which stops its
/// statements from outside.
#[cfg(feature = "postgres")]
pub struct PgLink {
    conn: crate::hidden::Hidden<sqlx::PgConnection>,
    /// The server process, `None` behind a pooler, which may use another one for each
    /// transaction: cancelling by the number would stop someone else's statement.
    pid: Option<i64>,
}

#[cfg(feature = "postgres")]
impl std::ops::Deref for PgLink {
    type Target = sqlx::PgConnection;
    fn deref(&self) -> &sqlx::PgConnection {
        &self.conn
    }
}

#[cfg(feature = "postgres")]
impl std::ops::DerefMut for PgLink {
    fn deref_mut(&mut self) -> &mut sqlx::PgConnection {
        &mut self.conn
    }
}

/// The text of a `BEGIN`, `COMMIT` or `ROLLBACK`: a constant, but for a query-log comment.
pub type ControlText = std::borrow::Cow<'static, str>;

/// Text sent as it is, no parameters and nothing prepared: `BEGIN`, `COMMIT`, `ROLLBACK`.
pub trait Raw {
    fn raw_sql(
        &mut self,
        sql: ControlText,
    ) -> impl std::future::Future<Output = std::result::Result<(), sqlx::Error>> + Send;
}

#[cfg(feature = "postgres")]
impl Raw for PgLink {
    async fn raw_sql(&mut self, sql: ControlText) -> std::result::Result<(), sqlx::Error> {
        let sent = sqlx::raw_sql(statement_text(sql)?).execute(&mut *self.conn);
        sent.await.map(|_| ())
    }
}

/// sqlx's `fetch_all`, except that other tasks get their turn. A read that finds data does not wait,
/// so with a server as fast as this side `fetch_all` keeps the thread for the whole result, and no
/// timeout around it can fire. A statement with a receiver gives it each full batch.
macro_rules! read_all {
    ($rows:expr, $receiver:expr, $row:expr) => {{
        let mut rows = $rows;
        let receiver: Option<crate::exec::receive::Receiver> = $receiver;
        if let Some(receiver) = &receiver {
            receiver.restart();
        }
        let mut all: Vec<Row> = Vec::new();
        loop {
            match std::future::poll_fn(|cx| rows.as_mut().poll_next(cx)).await {
                Some(Ok(row)) => {
                    if all.len() == crate::exec::receive::BATCH
                        && let Some(receiver) = &receiver
                    {
                        receiver.take(&mut all);
                    }
                    all.push($row(row));
                }
                Some(Err(error)) => break Err(error),
                None => break Ok(all),
            }
            // A turn costs more than a row: not for every one.
            if all.len() % 8 == 0 {
                tokio::task::consume_budget().await;
            }
        }
    }};
}
use read_all;

/// The one way a statement text built at run time goes to sqlx. A NUL character is refused here:
/// `sqlite3_prepare_v3` stops at it and reports success with no statement and nothing consumed,
/// and sqlx then asks for the rest of the text for ever; PostgreSQL's protocol ends the text
/// there and sqlx reports a lost connection.
fn statement_text<T: AsRef<str>>(
    sql: T,
) -> std::result::Result<sqlx::AssertSqlSafe<T>, sqlx::Error> {
    if sql.as_ref().as_bytes().contains(&0) {
        return Err(sqlx::Error::Protocol(
            "the statement text contains a NUL character".to_owned(),
        ));
    }
    Ok(sqlx::AssertSqlSafe(sql))
}

/// `slots::SlotConn` for a sqlx connection: `execute`, `ping` and `close` are the same on every
/// backend but the dialect errors are translated for; `extra` adds a backend's own methods.
macro_rules! slot_conn {
    ($conn:ty, $link:ident; $dialect:expr $(, $extra:item)*) => {
        impl slots::SlotConn for $conn {
            fn execute<'a>(&'a mut self, sql: &'a str) -> slots::Fut<'a, Result<()>> {
                let sql = sql.to_owned();
                Box::pin(async move {
                    let sent = Raw::raw_sql(self, sql.into()).await;
                    sent.map_err(|e| translate(e, $dialect))
                })
            }
            fn ping(&mut self) -> slots::Fut<'_, bool> {
                Box::pin(async move { sqlx::Connection::ping(&mut *self.$link).await.is_ok() })
            }
            fn close(self) -> slots::Fut<'static, ()> {
                Box::pin(async move {
                    let _ = sqlx::Connection::close(self.$link.into_inner()).await;
                })
            }
            $($extra)*
        }
    };
}

#[cfg(feature = "sqlite")]
slot_conn!(
    SqliteLink, conn;
    Dialect::Sqlite,
    fn ask_cancel_key(&mut self) -> slots::Fut<'_, Option<i64>> {
        Box::pin(async move {
            sqlx::query_scalar("SELECT loco_orm_interrupt_token()")
                .fetch_one(&mut **self)
                .await
                .ok()
        })
    }
);

#[cfg(feature = "postgres")]
slot_conn!(
    PgLink, conn;
    Dialect::Postgres,
    fn cancel_key(&self) -> Option<i64> {
        self.pid
    },
    fn backend_pid(&mut self) -> slots::Fut<'_, Option<i64>> {
        Box::pin(async move {
            if self.pid.is_some() {
                return self.pid;
            }
            let row = sqlx::raw_sql("SELECT pg_backend_pid()::int8")
                .fetch_one(&mut *self.conn)
                .await
                .ok()?;
            sqlx::Row::try_get(&row, 0).ok()
        })
    }
);

/// Rails' `configure_connection`: what runs on every new connection once it is open. Its error fails the
/// checkout (`ConnectionFailed`); nothing of the connection is kept.
#[derive(Clone)]
pub struct ConfigureHook(
    pub  std::sync::Arc<
        dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send>>
            + Send
            + Sync,
    >,
);

impl std::fmt::Debug for ConfigureHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConfigureHook(..)")
    }
}

/// What the driver needs to open a pool.
#[derive(Clone)]
// Each backend reads only its own settings; a single-backend build leaves the others unread.
#[cfg_attr(not(all(feature = "sqlite", feature = "postgres")), allow(dead_code))]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct PoolConfig {
    /// Rails `configure_connection`, run on every new connection.
    pub configure_connection: Option<ConfigureHook>,
    pub url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
    pub idle_timeout: Option<Duration>,
    pub max_lifetime: Option<Duration>,
    pub lock_timeout: Option<Duration>,
    /// PostgreSQL `statement_timeout` for every connection; `None` is the server's own.
    pub statement_timeout: Option<Duration>,
    /// Ping a pooled connection before handing it out (sqlx `test_before_acquire`).
    pub test_before_acquire: bool,
    /// SQLite `journal_mode`; `None` is WAL for file databases.
    pub journal_mode: Option<JournalMode>,
    /// SQLite `synchronous`; `None` is NORMAL for file databases.
    pub synchronous: Option<Synchronous>,
    /// Extra SQLite pragmas `(name, value)`, applied last on every new connection.
    pub pragmas: Vec<(String, String)>,
    /// PostgreSQL session variables `(name, value)` sent as startup options.
    pub session_variables: Vec<(String, String)>,
    /// SQLite: double-quoted strings are errors (`loco-orm-sqlite-ffi`).
    pub strict_strings: bool,
    /// SQLite: open the database read only.
    pub read_only: bool,
    /// SQLite shared-cache mode.
    pub shared_cache: bool,
    /// Prepared statements cached per connection (LRU).
    pub statement_cache_capacity: usize,
    /// The caller's word that a pooler in between runs in session mode.
    pub session_pooler: bool,
    /// `DefaultTimezone::Local`: PostgreSQL keeps the server's session time zone.
    pub local_timezone: bool,
    /// PostgreSQL: a plain multi-row `INSERT` of at least this many rows is sent as `COPY`.
    pub copy_threshold: Option<usize>,
    /// PostgreSQL: a statement round-trip that takes longer than this fails with
    /// `ConnectionLost` and its connection is discarded; `None` waits.
    pub client_timeout: Option<Duration>,
    /// SQLite: rows buffered between a connection's worker thread and the caller.
    pub row_buffer_size: usize,
    /// Rails' pool: nothing kept open after the first check, not active (see `ConnectOptions::lazy_pool`).
    pub lazy: bool,
    /// Rails `keepalive`.
    pub keepalive: Option<Duration>,
    /// Rails `reaping_frequency`: `None` unset, `Some(None)` no reaper.
    #[allow(clippy::option_option, reason = "outer: not given; inner: value")]
    pub reaping: Option<Option<Duration>>,
    /// `max_connections: nil`.
    pub unlimited: bool,
    /// Rails `pool_jitter`.
    pub max_age_jitter: f64,
}

/// SQLite `journal_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalMode {
    /// Roll back by deleting the journal file.
    Delete,
    /// Roll back by truncating the journal file to zero length.
    Truncate,
    /// Roll back by zeroing the journal header and keeping the file.
    Persist,
    /// Keep the journal in memory.
    Memory,
    /// Write-ahead log: readers do not block the writer (the default for file databases).
    Wal,
    /// No rollback journal.
    Off,
}

#[cfg_attr(not(all(feature = "sqlite", feature = "postgres")), allow(dead_code))]
impl JournalMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Delete => "DELETE",
            Self::Truncate => "TRUNCATE",
            Self::Persist => "PERSIST",
            Self::Memory => "MEMORY",
            Self::Wal => "WAL",
            Self::Off => "OFF",
        }
    }
}

/// SQLite `synchronous`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Synchronous {
    /// Hand writes to the operating system and carry on.
    Off,
    /// With WAL, a power loss can lose the last commits but never corrupts (the default for
    /// file databases, as in Rails 8).
    Normal,
    /// SQLite's own default.
    Full,
    /// `Full`, and also sync the directory holding the journal.
    Extra,
}

#[cfg_attr(not(all(feature = "sqlite", feature = "postgres")), allow(dead_code))]
impl Synchronous {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Normal => "NORMAL",
            Self::Full => "FULL",
            Self::Extra => "EXTRA",
        }
    }
}

/// Refuse a PostgreSQL URL with an `@` after the place of its user and password, or with a parameter
/// that asks for TLS in a way the driver would pass over.
///
/// # Errors
/// `Error::Configuration`, which does not repeat the URL.
pub fn refuse_wrong_url(url: &str) -> Result<()> {
    refuse_unknown_tls(url)?;
    let after_scheme = url.split_once(':').map_or(url, |(_, rest)| rest);
    let address = after_scheme.split('?').next().unwrap_or_default();
    let wrong = match address.strip_prefix("//") {
        None if address.contains('@') => "it needs `//` after `postgres:`",
        Some(rest)
            if rest
                .split_once('/')
                .is_some_and(|(_, path)| path.contains('@')) =>
        {
            "it has an `@` after the first `/`"
        }
        _ => return Ok(()),
    };
    Err(Error::Configuration(format!(
        "malformed database URL: {wrong}. Write `postgres://user:password@host:5432/database`, with \
         `@` as `%40`, `/` as `%2F` and `:` as `%3A` in a name or a password"
    )))
}

/// The driver leaves out a parameter it does not know, and connects without TLS for `sslmod=require`
/// or `ssl=true`.
fn refuse_unknown_tls(url: &str) -> Result<()> {
    const KNOWN: [&str; 9] = [
        "sslmode",
        "ssl-mode",
        "sslrootcert",
        "ssl-root-cert",
        "ssl-ca",
        "sslcert",
        "ssl-cert",
        "sslkey",
        "ssl-key",
    ];
    // Of libpq, and no weaker when left out.
    const HARMLESS: [&str; 6] = [
        "sslpassword",
        "sslsni",
        "sslcompression",
        "sslnegotiation",
        "sslcertmode",
        "gssencmode",
    ];
    let query = url.split_once('?').map_or("", |(_, query)| query);
    let query = query.split('#').next().unwrap_or_default();
    for name in query.split('&').filter_map(|pair| pair.split('=').next()) {
        let lower = name.to_ascii_lowercase();
        let about_tls = lower.contains("ssl") || lower.contains("tls") || lower.ends_with("mode");
        if about_tls
            && !name.starts_with("options")
            && !KNOWN.contains(&name)
            && !HARMLESS.contains(&name)
        {
            return Err(Error::Configuration(format!(
                "the database URL has an unknown parameter `{name}`, and the connection would not \
                 be encrypted as it asks. Write `sslmode=require` (or `verify-full`), with \
                 `sslrootcert`, `sslcert` and `sslkey` for certificates"
            )));
        }
    }
    Ok(())
}

/// The dialect a URL names.
///
/// A PostgreSQL URL whose user and password are not where they belong is refused: the driver would
/// take them for the name of a database, which the server and its log repeat.
pub fn dialect_of(url: &str) -> Result<Dialect> {
    if url.starts_with("sqlite:") {
        Ok(Dialect::Sqlite)
    } else if url.starts_with("postgres:") || url.starts_with("postgresql:") {
        refuse_wrong_url(url)?;
        Ok(Dialect::Postgres)
    } else if let Some((scheme, _)) = url.split_once("://")
        && scheme != "sqlite3"
    {
        Err(crate::database_url::adapter_not_found(
            &scheme.replace('-', "_"),
        ))
    } else {
        Err(Error::Configuration(
            "unsupported database URL scheme; expected sqlite: or postgres:".to_string(),
        ))
    }
}

#[cfg(not(all(feature = "sqlite", feature = "postgres")))]
fn disabled(feature: &'static str) -> Error {
    Error::Configuration(format!(
        "loco-orm was built without the `{feature}` feature"
    ))
}

/// A connection pool.
pub enum Pool {
    #[cfg(feature = "sqlite")]
    Sqlite(SqlitePool),
    #[cfg(feature = "postgres")]
    Postgres(PgPool, PgOpts),
}

/// Rows handed over one at a time. Over a pool the statement runs on a connection the
/// cursor holds until it is drained or dropped; anywhere else the rows were read already.
pub struct RowCursor {
    rows: Cursor,
    /// The statement's event, and the rows handed over so far: told once it ends.
    told: Option<(Box<crate::exec::instrument::Pending>, u64)>,
}

enum Cursor {
    Buffered(std::vec::IntoIter<Row>),
    #[cfg(feature = "sqlite")]
    Direct(Box<sqlite::DirectCursor>),
    Live {
        rows: tokio::sync::mpsc::Receiver<Result<Row>>,
        /// Stopped with the cursor. `None`: it sees the receiver go and ends by itself.
        task: Option<tokio::task::JoinHandle<()>>,
    },
}

impl RowCursor {
    pub(crate) fn buffered(rows: Vec<Row>) -> Self {
        Self::of(Cursor::Buffered(rows.into_iter()))
    }

    const fn of(rows: Cursor) -> Self {
        Self { rows, told: None }
    }

    /// Tell `pending` when the statement ends: at its last row, its error, or when this is dropped.
    pub(crate) fn tell(mut self, pending: Option<crate::exec::instrument::Pending>) -> Self {
        self.told = pending.map(|pending| (Box::new(pending), 0));
        self
    }

    /// The next row; `None` once the statement has no more.
    pub(crate) async fn next(&mut self) -> Result<Option<Row>> {
        let next = match &mut self.rows {
            Cursor::Buffered(rows) => Ok(rows.next()),
            #[cfg(feature = "sqlite")]
            Cursor::Direct(rows) => rows.next().await,
            Cursor::Live { rows, .. } => rows.recv().await.transpose(),
        };
        match &next {
            Ok(Some(_)) => {
                if let Some((_, read)) = &mut self.told {
                    *read += 1;
                }
            }
            Ok(None) => {
                if let Some(error) = self.end(None) {
                    return Err(error);
                }
            }
            Err(error) => {
                self.end(Some(error));
            }
        }
        next
    }

    /// Tell the event, once; the error a subscriber answered.
    fn end(&mut self, error: Option<&Error>) -> Option<Error> {
        let (pending, read) = self.told.take()?;
        pending.streamed(read, error)
    }
}

impl Drop for RowCursor {
    fn drop(&mut self) {
        if let Cursor::Live {
            task: Some(task), ..
        } = &self.rows
        {
            task.abort();
        }
        self.end(None);
    }
}

const CURSOR_AHEAD: usize = 16;

impl Pool {
    /// The pool's Rails-shaped operations, whatever its dialect.
    pub(crate) fn ops(&self) -> &dyn slots::PoolOps {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => &pool.slots,
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => pool,
        }
    }

    /// Replace this pool's warning policy and return the previous one. SQLite has no server
    /// notices, so it keeps nothing and returns the default.
    #[cfg_attr(
        not(feature = "postgres"),
        allow(unused_variables, clippy::needless_pass_by_value)
    )]
    pub(crate) fn set_warnings(
        &self,
        policy: self::warnings::WarningPolicy,
    ) -> self::warnings::WarningPolicy {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(_) => self::warnings::WarningPolicy::default(),
            #[cfg(feature = "postgres")]
            Self::Postgres(_, o) => {
                let mut slot = o
                    .warnings
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                std::mem::replace(&mut *slot, policy)
            }
        }
    }

    /// Run a read on one acquired connection and stream its rows. The acquire happens
    /// here, so a pool with no free connection fails now with `PoolTimeout`. Also how long it waited.
    pub(crate) async fn stream(&self, statement: Statement) -> Result<(RowCursor, Duration)> {
        stored::check(&statement, self.dialect())?;
        let began = std::time::Instant::now();
        let waited;
        let (tx, rows) = tokio::sync::mpsc::channel(CURSOR_AHEAD);
        let task = match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                // A stream takes no turn, so what it waited is taken off nothing.
                let mut conn = sqlite_acquire(pool, &mut Duration::default()).await?;
                waited = began.elapsed();
                sqlite::note_session_state(conn.marks(), statement.sql.as_str());
                conn = match pool.stream_direct(&statement, conn) {
                    Ok(rows) => return Ok((RowCursor::of(Cursor::Direct(Box::new(rows))), waited)),
                    Err(conn) => conn,
                };
                Some(tokio::spawn(async move {
                    sqlite::stream_into(&mut **conn, statement, tx).await;
                }))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, o) => {
                let mut conn = pg_acquire(pool, o).await?;
                waited = began.elapsed();
                let opts = o.clone();
                tokio::spawn(async move {
                    let mut on = conn.flight();
                    // Rows left on the server: the unlanded flight stops the statement.
                    if postgres::stream_into(&mut **on, statement, tx, &opts).await {
                        on.land(slots::End::Answered);
                    }
                });
                None
            }
        };
        Ok((RowCursor::of(Cursor::Live { rows, task }), waited))
    }
}

/// A client deadline and the flag a missed one sets on the pool (`PgOpts::lost`).
pub type Deadline = (Duration, std::sync::Arc<std::sync::atomic::AtomicBool>);

/// Per-pool PostgreSQL settings every call site needs.
#[cfg(feature = "postgres")]
#[derive(Clone, Debug)]
pub struct PgOpts {
    pub(crate) copy_at: Option<usize>,
    pub(crate) timeout: Option<Duration>,
    /// Set when a returned connection failed its deadline ping, cleared by the next acquire
    /// that gets a connection: the next connect is then bounded by the deadline.
    pub(crate) lost: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set when the connections go through a pooler ([`PgLink::pid`]).
    pub(crate) pooled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Prepared statements are off.
    pub(crate) unprepared: bool,
    /// Column types read for `COPY`, per table; cleared with the schema cache.
    pub(crate) types: std::sync::Arc<postgres::TypeCache>,
    /// What to do with a server warning; shared by every handle on the pool.
    pub(crate) warnings: self::warnings::Slot,
    pub(crate) url: std::sync::Arc<str>,
}

/// The lease ready to run a statement: one left running by a dropped caller is waited for first.
/// The statement counts as running until [`landed`]; a caller dropped before that has it cancelled.
#[cfg(feature = "postgres")]
async fn flight(conn: &mut PgLease) -> Result<slots::Flight<'_, PgLink>> {
    if conn.is_adrift() && !conn.recover().await {
        return Err(not_begun());
    }
    Ok(conn.flight())
}

/// The statement on `on` came back with `out`. A lost connection is closed on release; one that
/// missed the client deadline (`limit`) may still be working, so its statement is cancelled first.
#[cfg(feature = "postgres")]
fn landed<T>(on: slots::Flight<'_, PgLink>, limit: Option<Duration>, out: Result<T>) -> Result<T> {
    on.land(match &out {
        Err(Error::ConnectionLost { .. }) if limit.is_some() => slots::End::Expired,
        Err(Error::ConnectionLost { .. }) => slots::End::Lost,
        _ => slots::End::Answered,
    });
    out
}

/// One round-trip, pinned where its caller keeps it. [`bounded`] and [`warnings::watch`] await it in
/// more than one place: a future taken by value would be stored, and compiled, once for each.
#[cfg(feature = "postgres")]
type Work<'a, T> = std::pin::Pin<&'a mut (dyn std::future::Future<Output = Result<T>> + Send + 'a)>;

/// Run one statement round-trip under the client deadline. On expiry the future is dropped
/// (its connection goes through the pool's release check, which discards it) and the caller
/// gets the connection-lost error of `phase`.
#[cfg(feature = "postgres")]
async fn bounded<T>(
    limit: Option<Duration>,
    phase: crate::error::Phase,
    work: Work<'_, T>,
) -> Result<T> {
    match limit {
        None => work.await,
        Some(d) => tokio::time::timeout(d, work)
            .await
            .unwrap_or(Err(Error::ConnectionLost { phase })),
    }
}

/// A connection from the pool. With a client deadline, once a returned connection has failed
/// its ping (the path is dead) the next acquire is bounded by the deadline, so a reconnect into
/// a blackhole is `ConnectionLost` too. Otherwise the wait is `acquire_timeout`: a
/// saturated pool is waiting for a free connection, not for the network.
#[cfg(feature = "postgres")]
fn pg_acquire<'a>(
    pool: &'a PgPool,
    opts: &'a PgOpts,
) -> impl std::future::Future<Output = Result<PgLease>> + Send + 'a {
    once(pg_acquire_inner(pool, opts))
}

#[cfg(feature = "postgres")]
async fn pg_acquire_inner(pool: &PgPool, opts: &PgOpts) -> Result<PgLease> {
    use std::sync::atomic::Ordering;
    // Nothing has been sent yet, so a connection that fails here is `BeforeSend`.
    let work = pin!(pool.checkout());
    let out = match opts.timeout {
        // The ping that sets the flag runs after the release, so an acquire already waiting
        // watches for it: once the path is known dead it has one more deadline to connect.
        Some(d) => {
            let dead = async {
                while !opts.lost.load(Ordering::Acquire) {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                tokio::time::sleep(d).await;
            };
            tokio::select! {
                out = work => out,
                () = dead => Err(Error::ConnectionLost { phase: crate::error::Phase::BeforeSend }),
            }
        }
        None => work.await,
    };
    if out.is_ok() {
        opts.lost.store(false, Ordering::Release);
        crate::exec::carry::reached();
    }
    out
}

/// One pooled connection.
pub enum Conn {
    #[cfg(feature = "sqlite")]
    Sqlite(SqliteLease, write_queue::Writer),
    #[cfg(feature = "postgres")]
    Postgres(Option<PgLease>, PgOpts),
}

/// An open transaction. Dropping it rolls back.
pub enum Tx {
    #[cfg(feature = "sqlite")]
    Sqlite(opentx::SqliteTx),
    #[cfg(feature = "postgres")]
    Postgres(Option<opentx::PgTx>, PgOpts),
    /// A connection taken out of the pool whose `BEGIN` has not been sent: nothing is open
    /// on the database yet (lazy transactions). Dropping it sends nothing.
    Pending(Conn),
    /// A savepoint on the connection of a pinned [`Db`](crate::Db), in place of a `BEGIN` on one
    /// of its own.
    Nested(Box<crate::exec::pinned::Nested>),
    /// A `BEGIN` that failed took the connection with it.
    Gone,
}

impl Pool {
    const fn dialect(&self) -> Dialect {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(..) => Dialect::Sqlite,
            #[cfg(feature = "postgres")]
            Self::Postgres(..) => Dialect::Postgres,
        }
    }

    pub(crate) async fn connect(config: &PoolConfig) -> Result<Self> {
        match dialect_of(&config.url)? {
            #[cfg(feature = "sqlite")]
            Dialect::Sqlite => Ok(Self::Sqlite(sqlite::connect(config).await?)),
            #[cfg(not(feature = "sqlite"))]
            Dialect::Sqlite => Err(disabled("sqlite")),
            #[cfg(feature = "postgres")]
            Dialect::Postgres => {
                let lost = std::sync::Arc::<std::sync::atomic::AtomicBool>::default();
                let pooled = std::sync::Arc::<std::sync::atomic::AtomicBool>::default();
                Ok(Self::Postgres(
                    postgres::connect(config, lost.clone(), pooled.clone()).await?,
                    PgOpts {
                        pooled,
                        unprepared: config.statement_cache_capacity == 0,
                        copy_at: config.copy_threshold,
                        timeout: config.client_timeout,
                        lost,
                        types: std::sync::Arc::default(),
                        warnings: std::sync::Arc::default(),
                        url: config.url.as_str().into(),
                    },
                ))
            }
            #[cfg(not(feature = "postgres"))]
            Dialect::Postgres => Err(disabled("postgres")),
        }
    }

    pub(crate) async fn fetch(&self, statement: Statement) -> Result<Vec<Row>> {
        stored::check(&statement, self.dialect())?;
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut waited = Duration::ZERO;
                if let Some(rows) = pool.try_direct(&statement, &mut waited).await? {
                    return Ok(rows);
                }
                let mut conn = sqlite_acquire(pool, &mut waited).await?;
                sqlite::note_session_state(pool.marks(), statement.sql.as_str());
                let _turn = pool.turn_for(&statement, &mut conn, waited).await?;
                sqlite::fetch(&mut **conn, statement, sqlite::Answer::Checked).await
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, o) => {
                let mut conn = pg_acquire(pool, o).await?;
                let mut on = flight(&mut conn).await?;
                let out = bounded(
                    o.timeout,
                    Phase::BeforeSend,
                    pin!(postgres::fetch(&mut **on, statement, o)),
                )
                .await;
                landed(on, o.timeout, out)
            }
        }
    }

    /// [`Pool::fetch`] on a connection acquired first, with the time the acquire took (Rails
    /// `payload[:lock_wait]`). Only the statement-event path asks for it.
    pub(crate) async fn fetch_waited(&self, statement: Statement) -> Result<(Vec<Row>, Duration)> {
        stored::check(&statement, self.dialect())?;
        let started = std::time::Instant::now();
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut waited = Duration::ZERO;
                if let Some(rows) = pool.try_direct(&statement, &mut waited).await? {
                    return Ok((rows, started.elapsed()));
                }
                let mut conn = sqlite_acquire(pool, &mut waited).await?;
                let acquired = started.elapsed();
                sqlite::note_session_state(pool.marks(), statement.sql.as_str());
                let _turn = pool.turn_for(&statement, &mut conn, waited).await?;
                Ok((
                    sqlite::fetch(&mut **conn, statement, sqlite::Answer::Checked).await?,
                    acquired,
                ))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, o) => {
                let mut conn = pg_acquire(pool, o).await?;
                let waited = started.elapsed();
                let mut on = flight(&mut conn).await?;
                let out = bounded(
                    o.timeout,
                    Phase::BeforeSend,
                    pin!(postgres::fetch(&mut **on, statement, o)),
                )
                .await;
                let out = landed(on, o.timeout, out);
                Ok((out?, waited))
            }
        }
    }

    pub(crate) async fn fetch_first(&self, statement: Statement) -> Result<Option<Row>> {
        stored::check(&statement, self.dialect())?;
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut waited = Duration::ZERO;
                if let Some(rows) = pool.try_direct(&statement, &mut waited).await? {
                    return Ok(rows.into_iter().next());
                }
                let mut conn = sqlite_acquire(pool, &mut waited).await?;
                sqlite::note_session_state(pool.marks(), statement.sql.as_str());
                let _turn = pool.turn_for(&statement, &mut conn, waited).await?;
                sqlite::fetch_first(&mut **conn, statement).await
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, o) => {
                let mut conn = pg_acquire(pool, o).await?;
                let mut on = flight(&mut conn).await?;
                let out = bounded(
                    o.timeout,
                    Phase::BeforeSend,
                    pin!(postgres::fetch_first(&mut **on, statement, o)),
                )
                .await;
                landed(on, o.timeout, out)
            }
        }
    }

    pub(crate) async fn execute(&self, statement: Statement) -> Result<u64> {
        stored::check(&statement, self.dialect())?;
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut waited = Duration::ZERO;
                if let Some(changed) = pool.try_execute(&statement, &mut waited).await? {
                    return Ok(changed);
                }
                let mut conn = sqlite_acquire(pool, &mut waited).await?;
                sqlite::note_session_state(pool.marks(), statement.sql.as_str());
                let _turn = pool.turn_for(&statement, &mut conn, waited).await?;
                sqlite::execute(&mut **conn, statement).await
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, copy_at) => {
                if let Some(plan) = postgres::copy_plan(&statement, copy_at.copy_at) {
                    let mut conn = pg_acquire(pool, copy_at).await?;
                    copy(&mut conn, plan, statement, copy_at).await
                } else {
                    let mut conn = pg_acquire(pool, copy_at).await?;
                    let brief = postgres::answers_briefly(statement.sql.as_str());
                    let mut on = flight(&mut conn).await?.brief(brief);
                    let out = bounded(
                        copy_at.timeout,
                        Phase::AutocommitWrite,
                        pin!(postgres::execute(&mut **on, statement, copy_at)),
                    )
                    .await;
                    landed(on, copy_at.timeout, out)
                }
            }
        }
    }

    pub(crate) async fn acquire(&self) -> Result<Conn> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut waited = Duration::ZERO;
                let conn = sqlite_acquire(pool, &mut waited).await?;
                Ok(Conn::Sqlite(conn, pool.writer(waited)))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, copy_at) => Ok(Conn::Postgres(
                Some(pg_acquire(pool, copy_at).await?),
                copy_at.clone(),
            )),
        }
    }

    /// [`acquire`](Self::acquire) with one attempt to connect (Rails `reconnect!`).
    pub(crate) async fn acquire_once(&self) -> Result<Conn> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                let mut conn = pool.checkout_once().await?;
                pool.unhurried(&mut conn).await?;
                Ok(Conn::Sqlite(conn, pool.writer(Duration::ZERO)))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, copy_at) => Ok(Conn::Postgres(
                Some(pool.checkout_once().await?),
                copy_at.clone(),
            )),
        }
    }

    /// A connection whose `BEGIN` is sent later by [`Tx::materialize`].
    pub(crate) async fn begin_pending(&self) -> Result<Tx> {
        Ok(Tx::Pending(self.acquire().await?))
    }

    /// Forget the column types read for `COPY` (schema-cache reset).
    pub(crate) fn clear_copy_types(&self) {
        #[cfg(feature = "postgres")]
        #[cfg_attr(not(feature = "sqlite"), allow(irrefutable_let_patterns))]
        if let Self::Postgres(_, copy) = self {
            copy.types.clear();
        }
    }

    pub(crate) async fn close(&self) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.close().await,
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => pool.close().await,
        }
    }

    /// Empty the statement cache of every idle connection (Rails `clear_cache!`); a
    /// connection in use keeps its statements until it is next cleared.
    pub(crate) async fn clear_statements(&self) {
        use sqlx::Connection as _;
        macro_rules! clear {
            ($pool:expr) => {{
                let mut held = Vec::new();
                // A connection that has just finished a statement may still be on its way back to
                // the pool: wait a moment for it (only when the pool has one open).
                if $pool.size() > 0
                    && let Ok(Ok(conn)) = tokio::time::timeout(
                        std::time::Duration::from_millis(100),
                        $pool.checkout_within(std::time::Duration::from_millis(100)),
                    )
                    .await
                {
                    held.push(conn);
                }
                while let Some(conn) = $pool.try_checkout().await {
                    held.push(conn);
                }
                for conn in &mut held {
                    conn.clear_cached_statements().await.ok();
                }
            }};
        }
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => clear!(pool),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => clear!(pool),
        }
    }

    /// Close idle connections, keeping `keep` of them open (Rails `flush!` with
    /// `min_connections` kept). Connections in use are not touched. Returns how many closed.
    pub(crate) async fn flush(&self, keep: usize) -> usize {
        macro_rules! flush {
            ($pool:expr) => {{
                let mut held = Vec::new();
                while let Some(conn) = $pool.try_checkout().await {
                    held.push(conn);
                }
                let mut closed = 0;
                for (n, conn) in held.iter_mut().enumerate() {
                    if n >= keep {
                        conn.discard();
                        closed += 1;
                    }
                }
                drop(held);
                // Rails `disconnect!` is done when it returns: the sockets close in the background,
                // so wait for them.
                $pool.settle_closing().await;
                closed
            }};
        }
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => flush!(pool),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => flush!(pool),
        }
    }

    /// Open connections until `target` exist (Rails `prepopulate`). Returns the size reached.
    pub(crate) async fn prepopulate(&self, target: u32) -> Result<u32> {
        let mut held = Vec::new();
        while self.status().0 < target {
            held.push(self.acquire().await?);
        }
        drop(held);
        Ok(self.status().0)
    }

    /// Ping every idle connection now and close the ones that fail (the work of one
    /// keepalive tick). Returns how many were closed.
    pub(crate) async fn ping_idle(&self) -> usize {
        use sqlx::Connection as _;
        macro_rules! ping {
            ($pool:expr) => {{
                let mut held = Vec::new();
                while let Some(conn) = $pool.try_checkout().await {
                    held.push(conn);
                }
                let mut closed = 0;
                for conn in &mut held {
                    if conn.ping().await.is_err() {
                        conn.discard();
                        closed += 1;
                    }
                }
                closed
            }};
        }
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => ping!(pool),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => ping!(pool),
        }
    }

    /// Whether the pool was closed.
    pub(crate) fn is_closed(&self) -> bool {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.is_closed(),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => pool.is_closed(),
        }
    }

    /// See [`slots::SlotPool::track`].
    pub(crate) fn track(&self) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.track(),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => pool.track(),
        }
    }

    /// Stops what runs on the pool's tracked connections, and on the one `held` names.
    pub(crate) async fn cancel_running(&self, held: Option<i64>) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => {
                for token in pool.busy_keys().into_iter().chain(held) {
                    // A connection that has closed since has nothing left to stop.
                    let _ = loco_orm_sqlite_ffi::interrupt::interrupt(token);
                }
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => {
                for pid in pool.busy_keys().into_iter().chain(held) {
                    pool.cancel(pid).await;
                }
            }
        }
    }

    /// See [`slots::SlotPool::seal`].
    pub(crate) fn seal(&self, seal: Option<slots::Seal>) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.seal(seal),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => pool.seal(seal),
        }
    }

    /// A handle to the same pool (the driver pools are reference counted).
    pub(crate) fn share(&self) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => Self::Sqlite(pool.clone()),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, o) => Self::Postgres(pool.clone(), o.clone()),
        }
    }

    /// `(size, idle)`.
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    pub(crate) fn status(&self) -> (u32, usize) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => (pool.size() as u32, pool.num_idle()),
            #[cfg(feature = "postgres")]
            Self::Postgres(pool, _) => (pool.size() as u32, pool.num_idle()),
        }
    }
}

impl Conn {
    const fn dialect(&self) -> Dialect {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(..) => Dialect::Sqlite,
            #[cfg(feature = "postgres")]
            Self::Postgres(..) => Dialect::Postgres,
        }
    }

    /// The pool slot this connection is checked out of (Rails: the leased adapter object): stable while the slot
    /// is leased, and the same for any later lease of the same slot.
    pub(crate) fn slot_id(&self) -> u64 {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, _) => slots::LeaseOps::id(conn),
            #[cfg(feature = "postgres")]
            Self::Postgres(conn, _) => conn.as_ref().map_or(0, slots::LeaseOps::id),
        }
    }

    /// Give a dead connection up now: it leaves the pool's count at once (sqlx `detach`) instead of
    /// when it is dropped and closed, so its replacement can use the slot. SQLite has no
    /// connection that dies under the pool; it is only retired.
    pub(crate) fn discard(&mut self) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, _) => conn.discard(),
            #[cfg(feature = "postgres")]
            Self::Postgres(conn, _) => {
                if let Some(mut conn) = conn.take() {
                    conn.discard();
                }
            }
        }
    }

    /// [`discard`](Self::discard), with a SQLite connection closed by the time this returns.
    pub(crate) async fn close_now(&mut self) {
        self.discard();
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, _) => conn.close_now().await,
            #[cfg(feature = "postgres")]
            Self::Postgres(..) => {}
        }
    }

    /// A SQLite connection opened again in its own slot (the pool may hold only this one).
    #[cfg(feature = "sqlite")]
    pub(crate) async fn reopen_sqlite(&mut self) -> Option<Result<()>> {
        match self {
            Self::Sqlite(conn, _) => Some(conn.reopen().await),
            #[cfg(feature = "postgres")]
            Self::Postgres(..) => None,
        }
    }

    /// Close this connection when it goes back to the pool instead of keeping it (Rails
    /// `pool.recycle!` / `retire_old_connections`). With a [`Conn::cancel_key`], first stop the
    /// statement a dropped future left running, the connection still checked out.
    pub(crate) fn retire(&mut self, cancel: Option<i64>) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, _) => {
                if let Some(token) = cancel {
                    // Whether the connection was still open does not matter: it is retired next.
                    let _ = loco_orm_sqlite_ffi::interrupt::interrupt(token);
                }
                conn.discard();
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(slot, _) => {
                if cancel.is_none() {
                    return slot.iter_mut().for_each(slots::Lease::discard);
                }
                if let Some(mut conn) = slot.take() {
                    // A flight that never lands: the lease cancels it, then closes.
                    drop(conn.flight());
                }
            }
        }
    }

    /// The backend pid (PostgreSQL) or interrupt token (SQLite) `retire` cancels with, untraced.
    pub(crate) async fn cancel_key(&mut self) -> Option<i64> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, _) => {
                if !conn.connected() {
                    return None;
                }
                let key = sqlx::query_scalar("SELECT loco_orm_interrupt_token()");
                key.fetch_one(&mut ***conn).await.ok()
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(conn, _) => conn
                .as_ref()
                .and_then(|c| slots::SlotConn::cancel_key(&**c)),
        }
    }

    pub(crate) async fn fetch(&mut self, statement: Statement) -> Result<Vec<Row>> {
        stored::check(&statement, self.dialect())?;
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, writer) => {
                sqlite::note_session_state(conn.marks(), statement.sql.as_str());
                let joined = writer.join(statement.sql.as_str()).await?;
                conn.hurry(joined.left, writer.limit()).await?;
                let out = sqlite::fetch(&mut ***conn, statement, sqlite::Answer::Checked).await;
                writer.ran(&joined, out.is_ok());
                out
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(conn, o) => {
                let mut on = flight(live(conn)?).await?;
                let out = bounded(
                    o.timeout,
                    Phase::BeforeSend,
                    pin!(postgres::fetch(&mut **on, statement, o)),
                )
                .await;
                landed(on, o.timeout, out)
            }
        }
    }

    pub(crate) async fn execute(&mut self, statement: Statement) -> Result<u64> {
        stored::check(&statement, self.dialect())?;
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(conn, writer) => {
                sqlite::note_session_state(conn.marks(), statement.sql.as_str());
                let joined = writer.join(statement.sql.as_str()).await?;
                conn.hurry(joined.left, writer.limit()).await?;
                let out = sqlite::execute(&mut ***conn, statement).await;
                writer.ran(&joined, out.is_ok());
                out
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(slot, copy_at) => {
                if let Some(plan) = postgres::copy_plan(&statement, copy_at.copy_at) {
                    return copy(live(slot)?, plan, statement, copy_at).await;
                }
                let brief = postgres::answers_briefly(statement.sql.as_str());
                let mut on = flight(live(slot)?).await?.brief(brief);
                let out = bounded(
                    copy_at.timeout,
                    Phase::AutocommitWrite,
                    pin!(postgres::execute(&mut **on, statement, copy_at)),
                )
                .await;
                landed(on, copy_at.timeout, out)
            }
        }
    }
}

impl Tx {
    /// Whether the `BEGIN` has not been sent.
    pub(crate) fn is_pending(&self) -> bool {
        match self {
            Self::Pending(_) => true,
            Self::Nested(tx) => tx.is_pending(),
            _ => false,
        }
    }

    /// Send the `BEGIN` of a pending transaction (`sql`: `BEGIN IMMEDIATE`, `BEGIN ISOLATION
    /// LEVEL ..`). A transaction already begun is left alone. If the `BEGIN` fails the
    /// connection goes with it.
    pub(crate) async fn materialize(&mut self, sql: ControlText) -> Result<()> {
        if let Self::Nested(tx) = self {
            return if tx.is_pending() {
                tx.open(sql).await
            } else {
                Ok(())
            };
        }
        let Self::Pending(_) = self else {
            return Ok(());
        };
        let Self::Pending(conn) = std::mem::replace(self, Self::Gone) else {
            return Ok(());
        };
        match conn {
            #[cfg(feature = "sqlite")]
            Conn::Sqlite(mut conn, mut writer) => {
                let started = std::time::Instant::now();
                // A `BEGIN` that fails drops the writer, and its turn, with the connection.
                let joined = writer.join(&sql).await?;
                conn.hurry(joined.left, writer.limit()).await?;
                let keep = sqlite::is_the_database(conn.marks());
                // The transaction begins here: a caller dropped from now on takes the connection with it.
                conn.set_unfinished(!keep);
                conn.attach().await;
                conn.set_unfinished(false);
                let tx = opentx::SqliteTx::begin(conn, sql, None, writer, keep)
                    .await
                    .map_err(|e| {
                        locked_for(
                            begin_error(translate(e, Dialect::Sqlite)),
                            started.elapsed(),
                        )
                    })?;
                *self = Self::Sqlite(tx);
            }
            #[cfg(feature = "postgres")]
            Conn::Postgres(conn, copy_at) => {
                let conn = conn.ok_or_else(not_begun)?;
                // Under the deadline like any round-trip: on expiry the half-begun
                // transaction is dropped, and its drop rolls back or closes the connection.
                let deadline = copy_at.timeout.map(|d| (d, copy_at.lost.clone()));
                let tx = bounded(
                    copy_at.timeout,
                    Phase::InTransaction,
                    pin!(async {
                        opentx::PgTx::begin(conn, sql, deadline, (), false)
                            .await
                            .map_err(|e| begin_error(translate(e, Dialect::Postgres)))
                    }),
                )
                .await?;
                *self = Self::Postgres(Some(tx), copy_at);
            }
        }
        Ok(())
    }

    pub(crate) async fn fetch(&mut self, statement: Statement) -> Result<Vec<Row>> {
        let out = in_transaction(once(self.fetch_inner(statement)).await);
        self.abandon_if_lost(&out);
        out
    }

    /// The pool slot this transaction's connection is checked out of (0 when it has none).
    pub(crate) fn slot_id(&self) -> u64 {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => tx.slot(),
            #[cfg(feature = "postgres")]
            Self::Postgres(tx, _) => tx.as_ref().map_or(0, opentx::PgTx::slot),
            Self::Pending(conn) => conn.slot_id(),
            Self::Nested(tx) => tx.slot_id(),
            Self::Gone => 0,
        }
    }

    /// Close this transaction's connection without a rollback: it leaves the pool (a test fault, Rails'
    /// "connection removed from pool").
    pub(crate) fn throw_away(&mut self) {
        match std::mem::replace(self, Self::Gone) {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => tx.throw_away(),
            #[cfg(feature = "postgres")]
            Self::Postgres(Some(tx), _) => tx.throw_away(),
            _ => {}
        }
    }

    /// Roll back a transaction whose caller is gone, on its connection as it was left. Nothing to
    /// answer: a connection that cannot roll back is closed, which does.
    pub(crate) async fn abandon(self) {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => tx.abandon().await,
            #[cfg(feature = "postgres")]
            Self::Postgres(Some(tx), _) => tx.abandon().await,
            _ => {}
        }
    }

    /// A transaction whose connection was lost has nothing left to commit or roll back: drop
    /// it now, so the later rollback does not wait on a dead socket. The pool's release check
    /// closes the connection.
    fn abandon_if_lost<T>(&mut self, out: &Result<T>) {
        #[cfg(feature = "postgres")]
        if let (Err(Error::ConnectionLost { .. }), Self::Postgres(slot, _)) = (out, &mut *self) {
            slot.take();
        }
        #[cfg(not(feature = "postgres"))]
        let _ = out;
    }

    /// Refuse a value the database would not give back, before the transaction is touched.
    fn check(&self, statement: &Statement) -> Result<()> {
        let dialect = match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(_) => Dialect::Sqlite,
            #[cfg(feature = "postgres")]
            Self::Postgres(..) => Dialect::Postgres,
            Self::Pending(conn) => conn.dialect(),
            // The connection it runs on checks it.
            Self::Nested(_) | Self::Gone => return Ok(()),
        };
        stored::check(statement, dialect)
    }

    async fn fetch_inner(&mut self, statement: Statement) -> Result<Vec<Row>> {
        self.check(&statement)?;
        match self {
            Self::Nested(tx) => tx.fetch(statement).await,
            Self::Pending(_) | Self::Gone => Err(not_begun()),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => {
                sqlite::note_tx_state(tx, statement.sql.as_str());
                let joined = tx.place().join(statement.sql.as_str()).await?;
                let limit = tx.place().limit();
                tx.link().hurry(joined.left, limit).await?;
                let out = if let Some(rows) = tx.run(&statement).await {
                    rows.map(|rows| {
                        rows.map_or_else(Vec::new, |rows| sqlite::gather(rows, &statement))
                    })
                } else {
                    let sql = statement.sql.clone();
                    let answer = if is_read(&sql) {
                        sqlite::Answer::Checked
                    } else {
                        sqlite::Answer::AsIs
                    };
                    let out = sqlite::fetch(&mut ***tx, statement, answer).await;
                    tx.answered(&sql, out.is_ok());
                    out
                };
                tx.place().ran(&joined, out.is_ok());
                out
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(tx, o) => {
                let mut on = flight(tx_lease(tx)?).await?;
                let out = bounded(
                    o.timeout,
                    Phase::InTransaction,
                    pin!(postgres::fetch(&mut **on, statement, o)),
                )
                .await;
                landed(on, o.timeout, out)
            }
        }
    }

    pub(crate) async fn execute(&mut self, statement: Statement) -> Result<u64> {
        let out = in_transaction(once(self.execute_inner(statement)).await);
        self.abandon_if_lost(&out);
        out
    }

    async fn execute_inner(&mut self, statement: Statement) -> Result<u64> {
        self.check(&statement)?;
        match self {
            Self::Nested(tx) => tx.execute(statement).await,
            Self::Pending(_) | Self::Gone => Err(not_begun()),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => {
                sqlite::note_tx_state(tx, statement.sql.as_str());
                let joined = tx.place().join(statement.sql.as_str()).await?;
                let limit = tx.place().limit();
                tx.link().hurry(joined.left, limit).await?;
                let out = if let Some(rows) = tx.run(&statement).await {
                    rows.map(|rows| sqlite::changed(rows, &statement))
                } else {
                    let sql = statement.sql.clone();
                    let out = sqlite::execute(&mut ***tx, statement).await;
                    tx.answered(&sql, out.is_ok());
                    out
                };
                tx.place().ran(&joined, out.is_ok());
                out
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(slot, copy_at) => {
                if let Some(plan) = postgres::copy_plan(&statement, copy_at.copy_at) {
                    return copy(tx_lease(slot)?, plan, statement, copy_at).await;
                }
                let brief = postgres::answers_briefly(statement.sql.as_str());
                let mut on = flight(tx_lease(slot)?).await?.brief(brief);
                let out = bounded(
                    copy_at.timeout,
                    Phase::InTransaction,
                    pin!(postgres::execute(&mut **on, statement, copy_at)),
                )
                .await;
                landed(on, copy_at.timeout, out)
            }
        }
    }

    pub(crate) async fn commit(self) -> Result<()> {
        self.commit_with("COMMIT".into()).await
    }

    /// Commit with this statement text (`COMMIT /*application:blog*/`).
    pub(crate) async fn commit_with(self, sql: ControlText) -> Result<()> {
        match self {
            Self::Pending(_) => Ok(()),
            Self::Nested(tx) => tx.commit(sql).await,
            Self::Gone => Err(not_begun()),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => {
                let started = std::time::Instant::now();
                tx.end(sql)
                    .await
                    .map_err(|e| locked_for(commit_error(e, Dialect::Sqlite), started.elapsed()))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(tx, o) => {
                bounded(
                    o.timeout,
                    Phase::Commit,
                    pin!(async move {
                        tx.ok_or_else(not_begun)?
                            .end(sql)
                            .await
                            .map_err(|e| commit_error(e, Dialect::Postgres))
                    }),
                )
                .await
            }
        }
    }

    pub(crate) async fn rollback(self) -> Result<()> {
        self.rollback_with("ROLLBACK".into()).await
    }

    /// Roll back with this statement text.
    pub(crate) async fn rollback_with(self, sql: ControlText) -> Result<()> {
        match self {
            Self::Pending(_) => Ok(()),
            Self::Nested(tx) => tx.rollback(sql).await,
            Self::Gone => Err(not_begun()),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(tx) => tx.end(sql).await.map_err(|e| translate(e, Dialect::Sqlite)),
            #[cfg(feature = "postgres")]
            Self::Postgres(tx, o) => {
                bounded(
                    o.timeout,
                    Phase::InTransaction,
                    pin!(async move {
                        tx.ok_or_else(not_begun)?
                            .end(sql)
                            .await
                            .map_err(|e| translate(e, Dialect::Postgres))
                    }),
                )
                .await
            }
        }
    }
}

/// A connection lost under a statement of an open transaction: the transaction is gone and
/// none of its work was committed (`Phase::InTransaction`), whatever the statement was.
fn in_transaction<T>(result: Result<T>) -> Result<T> {
    result.map_err(|e| match e {
        Error::ConnectionLost { .. } => Error::ConnectionLost {
            phase: Phase::InTransaction,
        },
        other => other,
    })
}

/// A connection lost while the `BEGIN` went out: no statement of the block ran, so it is
/// `InTransaction` (retry the block), never `AutocommitWrite`.
fn begin_error(e: Error) -> Error {
    match e {
        Error::ConnectionLost { .. } => Error::ConnectionLost {
            phase: Phase::InTransaction,
        },
        other => other,
    }
}

/// A statement reached a transaction whose `BEGIN` was never sent or failed, or a connection a
/// cancelled `COPY` left out of step.
const fn not_begun() -> Error {
    Error::ConnectionLost {
        phase: Phase::InTransaction,
    }
}

#[cfg(feature = "postgres")]
fn live<T>(slot: &mut Option<T>) -> Result<&mut T> {
    slot.as_mut().ok_or_else(not_begun)
}

/// The connection of an open transaction, for its next statement.
#[cfg(feature = "postgres")]
fn tx_lease(tx: &mut Option<opentx::PgTx>) -> Result<&mut PgLease> {
    live(tx)?.lease().ok_or_else(not_begun)
}

/// Run `statement` as a `COPY` (see [`postgres::copy_or_run`]). The client deadline does not apply:
/// how long it takes depends on the rows. Dropped half way, nothing is stored and the connection,
/// left out of step, is closed.
#[cfg(feature = "postgres")]
async fn copy(
    conn: &mut PgLease,
    plan: copy::Plan,
    statement: Statement,
    opts: &PgOpts,
) -> Result<u64> {
    let mut on = flight(conn).await?.fatal().brief(true);
    // Boxed so this rare path does not size every write.
    let out = Box::pin(postgres::copy_or_run(&mut on, plan, statement, opts)).await;
    landed(on, None, out)
}

pub use stored::storable;

/// Record `sql` on a database error: Rails' `StatementInvalid#sql`.
pub fn attach(
    error: Error,
    sql: &std::sync::Arc<str>,
    binds: Option<&[crate::types::Bind]>,
) -> Error {
    let mut error = match binds {
        Some(binds) => bind_names::hide_values(error, sql, binds),
        None => bind_names::hide_quoted(error, sql),
    };
    match &mut error {
        Error::Database(e) | Error::PreparedStatementCacheExpired(e) => {
            e.statement = Some(match literals::loggable(sql, Some(e.dialect)) {
                std::borrow::Cow::Borrowed(_) => std::sync::Arc::clone(sql),
                std::borrow::Cow::Owned(hidden) => hidden.into(),
            });
            if let Some(binds) = binds {
                e.sent_with(binds.iter().filter_map(crate::types::Bind::to_value));
            }
        }
        _ => {}
    }
    error
}

fn commit_error(error: sqlx::Error, dialect: Dialect) -> Error {
    match translate(error, dialect) {
        Error::ConnectionLost { .. } => Error::ConnectionLost {
            phase: Phase::Commit,
        },
        other => other,
    }
}

/// A pooled connection idle longer than this is pinged before it is handed out
/// (`test_before_acquire` pings every one).
pub const VERIFY_AFTER_IDLE: Duration = Duration::from_secs(1);

/// Whether a statement is a plain read: a lost connection then cannot have applied it.
pub fn is_read(sql: &str) -> bool {
    let head = sql.trim_start();
    head.get(..6)
        .is_some_and(|w| w.eq_ignore_ascii_case("select"))
}

/// Map a driver error to the one error type.
pub fn translate(error: sqlx::Error, dialect: Dialect) -> Error {
    translate_for(error, dialect, false)
}

/// [`translate`], knowing whether the statement only read: a connection lost under a read
/// is `BeforeSend` (nothing was applied, retrying is safe).
pub fn translate_for(error: sqlx::Error, dialect: Dialect, read: bool) -> Error {
    match error {
        sqlx::Error::Database(db) => {
            let code = db.code().map(std::borrow::Cow::into_owned);
            let violation = Box::new(Violation {
                constraint: db.constraint().map(str::to_string),
                table: db.table().map(str::to_string),
                column: None,
                message: db.message().to_string(),
                connection_pool: None,
            });
            match db.kind() {
                sqlx::error::ErrorKind::UniqueViolation => Error::UniqueViolation(violation),
                sqlx::error::ErrorKind::ForeignKeyViolation => {
                    Error::ForeignKeyViolation(violation)
                }
                // `restrict_violation`: PostgreSQL 18's answer where `ON DELETE RESTRICT` stops a statement.
                _ if dialect == Dialect::Postgres && code.as_deref() == Some("23001") => {
                    Error::ForeignKeyViolation(violation)
                }
                sqlx::error::ErrorKind::NotNullViolation => Error::NotNullViolation(violation),
                // The range and length checks `migrate` puts on SQLite columns.
                sqlx::error::ErrorKind::CheckViolation
                    if violation.message.contains("loco_range_") =>
                {
                    Error::ValueOutOfRange {
                        column: None,
                        message: violation.message,
                    }
                }
                sqlx::error::ErrorKind::CheckViolation
                    if violation.message.contains("loco_len_") =>
                {
                    Error::ValueTooLong {
                        column: None,
                        message: violation.message,
                    }
                }
                sqlx::error::ErrorKind::CheckViolation => Error::CheckViolation(violation),
                sqlx::error::ErrorKind::ExclusionViolation => Error::ExclusionViolation(violation),
                #[cfg(feature = "postgres")]
                _ if is_stale_plan(&*db) => Error::PreparedStatementCacheExpired(DatabaseError {
                    code,
                    ..DatabaseError::new(dialect, violation.message)
                }),
                _ => by_code(code, violation.message, dialect),
            }
        }
        sqlx::Error::PoolTimedOut => Error::PoolTimeout {
            timeout: Duration::ZERO,
            waited: Duration::ZERO,
            pool: crate::error::NamedPool::default(),
        },
        sqlx::Error::PoolClosed => Error::PoolClosed,
        // The phase is not tracked per call site; the conservative
        // answer for a lost connection is "the write may have been applied".
        sqlx::Error::Io(_) => Error::ConnectionLost {
            phase: if read {
                Phase::BeforeSend
            } else {
                Phase::AutocommitWrite
            },
        },
        sqlx::Error::Configuration(e) => Error::Configuration(e.to_string()),
        other => Error::Database(DatabaseError {
            code: None,
            message: other.to_string(),
            dialect,
            statement: None,
            connection_pool: None,
            binds: None,
        }),
    }
}

/// Whether the plan of a prepared statement no longer fits its table (Rails `is_cached_plan_failure?`).
#[cfg(feature = "postgres")]
fn is_stale_plan(error: &dyn sqlx::error::DatabaseError) -> bool {
    error
        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
        .is_some_and(|e| e.code() == "0A000" && e.routine() == Some("RevalidateCachedQuery"))
}

// One arm per dialect and code, so the table reads like the SPEC's.
#[allow(clippy::match_same_arms)]
fn by_code(code: Option<String>, message: String, dialect: Dialect) -> Error {
    let known = match (dialect, code.as_deref()) {
        // The server went away (admin shutdown, crash, `pg_terminate_backend`) or the
        // connection failed: nothing of this statement was applied.
        (Dialect::Postgres, Some("57P01" | "57P02" | "57P03")) => Some(Error::ConnectionLost {
            phase: Phase::BeforeSend,
        }),
        (Dialect::Postgres, Some(c)) if c.starts_with("08") => Some(Error::ConnectionLost {
            phase: Phase::BeforeSend,
        }),
        (Dialect::Postgres, Some("40P01")) => Some(Error::Deadlock),
        (Dialect::Postgres, Some("40001")) => Some(Error::SerializationFailure),
        (Dialect::Postgres, Some("55P03")) => Some(Error::LockTimeout),
        (Dialect::Postgres, Some("57014")) => Some(Error::StatementTimeout {
            by: TimeoutSource::Server,
        }),
        (Dialect::Postgres, Some("25P02")) => Some(Error::TransactionAborted),
        (Dialect::Postgres, Some("25006")) => Some(Error::read_only("")),
        (Dialect::Postgres, Some("22001")) => Some(Error::ValueTooLong {
            column: None,
            message: message.clone(),
        }),
        (Dialect::Postgres, Some("22003")) => Some(Error::ValueOutOfRange {
            column: None,
            message: message.clone(),
        }),
        // A NUL in a text value (`character_not_in_repertoire`) or in a JSON string
        // (`untranslatable_character`): the only text Rust holds that PostgreSQL does not.
        (Dialect::Postgres, Some("22021" | "22P05")) => Some(Error::InvalidText {
            message: message.clone(),
        }),
        // SQLITE_BUSY (5) and its subcodes RECOVERY (261), SNAPSHOT (517), TIMEOUT (773) are
        // `StatementTimeout`, as Rails' `translate_exception` maps `SQLite3::BusyException`
        // (`sqlite3_adapter.rb:739-740`).
        // How long the wait was is filled in by `locked_for`.
        (Dialect::Sqlite, Some("5" | "261" | "517" | "773")) => Some(Error::StatementTimeout {
            by: TimeoutSource::DatabaseLocked {
                waited: Duration::ZERO,
            },
        }),
        // SQLITE_READONLY (8) is not mapped: Rails' `translate_exception` has no case for
        // `SQLite3::ReadOnlyException`, so a write on a database opened `mode=ro` is a plain
        // `StatementInvalid` (`Error::Database`), not `ReadOnlyError` (that one is the
        // `preventing_writes` guard and PostgreSQL's 25006). The recorded trace of
        // `sqlite3_adapter_test#test_writes_are_not_permitted_to_readonly_databases` says so.
        // SQLITE_LOCKED (6) and its subcodes SHAREDCACHE (262), VTAB (518): Rails has no mapping
        // (a plain `StatementInvalid`); the nearest typed class stays `LockTimeout`.
        (Dialect::Sqlite, Some("6" | "262" | "518")) => Some(Error::LockTimeout),
        // `ON DELETE RESTRICT` / `NO ACTION` raise SQLITE_CONSTRAINT_TRIGGER (1811), which
        // sqlx files under `Other`; the message is the only thing that says it is a foreign key.
        (Dialect::Sqlite, Some("1811")) if message.contains("FOREIGN KEY constraint failed") => {
            Some(Error::ForeignKeyViolation(Box::new(Violation {
                message: message.clone(),
                ..Violation::default()
            })))
        }
        _ => None,
    };
    known.unwrap_or(Error::Database(DatabaseError {
        code,
        message,
        dialect,
        statement: None,
        connection_pool: None,
        binds: None,
    }))
}

pub enum RowInner {
    #[cfg(feature = "sqlite")]
    Sqlite(sqlite::SRow),
    #[cfg(feature = "postgres")]
    Postgres(sqlx::postgres::PgRow),
}

/// One result row. Opaque: values are read by position through the typed getters.
///
/// A row straight from the driver is owned (no allocation beyond the driver's own); the
/// query cache turns the rows it keeps into shared ones, the only place a row is cloned.
///
/// The third field maps a position in the select list as built to the one that was sent
/// (`query/listed.rs`, `names.rs`); `None` when they agree. The fourth says that the caller wrote the
/// statement (`Row::written`).
///
/// The last one holds the scales of the decimal sums the row is read with (`Row::scaled`).
pub struct Row(
    Repr,
    bool,
    Option<std::sync::Arc<[usize]>>,
    bool,
    std::sync::OnceLock<Scales>,
);

/// Where a select list starts in the row, and the scale each of its entries is rounded to (`Node::sum_scale`).
type Scales = (usize, std::sync::Arc<[Option<u32>]>);

enum Repr {
    Owned(RowInner),
    Shared(std::sync::Arc<RowInner>),
}

impl Row {
    pub(crate) const fn new(inner: RowInner) -> Self {
        Self(
            Repr::Owned(inner),
            false,
            None,
            false,
            std::sync::OnceLock::new(),
        )
    }

    /// The row came from a pool with `default_timezone(Local)`: SQLite `timestamp` text is local wall time.
    pub(crate) const fn with_local(mut self, local: bool) -> Self {
        self.1 = local;
        self
    }

    /// The row of a select list that was sent in another order than it was built in: the column
    /// built at `i` is read at `positions[i]`.
    pub(crate) fn listed(mut self, positions: std::sync::Arc<[usize]>) -> Self {
        self.2 = Some(positions);
        self
    }

    /// The row of a statement the caller wrote, read into named fields: an integer it returns for a text
    /// field is written out, as Rails casts it and as SQLite reads it.
    pub(crate) const fn written(mut self) -> Self {
        self.3 = true;
        self
    }

    /// The select list read from `start` on holds sums of decimal columns, to round to these scales: SQLite adds them as
    /// floats, and a sum of prices would read `2028.699999999999`. PostgreSQL's are exact.
    pub(crate) fn scaled(&self, start: usize, scales: &std::sync::Arc<[Option<u32>]>) {
        #[cfg(feature = "sqlite")]
        if matches!(self.inner(), RowInner::Sqlite(_)) {
            let _ = self.4.set((start, scales.clone()));
        }
        #[cfg(not(feature = "sqlite"))]
        let _ = (start, scales, &self.4);
    }

    /// The decimal at `index`, rounded to its scale when it is a sum ([`Self::scaled`]).
    #[doc(hidden)]
    pub fn get_decimal(&self, index: usize) -> Result<Option<Decimal>> {
        use rust_decimal::RoundingStrategy::MidpointAwayFromZero as HalfUp;
        let value = match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_decimal(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_decimal(row, self.at(index)),
        }?;
        let scale = self
            .4
            .get()
            .and_then(|(start, scales)| *scales.get(index.checked_sub(*start)?)?);
        Ok(match (value, scale) {
            (Some(v), Some(scale)) => Some(v.round_dp_with_strategy(scale, HalfUp)),
            (value, _) => value,
        })
    }

    /// Where the column built at `index` stands in the answer.
    #[inline]
    fn at(&self, index: usize) -> usize {
        self.2
            .as_ref()
            .and_then(|positions| positions.get(index).copied())
            .unwrap_or(index)
    }

    /// The number of each column in its table (PostgreSQL `attnum`), when every column is a
    /// plain column of one table.
    pub(crate) fn table_column_numbers(&self) -> Option<Vec<i16>> {
        #[cfg(feature = "postgres")]
        use sqlx::Row as _;
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(_) => None,
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => {
                let columns = row.columns();
                let table = columns.first()?.relation_id()?;
                columns
                    .iter()
                    .map(|column| {
                        column
                            .relation_attribute_no()
                            .filter(|_| column.relation_id() == Some(table))
                    })
                    .collect()
            }
        }
    }

    #[inline]
    fn inner(&self) -> &RowInner {
        match &self.0 {
            Repr::Owned(inner) => inner,
            Repr::Shared(inner) => inner,
        }
    }

    /// The row's inner value, shareable (what the query cache keeps).
    pub(crate) fn into_shared(self) -> (std::sync::Arc<RowInner>, bool) {
        let local = self.1;
        match self.0 {
            Repr::Owned(inner) => (std::sync::Arc::new(inner), local),
            Repr::Shared(inner) => (inner, local),
        }
    }

    /// A row over a shared inner value.
    pub(crate) const fn from_shared(inner: std::sync::Arc<RowInner>, local: bool) -> Self {
        Self(
            Repr::Shared(inner),
            local,
            None,
            false,
            std::sync::OnceLock::new(),
        )
    }
}

impl Row {
    /// A whole array at `index`, elements as binds of the element type; `None` inside is a NULL
    /// element.
    #[doc(hidden)]
    pub fn get_array_nullable(
        &self,
        index: usize,
        element: crate::types::Element,
    ) -> Result<Option<Vec<Option<crate::types::Bind>>>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_array_nullable(row, self.at(index), element),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_array_nullable(row, self.at(index), element),
        }
    }
}

impl Row {
    #[doc(hidden)]
    #[inline]
    pub fn get_string(&self, index: usize) -> Result<Option<String>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_string(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_string(row, self.at(index)).or_else(|error| {
                if !self.3 {
                    return Err(error);
                }
                match postgres::get_i64(row, self.at(index)) {
                    Ok(value) => Ok(value.map(|value| value.to_string())),
                    Err(_) => Err(error),
                }
            }),
        }
    }

    /// The label of a native enum column: PostgreSQL sends it as the UTF-8 text of the label
    /// (binary format), which sqlx will not read as `String`; SQLite stores it as text.
    #[doc(hidden)]
    pub fn get_enum_label(&self, index: usize) -> Result<Option<String>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_string(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => match postgres::get_raw(row, self.at(index))? {
                None => Ok(None),
                Some(bytes) => String::from_utf8(bytes)
                    .map(Some)
                    .map_err(|e| Error::decode(index, e.to_string())),
            },
        }
    }
}

/// A wall time in the process zone as an instant (Ruby `Time.local`): a time that happens twice
/// (the clocks went back) is the later one, as Ruby's `Time.local` reads it; one that does not happen (the clocks went forward)
/// is read with the offset in force before the change, so it lands an hour later on the clock.
pub fn local_instant(naive: NaiveDateTime) -> Timestamp {
    use chrono::{Offset, TimeZone};
    match chrono::Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(t) => t.with_timezone(&chrono::Utc),
        chrono::LocalResult::Ambiguous(a, b) => a.max(b).with_timezone(&chrono::Utc),
        chrono::LocalResult::None => {
            let before = naive - chrono::Duration::hours(6);
            let offset = chrono::Local
                .from_local_datetime(&before)
                .earliest()
                .map_or(0, |t| t.offset().fix().local_minus_utc());
            (naive - chrono::Duration::seconds(i64::from(offset))).and_utc()
        }
    }
}

impl Row {
    /// A `timestamp` at `index`. A SQLite row from a `default_timezone(Local)` pool holds local wall time.
    #[doc(hidden)]
    #[inline]
    pub fn get_timestamp(&self, index: usize) -> Result<Option<Timestamp>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_timestamp(row, self.at(index), self.1),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_timestamp(row, self.at(index), self.1),
        }
    }

    /// A `timestamptz[]`, or a `timestamp[]` read as [`Self::get_timestamp`] reads one.
    #[doc(hidden)]
    pub fn get_array_timestamp(&self, index: usize) -> Result<Option<Vec<Timestamp>>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_array_timestamp(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_array_timestamp(row, self.at(index), self.1),
        }
    }

    /// [`Self::get_array_timestamp`] with NULL elements.
    #[doc(hidden)]
    pub fn get_array_opt_timestamp(&self, index: usize) -> Result<Option<Vec<Option<Timestamp>>>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_array_opt_timestamp(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => {
                postgres::get_array_opt_timestamp(row, self.at(index), self.1)
            }
        }
    }
}

macro_rules! getters {
    ($($name:ident -> $t:ty;)+) => {
        impl Row {
            $(
                #[doc(hidden)]
                #[inline]
                pub fn $name(&self, index: usize) -> Result<Option<$t>> {
                    match self.inner() {
                        #[cfg(feature = "sqlite")]
                        RowInner::Sqlite(row) => sqlite::$name(row, self.at(index)),
                        #[cfg(feature = "postgres")]
                        RowInner::Postgres(row) => postgres::$name(row, self.at(index)),
                    }
                }
            )+
        }
    };
}

getters! {
    get_bool -> bool;
    get_i16 -> i16;
    get_i32 -> i32;
    get_i64 -> i64;
    get_f32 -> f32;
    get_f64 -> f64;
    get_bytes -> Vec<u8>;
    get_naive_datetime -> NaiveDateTime;
    get_date -> Date;
    get_time -> Time;
    get_uuid -> Uuid;
    get_numeric -> String;
    get_json -> serde_json::Value;
    get_raw -> Vec<u8>;
}

arrays!(getters);
number_arrays!(getters);

impl Row {
    /// An array of any dimension: each dimension's length and the elements row-major as raw
    /// binary values (`None` for NULL). PostgreSQL only.
    #[doc(hidden)]
    #[allow(clippy::type_complexity)]
    pub fn get_array_dims(
        &self,
        index: usize,
    ) -> Result<Option<(Vec<usize>, Vec<Option<Vec<u8>>>)>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_array_dims(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_array_dims(row, self.at(index)),
        }
    }

    /// The value at `index` as a [`Bind`] of the type the column holds: a key read without a
    /// model (`disable_joins`). `None` for NULL.
    pub(crate) fn get_key(&self, index: usize) -> Result<Option<crate::types::Bind>> {
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => sqlite::get_key(row, self.at(index)),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => postgres::get_key(row, self.at(index)),
        }
    }

    /// Number of columns.
    pub fn len(&self) -> usize {
        #[cfg(feature = "postgres")]
        use sqlx::Row as _;
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => row.len(),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => row.len(),
        }
    }

    /// Whether the column at `index` is NULL, whatever its type (the key of a `LEFT JOIN` that matched nothing).
    pub(crate) fn is_null(&self, index: usize) -> Result<bool> {
        #[cfg(feature = "postgres")]
        use sqlx::{Row as _, ValueRef as _};
        let null = match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => row.is_null(self.at(index)).map_err(|e| e.to_string()),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => row
                .try_get_raw(self.at(index))
                .map(|v| v.is_null())
                .map_err(|e| e.to_string()),
        };
        null.map_err(|e| Error::decode(index, e))
    }

    /// Whether the statement returned no column for the one built at `index`.
    pub(crate) fn lacks(&self, index: usize) -> bool {
        self.at(index) >= self.len()
    }

    /// True when the row has no columns.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The position of the first column called `name`: a reader of a `"t".*` select finds a key by name.
    pub(crate) fn index_of(&self, name: &str) -> Option<usize> {
        let names = self.column_names();
        let slots = self.2.as_ref().map_or(0, |places| places.len());
        (0..names.len().max(slots)).find(|index| {
            names
                .get(self.at(*index))
                .is_some_and(|known| known == name)
        })
    }

    /// The declared type of each column as the driver names it (SQLite `INTEGER`, `DATE`, `DATETIME`; PostgreSQL `INT4`, `TEXT`).
    #[doc(hidden)]
    pub fn column_type_names(&self) -> Vec<String> {
        #[cfg(feature = "postgres")]
        use sqlx::{Column as _, Row as _, TypeInfo as _};
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => row.column_type_names(),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => row
                .columns()
                .iter()
                .map(|c| c.type_info().name().to_owned())
                .collect(),
        }
    }

    /// Whether each column is of a PostgreSQL enum type.
    #[doc(hidden)]
    pub fn enum_columns(&self) -> Vec<bool> {
        #[cfg(feature = "postgres")]
        use sqlx::{postgres::PgTypeKind, Column as _, Row as _};
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(_) => Vec::new(),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => row
                .columns()
                .iter()
                .map(|c| matches!(c.type_info().kind(), PgTypeKind::Enum(_)))
                .collect(),
        }
    }

    /// The column names, in order.
    #[doc(hidden)]
    pub fn column_names(&self) -> Vec<String> {
        #[cfg(feature = "postgres")]
        use sqlx::{Column as _, Row as _};
        match self.inner() {
            #[cfg(feature = "sqlite")]
            RowInner::Sqlite(row) => row.column_names(),
            #[cfg(feature = "postgres")]
            RowInner::Postgres(row) => row.columns().iter().map(|c| c.name().to_owned()).collect(),
        }
    }
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Row({} columns)", self.len())
    }
}

/// Whether the text starts with one of `words` (ASCII, any case) after leading blanks. No allocation.
fn starts_with_word(sql: &str, words: &[&str]) -> bool {
    let head = sql.trim_start().as_bytes();
    words
        .iter()
        .any(|w| head.len() >= w.len() && head[..w.len()].eq_ignore_ascii_case(w.as_bytes()))
}

/// Whether Rails prepares and remembers this statement: a read (`SELECT`, `WITH`). Writes go through
/// the adapter's `exec_no_cache`: parameters are sent, nothing is kept. This is the statement
/// registry Rails shows ([`crate::Db::prepared_statements`]); what the driver keeps prepared is
/// [`keeps_prepared`].
pub fn is_cached_read(sql: &str) -> bool {
    starts_with_word(sql, &["select", "with"])
}

/// Whether the driver prepares this statement once per connection and reuses it: every read, and an
/// `INSERT`/`UPDATE`/`DELETE` that carries bound values. A write with its values written into
/// the text (`unprepared_statement`) is one-off and is not kept. Rails' own registry is unchanged
/// ([`is_cached_read`]).
pub fn keeps_prepared(sql: &str, has_binds: bool) -> bool {
    is_cached_read(sql)
        || (has_binds && starts_with_word(sql, &["insert", "update", "delete", "replace"]))
}

/// A pool acquire timed out: fill in what Rails' `ConnectionTimeoutError` message names, the
/// timeout and how long the caller waited.
pub fn with_wait(error: Error, timeout: Duration, waited: Duration) -> Error {
    match error {
        Error::PoolTimeout { pool, .. } => Error::PoolTimeout {
            timeout,
            waited,
            pool,
        },
        other => other,
    }
}

/// A SQLite statement that found the database locked: fill in how long it waited for the lock.
#[cfg(feature = "sqlite")]
pub fn locked_for(error: Error, waited: Duration) -> Error {
    match error {
        Error::StatementTimeout {
            by: TimeoutSource::DatabaseLocked { .. },
        } => Error::StatementTimeout {
            by: TimeoutSource::DatabaseLocked { waited },
        },
        other => other,
    }
}

/// A wait for the connections of writers in the queue is part of the wait for the lock: it is added
/// to `waited`.
#[cfg(feature = "sqlite")]
async fn sqlite_acquire(pool: &SqlitePool, waited: &mut Duration) -> Result<SqliteLease> {
    let before = pool.writers_waited();
    let mut lease = pool.checkout().await?;
    crate::exec::carry::reached();
    *waited += pool.writers_waited().saturating_sub(before);
    pool.unhurried(&mut lease).await?;
    Ok(lease)
}

#[cfg(all(test, feature = "postgres"))]
mod round_trip_tests {
    use super::*;

    fn size_of_future<A, F: std::future::Future>(_: fn(A) -> F) -> usize {
        std::mem::size_of::<F>()
    }

    type Sent = (&'static mut sqlx::PgConnection, Statement, &'static PgOpts);

    #[test]
    fn a_transaction_stores_its_statement_once() {
        let sent = size_of_future(|(on, statement, o): Sent| postgres::execute(on, statement, o));
        let around = size_of_future(|(tx, statement): (&'static mut Tx, _)| tx.execute(statement));
        assert!(around < 2 * sent, "execute: {around} bytes for {sent}");
        let sent = size_of_future(|(on, statement, o): Sent| postgres::fetch(on, statement, o));
        let around = size_of_future(|(tx, statement): (&'static mut Tx, _)| tx.fetch(statement));
        assert!(around < 2 * sent, "fetch: {around} bytes for {sent}");
    }
}

#[cfg(test)]
mod by_code_tests {
    use super::*;

    #[test]
    fn sqlite_restrict_foreign_key_failure_is_a_foreign_key_violation() {
        // SQLITE_CONSTRAINT_TRIGGER (1811) is what `ON DELETE RESTRICT` raises.
        let e = by_code(
            Some("1811".into()),
            "FOREIGN KEY constraint failed".into(),
            Dialect::Sqlite,
        );
        assert_eq!(e.label(), "foreign_key_violation");
        // Any other 1811 stays a plain database error.
        let e = by_code(Some("1811".into()), "RAISE() fired".into(), Dialect::Sqlite);
        assert_eq!(e.label(), "database");
    }
}

#[cfg(test)]
mod url_tests {
    use super::*;

    #[test]
    fn a_login_in_the_place_of_the_database_is_refused() {
        for url in [
            "postgres:/app:PW@localhost/b",
            "postgres:app:PW@localhost/b",
            "postgresql:app:PW@localhost/b",
            "postgres:///app:PW@localhost/b",
            "postgres://app:12/PW@localhost/b",
        ] {
            let error = dialect_of(url).unwrap_err().to_string();
            assert!(error.contains("postgres://user:password@host"), "{error}");
            assert!(!error.contains("PW"), "{error}");
        }
        for url in [
            "postgres://app:PW@localhost/b",
            "postgres://app:P%40W@localhost/b%40c",
            "postgres:///b?host=/run/postgresql&user=a@b",
            "postgres:b",
            "postgres://localhost",
        ] {
            assert_eq!(dialect_of(url).unwrap(), Dialect::Postgres, "{url}");
        }
        for name in [
            "sslmod", "sslMode", "SSLMODE", "ssl", "tls", "ssl_mode", "slmode",
        ] {
            let error = dialect_of(&format!("postgres://a:s3cret@db/app?user=a&{name}=require"))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(&format!("unknown parameter `{name}`")),
                "{error}"
            );
            assert!(!error.contains("s3cret"), "{error}");
        }
        for query in [
            "sslmode=require&sslrootcert=a&sslcert=b&sslkey=c",
            "ssl-mode=require&sslnegotiation=postgres&channel_binding=require",
            "application_name=tls&options[ssl_x]=1&password=ssl",
        ] {
            let url = format!("postgres://a@db/app?{query}");
            assert_eq!(dialect_of(&url).unwrap(), Dialect::Postgres, "{url}");
        }
        assert_eq!(dialect_of("sqlite:a@b.db").unwrap(), Dialect::Sqlite);
    }
}
