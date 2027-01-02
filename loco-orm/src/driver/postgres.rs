//! PostgreSQL through sqlx.

use std::pin::pin;
use std::str::FromStr;

use sqlx::postgres::{PgConnectOptions, PgRow};
use sqlx::{ConnectOptions as _, Row as _};

use super::{pooler, translate, translate_for, PoolConfig, Row, RowInner};
use crate::ast::Statement;
use crate::error::{ConnectFailure, ConnectReason, Dialect, Error, Result};
use crate::types::{
    Bind, Date, Decimal, Element, LogicalType, NaiveDateTime, Time, Timestamp, Uuid,
};

/// Open a connection on a thread of its own. The password exchange (SCRAM) hands the runtime back
/// hundreds of times; on a busy runtime each of those waits behind every ready task, and a login
/// that takes milliseconds takes longer than a checkout may. It is not one of the runtime's
/// blocking threads: looking up the host needs one of those, and a login holding the last would
/// wait for itself. When the caller is dropped the attempt ends at once.
async fn open(options: PgConnectOptions) -> std::result::Result<sqlx::PgConnection, sqlx::Error> {
    use sqlx::Connection as _;
    let runtime = tokio::runtime::Handle::current();
    let (mut done, opened) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("loco-orm-login".into())
        .spawn(move || {
            let out = runtime.block_on(async {
                tokio::select! {
                    biased;
                    () = done.closed() => None,
                    out = sqlx::PgConnection::connect_with(&options) => Some(out),
                }
            });
            if let Some(out) = out {
                drop(done.send(out));
            }
        })?;
    // No answer: the runtime is shutting down.
    opened.await.unwrap_or(Err(sqlx::Error::PoolClosed))
}

/// How long a cancel waits before it opens a connection: most statements left behind have ended by then.
const CANCEL_GRACE: std::time::Duration = std::time::Duration::from_millis(10);

/// Stops statements from outside their connection with `pg_cancel_backend`, over one connection of
/// its own: calls that come in while it works wait for its next round, so any number of them
/// adds at most one connection to the server.
struct Canceller {
    options: PgConnectOptions,
    limit: std::time::Duration,
    queue: std::sync::Mutex<CancelQueue>,
}

#[derive(Default)]
struct CancelQueue {
    running: bool,
    calls: Vec<(i64, tokio::sync::oneshot::Sender<bool>)>,
}

impl CancelQueue {
    /// The calls still wanted, without those that were taken back. With none left the worker is
    /// done, and the next call starts another.
    fn take(&mut self) -> Vec<(i64, tokio::sync::oneshot::Sender<bool>)> {
        self.calls.retain(|(_, done)| !done.is_closed());
        self.running = !self.calls.is_empty();
        std::mem::take(&mut self.calls)
    }
}

impl Canceller {
    fn queue(&self) -> std::sync::MutexGuard<'_, CancelQueue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `true` once the server has signalled `pid`, `false` when the attempt failed.
    async fn cancel(self: std::sync::Arc<Self>, pid: i64) -> bool {
        let (tx, done) = tokio::sync::oneshot::channel();
        let start = {
            let mut queue = self.queue();
            queue.calls.push((pid, tx));
            !std::mem::replace(&mut queue.running, true)
        };
        if start {
            tokio::spawn(async move { self.work().await });
        }
        done.await.unwrap_or(false)
    }

    async fn work(&self) {
        use sqlx::Connection as _;
        /// However the worker ends, the next call starts another.
        struct Stop<'a>(&'a Canceller);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                let mut queue = self.0.queue();
                queue.running = false;
                queue.calls.clear();
            }
        }
        let stop = Stop(self);
        // Whoever learns meanwhile that its statement has ended takes the call back.
        tokio::time::sleep(CANCEL_GRACE).await;
        let mut calls = self.queue().take();
        if calls.is_empty() {
            std::mem::forget(stop);
            return;
        }
        let opened = tokio::time::timeout(self.limit, open(self.options.clone())).await;
        let Ok(Ok(mut conn)) = opened else {
            return;
        };
        while !calls.is_empty() {
            // Opening the connection took a while: more may have been taken back by now.
            let pids: Vec<i64> = calls
                .iter()
                .filter(|(_, done)| !done.is_closed())
                .map(|(pid, _)| *pid)
                .collect();
            let sent =
                sqlx::query("SELECT pg_cancel_backend(p::integer) FROM unnest($1::bigint[]) p")
                    .bind(pids)
                    .execute(&mut conn);
            if !matches!(tokio::time::timeout(self.limit, sent).await, Ok(Ok(_))) {
                return;
            }
            for (_, done) in calls {
                let _ = done.send(true);
            }
            calls = self.queue().take();
        }
        // `running` is already off, and another worker may have taken over.
        std::mem::forget(stop);
        let _ = conn.close().await;
    }
}

/// Where `options` leads, for an error message; the password stays out of it.
fn failure(options: &PgConnectOptions, reason: ConnectReason, message: String) -> Error {
    let host = options.get_socket().map_or_else(
        || options.get_host().to_owned(),
        |dir| dir.display().to_string(),
    );
    let user = options.get_username();
    Error::ConnectionNotEstablished(Box::new(ConnectFailure {
        reason,
        host,
        port: options.get_port(),
        // The server's own default is the database named like the user.
        database: options.get_database().unwrap_or(user).to_owned(),
        message,
    }))
}

/// Why no connection could be opened. What is neither the network nor the server refusing the
/// login is a plain error, as for any statement.
fn not_established(options: &PgConnectOptions, error: sqlx::Error) -> Error {
    let reason = match &error {
        sqlx::Error::Io(e) => match e.kind() {
            // A Unix socket that is not there is a server that is not there.
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound => {
                ConnectReason::Refused
            }
            std::io::ErrorKind::TimedOut => ConnectReason::TimedOut,
            std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::NotConnected
            | std::io::ErrorKind::UnexpectedEof => ConnectReason::Interrupted,
            _ => ConnectReason::Unreachable,
        },
        sqlx::Error::Tls(_) => ConnectReason::Tls,
        sqlx::Error::Database(db) => match db.code().as_deref() {
            Some(code) if code.starts_with("28") => ConnectReason::Authentication,
            Some("3D000") => ConnectReason::UnknownDatabase,
            Some("53300") => ConnectReason::TooManyClients,
            Some("57P01" | "57P02" | "57P03") => ConnectReason::NotReady,
            _ => return translate_for(error, Dialect::Postgres, true),
        },
        _ => return translate_for(error, Dialect::Postgres, true),
    };
    let message = match &error {
        sqlx::Error::Io(e) => e.to_string(),
        sqlx::Error::Tls(e) => e.to_string(),
        sqlx::Error::Database(db) => db.message().to_owned(),
        other => other.to_string(),
    };
    failure(options, reason, message)
}

/// What the pool is told about the server behind it: how to stop a statement, and how to report
/// that it did not answer.
fn wire(
    config: &PoolConfig,
    options: PgConnectOptions,
    lost: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> super::slots::Wire {
    let limit = config
        .client_timeout
        .unwrap_or(std::time::Duration::from_secs(5));
    let canceller = std::sync::Arc::new(Canceller {
        options: options.clone(),
        limit,
        queue: std::sync::Mutex::default(),
    });
    super::slots::Wire {
        no_answer: Some(std::sync::Arc::new(move |waited| {
            failure(
                &options,
                ConnectReason::TimedOut,
                format!(
                    "no connection was ready within {:.3} seconds",
                    waited.as_secs_f64()
                ),
            )
        })),
        cancel: Some(std::sync::Arc::new(move |pid| {
            Box::pin(std::sync::Arc::clone(&canceller).cancel(pid))
        })),
        cancel_limit: limit,
        lost: config.client_timeout.map(|_| lost),
        file: false,
    }
}

/// A letter, a digit, `_` and `.` only: what the server takes in the name of a setting. Every
/// quoted text relies on `standard_conforming_strings`: without it a backslash in a value ends
/// the text early, and the rest of the value runs as SQL.
fn check_variables(config: &PoolConfig) -> Result<()> {
    for (name, value) in &config.session_variables {
        if name.eq_ignore_ascii_case("standard_conforming_strings")
            && !["'on'", "'true'"].contains(&value.to_lowercase().as_str())
        {
            return Err(Error::Configuration(
                "the session variable `standard_conforming_strings` must stay on: values are \
                 quoted for it"
                    .to_owned(),
            ));
        }
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        {
            return Err(Error::Configuration(format!(
                "session variable name `{name}` must be letters, digits, `_` or `.`"
            )));
        }
    }
    Ok(())
}

/// `SET` for as long as `conn` lives; `value` is SQL.
async fn set(conn: &mut sqlx::PgConnection, name: &str, value: &str) -> Result<()> {
    let sql = super::statement_text(format!(
        "SET {} TO {value}",
        crate::render::quote::setting(name)
    ))
    .map_err(|e| translate(e, Dialect::Postgres))?;
    sqlx::query(sql)
        .execute(conn)
        .await
        .map(drop)
        .map_err(|e| translate_for(e, Dialect::Postgres, true))
}

/// Through a pooler in transaction mode a `SET` reaches whichever server process answers.
fn refuse_variables(variables: &[(String, String)]) -> Result<()> {
    let Some((name, _)) = variables.first() else {
        return Ok(());
    };
    Err(Error::Configuration(format!(
        "the session variable `{name}` cannot be set through a pooler in transaction mode: it \
         would stay behind for other clients. Set it for the database user with \
         `ALTER ROLE .. SET`"
    )))
}

pub(super) async fn connect(
    config: &PoolConfig,
    lost: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pooled: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<super::PgPool> {
    // `lock_timeout` and `statement_timeout` are startup options, so every connection has
    // them from its first statement; a transaction narrows them with `SET LOCAL`.
    let started = std::time::Instant::now();
    let mut startup = vec![
        ("standard_conforming_strings".to_owned(), "on".to_owned()),
        // Rails' PostgreSQL adapter runs `SET intervalstyle = iso_8601` at connect.
        ("intervalstyle".to_owned(), "iso_8601".to_owned()),
        // Rails' `configure_connection` runs `SET client_min_messages TO 'warning'` (`client_min_messages`
        // defaults to `warning`), so notices are not sent.
        ("client_min_messages".to_owned(), "warning".to_owned()),
        (pooler::DIRECT.to_owned(), "1".to_owned()),
    ];
    // The session zone is UTC, or under `default_timezone :local` the process zone, so the wall time of a
    // literal means the same instant in the database and in the process.
    // sqlx's own startup packet carries `TimeZone=UTC`, which wins over an option, so the process zone is
    // `SET` after the connection opens.
    let local_zone = if config.local_timezone {
        local_zone_name()
    } else {
        None
    };
    startup.insert(0, ("TimeZone".to_owned(), "UTC".to_owned()));
    if let Some(d) = config.lock_timeout {
        startup.push(("lock_timeout".to_owned(), d.as_millis().to_string()));
    }
    if let Some(d) = config.statement_timeout {
        startup.push(("statement_timeout".to_owned(), d.as_millis().to_string()));
    }
    check_variables(config)?;
    let variables = config.session_variables.clone();
    let configure = config.configure_connection.clone();
    let options = PgConnectOptions::from_str(&config.url)
        .map_err(|e| Error::Configuration(e.to_string()))?
        // Behind a pooler every statement needs a name, which the driver gives to those it keeps.
        .statement_cache_capacity(config.statement_cache_capacity.max(1))
        .options(startup.clone())
        // The driver would log every statement with its literals; `loco_orm::sql` logs them.
        .disable_statement_logging();
    let session_pooler = config.session_pooler;
    let settings = std::sync::Arc::new(startup);
    let connect: super::slots::Connector<super::PgLink> = {
        let options = options.clone();
        std::sync::Arc::new(move || {
            let pooled = pooled.clone();
            let settings = settings.clone();
            let options = options.clone();
            let variables = variables.clone();
            let configure = configure.clone();
            let local_zone = local_zone.clone();
            Box::pin(async move {
                let mut conn = open(options.clone())
                    .await
                    .map_err(|e| not_established(&options, e))?;
                let route = pooler::route(&mut conn, session_pooler).await?;
                if route == pooler::Route::Transaction {
                    refuse_variables(&variables)?;
                    pooled.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                if let pooler::Route::Session(_) = route {
                    // It dropped the startup options, and what is set here stays with this client.
                    for (name, value) in settings.iter().filter(|(name, _)| name != pooler::DIRECT)
                    {
                        set(&mut conn, name, &crate::render::quote::text(value)).await?;
                    }
                }
                if let Some(zone) = &local_zone {
                    set(&mut conn, "TimeZone", &crate::render::quote::text(zone)).await?;
                }
                for (name, rhs) in &variables {
                    set(&mut conn, name, rhs).await?;
                }
                if let Some(hook) = &configure {
                    (hook.0)().await?;
                }
                Ok(super::PgLink {
                    conn: crate::hidden::Hidden::new(conn),
                    pid: route.pid(),
                })
            })
        })
    };
    let slots = super::slots::Settings::for_config(config);
    let wire = wire(config, options, lost.clone());
    let pool = super::slots::SlotPool::open(slots, connect, wire, config, false, started).await?;
    // The release check starts after the probe above, which went back untested.
    // With a client deadline a connection returned mid-statement may be on a dead path; one that
    // cannot answer a ping in time is closed, not pooled.
    if let Some(d) = config.client_timeout {
        pool.set_after_release(std::sync::Arc::new(move |conn: &mut super::PgLink| {
            let lost = lost.clone();
            Box::pin(async move {
                use sqlx::Connection as _;
                if matches!(tokio::time::timeout(d, conn.ping()).await, Ok(Ok(()))) {
                    true
                } else {
                    lost.store(true, std::sync::atomic::Ordering::Release);
                    false
                }
            })
        }));
    }
    Ok(pool)
}

/// A text parameter the server types from context (parameter type OID 0).
struct Untyped<'a>(&'a str);

impl sqlx::Type<sqlx::Postgres> for Untyped<'_> {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        sqlx::postgres::PgTypeInfo::with_oid(sqlx::postgres::types::Oid(0))
    }
    fn compatible(_: &sqlx::postgres::PgTypeInfo) -> bool {
        true
    }
}

impl sqlx::Encode<'_, sqlx::Postgres> for Untyped<'_> {
    fn encode_by_ref(
        &self,
        buf: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> std::result::Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <&str as sqlx::Encode<sqlx::Postgres>>::encode_by_ref(&self.0, buf)
    }
}

type Query =
    sqlx::query::Query<'static, sqlx::Postgres, <sqlx::Postgres as sqlx::Database>::Arguments>;

/// A JSON document sent as `jsonb`.
struct Document<'a>(&'a serde_json::Value);

impl sqlx::Type<sqlx::Postgres> for Document<'_> {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        <serde_json::Value as sqlx::Type<sqlx::Postgres>>::type_info()
    }
}

impl sqlx::postgres::PgHasArrayType for Document<'_> {
    fn array_type_info() -> sqlx::postgres::PgTypeInfo {
        <serde_json::Value as sqlx::postgres::PgHasArrayType>::array_type_info()
    }
}

impl sqlx::Encode<'_, sqlx::Postgres> for Document<'_> {
    fn encode_by_ref(
        &self,
        buf: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> std::result::Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        // The version byte of `jsonb`'s binary form.
        buf.push(1);
        crate::types::write_json(&mut **buf, self.0)?;
        Ok(sqlx::encode::IsNull::No)
    }
}

fn prepare(statement: &Statement, cfg: &super::PgOpts) -> Result<Query> {
    // A statement without a name is parsed by one message and run by the next, and a pooler may
    // take another server process in between, where the last one parsed is someone else's.
    // A name leads to its own.
    let names = if cfg.pooled.load(std::sync::atomic::Ordering::Relaxed) {
        Names::All
    } else if cfg.unprepared {
        Names::None
    } else {
        Names::Kept
    };
    encode(statement, names)
        .map_err(|e| super::bind_names::hide_values(e, &statement.sql, &statement.binds))
}

/// 2000-01-01, which PostgreSQL counts from, in microseconds since 1970.
const EPOCH_MICROS: i64 = 946_684_800_000_000;

/// A `timestamptz` without a part below the microsecond, as the server stores it. The driver's own
/// encoding subtracts two dates to get there.
struct WholeMicros(i64);

impl WholeMicros {
    /// Neither a finer part nor a leap second.
    const fn holds(at: Timestamp) -> bool {
        let nanos = at.timestamp_subsec_nanos();
        nanos.is_multiple_of(1_000) && nanos < 1_000_000_000
    }
}

impl sqlx::Type<sqlx::Postgres> for WholeMicros {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        <Timestamp as sqlx::Type<sqlx::Postgres>>::type_info()
    }
}

impl sqlx::Encode<'_, sqlx::Postgres> for WholeMicros {
    fn encode_by_ref(
        &self,
        buf: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> std::result::Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        buf.extend_from_slice(&self.0.to_be_bytes());
        Ok(sqlx::encode::IsNull::No)
    }

    fn size_hint(&self) -> usize {
        8
    }
}

/// The types the values of a statement are sent as.
///
/// The driver keeps a prepared statement under its text, with the types of the first call, and
/// sends the values of a later call as they are. A `bigint` read as an `integer` ends the
/// connection, and a `double precision` read as a `bigint` is another number without an error. So
/// a text has one list of types without a mark, and with any other it gets a comment that names
/// them, and a cache entry of its own.
mod shapes {
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::types::{Bind, Element, LogicalType};

    /// The list of types each text was first sent with, by the hash of the text: the upper half
    /// of an entry is from the text, the lower one from the types. An entry is never changed, so
    /// a text without a mark always has the same types, here and on every connection.
    static FIRST: [AtomicU64; 8192] = [const { AtomicU64::new(0) }; 8192];
    /// How many entries a text can take. When all have another one, it gets its mark.
    const TRIES: usize = 8;

    /// Whether `sql` is sent without a mark: always, and only, with the types of `binds`.
    pub(super) fn is_first(sql: &str, binds: &[Bind]) -> bool {
        is_first_in(&FIRST, sql, binds)
    }

    fn is_first_in(table: &[AtomicU64], sql: &str, binds: &[Bind]) -> bool {
        if binds.is_empty() {
            return true;
        }
        let text = mixed(sql.as_bytes().chunks(8).map(|part| {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            u64::from_le_bytes(word)
        }));
        let types = mixed(binds.iter().map(|bind| u64::from(number(bind))));
        // Never 0, which is an entry not taken.
        let entry = (text & 0xffff_ffff_0000_0000) | (types >> 32) | 1;
        let at = usize::try_from(text & 0xffff).unwrap_or(0);
        for next in at..at + TRIES {
            let place = &table[next % table.len()];
            let mut held = place.load(Ordering::Relaxed);
            if held == 0 {
                held = place
                    .compare_exchange(0, entry, Ordering::Relaxed, Ordering::Relaxed)
                    .map_or_else(|other| other, |_| entry);
            }
            if held >> 32 == entry >> 32 {
                return held == entry;
            }
        }
        false
    }

    fn mixed(words: impl Iterator<Item = u64>) -> u64 {
        let hash = words.fold(0x9e37_79b9_7f4a_7c15, |hash: u64, word| {
            (hash.rotate_left(5) ^ word).wrapping_mul(0xf135_7aea_2e62_a9c5)
        });
        let hash = (hash ^ (hash >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
        hash ^ (hash >> 32)
    }

    /// A value with trailing blanks is sent without a type, see `encode`.
    pub(super) fn is_untyped(value: &str) -> bool {
        value.ends_with(' ')
    }

    const NAMES: [&str; 17] = [
        "other",
        "bool",
        "int2",
        "int4",
        "int8",
        "float4",
        "float8",
        "numeric",
        "text",
        "bytea",
        "timestamptz",
        "timestamp",
        "date",
        "time",
        "uuid",
        "jsonb",
        "untyped",
    ];

    /// The type `bind` is sent as, for the mark.
    pub(super) fn name(bind: &Bind) -> &'static str {
        match bind {
            Bind::Array(element, _) | Bind::Null(LogicalType::Array(element)) => match element {
                Element::Bool => "bool[]",
                Element::SmallInt => "int2[]",
                Element::Integer => "int4[]",
                Element::BigInt => "int8[]",
                Element::Real => "float4[]",
                Element::Double => "float8[]",
                Element::Decimal => "numeric[]",
                Element::Text | Element::Enum(..) => "text[]",
                Element::Bytes => "bytea[]",
                Element::Timestamp => "timestamptz[]",
                Element::NaiveDateTime => "timestamp[]",
                Element::Date => "date[]",
                Element::Time => "time[]",
                Element::Uuid => "uuid[]",
                Element::Json => "jsonb[]",
            },
            other => NAMES[usize::from(number(other))],
        }
    }

    fn number(bind: &Bind) -> u8 {
        match bind {
            Bind::Bool(_) | Bind::Null(LogicalType::Bool) => 1,
            Bind::I16(_) | Bind::Null(LogicalType::SmallInt) => 2,
            Bind::I32(_) | Bind::Null(LogicalType::Integer) => 3,
            Bind::I64(_) | Bind::Null(LogicalType::BigInt) => 4,
            Bind::F32(_) | Bind::Null(LogicalType::Real) => 5,
            Bind::F64(_) | Bind::Null(LogicalType::Double) => 6,
            Bind::Decimal(_) | Bind::Numeric(_) | Bind::Null(LogicalType::Decimal) => 7,
            Bind::Text(v) if is_untyped(v) => 16,
            Bind::Text(_)
            | Bind::Null(LogicalType::Text | LogicalType::Pg(_) | LogicalType::Enum(_)) => 8,
            Bind::Bytes(_) | Bind::Null(LogicalType::Bytes) => 9,
            Bind::Timestamp(_) | Bind::Null(LogicalType::Timestamp) => 10,
            Bind::NaiveDateTime(_) | Bind::Null(LogicalType::NaiveDateTime) => 11,
            Bind::Date(_) | Bind::Null(LogicalType::Date) => 12,
            Bind::Time(_) | Bind::Null(LogicalType::Time) => 13,
            Bind::Uuid(_) | Bind::Null(LogicalType::Uuid) => 14,
            Bind::Json(_) | Bind::Null(LogicalType::Json) => 15,
            Bind::Array(element, _) | Bind::Null(LogicalType::Array(element)) => {
                32 + match element {
                    Element::Bool => 1,
                    Element::SmallInt => 2,
                    Element::Integer => 3,
                    Element::BigInt => 4,
                    Element::Real => 5,
                    Element::Double => 6,
                    Element::Decimal => 7,
                    Element::Text | Element::Enum(..) => 8,
                    Element::Bytes => 9,
                    Element::Timestamp => 10,
                    Element::NaiveDateTime => 11,
                    Element::Date => 12,
                    Element::Time => 13,
                    Element::Uuid => 14,
                    Element::Json => 15,
                }
            }
            // These are refused before they are sent.
            _ => 0,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_text_is_unmarked_with_one_list_of_types() {
            let table = [const { AtomicU64::new(0) }; 16];
            let is_first = |sql: &str, binds: &[Bind]| is_first_in(&table, sql, binds);
            let sql = "SELECT 1 WHERE $1 < $2";
            let first = [Bind::I64(1), Bind::I32(2)];
            assert!(is_first(sql, &first));
            for other in [
                [Bind::I32(1), Bind::I64(2)],
                [Bind::F64(1.0), Bind::I32(2)],
                [Bind::I64(1), Bind::Null(LogicalType::BigInt)],
                [Bind::I64(1), Bind::Text("a ".into())],
            ] {
                assert!(!is_first(sql, &other), "{other:?}");
                assert!(!is_first(sql, &other), "{other:?}");
            }
            assert!(is_first(
                sql,
                &[Bind::I64(3), Bind::Null(LogicalType::Integer)]
            ));
            assert!(is_first(sql, &[]));
        }

        /// More texts than there are entries: whatever is unmarked stays so, alone.
        #[test]
        fn a_full_table_marks_the_rest() {
            let table = [const { AtomicU64::new(0) }; 16];
            let unmarked = || -> Vec<bool> {
                (0..100)
                    .map(|n| {
                        let sql = format!("SELECT 1 WHERE {n} = $1");
                        let first = is_first_in(&table, &sql, &[Bind::I64(1)]);
                        assert!(!is_first_in(&table, &sql, &[Bind::I32(1)]), "{n}");
                        first
                    })
                    .collect()
            };
            let seen = unmarked();
            assert!(seen.contains(&true) && seen.contains(&false));
            assert_eq!(unmarked(), seen);
        }
    }
}

/// Which statements are prepared under a name.
#[derive(Clone, Copy)]
enum Names {
    All,
    /// Those worth keeping ([`super::keeps_prepared`]).
    Kept,
    None,
}

#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
fn encode(statement: &Statement, names: Names) -> Result<Query> {
    use sqlx::Arguments as _;

    let sql = statement.sql.shared();
    let sql: std::sync::Arc<str> = if shapes::is_first(&sql, &statement.binds) {
        sql
    } else {
        let names: Vec<&str> = statement.binds.iter().map(shapes::name).collect();
        format!("{sql} /* binds: {} */", names.join(", ")).into()
    };
    let cached = match names {
        Names::All => true,
        Names::Kept => super::keeps_prepared(&sql, !statement.binds.is_empty()),
        Names::None => false,
    };
    // Room for every bind up front: the argument buffer then never regrows while binding.
    let mut args = sqlx::postgres::PgArguments::default();
    let size = |b: &Bind| 4 + if let Bind::Text(v) = b { v.len() } else { 16 };
    args.reserve(
        statement.binds.len(),
        statement.binds.iter().map(size).sum(),
    );
    let sql = super::statement_text(sql).map_err(|e| translate(e, Dialect::Postgres))?;
    // The values go straight into the argument buffer: `Query::bind` moves the whole query, once per value.
    let mut failed: Option<sqlx::error::BoxDynError> = None;
    for (at, bind) in statement.binds.iter().enumerate() {
        let added = match bind {
            Bind::Null(kind) => match kind {
                LogicalType::Bool => args.add(None::<bool>),
                LogicalType::SmallInt => args.add(None::<i16>),
                LogicalType::Integer => args.add(None::<i32>),
                LogicalType::BigInt => args.add(None::<i64>),
                LogicalType::Real => args.add(None::<f32>),
                LogicalType::Double => args.add(None::<f64>),
                LogicalType::Decimal => args.add(None::<Decimal>),
                LogicalType::Text | LogicalType::Pg(_) | LogicalType::Enum(_) => {
                    args.add(None::<String>)
                }
                LogicalType::Bytes => args.add(None::<Vec<u8>>),
                LogicalType::Timestamp => args.add(None::<Timestamp>),
                LogicalType::NaiveDateTime => args.add(None::<NaiveDateTime>),
                LogicalType::Date => args.add(None::<Date>),
                LogicalType::Time => args.add(None::<Time>),
                LogicalType::Uuid => args.add(None::<Uuid>),
                LogicalType::Json => args.add(None::<serde_json::Value>),
                LogicalType::Array(element) => match element {
                    Element::Bool => args.add(None::<Vec<bool>>),
                    Element::SmallInt => args.add(None::<Vec<i16>>),
                    Element::Integer => args.add(None::<Vec<i32>>),
                    Element::BigInt => args.add(None::<Vec<i64>>),
                    Element::Double => args.add(None::<Vec<f64>>),
                    Element::Real => args.add(None::<Vec<f32>>),
                    Element::Date => args.add(None::<Vec<Date>>),
                    Element::Time => args.add(None::<Vec<Time>>),
                    Element::Bytes => args.add(None::<Vec<Vec<u8>>>),
                    Element::Text | Element::Enum(..) => args.add(None::<Vec<String>>),
                    Element::Uuid => args.add(None::<Vec<Uuid>>),
                    Element::NaiveDateTime => args.add(None::<Vec<NaiveDateTime>>),
                    Element::Timestamp => args.add(None::<Vec<Timestamp>>),
                    Element::Decimal => args.add(None::<Vec<Decimal>>),
                    Element::Json => args.add(None::<Vec<serde_json::Value>>),
                },
            },
            Bind::Bool(v) => args.add(*v),
            Bind::I16(v) => args.add(*v),
            Bind::I32(v) => args.add(*v),
            Bind::I64(v) => args.add(*v),
            Bind::F32(v) => args.add(*v),
            Bind::F64(v) => args.add(*v),
            // A value with trailing blanks is a `char(n)` lookup the model padded. Bound as
            // `text` it is compared with the column's blanks stripped and never matches; sent
            // untyped, the server takes the column's own type (`bpchar` ignores the padding).
            Bind::Text(v) if shapes::is_untyped(v) => args.add(Untyped(v)),
            Bind::Text(v) => args.add(v.as_str()),
            Bind::Bytes(v) => args.add(v.as_slice()),
            Bind::Timestamp(v) if WholeMicros::holds(*v) => {
                args.add(WholeMicros(v.timestamp_micros() - EPOCH_MICROS))
            }
            Bind::Timestamp(v) => args.add(*v),
            Bind::NaiveDateTime(v) => args.add(crate::types::whole_micros(*v)),
            Bind::Date(v) => args.add(*v),
            Bind::Time(v) => args.add(crate::types::whole_micros(*v)),
            Bind::Uuid(v) => args.add(*v),
            Bind::Decimal(v) => args.add(*v),
            Bind::Numeric(v) => args.add(
                v.parse::<bigdecimal::BigDecimal>()
                    .map_err(|e| Error::Configuration(format!("`{v}` is not a numeric: {e}")))?,
            ),
            Bind::Json(v) => args.add(Document(v)),
            Bind::Pg(..) | Bind::Enum(..) => {
                return Err(Error::Configuration(
                    "a PostgreSQL value reached the driver without its cast".to_owned(),
                ))
            }
            Bind::Array(element, items) => {
                // The elements as one typed vector, which the driver sends as an array.
                macro_rules! typed {
                    ($variant:ident, $t:ty, |$v:ident| $get:expr) => {{
                        let mut out: Vec<Option<$t>> = Vec::with_capacity(items.len());
                        for item in items {
                            match item {
                                Bind::$variant($v) => out.push(Some($get)),
                                Bind::Null(_) => out.push(None),
                                other => {
                                    return Err(Error::Configuration(format!(
                                        "array element {other:?} is not of the array's element type"
                                    )))
                                }
                            }
                        }
                        args.add(out)
                    }};
                }
                match element {
                    Element::Bool => typed!(Bool, bool, |v| *v),
                    Element::SmallInt => typed!(I16, i16, |v| *v),
                    Element::Integer => typed!(I32, i32, |v| *v),
                    Element::BigInt => typed!(I64, i64, |v| *v),
                    Element::Double => typed!(F64, f64, |v| *v),
                    Element::Text => typed!(Text, &str, |v| v.as_str()),
                    Element::Real => typed!(F32, f32, |v| *v),
                    Element::Date => typed!(Date, Date, |v| *v),
                    Element::Time => typed!(Time, Time, |v| *v),
                    Element::Bytes => typed!(Bytes, &[u8], |v| v.as_slice()),
                    Element::Uuid => typed!(Uuid, Uuid, |v| *v),
                    Element::NaiveDateTime => typed!(NaiveDateTime, NaiveDateTime, |v| *v),
                    Element::Timestamp => typed!(Timestamp, Timestamp, |v| *v),
                    Element::Decimal => typed!(Decimal, Decimal, |v| *v),
                    Element::Json => typed!(Json, Document<'_>, |v| Document(v)),
                    Element::Enum(..) => {
                        return Err(Error::Configuration(
                            "an enum array reached the driver without its cast".to_owned(),
                        ))
                    }
                }
            }
            Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
            Bind::Held(held) => return Err(Error::Configuration(held.message().to_owned())),
            Bind::Row(_) => {
                return Err(Error::Configuration(
                    "a row value reached the driver unflattened".to_owned(),
                ))
            }
        };
        if let Err(error) = added {
            failed = Some(format!("Encoding argument ${} failed: {error}", at + 1).into());
            break;
        }
    }
    // As with `Query::bind`, a value that does not encode fails the statement when it is run.
    let args = failed.map_or(Ok(args), Err);
    Ok(sqlx::__query_with_result(sql, args).persistent(cached))
}

pub(super) async fn fetch<'c, X>(
    executor: X,
    statement: Statement,
    cfg: &super::PgOpts,
) -> Result<Vec<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    // The driver collects the rows of `fetch` through one more stream than those of `fetch_optional`.
    if statement.single {
        let row = fetch_first(executor, statement, cfg).await?;
        return Ok(row.into_iter().collect());
    }
    let read = super::is_read(&statement.sql);
    let sql = statement.sql.shared();
    let local = statement.local;
    let query = prepare(&statement, cfg)?;
    let mut rejected = super::stored::Rejected::default();
    let mut seen = false;
    let sent = super::warnings::watch(
        &cfg.warnings,
        &sql,
        pin!(async {
            super::read_all!(query.fetch(executor), statement.receiver.clone(), |row| {
                if !std::mem::replace(&mut seen, true) {
                    warn_unknown_oids(&row);
                }
                Row::new(RowInner::Postgres(row)).with_local(local)
            })
            .map_err(|e| super::attach(rejected.note(e, read), &sql, Some(&statement.binds)))
        }),
    )
    .await;
    match sent {
        Ok(rows) => Ok(rows),
        Err(error) => Err(rejected.named(error, &statement, cfg).await),
    }
}

/// Rails' "unknown OID" warning: a result column of a type this crate does not read natively is
/// treated as text, and said so once per OID, as a `tracing` warning on target `loco_orm::unknown_oid` (`PostgreSQLAdapter#warn_unknown_oid`).
fn warn_unknown_oids(row: &PgRow) {
    use sqlx::{Column, Row as _, TypeInfo};
    for column in row.columns() {
        let info = column.type_info();
        let name = info.name();
        // Runs for every statement that returns rows: nothing is copied for a type of any other name.
        if !name
            .get(..3)
            .is_some_and(|start| start.eq_ignore_ascii_case("reg"))
        {
            continue;
        }
        let name = name.to_ascii_lowercase();
        let unknown = matches!(
            name.as_str(),
            "regclass"
                | "regproc"
                | "regprocedure"
                | "regoper"
                | "regoperator"
                | "regtype"
                | "regconfig"
                | "regdictionary"
                | "regnamespace"
                | "regrole"
                | "regcollation"
        );
        let Some(oid) = info.oid() else { continue };
        if !unknown {
            continue;
        }
        if super::warnings::first_sight_of_oid(oid.0) {
            tracing::warn!(
                target: "loco_orm::unknown_oid",
                "unknown OID {}: failed to recognize type of '{name}'. It will be treated as String.",
                oid.0
            );
        }
    }
}

/// Column names and types per table, read for `COPY`.
#[derive(Default, Debug)]
pub struct TypeCache(std::sync::Mutex<std::collections::HashMap<String, ColumnTypes>>);

impl TypeCache {
    fn get(&self, table: &str) -> Option<std::sync::Arc<Vec<(String, String)>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(table)
            .cloned()
    }

    fn put(
        &self,
        table: &str,
        types: Vec<(String, String)>,
    ) -> std::sync::Arc<Vec<(String, String)>> {
        let types = std::sync::Arc::new(types);
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(table.to_owned(), types.clone());
        types
    }

    fn forget(&self, table: &str) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(table);
    }

    pub(crate) fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

/// The copy `statement` should be sent as, when it is a plain multi-row `INSERT` of at
/// least `copy_at` rows (see `copy.rs`).
pub(super) fn copy_plan(
    statement: &Statement,
    copy_at: Option<usize>,
) -> Option<super::copy::Plan> {
    super::copy::plan(&statement.sql, &statement.binds, copy_at?)
}

/// Run `statement` as the copy `plan` describes when every bind matches its column's type,
/// else run the `INSERT` itself. The row count is what the server reports, as for the
/// `INSERT` (a trigger can skip rows). Dropping a `COPY` half way leaves the connection out of
/// step: see `copy` in `mod.rs`.
pub(super) async fn copy_or_run(
    conn: &mut sqlx::PgConnection,
    plan: super::copy::Plan,
    statement: Statement,
    cfg: &super::PgOpts,
) -> Result<u64> {
    let sql = statement.sql.shared();
    let mut rejected = super::stored::Rejected::default();
    let sent = super::warnings::watch(
        &cfg.warnings,
        &sql,
        pin!(copy_or_run_inner(
            conn,
            plan,
            &statement,
            cfg,
            &mut rejected
        )),
    )
    .await;
    match sent {
        Ok(count) => Ok(count),
        Err(error) => Err(rejected.named(error, &statement, cfg).await),
    }
}

async fn copy_or_run_inner(
    conn: &mut sqlx::PgConnection,
    plan: super::copy::Plan,
    statement: &Statement,
    cfg: &super::PgOpts,
    rejected: &mut super::stored::Rejected,
) -> Result<u64> {
    let mut fail = |e| {
        let error = rejected.note(e, false);
        super::bind_names::hide_values(error, &statement.sql, &statement.binds)
    };
    let cached = cfg.types.get(&plan.table);
    let types: std::sync::Arc<Vec<(String, String)>> = if let Some(types) = cached {
        types
    } else {
        let read: Vec<(String, String)> = sqlx::query_as(
            "SELECT a.attname::text, a.atttypid::regtype::text FROM pg_attribute a \
             WHERE a.attrelid = $1::text::regclass AND a.attnum > 0 AND NOT a.attisdropped",
        )
        .bind(&plan.table)
        .fetch_all(&mut *conn)
        .await
        .map_err(&mut fail)?;
        cfg.types.put(&plan.table, read)
    };
    let matches = statement.binds.iter().enumerate().all(|(i, bind)| {
        let column = &plan.columns[i % plan.width];
        types
            .iter()
            .find(|(name, _)| name == column)
            .is_some_and(|(_, ty)| super::copy::accepts(bind, ty))
    });
    if matches && let Some(data) = super::copy::encode(&statement.binds, plan.width) {
        let command = super::statement_text(&plan.command).map_err(&mut fail)?.0;
        let mut copy = conn.copy_in_raw(command).await.map_err(&mut fail)?;
        let sent = match copy.send(data).await {
            Ok(_) => copy.finish().await,
            Err(e) => Err(e),
        };
        if sent.is_err() {
            // A table changed outside a migration: read its types afresh next time.
            cfg.types.forget(&plan.table);
        }
        return sent.map_err(fail);
    }
    let done = prepare(statement, cfg)?
        .execute(&mut *conn)
        .await
        .map_err(fail)?;
    Ok(done.rows_affected())
}

/// Whether the answer to `sql` is short whatever it does: it writes and returns no rows.
pub(super) fn answers_briefly(sql: &str) -> bool {
    let word = sql.split_whitespace().next().unwrap_or_default();
    ["insert", "update", "delete"]
        .iter()
        .any(|w| word.eq_ignore_ascii_case(w))
        && !sql.to_ascii_lowercase().contains("returning")
}

/// How long the rest of a stream nobody listens to is read before its statement is stopped.
const STREAM_GRACE: std::time::Duration = std::time::Duration::from_millis(10);

/// Run a read and hand its rows over one at a time: the receiver sets the pace, the
/// connection stays with this task until the cursor is drained or dropped. `false`: it stopped with
/// rows still to come.
pub(super) async fn stream_into<'c, X>(
    executor: X,
    statement: Statement,
    out: tokio::sync::mpsc::Sender<Result<Row>>,
    cfg: &super::PgOpts,
) -> bool
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    let read = super::is_read(&statement.sql);
    let sql = statement.sql.shared();
    let local = statement.local;
    let query = match prepare(&statement, cfg) {
        Ok(query) => query,
        Err(error) => {
            out.send(Err(error)).await.ok();
            return true;
        }
    };
    let binds = statement.binds;
    // A warning is judged once the stream ends cleanly; it then arrives as the last item.
    let tail = out.clone();
    let mut ended = true;
    let result = super::warnings::watch(
        &cfg.warnings,
        &sql,
        pin!(async {
            let mut rows = query.fetch(executor);
            let mut left = pin!(out.closed());
            loop {
                // `None`: the receiver left while the server was still working.
                let next = std::future::poll_fn(|cx| match rows.as_mut().poll_next(cx) {
                    std::task::Poll::Pending => left.as_mut().poll(cx).map(|()| None),
                    std::task::Poll::Ready(row) => std::task::Poll::Ready(Some(row)),
                });
                let Some(next) = next.await else {
                    ended = rest_ends(&mut rows).await;
                    return Err(crate::error::Error::PoolClosed);
                };
                let Some(next) = next else {
                    return Ok(());
                };
                let item = match next {
                    Ok(row) => Ok(Row::new(RowInner::Postgres(row)).with_local(local)),
                    Err(e) => Err(super::attach(
                        super::translate_for(e, Dialect::Postgres, read),
                        &sql,
                        Some(&binds),
                    )),
                };
                // A database error ends the statement; any other leaves its state unknown.
                ended = !matches!(
                    item,
                    Err(crate::error::Error::ConnectionLost { .. }
                        | crate::error::Error::PoolClosed)
                );
                let failed = item.is_err();
                let gone = out.send(item).await.is_err();
                if gone && !failed {
                    ended = rest_ends(&mut rows).await;
                }
                if gone || failed {
                    // Already reported (or nobody is listening): no warning verdict on top.
                    return Err(crate::error::Error::PoolClosed);
                }
            }
        }),
    )
    .await;
    if let Err(e @ crate::error::Error::Warning(_)) = result {
        tail.send(Err(e)).await.ok();
    }
    ended
}

type Rows<'a, T> = std::pin::Pin<Box<dyn futures_core::Stream<Item = T> + Send + 'a>>;

/// Read the rows nobody wants any more, for a moment: often the server has sent the last one
/// already. `true` when the statement has ended and the connection is ready for the next one.
async fn rest_ends(rows: &mut Rows<'_, std::result::Result<PgRow, sqlx::Error>>) -> bool {
    let rest = async {
        while let Some(next) = std::future::poll_fn(|cx| rows.as_mut().poll_next(cx)).await {
            if let Err(error) = next {
                return matches!(error, sqlx::Error::Database(_));
            }
            tokio::task::consume_budget().await;
        }
        true
    };
    matches!(tokio::time::timeout(STREAM_GRACE, rest).await, Ok(true))
}

/// Read an answer to its end and return the number of rows the statement changed.
async fn read_past(
    mut answer: Rows<
        '_,
        std::result::Result<sqlx::Either<sqlx::postgres::PgQueryResult, PgRow>, sqlx::Error>,
    >,
) -> std::result::Result<u64, sqlx::Error> {
    let mut changed = 0;
    while let Some(next) = std::future::poll_fn(|cx| answer.as_mut().poll_next(cx)).await {
        match next? {
            sqlx::Either::Left(done) => changed += done.rows_affected(),
            sqlx::Either::Right(_) => tokio::task::consume_budget().await,
        }
    }
    Ok(changed)
}

/// The first row only (`fetch_optional`): a statement that returns at most one row does not
/// wait for the driver's end-of-results message.
pub(super) async fn fetch_first<'c, X>(
    executor: X,
    statement: Statement,
    cfg: &super::PgOpts,
) -> Result<Option<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    let read = super::is_read(&statement.sql);
    let sql = statement.sql.shared();
    let local = statement.local;
    let query = prepare(&statement, cfg)?;
    let mut rejected = super::stored::Rejected::default();
    let sent = super::warnings::watch(
        &cfg.warnings,
        &sql,
        pin!(async {
            query
                .fetch_optional(executor)
                .await
                .map_err(|e| super::attach(rejected.note(e, read), &sql, Some(&statement.binds)))
        }),
    )
    .await;
    let row = match sent {
        Ok(row) => row,
        Err(error) => return Err(rejected.named(error, &statement, cfg).await),
    };
    Ok(row.map(|row| {
        warn_unknown_oids(&row);
        Row::new(RowInner::Postgres(row)).with_local(local)
    }))
}

pub(super) async fn execute<'c, X>(
    executor: X,
    statement: Statement,
    cfg: &super::PgOpts,
) -> Result<u64>
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    let sql = statement.sql.shared();
    // A fixture set's batch (`Fixtures Load`, several `;\n`-joined statements with the values
    // written in) goes out as a simple query: a prepared statement holds one command.
    if statement.binds.is_empty() && statement.label.is_some_and(|l| l.model == "Fixtures") {
        let text =
            super::statement_text(sql.clone()).map_err(|e| translate(e, Dialect::Postgres))?;
        let done = super::warnings::watch(
            &cfg.warnings,
            &sql,
            pin!(async {
                sqlx::raw_sql(text)
                    .execute(executor)
                    .await
                    .map_err(|e| super::attach(translate(e, Dialect::Postgres), &sql, Some(&[])))
            }),
        )
        .await?;
        return Ok(done.rows_affected());
    }
    let query = prepare(&statement, cfg)?;
    let mut rejected = super::stored::Rejected::default();
    let sent = super::warnings::watch(
        &cfg.warnings,
        &sql,
        pin!(async {
            read_past(sqlx::Executor::fetch_many(executor, query))
                .await
                .map_err(|e| super::attach(rejected.note(e, false), &sql, Some(&statement.binds)))
        }),
    )
    .await;
    let done = match sent {
        Ok(done) => done,
        Err(error) => return Err(rejected.named(error, &statement, cfg).await),
    };
    Ok(done)
}

fn fail(index: usize, error: impl std::fmt::Display) -> Error {
    Error::decode(index, error.to_string())
}

/// A whole array whose elements may be NULL, each as a [`Bind`] of the element type.
pub(super) fn get_array_nullable(
    row: &PgRow,
    index: usize,
    element: Element,
) -> Result<Option<Vec<Option<Bind>>>> {
    macro_rules! read {
        ($t:ty, $wrap:expr) => {
            row.try_get::<Option<Vec<Option<$t>>>, _>(index)
                .map_err(|e| fail(index, e))?
                .map(|items| items.into_iter().map(|v| v.map($wrap)).collect())
        };
    }
    Ok(match element {
        Element::Bool => read!(bool, Bind::Bool),
        Element::SmallInt => read!(i16, Bind::I16),
        Element::Integer => read!(i32, Bind::I32),
        Element::BigInt => read!(i64, Bind::I64),
        Element::Double => read!(f64, Bind::F64),
        Element::Text => read!(String, Bind::Text),
        Element::Real => read!(f32, Bind::F32),
        Element::Date => read!(Date, Bind::Date),
        Element::Time => read!(Time, Bind::Time),
        Element::Bytes => read!(Vec<u8>, Bind::Bytes),
        Element::Uuid => read!(Uuid, Bind::Uuid),
        Element::NaiveDateTime => read!(NaiveDateTime, Bind::NaiveDateTime),
        Element::Timestamp => read!(Timestamp, Bind::Timestamp),
        Element::Decimal => read!(Decimal, Bind::Decimal),
        Element::Json => read!(serde_json::Value, Bind::Json),
        Element::Enum(ty, _) => {
            let Some(bytes) = get_raw(row, index)? else {
                return Ok(None);
            };
            let bad = || fail(index, "malformed enum array");
            let (_, items) = crate::types::parse_pg_binary_array(&bytes).ok_or_else(bad)?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(match item {
                    None => None,
                    Some(label) => Some(Bind::Enum(
                        ty,
                        String::from_utf8(label.to_vec()).map_err(|_| bad())?,
                    )),
                });
            }
            Some(out)
        }
    })
}

/// Binary-format fast path: the column's type OID and, when the value is not NULL,
/// its bytes. `None` means "take the general path" (text format, or an unreadable column), which
/// keeps sqlx's type-compatibility checks and error messages for everything unusual.
fn binary_cell(row: &PgRow, index: usize) -> Option<(u32, Option<&[u8]>)> {
    binary_value(&row.try_get_raw(index).ok()?)
}

fn binary_value<'r>(raw: &sqlx::postgres::PgValueRef<'r>) -> Option<(u32, Option<&'r [u8]>)> {
    use sqlx::ValueRef as _;
    if raw.format() != sqlx::postgres::PgValueFormat::Binary {
        return None;
    }
    let oid = raw.type_info().oid()?.0;
    if raw.is_null() {
        return Some((oid, None));
    }
    raw.as_bytes().ok().map(|bytes| (oid, Some(bytes)))
}

const OID_INT8: u32 = 20;
const OID_INT2: u32 = 21;
const OID_INT4: u32 = 23;
const OID_TEXT: u32 = 25;
const OID_VARCHAR: u32 = 1043;
const OID_TIMESTAMP: u32 = 1114;
const OID_TIMESTAMPTZ: u32 = 1184;
/// Microseconds from the Unix epoch to PostgreSQL's 2000-01-01.
const PG_EPOCH_MICROS: i64 = 946_684_800_000_000;

/// A binary `timestamp` / `timestamptz` as an instant; `None` for `infinity` or anything out of range.
fn timestamp_micros(bytes: &[u8]) -> Option<chrono::DateTime<chrono::Utc>> {
    let micros = i64::from_be_bytes(bytes.try_into().ok()?);
    chrono::DateTime::from_timestamp_micros(micros.checked_add(PG_EPOCH_MICROS)?)
}

/// A `timestamptz`, or a plain `timestamp` read as UTC (Rails `default_timezone = :utc`; as process-zone wall time under
/// `:local`; `t.timestamps`
/// is a `timestamp` unless `datetime_type` says otherwise).
pub(super) fn get_timestamp(row: &PgRow, index: usize, local: bool) -> Result<Option<Timestamp>> {
    use sqlx::{TypeInfo, ValueRef};
    match binary_cell(row, index) {
        Some((_, None)) => return Ok(None),
        Some((OID_TIMESTAMPTZ, Some(bytes))) => {
            if let Some(t) = timestamp_micros(bytes) {
                return Ok(Some(t));
            }
        }
        Some((OID_TIMESTAMP, Some(bytes))) => {
            if let Some(t) = timestamp_micros(bytes) {
                return Ok(Some(if local {
                    super::local_instant(t.naive_utc())
                } else {
                    t
                }));
            }
        }
        _ => {}
    }
    let plain = row
        .try_get_raw(index)
        .is_ok_and(|v| v.type_info().name() == "TIMESTAMP");
    if plain {
        return row
            .try_get::<Option<NaiveDateTime>, _>(index)
            .map(|v| v.map(|n| instant(n, local)))
            .map_err(|e| fail(index, e));
    }
    row.try_get::<Option<Timestamp>, _>(index)
        .map_err(|e| fail(index, e))
}

/// A `real` column, or a `float` / `double precision` one (Rails' `t.float` is `float8`) narrowed to the field's `f32`.
#[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
pub(super) fn get_f32(row: &PgRow, index: usize) -> Result<Option<f32>> {
    use sqlx::{TypeInfo, ValueRef};
    let wide = row
        .try_get_raw(index)
        .is_ok_and(|v| v.type_info().name() == "FLOAT8");
    if wide {
        return row
            .try_get::<Option<f64>, _>(index)
            .map(|v| v.map(|f| f as f32))
            .map_err(|e| fail(index, e));
    }
    row.try_get::<Option<f32>, _>(index)
        .map_err(|e| fail(index, e))
}

macro_rules! exact {
    ($($name:ident -> $t:ty;)+) => {
        $(
            pub(super) fn $name(row: &PgRow, index: usize) -> Result<Option<$t>> {
                row.try_get::<Option<$t>, _>(index).map_err(|e| fail(index, e))
            }
        )+
    };
}

exact! {
    get_bool -> bool;
    get_f64 -> f64;
    get_bytes -> Vec<u8>;
    get_naive_datetime -> NaiveDateTime;
    get_date -> Date;
    get_time -> Time;
    get_uuid -> Uuid;
    get_decimal -> Decimal;
}

arrays!(exact);

/// An array read as `$t`, or else as the first of the other element types that it holds, converted as
/// a single value of that type is. The error is the one for `$t`.
macro_rules! converted {
    ($row:ident, $index:ident, $t:ty $(, $from:ty => $convert:expr)+) => {{
        let first = match $row.try_get::<Option<Vec<$t>>, _>($index) {
            Ok(items) => return Ok(items),
            Err(error) => error,
        };
        $(
            if let Ok(items) = $row.try_get::<Option<Vec<$from>>, _>($index) {
                return Ok(items.map(|items| items.into_iter().map($convert).collect()));
            }
        )+
        Err(fail($index, first))
    }};
}

#[allow(clippy::cast_possible_truncation, reason = "as a single `f32` is read")]
const fn narrowed(wide: f64) -> f32 {
    wide as f32
}

/// A `timestamp` as an instant: UTC, or process-zone wall time under `:local`.
fn instant(naive: NaiveDateTime, local: bool) -> Timestamp {
    if local {
        super::local_instant(naive)
    } else {
        naive.and_utc()
    }
}

pub(super) fn get_array_i32(row: &PgRow, index: usize) -> Result<Option<Vec<i32>>> {
    converted!(row, index, i32, i16 => i32::from)
}

pub(super) fn get_array_opt_i32(row: &PgRow, index: usize) -> Result<Option<Vec<Option<i32>>>> {
    converted!(row, index, Option<i32>, Option<i16> => |v| v.map(i32::from))
}

pub(super) fn get_array_i64(row: &PgRow, index: usize) -> Result<Option<Vec<i64>>> {
    converted!(row, index, i64, i32 => i64::from, i16 => i64::from)
}

pub(super) fn get_array_opt_i64(row: &PgRow, index: usize) -> Result<Option<Vec<Option<i64>>>> {
    converted!(row, index, Option<i64>,
        Option<i32> => |v| v.map(i64::from),
        Option<i16> => |v| v.map(i64::from))
}

pub(super) fn get_array_f32(row: &PgRow, index: usize) -> Result<Option<Vec<f32>>> {
    converted!(row, index, f32, f64 => narrowed)
}

pub(super) fn get_array_opt_f32(row: &PgRow, index: usize) -> Result<Option<Vec<Option<f32>>>> {
    converted!(row, index, Option<f32>, Option<f64> => |v| v.map(narrowed))
}

pub(super) fn get_array_timestamp(
    row: &PgRow,
    index: usize,
    local: bool,
) -> Result<Option<Vec<Timestamp>>> {
    converted!(row, index, Timestamp, NaiveDateTime => |n| instant(n, local))
}

pub(super) fn get_array_opt_timestamp(
    row: &PgRow,
    index: usize,
    local: bool,
) -> Result<Option<Vec<Option<Timestamp>>>> {
    converted!(row, index, Option<Timestamp>,
        Option<NaiveDateTime> => |v| v.map(|n| instant(n, local)))
}

/// `text` / `varchar`, read straight from the binary cell; any other type goes through sqlx's
/// compatibility rules.
pub(super) fn get_string(row: &PgRow, index: usize) -> Result<Option<String>> {
    match binary_cell(row, index) {
        Some((_, None)) => return Ok(None),
        Some((OID_TEXT | OID_VARCHAR, Some(bytes))) => {
            if let Ok(text) = std::str::from_utf8(bytes) {
                return Ok(Some(text.to_owned()));
            }
        }
        _ => {}
    }
    row.try_get::<Option<String>, _>(index)
        .map_err(|e| fail(index, e))
}

/// `json` or `jsonb`; or a `text` column that holds a JSON document (Rails `serialize :content,
/// coder: JSON`), which is parsed.
/// The column's bytes in PostgreSQL's binary format, for a type parsed in `pg`.
pub(super) fn get_raw(row: &PgRow, index: usize) -> Result<Option<Vec<u8>>> {
    use sqlx::ValueRef;
    let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
    if raw.is_null() {
        return Ok(None);
    }
    let bytes = raw.as_bytes().map_err(|e| fail(index, e))?;
    Ok(Some(bytes.to_vec()))
}

/// A `numeric` as text, whatever its size: the binary form is base-10000 digits, the place of the
/// first one, the sign and the number of decimals to show.
pub(super) fn get_numeric(row: &PgRow, index: usize) -> Result<Option<String>> {
    use sqlx::ValueRef;
    let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
    if raw.is_null() {
        return Ok(None);
    }
    if raw.format() == sqlx::postgres::PgValueFormat::Text {
        let text = raw.as_str().map_err(|e| fail(index, e))?;
        return Ok(Some(text.to_owned()));
    }
    let bytes = raw.as_bytes().map_err(|e| fail(index, e))?;
    numeric_text(bytes)
        .map(Some)
        .ok_or_else(|| fail(index, "the stored numeric is not a finite number"))
}

fn numeric_text(bytes: &[u8]) -> Option<String> {
    use std::fmt::Write as _;
    let mut fields = bytes.as_chunks::<2>().0.iter().copied();
    let count = usize::from(u16::from_be_bytes(fields.next()?));
    let weight = i32::from(i16::from_be_bytes(fields.next()?));
    let sign = u16::from_be_bytes(fields.next()?);
    let scale = usize::from(u16::from_be_bytes(fields.next()?));
    let digits: Vec<u16> = fields.map(u16::from_be_bytes).collect();
    if digits.len() != count || !matches!(sign, 0 | 0x4000) {
        return None;
    }
    let digit = |place: i32| {
        usize::try_from(weight - place)
            .ok()
            .and_then(|at| digits.get(at))
            .copied()
            .unwrap_or(0)
    };
    let mut out = String::from(if sign == 0 { "" } else { "-" });
    // Writing to a `String` cannot fail.
    let _ = write!(out, "{}", digit(weight.max(0)));
    for place in (0..weight.max(0)).rev() {
        let _ = write!(out, "{:04}", digit(place));
    }
    if scale > 0 {
        out.push('.');
        let end = out.len() + scale;
        for place in 1..=i32::try_from(scale.div_ceil(4)).ok()? {
            let _ = write!(out, "{:04}", digit(-place));
        }
        out.truncate(end);
    }
    Some(out)
}

/// An array of any dimension in PostgreSQL's binary format: the length of each dimension and the
/// elements, flattened row-major, each its raw bytes (`None` for NULL). sqlx decodes one
/// dimension only.
pub(super) fn get_array_dims(
    row: &PgRow,
    index: usize,
) -> Result<Option<(Vec<usize>, Vec<Option<Vec<u8>>>)>> {
    let Some(bytes) = get_raw(row, index)? else {
        return Ok(None);
    };
    let bad = || fail(index, "malformed array value");
    let int = |at: usize| -> Result<i32> {
        bytes
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(i32::from_be_bytes)
            .ok_or_else(bad)
    };
    let ndim = usize::try_from(int(0)?).map_err(|_| bad())?;
    let mut at = 12;
    let mut dims = Vec::with_capacity(ndim);
    for _ in 0..ndim {
        dims.push(usize::try_from(int(at)?).map_err(|_| bad())?);
        at += 8;
    }
    let total: usize = dims.iter().product();
    let mut elements = Vec::with_capacity(total);
    for _ in 0..if ndim == 0 { 0 } else { total } {
        let len = int(at)?;
        at += 4;
        if len < 0 {
            elements.push(None);
        } else {
            let len = usize::try_from(len).map_err(|_| bad())?;
            elements.push(Some(bytes.get(at..at + len).ok_or_else(bad)?.to_vec()));
            at += len;
        }
    }
    Ok(Some((dims, elements)))
}

pub(super) fn get_json(row: &PgRow, index: usize) -> Result<Option<serde_json::Value>> {
    match row.try_get::<Option<serde_json::Value>, _>(index) {
        Ok(value) => Ok(value),
        Err(first) => match row.try_get::<Option<String>, _>(index) {
            Ok(None) => Ok(None),
            Ok(Some(text)) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|_| fail(index, first)),
            Err(_) => Err(fail(index, first)),
        },
    }
}

pub(super) fn get_i16(row: &PgRow, index: usize) -> Result<Option<i16>> {
    binary_int(row, index).map_or_else(|| row.try_get(index).map_err(|e| fail(index, e)), Ok)
}

/// `integer`, or `smallint` widened.
pub(super) fn get_i32(row: &PgRow, index: usize) -> Result<Option<i32>> {
    if let Some(value) = binary_int(row, index) {
        return Ok(value);
    }
    match row.try_get::<Option<i32>, _>(index) {
        Ok(value) => Ok(value),
        Err(first) => match row.try_get::<Option<i16>, _>(index) {
            Ok(value) => Ok(value.map(i32::from)),
            Err(_) => Err(fail(index, first)),
        },
    }
}

/// The value of a key column as a [`Bind`], by its PostgreSQL type (`disable_joins`).
#[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
pub(super) fn get_key(row: &PgRow, index: usize) -> Result<Option<Bind>> {
    use sqlx::{TypeInfo, ValueRef};
    let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
    if let Some(cell) = binary_value(&raw)
        && let Some(v) = int_of::<i64>(cell)
    {
        return Ok(v.map(|v| match cell.0 {
            OID_INT2 => Bind::I16(v as i16),
            OID_INT4 => Bind::I32(v as i32),
            _ => Bind::I64(v),
        }));
    }
    Ok(match raw.type_info().name() {
        "INT2" => get_i16(row, index)?.map(Bind::I16),
        "INT4" => get_i32(row, index)?.map(Bind::I32),
        "INT8" => get_i64(row, index)?.map(Bind::I64),
        "UUID" => get_uuid(row, index)?.map(Bind::Uuid),
        "TEXT" | "VARCHAR" | "BPCHAR" | "CHAR" => get_string(row, index)?.map(Bind::Text),
        _ if raw.is_null() => None,
        other => return Err(fail(index, format!("a `{other}` column is not a key type"))),
    })
}

/// `bigint`, or a narrower integer widened.
pub(super) fn get_i64(row: &PgRow, index: usize) -> Result<Option<i64>> {
    if let Some(value) = binary_int(row, index) {
        return Ok(value);
    }
    match row.try_get::<Option<i64>, _>(index) {
        Ok(value) => Ok(value),
        Err(first) => match get_i32(row, index) {
            Ok(value) => Ok(value.map(i64::from)),
            Err(_) => Err(fail(index, first)),
        },
    }
}

/// A binary `smallint` / `integer` / `bigint` cell no wider than `T`, widened; `None` takes the
/// general path (sqlx's type checks and errors).
#[allow(clippy::option_option, reason = "outer: not given; inner: value")]
fn binary_int<T: TryFrom<i64>>(row: &PgRow, index: usize) -> Option<Option<T>> {
    int_of(binary_cell(row, index)?)
}

#[allow(clippy::option_option, reason = "outer: not given; inner: value")]
fn int_of<T: TryFrom<i64>>(cell: (u32, Option<&[u8]>)) -> Option<Option<T>> {
    let (oid, b) = match cell {
        (_, None) => return Some(None),
        (oid, Some(b)) if b.len() <= std::mem::size_of::<T>() => (oid, b),
        _ => return None,
    };
    let wide = match oid {
        OID_INT2 => i16::from_be_bytes(b.try_into().ok()?).into(),
        OID_INT4 => i32::from_be_bytes(b.try_into().ok()?).into(),
        OID_INT8 => i64::from_be_bytes(b.try_into().ok()?),
        _ => return None,
    };
    T::try_from(wide).ok().map(Some)
}

/// A table's `(column, type)` pairs.
type ColumnTypes = std::sync::Arc<Vec<(String, String)>>;

/// The process time zone as an IANA name: `TZ` when it names one, else the `/etc/localtime` link.
fn local_zone_name() -> Option<String> {
    use std::str::FromStr;
    if let Ok(tz) = std::env::var("TZ") {
        let name = tz.trim_start_matches(':');
        if chrono_tz::Tz::from_str(name).is_ok() {
            return Some(name.to_owned());
        }
    }
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let text = link.to_string_lossy().into_owned();
    let name = text.split("zoneinfo/").nth(1)?;
    chrono_tz::Tz::from_str(name).ok().map(|_| name.to_owned())
}

#[cfg(test)]
mod tests {
    //! The binary fast paths must agree with sqlx's own decode on every edge case. Needs `ORM_PG_URL`; skipped
    //! without it.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use sqlx::Connection as _;

    async fn conn() -> Option<sqlx::PgConnection> {
        let url = std::env::var("ORM_PG_URL").ok()?;
        Some(sqlx::PgConnection::connect(&url).await.unwrap())
    }

    async fn one(c: &mut sqlx::PgConnection, sql: &str) -> PgRow {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_one(c)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn integers_widen_into_i64_like_sqlx() {
        let Some(mut c) = conn().await else { return };
        let row = one(
            &mut c,
            "select 7::int2 a, -70000::int4 b, 9223372036854775807::int8 c, null::int4 d, \
             (-32768)::int2 e, (-9223372036854775807 - 1)::int8 f",
        )
        .await;
        assert_eq!(get_i64(&row, 0).unwrap(), Some(7));
        assert_eq!(get_i64(&row, 1).unwrap(), Some(-70000));
        assert_eq!(get_i64(&row, 2).unwrap(), Some(i64::MAX));
        assert_eq!(get_i64(&row, 3).unwrap(), None);
        assert_eq!(get_i64(&row, 4).unwrap(), Some(-32768));
        assert_eq!(get_i64(&row, 5).unwrap(), Some(i64::MIN));
        // Narrower reads widen like sqlx's i32-then-i16 retry and refuse a wider type.
        assert_eq!(get_i32(&row, 0).unwrap(), Some(7));
        assert_eq!(get_i32(&row, 1).unwrap(), Some(-70000));
        assert_eq!(get_i32(&row, 3).unwrap(), None);
        assert_eq!(get_i16(&row, 4).unwrap(), Some(-32768));
        assert!(get_i32(&row, 2).is_err() && get_i16(&row, 1).is_err());
        // A type that is not an integer is still an error, not a silent zero.
        let row = one(&mut c, "select 'x'::text t, 1.5::float8 f").await;
        assert!(get_i64(&row, 0).is_err() && get_i32(&row, 0).is_err());
        assert!(get_i64(&row, 1).is_err() && get_i16(&row, 1).is_err());
    }

    #[tokio::test]
    async fn timestamps_match_sqlx_for_both_types() {
        let Some(mut c) = conn().await else { return };
        let row = one(
            &mut c,
            "select '2024-02-29 13:14:15.123456'::timestamp a, '2024-02-29 13:14:15.123456+05'::timestamptz b, \
             null::timestamp c, null::timestamptz d, '1969-12-31 23:59:59.999999'::timestamp e, \
             '4713-01-01 00:00:00 BC'::timestamp f",
        )
        .await;
        for (i, plain) in [(0, true), (1, false), (4, true)] {
            let want = if plain {
                row.try_get::<chrono::NaiveDateTime, _>(i)
                    .unwrap()
                    .and_utc()
            } else {
                row.try_get::<chrono::DateTime<chrono::Utc>, _>(i).unwrap()
            };
            assert_eq!(
                get_timestamp(&row, i, false).unwrap(),
                Some(want),
                "col {i}"
            );
        }
        assert_eq!(get_timestamp(&row, 2, false).unwrap(), None);
        assert_eq!(get_timestamp(&row, 3, false).unwrap(), None);
        // Before chrono's range, the fast path declines and the sqlx result (value or error) is what comes back.
        let general = row
            .try_get::<Option<chrono::NaiveDateTime>, _>(5)
            .map(|v| v.map(|n| n.and_utc()));
        assert_eq!(get_timestamp(&row, 5, false).ok(), general.ok());
    }

    #[tokio::test]
    async fn infinite_timestamps_take_the_general_path() {
        let Some(mut c) = conn().await else { return };
        let row = one(
            &mut c,
            "select 'infinity'::timestamp a, '-infinity'::timestamptz b, 'infinity'::timestamptz c",
        )
        .await;
        for i in 0..3 {
            let plain = row
                .try_get_raw(i)
                .map(|v| {
                    use sqlx::{TypeInfo as _, ValueRef as _};
                    v.type_info().name() == "TIMESTAMP"
                })
                .unwrap();
            let sqlx_result = if plain {
                row.try_get::<Option<chrono::NaiveDateTime>, _>(i)
                    .map(|v| v.map(|n| n.and_utc()))
            } else {
                row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(i)
            };
            let ours = get_timestamp(&row, i, false);
            assert_eq!(ours.is_ok(), sqlx_result.is_ok(), "col {i}");
            if let (Ok(a), Ok(b)) = (ours, sqlx_result) {
                assert_eq!(a, b);
            }
        }
    }

    #[tokio::test]
    async fn text_matches_sqlx_including_non_utf8_client_encoding() {
        let Some(mut c) = conn().await else { return };
        let row = one(
            &mut c,
            "select 'héllo ✓'::text a, 'v'::varchar b, null::text c, ''::text d, 'x'::char(3) e, 5::int4 f",
        )
        .await;
        assert_eq!(get_string(&row, 0).unwrap().as_deref(), Some("héllo ✓"));
        assert_eq!(get_string(&row, 1).unwrap().as_deref(), Some("v"));
        assert_eq!(get_string(&row, 2).unwrap(), None);
        assert_eq!(get_string(&row, 3).unwrap().as_deref(), Some(""));
        assert_eq!(
            get_string(&row, 4).ok(),
            row.try_get::<Option<String>, _>(4).ok()
        );
        assert!(get_string(&row, 5).is_err());
        // The connection above is UTF8 (sqlx's startup packet). If a session changes its client encoding, bytes that
        // are not UTF-8 must come back as sqlx decodes them (an error), never as lossy text.
        sqlx::query("set client_encoding = 'LATIN1'")
            .execute(&mut c)
            .await
            .unwrap();
        let row = one(
            &mut c,
            "select convert_from('\\xe9'::bytea, 'LATIN1')::text a, 'abc'::text b",
        )
        .await;
        assert_eq!(
            get_string(&row, 0).ok(),
            row.try_get::<Option<String>, _>(0).ok()
        );
        assert_eq!(get_string(&row, 1).unwrap().as_deref(), Some("abc"));
    }

    #[tokio::test]
    async fn text_format_rows_still_decode() {
        let Some(mut c) = conn().await else { return };
        // `raw_sql` uses the simple protocol: every cell arrives as text, so `binary_cell` must decline.
        let rows =
            sqlx::raw_sql("select 12::int4 a, 'hi'::text b, '2024-01-02 03:04:05'::timestamptz c")
                .fetch_all(&mut c)
                .await
                .unwrap();
        let row = &rows[0];
        assert!(binary_cell(row, 0).is_none());
        // sqlx alone refuses an int4 as i64; the general path retries as i32 and widens.
        assert_eq!(get_i64(row, 0).unwrap(), Some(12));
        assert_eq!(
            get_string(row, 1).ok(),
            row.try_get::<Option<String>, _>(1).ok()
        );
        assert_eq!(
            get_timestamp(row, 2, false).ok(),
            row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(2)
                .ok()
        );
    }
}

#[cfg(test)]
mod reason_tests {
    #![allow(clippy::panic, reason = "test code")]
    use std::io::{Error as Io, ErrorKind};

    use super::*;

    #[test]
    fn a_cut_login_is_not_a_host_that_is_not_there() {
        let reason = |e: Io| match not_established(&PgConnectOptions::new(), sqlx::Error::Io(e)) {
            Error::ConnectionNotEstablished(failure) => failure.reason,
            other => panic!("{other:?}"),
        };
        for kind in [ErrorKind::ConnectionReset, ErrorKind::UnexpectedEof] {
            assert_eq!(reason(kind.into()), ConnectReason::Interrupted);
        }
        // What the resolver returns for a name it does not know.
        let unknown = Io::other("failed to lookup address information");
        assert_eq!(reason(unknown), ConnectReason::Unreachable);
        assert_eq!(
            reason(ErrorKind::ConnectionRefused.into()),
            ConnectReason::Refused
        );
    }
}
