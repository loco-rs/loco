//! SQLite through sqlx.

use std::str::FromStr;
use std::time::Duration;

use chrono::Timelike as _;
use sqlx::sqlite::{SqliteConnectOptions, SqliteRow};
use sqlx::Row as _;
use std::borrow::Cow;
use std::sync::Arc;

use super::{translate, JournalMode, PoolConfig, Row, RowInner, Synchronous};
use crate::ast::Statement;
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{Bind, Date, Decimal, NaiveDateTime, Time, Timestamp, Uuid};

const TIMESTAMP_FORMAT: &str = "%Y-%m-%d %H:%M:%S%.6f";
const DATE_FORMAT: &str = "%Y-%m-%d";

/// Whether the file a `sqlite:` URL names exists; an in-memory database always does.
pub(super) fn file_exists(url: &str) -> bool {
    if super::is_in_memory(url) {
        return true;
    }
    SqliteConnectOptions::from_str(url)
        .map(|o| o.get_filename().exists())
        .unwrap_or(false)
}

/// The pragmas SQLite defines (`PRAGMA pragma_list`); a name outside it is Rails' `Unknown SQLite
/// pragma` warning.
const KNOWN_PRAGMAS: &[&str] = &[
    "application_id",
    "auto_vacuum",
    "automatic_index",
    "busy_timeout",
    "cache_size",
    "cache_spill",
    "case_sensitive_like",
    "cell_size_check",
    "checkpoint_fullfsync",
    "collation_list",
    "compile_options",
    "count_changes",
    "data_version",
    "database_list",
    "default_cache_size",
    "defer_foreign_keys",
    "empty_result_callbacks",
    "encoding",
    "foreign_key_check",
    "foreign_key_list",
    "foreign_keys",
    "freelist_count",
    "full_column_names",
    "fullfsync",
    "function_list",
    "hard_heap_limit",
    "ignore_check_constraints",
    "incremental_vacuum",
    "index_info",
    "index_list",
    "index_xinfo",
    "integrity_check",
    "journal_mode",
    "journal_size_limit",
    "legacy_alter_table",
    "legacy_file_format",
    "lock_proxy_file",
    "locking_mode",
    "max_page_count",
    "mmap_size",
    "module_list",
    "optimize",
    "page_count",
    "page_size",
    "parser_trace",
    "pragma_list",
    "query_only",
    "quick_check",
    "read_uncommitted",
    "recursive_triggers",
    "reverse_unordered_selects",
    "schema_version",
    "secure_delete",
    "short_column_names",
    "shrink_memory",
    "soft_heap_limit",
    "stats",
    "synchronous",
    "table_info",
    "table_list",
    "table_xinfo",
    "temp_store",
    "temp_store_directory",
    "threads",
    "trusted_schema",
    "user_version",
    "vdbe_addoptrace",
    "vdbe_debug",
    "vdbe_listing",
    "vdbe_trace",
    "wal_autocheckpoint",
    "wal_checkpoint",
    "writable_schema",
];

/// The warning Rails prints (and carries on) for a pragma SQLite does not define.
#[must_use]
pub fn unknown_pragma_warning(name: &str) -> Option<String> {
    (!KNOWN_PRAGMAS.contains(&name.to_ascii_lowercase().as_str()))
        .then(|| format!("Unknown SQLite pragma: {name}"))
}

/// Rails' `SQLite3::Pragmas` setters refuse a value they cannot read: `unrecognized
/// journal_mode false`, `unrecognized synchronous false`, and a non-integer `mmap_size`,
/// `journal_size_limit` or `cache_size`. SQLite itself would take a boolean word (`false` is `0`)
/// or ignore the pragma, so the check is made here; other pragmas pass through.
fn check_pragma_value(name: &str, value: &str) -> Result<()> {
    let lower = value.to_ascii_lowercase();
    let bad = match name.to_ascii_lowercase().as_str() {
        "journal_mode" => (!matches!(
            lower.as_str(),
            "delete" | "truncate" | "persist" | "memory" | "wal" | "off"
        ))
        .then(|| format!("unrecognized journal_mode {value}")),
        "synchronous" => (!matches!(
            lower.as_str(),
            "off" | "normal" | "full" | "extra" | "0" | "1" | "2" | "3"
        ))
        .then(|| format!("unrecognized synchronous {value}")),
        "journal_size_limit" | "mmap_size" | "cache_size" => value
            .parse::<i64>()
            .is_err()
            .then(|| format!("pragma {name} takes an integer, not `{value}`")),
        _ => None,
    };
    bad.map_or(Ok(()), |message| Err(Error::Configuration(message)))
}

pub(super) async fn connect(config: &PoolConfig) -> Result<Handle> {
    let in_memory = super::is_in_memory(&config.url);
    let mut options = SqliteConnectOptions::from_str(&config.url)
        .map_err(|e| Error::Configuration(e.to_string()))?
        .foreign_keys(true)
        .statement_cache_capacity(config.statement_cache_capacity)
        .row_buffer_size(config.row_buffer_size);
    if let Some(timeout) = config.lock_timeout {
        options = options.busy_timeout(timeout);
    }
    if config.read_only {
        options = options.read_only(true);
    }
    if config.shared_cache {
        options = options.shared_cache(true);
    }
    if !in_memory {
        // Rails creates the missing parent directories of the database file.
        if let Some(parent) = options.get_filename().parent()
            && !parent.as_os_str().is_empty()
            && !config.read_only
        {
            std::fs::create_dir_all(parent).map_err(|e| Error::Configuration(e.to_string()))?;
        }
        options = options.create_if_missing(!config.read_only);
        // Rails 8's defaults for a file database (activerecord sqlite3_adapter.rb
        // DEFAULT_PRAGMAS); the explicit options and `pragmas` below override them.
        if !config.read_only {
            // Switching the journal mode writes the file, which a read-only open cannot do.
            options = options.pragma("journal_mode", JournalMode::Wal.as_str());
        }
        options = options
            .pragma("synchronous", Synchronous::Normal.as_str())
            .pragma("mmap_size", "134217728")
            .pragma("journal_size_limit", "67108864")
            .pragma("cache_size", "2000");
    }
    if let Some(mode) = config.journal_mode {
        options = options.pragma("journal_mode", mode.as_str());
    }
    if let Some(sync) = config.synchronous {
        options = options.pragma("synchronous", sync.as_str());
    }
    for (name, value) in &config.pragmas {
        let word = |t: &str| {
            !t.is_empty()
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '+'))
        };
        if !word(name) || !word(value) {
            return Err(Error::Configuration(format!(
                "invalid SQLite pragma `{name} = {value}`: use plain words"
            )));
        }
        check_pragma_value(name, value)?;
        if let Some(warning) = unknown_pragma_warning(name) {
            // Rails warns and connects without it.
            tracing::warn!("{warning}");
            continue;
        }
        options = options.pragma(name.clone(), value.clone());
    }
    let db_path = options.get_filename().to_path_buf();
    if config.strict_strings {
        // Strict strings are applied inside `sqlite3_open` by a process-wide auto-extension
        // that acts only on threads named with the marker. sqlx opens each connection on a
        // worker thread named by `thread_name`. No `lock_handle`: sqlx 0.9.1's can deadlock
        // (CORE.md, strict-strings hang).
        loco_orm_sqlite_ffi::install_strict_strings_hook().map_err(|code| {
            Error::Configuration(format!("sqlite3_auto_extension failed: {code}"))
        })?;
        options =
            options.thread_name(|id| format!("{}{id}", loco_orm_sqlite_ffi::STRICT_THREAD_PREFIX));
    }
    let configure = config.configure_connection.clone();
    let connect: super::slots::Connector<sqlx::SqliteConnection> = {
        let options = options.clone();
        std::sync::Arc::new(move || {
            let options = options.clone();
            let configure = configure.clone();
            Box::pin(async move {
                use sqlx::Connection as _;
                let conn = sqlx::SqliteConnection::connect_with(&options)
                    .await
                    .map_err(|e| translate(e, Dialect::Sqlite))?;
                if let Some(hook) = &configure {
                    (hook.0)().await?;
                }
                Ok(conn)
            })
        })
    };
    // Every connection to `:memory:` is its own database: keep exactly one and never retire it.
    let settings = if in_memory {
        super::slots::Settings {
            max: Some(1),
            min: 1,
            checkout_timeout: config.acquire_timeout,
            idle_timeout: None,
            max_age: None,
            keepalive: None,
            max_jitter: 0.0,
            always_verify: config.test_before_acquire,
            automatic_reconnect: true,
        }
    } else {
        super::slots::Settings {
            max: (!config.unlimited).then_some(config.max_connections as usize),
            min: config.min_connections as usize,
            checkout_timeout: config.acquire_timeout,
            idle_timeout: config.idle_timeout,
            max_age: config.max_lifetime,
            keepalive: config.keepalive,
            max_jitter: config.max_age_jitter,
            always_verify: config.test_before_acquire,
            automatic_reconnect: true,
        }
    };
    let pool = super::slots::SlotPool::new(settings, connect, super::slots::monotonic());
    let started = std::time::Instant::now();
    // The first connection opens now, so a bad URL or an unreadable file fails here.
    // A pool of size zero has nothing to open.
    if config.max_connections > 0 {
        match pool
            .checkout_within(config.acquire_timeout.max(Duration::from_secs(5)))
            .await
        {
            Ok(mut first) => {
                if config.lazy && !in_memory {
                    first.discard();
                }
            }
            Err(e) => {
                return Err(super::with_wait(
                    e,
                    config.acquire_timeout,
                    started.elapsed(),
                ));
            }
        }
    }
    if config.lazy {
        pool.set_activated(false);
    } else {
        // The pool is wanted now: it makes `min_connections` slots (Rails `prepopulate`).
        pool.set_activated(true);
        pool.prepopulate().await.ok();
    }
    // Rails' `Reaper`: every `reaping_frequency` (unset: the least of 20 s, `idle_timeout`, `max_age`, `keepalive`;
    // `nil`: none).
    let every = match config.reaping {
        Some(every) => every,
        None => Some(
            [
                Some(Duration::from_secs(20)),
                config.idle_timeout,
                config.max_lifetime,
                config.keepalive,
            ]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(Duration::from_secs(20)),
        ),
    };
    if let Some(every) = every {
        pool.start_reaper(every);
    }
    // The first checkout above created the file: read connections can open it now.
    let readers = ReadPool::for_config(config, &db_path, false);
    let writers = ReadPool::for_config(config, &db_path, true);
    Ok(Handle {
        slots: pool,
        readers,
        writers,
    })
}

type Query = sqlx::query::Query<'static, sqlx::Sqlite, <sqlx::Sqlite as sqlx::Database>::Arguments>;

/// A trailing `LIMIT ?` / `LIMIT ? OFFSET ?` with integer binds, written into the text.
///
/// SQLite reads a bound `LIMIT` while planning and so marks the statement for re-preparation
/// on every rebind: each execution then parses and plans the statement again, which costs
/// more than a point read itself. The integers are the statement's own and are written in
/// decimal, so the text differs only by value: statements with the same limit share one
/// cached prepared statement.
fn inline_limit(statement: &mut Statement) -> Option<String> {
    let (text, keep) = inline_limit_view(statement)?;
    statement.binds.truncate(keep);
    Some(text)
}

/// [`inline_limit`] without changing the statement: the rewritten text and how many binds stay.
fn inline_limit_view(statement: &Statement) -> Option<(String, usize)> {
    const LIMIT: &str = " LIMIT ?";
    const BOTH: &str = " LIMIT ? OFFSET ?";
    let sql = statement.sql.as_str();
    let (head, count) = if let Some(head) = sql.strip_suffix(BOTH) {
        (head, 2)
    } else {
        let head = sql.strip_suffix(LIMIT)?;
        (head, 1)
    };
    let at = statement.binds.len().checked_sub(count)?;
    // At most two integers: read without a vector.
    let int = |b: &Bind| match b {
        Bind::I64(v) => Some(*v),
        _ => None,
    };
    let limit = int(&statement.binds[at])?;
    let offset = match count {
        2 => Some(int(&statement.binds[at + 1])?),
        _ => None,
    };
    // The placeholders left in the head must be exactly the binds left.
    if head.bytes().filter(|&c| c == b'?').count() != at {
        return None;
    }
    use std::fmt::Write as _;
    let mut text = String::with_capacity(sql.len() + 24);
    text.push_str(head);
    // reason: writing to a `String` cannot fail.
    let _ = write!(text, " LIMIT {limit}");
    if let Some(offset) = offset {
        let _ = write!(text, " OFFSET {offset}");
    }
    Some((text, at))
}

/// [`inline_limit_view`] with its text kept: a statement sent again with the same text and limit
/// (the shared text of a cached shape) reuses the rewritten text instead of building it.
fn inline_limit_shared(memo: &LimitMemo, statement: &Statement) -> Option<(Arc<str>, usize)> {
    let sql = statement.sql.as_str();
    let tail = |at: usize| match statement.binds.get(at) {
        Some(Bind::I64(v)) => Some(*v),
        _ => None,
    };
    let n = statement.binds.len();
    let (limit, offset) = if sql.ends_with(" OFFSET ?") {
        (n.checked_sub(2).and_then(tail), tail(n.wrapping_sub(1)))
    } else {
        (n.checked_sub(1).and_then(tail), None)
    };
    let found = memo.lock().ok().and_then(|memo| {
        memo.iter().find_map(|(text, l, o, out)| {
            (std::ptr::eq(text.as_str().as_ptr(), sql.as_ptr())
                && text.as_str().len() == sql.len()
                && *l == limit
                && *o == offset)
                .then(|| out.clone())
        })
    });
    if let Some(out) = found {
        return out;
    }
    let out = inline_limit_view(statement).map(|(text, keep)| (Arc::<str>::from(text), keep));
    if let Ok(mut memo) = memo.lock() {
        if memo.len() >= 32 {
            memo.clear();
        }
        memo.push((statement.sql.clone(), limit, offset, out.clone()));
    }
    out
}

/// Rewritten limit texts kept by a pool: the statement text (by address) and its limit and
/// offset, then the text with them written in and how many binds it keeps.
type LimitMemo = std::sync::Mutex<
    Vec<(
        crate::ast::SqlText,
        Option<i64>,
        Option<i64>,
        Option<(Arc<str>, usize)>,
    )>,
>;

/// Set once any statement touches connection-local state (TEMP objects, ATTACH/DETACH). A read
/// connection of its own cannot see that state, so from then on every read stays on sqlx. It is
/// process-wide and never cleared: the cheap, conservative choice.
static SESSION_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn note_session_state(sql: &str) {
    if SESSION_STATE.load(std::sync::atomic::Ordering::Relaxed) || super::is_read(sql) {
        return;
    }
    let lower = sql.to_ascii_lowercase();
    if ["temp", "attach", "detach"]
        .iter()
        .any(|k| lower.contains(k))
    {
        SESSION_STATE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

fn prepare(mut statement: Statement) -> Result<Query> {
    note_session_state(statement.sql.as_str());
    let text = match inline_limit(&mut statement) {
        Some(text) => std::sync::Arc::<str>::from(text),
        None => statement.sql.shared(),
    };
    let cached = super::keeps_prepared(&text, !statement.binds.is_empty());
    let mut query: Query = sqlx::query(sqlx::AssertSqlSafe(text)).persistent(cached);
    for bind in statement.binds {
        query = match bind {
            Bind::Null(_) => query.bind(None::<i64>),
            Bind::Bool(v) => query.bind(v),
            Bind::I16(v) => query.bind(i64::from(v)),
            Bind::I32(v) => query.bind(i64::from(v)),
            Bind::I64(v) => query.bind(v),
            Bind::F32(v) => query.bind(f64::from(v)),
            Bind::F64(v) => query.bind(v),
            Bind::Text(v) => query.bind(v),
            Bind::Bytes(v) => query.bind(v),
            Bind::Timestamp(v) => query.bind(format_naive(&v.naive_utc())),
            Bind::NaiveDateTime(v) => query.bind(format_naive(&v)),
            Bind::Date(v) => query.bind(v.format(DATE_FORMAT).to_string()),
            // Rails stores a time of day as a datetime on 2000-01-01, with the fraction only when
            // the microseconds are not zero (`quoted_time`, `quoted_date`).
            Bind::Time(v) => query.bind(if v.nanosecond() / 1000 > 0 {
                format!("2000-01-01 {}", v.format("%H:%M:%S%.6f"))
            } else {
                format!("2000-01-01 {}", v.format("%H:%M:%S"))
            }),
            Bind::Uuid(v) => query.bind(v.hyphenated().to_string()),
            // A whole decimal is an integer (Rails binds an Integer `BigDecimal` as one: `2**62` reads back exact).
            Bind::Decimal(v) => match (
                v.fract().is_zero().then(|| i64::try_from(v).ok()).flatten(),
                decimal_as_real(&v),
            ) {
                (Some(whole), _) => query.bind(whole),
                (None, Some(real)) => query.bind(real),
                (None, None) => query.bind(v.to_string()),
            },
            Bind::Numeric(v) => query.bind(v),
            Bind::Json(v) => query.bind(v.to_string()),
            Bind::Enum(_, label) => query.bind(label),
            Bind::Array(..) => return Err(NO_ARRAYS),
            Bind::Pg(kind, _) => {
                return Err(Error::Unsupported {
                    feature: kind.feature(),
                    dialect: Dialect::Sqlite,
                })
            }
            Bind::Unencodable(message) => return Err(Error::Configuration(message)),
            Bind::Held(held) => return Err(Error::Configuration(held.message().to_owned())),
            Bind::Row(_) => {
                return Err(Error::Configuration(
                    "a row value reached the driver unflattened".to_owned(),
                ))
            }
        };
    }
    Ok(query)
}

pub(super) async fn fetch<'c, X>(executor: X, statement: Statement) -> Result<Vec<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let read = super::is_read(&statement.sql);
    let local = statement.local;
    let sql = statement.sql.shared();
    let query = prepare(statement)?;
    let rows = query
        .fetch_all(executor)
        .await
        .map_err(|e| super::attach(super::translate_for(e, Dialect::Sqlite, read), &sql))?;
    Ok(rows
        .into_iter()
        .map(|row| Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local))
        .collect())
}

/// Run a read and hand its rows over one at a time (D927): the receiver sets the pace, the
/// connection stays with this task until the cursor is drained or dropped.
pub(super) async fn stream_into<'c, X>(
    executor: X,
    statement: Statement,
    out: tokio::sync::mpsc::Sender<Result<Row>>,
) where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let read = super::is_read(&statement.sql);
    let local = statement.local;
    let sql = statement.sql.shared();
    let query = match prepare(statement) {
        Ok(query) => query,
        Err(error) => {
            out.send(Err(error)).await.ok();
            return;
        }
    };
    let mut rows = query.fetch(executor);
    loop {
        let next = std::future::poll_fn(|cx| rows.as_mut().poll_next(cx)).await;
        let item = match next {
            None => return,
            Some(Ok(row)) => Ok(Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local)),
            Some(Err(e)) => Err(super::attach(
                super::translate_for(e, Dialect::Sqlite, read),
                &sql,
            )),
        };
        let failed = item.is_err();
        if out.send(item).await.is_err() || failed {
            return;
        }
    }
}

/// The first row only (`fetch_optional`): a statement that returns at most one row does not
/// wait for the driver's end-of-results message.
pub(super) async fn fetch_first<'c, X>(executor: X, statement: Statement) -> Result<Option<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let read = super::is_read(&statement.sql);
    let local = statement.local;
    let sql = statement.sql.shared();
    let query = prepare(statement)?;
    let row = query
        .fetch_optional(executor)
        .await
        .map_err(|e| super::attach(super::translate_for(e, Dialect::Sqlite, read), &sql))?;
    Ok(row.map(|row| Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local)))
}

pub(super) async fn execute<'c, X>(executor: X, statement: Statement) -> Result<u64>
where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let sql = statement.sql.shared();
    let query = prepare(statement)?;
    let done = query
        .execute(executor)
        .await
        .map_err(|e| super::attach(translate(e, Dialect::Sqlite), &sql))?;
    Ok(done.rows_affected())
}

fn fail(index: usize, error: impl std::fmt::Display) -> Error {
    Error::decode(index, error.to_string())
}

fn text(row: &SRow, index: usize) -> Result<Option<String>> {
    Ok(row.str_at(index)?.map(Cow::into_owned))
}

pub(super) fn get_i64(row: &SRow, index: usize) -> Result<Option<i64>> {
    row.i64_at(index)
}

/// The value of a key column as a [`Bind`], by the storage class it holds (`disable_joins`,
/// D231: the links of a chain are read without a model for the table).
pub(super) fn get_key(row: &SRow, index: usize) -> Result<Option<Bind>> {
    let Some(name) = row.kind_at(index)? else {
        return Ok(None);
    };
    Ok(Some(match &*name {
        "TEXT" => Bind::Text(
            get_string(row, index)?.ok_or_else(|| fail(index, "a key column read as NULL"))?,
        ),
        "REAL" | "FLOAT" | "DOUBLE" => {
            Bind::F64(get_f64(row, index)?.ok_or_else(|| fail(index, "a key column read as NULL"))?)
        }
        "BLOB" => Bind::Bytes(
            get_bytes(row, index)?.ok_or_else(|| fail(index, "a key column read as NULL"))?,
        ),
        _ => {
            Bind::I64(get_i64(row, index)?.ok_or_else(|| fail(index, "a key column read as NULL"))?)
        }
    }))
}

pub(super) fn get_bool(row: &SRow, index: usize) -> Result<Option<bool>> {
    Ok(get_i64(row, index)?.map(|v| v != 0))
}

pub(super) fn get_i16(row: &SRow, index: usize) -> Result<Option<i16>> {
    match get_i64(row, index)? {
        None => Ok(None),
        Some(v) => i16::try_from(v)
            .map(Some)
            .map_err(|_| fail(index, format!("{v} does not fit i16"))),
    }
}

pub(super) fn get_i32(row: &SRow, index: usize) -> Result<Option<i32>> {
    match get_i64(row, index)? {
        None => Ok(None),
        Some(v) => i32::try_from(v)
            .map(Some)
            .map_err(|_| fail(index, format!("{v} does not fit i32"))),
    }
}

pub(super) fn get_f64(row: &SRow, index: usize) -> Result<Option<f64>> {
    row.f64_at(index)
}

// SQLite stores every REAL as f64; an f32 column narrows back to what was written.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn get_f32(row: &SRow, index: usize) -> Result<Option<f32>> {
    Ok(get_f64(row, index)?.map(|v| v as f32))
}

pub(super) fn get_string(row: &SRow, index: usize) -> Result<Option<String>> {
    text(row, index)
}

pub(super) fn get_bytes(row: &SRow, index: usize) -> Result<Option<Vec<u8>>> {
    row.bytes_at(index)
}

/// `YYYY-MM-DD HH:MM:SS.ffffff`, byte-identical to chrono's `TIMESTAMP_FORMAT` and without its
/// per-call format-string parse (~4.3 M instructions per 1000-row insert). Anything outside the
/// plain shape (year outside 0..=9999, leap-second nanos) goes through chrono so the output
/// never differs.
fn format_naive(v: &NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};
    let (year, nanos) = (v.year(), v.nanosecond());
    if !(0..=9999).contains(&year) || nanos >= 1_000_000_000 {
        return v.format(TIMESTAMP_FORMAT).to_string();
    }
    let mut out = [b'0'; 26];
    let mut put = |at: usize, width: usize, mut n: u32| {
        for i in (0..width).rev() {
            out[at + i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    };
    put(0, 4, year as u32);
    put(5, 2, v.month());
    put(8, 2, v.day());
    put(11, 2, v.hour());
    put(14, 2, v.minute());
    put(17, 2, v.second());
    put(20, 6, nanos / 1000);
    out[4] = b'-';
    out[7] = b'-';
    out[10] = b' ';
    out[13] = b':';
    out[16] = b':';
    out[19] = b'.';
    // Every byte is ASCII: one bulk copy, not a push per char.
    std::str::from_utf8(&out)
        .map(str::to_owned)
        .unwrap_or_default()
}

/// The text of a cell, borrowed from the row (no allocation).
fn text_ref(row: &SRow, index: usize) -> Result<Option<Cow<'_, str>>> {
    row.str_at(index)
}

/// Fixed-offset parser for `YYYY-MM-DD[ T]HH:MM:SS[.f{1,9}]` with nothing trailing: the shape
/// SQLite stores. chrono's strftime parser re-reads its format string for every cell, which was
/// ~25% of the instructions of a 100-row read. `None` means "not this shape": the caller falls
/// back to the general parsers, so the set of accepted inputs does not change.
fn parse_naive_fast(value: &str) -> Option<NaiveDateTime> {
    const ZEROS: u64 = u64::from_le_bytes(*b"00000000");
    /// Bytes 0..8 (`YYYY-MM-`) and 8..16 (`DD HH:MM`) as eight lanes: digit lanes become
    /// 0..=9, separator lanes must equal `sep` exactly (`None` otherwise).
    #[inline(always)]
    fn lanes(word: [u8; 8], digits: u64, sep: u64) -> Option<u64> {
        let w = u64::from_le_bytes(word);
        let d = (w ^ ZEROS) & digits;
        // Each digit lane is 0x30..=0x39: high nibble 3 (now 0), low nibble at most 9.
        let ok = (w & !digits) == sep
            && d & 0xF0F0_F0F0_F0F0_F0F0 == 0
            && (d + 0x0606_0606_0606_0606) & 0x1010_1010_1010_1010 & digits == 0;
        ok.then_some(d)
    }
    /// Lane `i` of the result is the two-digit number in lanes `i` and `i + 1` (lanes hold
    /// 0..=9, so `*10` stays inside a lane and the sum is at most 99).
    #[inline(always)]
    fn pairs(d: u64) -> u64 {
        d.wrapping_mul(10).wrapping_add(d >> 8)
    }
    #[inline(always)]
    fn lane(v: u64, i: u32) -> u32 {
        ((v >> (8 * i)) & 0xFF) as u32
    }
    let b = value.as_bytes();
    let (head, frac) = b.split_first_chunk::<19>()?;
    let (a, rest) = head.split_first_chunk::<8>()?;
    let (c, tail) = rest.split_first_chunk::<8>()?;
    // `YYYY-MM-`: digits in lanes 0-3, 5, 6; `-` in lanes 4 and 7.
    let a = pairs(lanes(*a, 0x00FF_FF00_FFFF_FFFF, 0x2D00_002D_0000_0000)?);
    // `DD HH:MM` or `DDTHH:MM`: digits in lanes 0, 1, 3, 4, 6, 7; `:` in lane 5.
    let c = pairs(
        lanes(*c, 0xFFFF_00FF_FF00_FFFF, 0x0000_3A00_0020_0000)
            .or_else(|| lanes(*c, 0xFFFF_00FF_FF00_FFFF, 0x0000_3A00_0054_0000))?,
    );
    // `:SS`.
    let (s1, s2) = (tail[1].wrapping_sub(b'0'), tail[2].wrapping_sub(b'0'));
    if tail[0] != b':' || s1 > 5 || s2 > 9 {
        return None;
    }
    let sec = u32::from(s1) * 10 + u32::from(s2);
    let nanos = match frac {
        [] => 0,
        // `.` then 1..=9 digits, nothing else.
        [b'.', digits @ ..] if (1..=9).contains(&digits.len()) => {
            let mut acc = 0u32;
            for &c in digits {
                let d = c.wrapping_sub(b'0');
                if d > 9 {
                    return None;
                }
                acc = acc * 10 + u32::from(d);
            }
            acc * [
                1,
                10,
                100,
                1_000,
                10_000,
                100_000,
                1_000_000,
                10_000_000,
                100_000_000,
            ][9 - digits.len()]
        }
        _ => return None,
    };
    let year = lane(a, 0) * 100 + lane(a, 2);
    chrono::NaiveDate::from_ymd_opt(year.cast_signed(), lane(a, 5), lane(c, 0))?.and_hms_nano_opt(
        lane(c, 3),
        lane(c, 6),
        sec,
        nanos,
    )
}

fn parse_naive(index: usize, value: &str) -> Result<NaiveDateTime> {
    if let Some(fast) = parse_naive_fast(value) {
        return Ok(fast);
    }
    NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f"))
        // Rails writes a Date given to a datetime column as the bare date: midnight.
        .or_else(|_| {
            chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .ok_or(())
        })
        .map_err(|()| fail(index, format!("`{value}` is not a timestamp")))
}

pub(super) fn get_timestamp(row: &SRow, index: usize, local: bool) -> Result<Option<Timestamp>> {
    match text_ref(row, index)? {
        None => Ok(None),
        Some(value) => {
            let value = &*value;
            // Zone-less text is never valid RFC 3339, so trying the fast shape first is safe.
            let naive = if let Some(fast) = parse_naive_fast(value) {
                fast
            } else if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(value) {
                return Ok(Some(parsed.with_timezone(&chrono::Utc)));
            } else {
                parse_naive(index, value)?
            };
            Ok(Some(if local {
                super::local_instant(naive)
            } else {
                naive.and_utc()
            }))
        }
    }
}

pub(super) fn get_naive_datetime(row: &SRow, index: usize) -> Result<Option<NaiveDateTime>> {
    match text_ref(row, index)? {
        None => Ok(None),
        Some(value) => Ok(Some(parse_naive(index, &value)?)),
    }
}

pub(super) fn get_date(row: &SRow, index: usize) -> Result<Option<Date>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => Date::parse_from_str(&value, DATE_FORMAT)
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a date: {e}"))),
    }
}

/// SQLite has no array type (SPEC §13).
const NO_ARRAYS: Error = Error::Unsupported {
    feature: "array columns",
    dialect: Dialect::Sqlite,
};

pub(super) const fn get_array_nullable(
    _row: &SRow,
    _index: usize,
    _element: crate::types::Element,
) -> Result<Option<Vec<Option<Bind>>>> {
    Err(NO_ARRAYS)
}

macro_rules! no_arrays {
    ($($name:ident -> $t:ty;)+) => {
        $(
            pub(super) const fn $name(_row: &SRow, _index: usize) -> Result<Option<$t>> {
                Err(NO_ARRAYS)
            }
        )+
    };
}

no_arrays! {
    get_array_bool -> Vec<bool>;
    get_array_i16 -> Vec<i16>;
    get_array_i32 -> Vec<i32>;
    get_array_i64 -> Vec<i64>;
    get_array_f64 -> Vec<f64>;
    get_array_string -> Vec<String>;
    get_array_uuid -> Vec<Uuid>;
    get_array_naive_datetime -> Vec<NaiveDateTime>;
    get_array_timestamp -> Vec<Timestamp>;
    get_array_decimal -> Vec<Decimal>;
    get_array_json -> Vec<serde_json::Value>;
    get_array_opt_bool -> Vec<Option<bool>>;
    get_array_opt_i16 -> Vec<Option<i16>>;
    get_array_opt_i32 -> Vec<Option<i32>>;
    get_array_opt_i64 -> Vec<Option<i64>>;
    get_array_opt_f64 -> Vec<Option<f64>>;
    get_array_opt_string -> Vec<Option<String>>;
    get_array_opt_uuid -> Vec<Option<Uuid>>;
    get_array_opt_naive_datetime -> Vec<Option<NaiveDateTime>>;
    get_array_opt_timestamp -> Vec<Option<Timestamp>>;
    get_array_opt_decimal -> Vec<Option<Decimal>>;
    get_array_opt_json -> Vec<Option<serde_json::Value>>;
}

pub(super) const fn get_array_dims(
    _row: &SRow,
    _index: usize,
) -> Result<Option<(Vec<usize>, Vec<Option<Vec<u8>>>)>> {
    Err(NO_ARRAYS)
}

pub(super) fn get_time(row: &SRow, index: usize) -> Result<Option<Time>> {
    match text(row, index)? {
        None => Ok(None),
        // A bare `HH:MM:SS[.f]` (older rows, hand-written data) or Rails' `2000-01-01 HH:MM:SS.ffffff`.
        Some(value) => Time::parse_from_str(&value, "%H:%M:%S%.f")
            .or_else(|_| {
                NaiveDateTime::parse_from_str(&value, "%Y-%m-%d %H:%M:%S%.f").map(|d| d.time())
            })
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a time: {e}"))),
    }
}

pub(super) fn get_uuid(row: &SRow, index: usize) -> Result<Option<Uuid>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => Uuid::parse_str(&value)
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a UUID: {e}"))),
    }
}

/// A decimal SQLite compares correctly against a numeric expression such as `SUM(..)`: bound as
/// a number when the float reads back as the same decimal, else as text (a text bind is only
/// coerced by a column's affinity, never against an aggregate).
pub(super) fn decimal_as_real(v: &Decimal) -> Option<f64> {
    use std::str::FromStr;
    let f = f64::try_from(*v).ok()?;
    let back = Decimal::from_str(&format!("{f}")).ok()?;
    (back == *v).then_some(f)
}

/// The shortest scientific text of `f`, cut to 16 significant digits (no rounding).
fn truncate_16_digits(f: f64) -> Option<String> {
    let text = format!("{f:e}");
    let (mantissa, exp) = text.split_once('e')?;
    let (sign, digits) = mantissa
        .strip_prefix('-')
        .map_or(("", mantissa), |m| ("-", m));
    let mut kept = 0;
    let mut out = String::new();
    for c in digits.chars() {
        if c.is_ascii_digit() {
            if kept == 16 {
                continue;
            }
            kept += 1;
        }
        out.push(c);
    }
    Some(format!("{sign}{out}e{exp}"))
}

pub(super) fn get_decimal(row: &SRow, index: usize) -> Result<Option<Decimal>> {
    // A `decimal` SQLite keeps as a float (`REAL`) reads as the float's shortest decimal form
    // (Rails: `2.718281828459045`), not the 17 digits the text conversion of the double gives.
    {
        let real = row
            .kind_at(index)?
            .is_some_and(|k| k.eq_ignore_ascii_case("REAL"));
        if real && let Some(f) = get_f64(row, index)? {
            // Ruby's `Float#to_d` keeps 16 significant digits (`Float::DIG + 1`), truncating:
            // a double whose shortest text has 17 (`AVG` of big integers) loses the last one.
            if let Some(cut) = truncate_16_digits(f)
                && let Ok(d) = Decimal::from_scientific(&cut)
            {
                return Ok(Some(d.normalize()));
            }
            return Decimal::from_str(&format!("{f}"))
                .or_else(|_| Decimal::from_scientific(&format!("{f:e}")))
                .map(Some)
                .map_err(|e| fail(index, format!("`{f}` is not a decimal: {e}")));
        }
    }
    match text(row, index)? {
        None => Ok(None),
        Some(value) => Decimal::from_str(&value)
            .or_else(|_| Decimal::from_scientific(&value))
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a decimal: {e}"))),
    }
}

pub(super) fn get_raw(_row: &SRow, _index: usize) -> Result<Option<Vec<u8>>> {
    Err(Error::Unsupported {
        feature: "PostgreSQL value types",
        dialect: Dialect::Sqlite,
    })
}

pub(super) fn get_json(row: &SRow, index: usize) -> Result<Option<serde_json::Value>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => serde_json::from_str(&value)
            .map(Some)
            .map_err(|e| fail(index, format!("stored text is not JSON: {e}"))),
    }
}

#[cfg(test)]
mod fast_timestamp_tests {
    use super::parse_naive_fast;
    use chrono::Timelike as _;

    #[test]
    fn fractional_one_to_nine_digits() {
        for n in 1..=9usize {
            let value = format!("2024-03-05 06:07:08.{}", "123456789".get(..n).unwrap());
            let parsed = parse_naive_fast(&value).unwrap_or_else(|| panic!("{value}"));
            let expect = 123_456_789u32 / 10u32.pow(9 - n as u32) * 10u32.pow(9 - n as u32);
            assert_eq!(parsed.nanosecond(), expect, "{value}");
        }
    }

    #[test]
    fn both_separators_and_no_fraction() {
        let a = parse_naive_fast("2024-03-05 06:07:08").unwrap();
        let b = parse_naive_fast("2024-03-05T06:07:08").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.to_string(), "2024-03-05 06:07:08");
    }

    #[test]
    fn agrees_with_chrono() {
        for v in [
            "2024-03-05 06:07:08.5",
            "1999-12-31T23:59:59.999999999",
            "0001-01-01 00:00:00",
        ] {
            let slow = chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%d %H:%M:%S%.f")
                .or_else(|_| chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M:%S%.f"))
                .unwrap();
            assert_eq!(parse_naive_fast(v), Some(slow), "{v}");
        }
    }

    /// Every single-byte change of a valid value: whatever the fast path accepts, chrono reads
    /// the same way, and a digit swapped for a digit is accepted exactly when chrono accepts it.
    #[test]
    fn single_byte_changes_agree_with_chrono() {
        let base = *b"2024-03-05 06:07:08.123456";
        for at in 0..base.len() {
            for byte in 0..0x80u8 {
                let mut v = base;
                v[at] = byte;
                let v = std::str::from_utf8(&v).unwrap();
                let slow = chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%d %H:%M:%S%.f")
                    .or_else(|_| chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M:%S%.f"))
                    .ok();
                let fast = parse_naive_fast(v);
                if fast.is_some() || (base[at].is_ascii_digit() && byte.is_ascii_digit()) {
                    assert_eq!(fast, slow, "{v:?}");
                }
            }
        }
    }

    #[test]
    fn rejects_so_the_caller_falls_back() {
        for v in [
            "2024-03-05 06:07:08Z",
            "2024-03-05 06:07:08+02:00",
            "2024-03-05T06:07:08.123Z",
            "2024-03-05 06:07:08 ",
            "2024-03-05 06:07:08.",
            "2024-03-05 06:07:08.1234567890",
            "2024-03-05 06:07:60",
            "2024-02-30 06:07:08",
            "2024-13-05 06:07:08",
            "2024-03-05 24:07:08",
            "2024-03-05 06:60:08",
            "2024-03-05",
            "2024/03/05 06:07:08",
            "2024-03-05_06:07:08",
            "20x4-03-05 06:07:08",
            "+024-03-05 06:07:08",
            "",
        ] {
            assert_eq!(parse_naive_fast(v), None, "{v:?}");
        }
    }

    #[test]
    fn format_naive_matches_chrono() {
        use chrono::NaiveDate;
        let mut cases = Vec::new();
        for (y, m, d) in [
            (1, 1, 1),
            (99, 2, 28),
            (999, 12, 31),
            (1000, 6, 15),
            (1970, 1, 1),
            (2024, 2, 29),
            (9999, 12, 31),
            (0, 1, 1),
            (-1, 1, 1),
            (-4712, 1, 1),
            (10000, 1, 1),
            (262_000, 1, 1),
        ] {
            for (h, mi, s, n) in [
                (0, 0, 0, 0),
                (23, 59, 59, 999_999_999),
                (12, 34, 56, 1_000),
                (1, 2, 3, 999),
                (1, 2, 3, 123_456_789),
                (23, 59, 59, 1_000_000_000),
                (23, 59, 59, 1_999_999_999),
                (7, 8, 9, 100_000_000),
            ] {
                if let Some(v) =
                    NaiveDate::from_ymd_opt(y, m, d).and_then(|x| x.and_hms_nano_opt(h, mi, s, n))
                {
                    cases.push(v);
                }
            }
        }
        assert!(cases.len() > 50);
        for v in cases {
            assert_eq!(
                super::format_naive(&v),
                v.format(super::TIMESTAMP_FORMAT).to_string(),
                "{v:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Own-connection reads (P1 spike, D-proposal in perf-hunt/BENCH.md).
//
// A multi-row read outside a transaction, on a file database in WAL mode, runs on a read-only
// connection of our own (`loco_orm_sqlite_ffi::direct::ReadConn`) on the calling thread instead
// of the sqlx worker thread: no channel message per row, no `sqlite3_value_dup` per cell, and
// a prepared-statement cache of its own. Everything else (transactions, pinned connections,
// `:memory:`, writes, errors) stays on sqlx.
// ---------------------------------------------------------------------------------------------

use loco_orm_sqlite_ffi::direct::{CellRef, Param, ReadConn, Rows, SEEN_CONNECTION, SEEN_SESSION};

/// A SQLite row: decoded by sqlx, or copied out by a [`ReadConn`].
pub(crate) enum SRow {
    Sqlx(SqliteRow),
    Direct(DirectRow),
}

/// One row of a [`Rows`] result: the result is shared by its rows.
pub(crate) struct DirectRow {
    rows: Arc<Rows>,
    at: usize,
}

impl DirectRow {
    fn cell(&self, index: usize) -> Result<CellRef<'_>> {
        let width = self.rows.width();
        if index >= width {
            return Err(fail(
                index,
                format!("column index {index} out of bounds (len {width})"),
            ));
        }
        Ok(self.rows.get(self.at * width + index))
    }
}

/// SQLite's integer prefix of a text (`sqlite3Atoi64`): blanks, a sign, digits; 0 when none.
fn atoi_prefix(text: &[u8]) -> i64 {
    let mut it = text
        .iter()
        .copied()
        .skip_while(u8::is_ascii_whitespace)
        .peekable();
    let negative = match it.peek() {
        Some(b'-') => {
            it.next();
            true
        }
        Some(b'+') => {
            it.next();
            false
        }
        _ => false,
    };
    let mut acc: i128 = 0;
    for c in it.take_while(u8::is_ascii_digit) {
        acc = (acc * 10 + i128::from(c - b'0')).min(i128::from(i64::MAX) + 1);
    }
    let v = if negative { -acc } else { acc };
    i64::try_from(v).unwrap_or(if negative { i64::MIN } else { i64::MAX })
}

/// SQLite's real prefix of a text (`sqlite3AtoF`): blanks, then the longest numeric prefix; 0.0 when none.
fn atof_prefix(text: &[u8]) -> f64 {
    let t = text.trim_ascii_start();
    let mut end = 0;
    let digits = |from: usize| t[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    if matches!(t.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let int = digits(end);
    end += int;
    let mut frac = 0;
    if t.get(end) == Some(&b'.') {
        frac = digits(end + 1);
        end += 1 + frac;
    }
    if int + frac == 0 {
        return 0.0;
    }
    if matches!(t.get(end), Some(b'e' | b'E')) {
        let mut e = end + 1;
        if matches!(t.get(e), Some(b'+' | b'-')) {
            e += 1;
        }
        let ed = digits(e);
        if ed > 0 {
            end = e + ed;
        }
    }
    std::str::from_utf8(&t[..end])
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0)
}

impl SRow {
    pub(crate) fn len(&self) -> usize {
        use sqlx::Row as _;
        match self {
            Self::Sqlx(row) => row.len(),
            Self::Direct(row) => row.rows.width(),
        }
    }

    pub(crate) fn is_null(&self, index: usize) -> Result<bool> {
        use sqlx::{Row as _, ValueRef as _};
        match self {
            Self::Sqlx(row) => row
                .try_get_raw(index)
                .map(|v| v.is_null())
                .map_err(|e| fail(index, e)),
            Self::Direct(row) => Ok(matches!(row.cell(index)?, CellRef::Null)),
        }
    }

    pub(crate) fn column_names(&self) -> Vec<String> {
        use sqlx::{Column as _, Row as _};
        match self {
            Self::Sqlx(row) => row.columns().iter().map(|c| c.name().to_owned()).collect(),
            Self::Direct(row) => row.rows.names.iter().map(|n| n.to_string()).collect(),
        }
    }

    pub(crate) fn column_type_names(&self) -> Vec<String> {
        use sqlx::{Column as _, Row as _, TypeInfo as _};
        match self {
            Self::Sqlx(row) => row
                .columns()
                .iter()
                .map(|c| c.type_info().name().to_owned())
                .collect(),
            // sqlx names a column by its declared type, upper-cased (`INTEGER`, `DATETIME`);
            // an expression has none and sqlx says `NULL`.
            Self::Direct(row) => row
                .rows
                .decl
                .iter()
                .map(|d| {
                    if d.is_empty() {
                        "NULL".to_owned()
                    } else {
                        d.to_ascii_uppercase()
                    }
                })
                .collect(),
        }
    }

    /// The storage class of a non-NULL cell (`INTEGER`, `REAL`, `TEXT`, `BLOB`); `None` for NULL.
    fn kind_at(&self, index: usize) -> Result<Option<Cow<'static, str>>> {
        use sqlx::{Row as _, TypeInfo as _, ValueRef as _};
        match self {
            Self::Sqlx(row) => {
                let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
                if raw.is_null() {
                    return Ok(None);
                }
                Ok(Some(Cow::Owned(
                    raw.type_info().name().to_ascii_uppercase(),
                )))
            }
            Self::Direct(row) => Ok(match row.cell(index)? {
                CellRef::Null => None,
                CellRef::Int(_) => Some(Cow::Borrowed("INTEGER")),
                CellRef::Real(_) => Some(Cow::Borrowed("REAL")),
                CellRef::Text(_) => Some(Cow::Borrowed("TEXT")),
                CellRef::Blob(_) => Some(Cow::Borrowed("BLOB")),
            }),
        }
    }

    /// `sqlite3_value_int64`: what the cell reads as an integer, whatever it holds.
    fn i64_at(&self, index: usize) -> Result<Option<i64>> {
        match self {
            Self::Sqlx(row) => row
                .try_get_unchecked::<Option<i64>, _>(index)
                .map_err(|e| fail(index, e)),
            #[allow(clippy::cast_possible_truncation)]
            Self::Direct(row) => Ok(match row.cell(index)? {
                CellRef::Null => None,
                CellRef::Int(v) => Some(v),
                CellRef::Real(f) => Some(f as i64),
                CellRef::Text(t) => Some(atoi_prefix(t.as_bytes())),
                CellRef::Blob(b) => Some(atoi_prefix(b)),
            }),
        }
    }

    /// `sqlite3_value_double`.
    fn f64_at(&self, index: usize) -> Result<Option<f64>> {
        match self {
            Self::Sqlx(row) => row
                .try_get_unchecked::<Option<f64>, _>(index)
                .map_err(|e| fail(index, e)),
            #[allow(clippy::cast_precision_loss)]
            Self::Direct(row) => Ok(match row.cell(index)? {
                CellRef::Null => None,
                CellRef::Int(v) => Some(v as f64),
                CellRef::Real(f) => Some(f),
                CellRef::Text(t) => Some(atof_prefix(t.as_bytes())),
                CellRef::Blob(b) => Some(atof_prefix(b)),
            }),
        }
    }

    /// `sqlite3_value_text`: the cell as text (borrowed when it is text).
    fn str_at(&self, index: usize) -> Result<Option<Cow<'_, str>>> {
        match self {
            Self::Sqlx(row) => row
                .try_get_unchecked::<Option<&str>, _>(index)
                .map(|o| o.map(Cow::Borrowed))
                .map_err(|e| fail(index, e)),
            Self::Direct(row) => Ok(match row.cell(index)? {
                CellRef::Null => None,
                CellRef::Int(v) => Some(Cow::Owned(v.to_string())),
                CellRef::Real(f) => Some(Cow::Owned(loco_orm_sqlite_ffi::direct::real_text(f))),
                CellRef::Text(t) => Some(Cow::Borrowed(t)),
                CellRef::Blob(b) => Some(Cow::Borrowed(
                    std::str::from_utf8(b).map_err(|e| fail(index, e))?,
                )),
            }),
        }
    }

    /// `sqlite3_value_blob`.
    fn bytes_at(&self, index: usize) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Sqlx(row) => row
                .try_get_unchecked::<Option<Vec<u8>>, _>(index)
                .map_err(|e| fail(index, e)),
            Self::Direct(row) => Ok(match row.cell(index)? {
                CellRef::Null => None,
                CellRef::Blob(b) => Some(b.to_vec()),
                CellRef::Text(t) => Some(t.as_bytes().to_vec()),
                CellRef::Int(v) => Some(v.to_string().into_bytes()),
                CellRef::Real(f) => Some(loco_orm_sqlite_ffi::direct::real_text(f).into_bytes()),
            }),
        }
    }
}

/// The idle read-only connections of one pool, opened on demand up to `cap`.
pub(crate) struct ReadPool {
    path: std::path::PathBuf,
    pragmas: Vec<(String, String)>,
    strict: bool,
    writable: bool,
    busy_ms: u32,
    cap: usize,
    idle: std::sync::Mutex<Vec<ReadConn>>,
    limits: LimitMemo,
    opened: std::sync::atomic::AtomicUsize,
    broken: std::sync::atomic::AtomicBool,
}

/// Pragmas a read-only connection takes from the config: they tune reading only.
const READ_PRAGMAS: &[&str] = &[
    "cache_size",
    "mmap_size",
    "temp_store",
    "case_sensitive_like",
    "reverse_unordered_selects",
    "automatic_index",
    "trusted_schema",
    "recursive_triggers",
    "foreign_keys",
];
/// Pragmas that only shape writing or the journal: a read-only connection leaves them out.
const WRITE_PRAGMAS: &[&str] = &[
    "journal_mode",
    "synchronous",
    "journal_size_limit",
    "wal_autocheckpoint",
    "auto_vacuum",
    "page_size",
    "secure_delete",
    "busy_timeout",
    "locking_mode",
    "fullfsync",
    "checkpoint_fullfsync",
];

impl ReadPool {
    /// `None` when direct reads do not apply to this configuration (the sqlx path stays whole).
    fn for_config(
        config: &PoolConfig,
        path: &std::path::Path,
        writable: bool,
    ) -> Option<Arc<Self>> {
        if super::is_in_memory(&config.url)
            || config.read_only
            || config.shared_cache
            || config.max_connections == 0
            // A pool of one is the only pool where "write, then ask the connection" works by luck:
            // its writes stay on that connection.
            || (writable && config.max_connections == 1)
            // A `configure_connection` hook runs arbitrary SQL on each sqlx connection; a read
            // connection cannot mirror it, so it is not guessed at.
            || config.configure_connection.is_some()
            || path.as_os_str().is_empty()
            || !path.exists()
        {
            return None;
        }
        // Readers see the writers' commits at once only in WAL mode; in a rollback journal a
        // writer would lock them out.
        if config.journal_mode.is_some_and(|m| m != JournalMode::Wal) {
            return None;
        }
        let mut pragmas = vec![
            ("foreign_keys".to_owned(), "ON".to_owned()),
            ("mmap_size".to_owned(), "134217728".to_owned()),
            ("cache_size".to_owned(), "2000".to_owned()),
        ];
        if writable {
            // A write is synced by the thread that issues it: only a sync that is cheap in WAL.
            let sync = config.synchronous.unwrap_or(Synchronous::Normal);
            if !matches!(sync, Synchronous::Normal | Synchronous::Off) {
                return None;
            }
            pragmas.push(("synchronous".to_owned(), sync.as_str().to_owned()));
            pragmas.push(("journal_size_limit".to_owned(), "67108864".to_owned()));
        }
        for (name, value) in &config.pragmas {
            let lower = name.to_ascii_lowercase();
            if writable && matches!(lower.as_str(), "synchronous" | "locking_mode" | "fullfsync") {
                // Settings that change what a commit costs or holds: sqlx keeps the write.
                return None;
            }
            if writable && WRITE_PRAGMAS.contains(&lower.as_str()) {
                // Database-wide, or sqlx's own to set: only these are repeated here.
                if matches!(
                    lower.as_str(),
                    "journal_size_limit" | "wal_autocheckpoint" | "secure_delete"
                ) {
                    pragmas.push((lower, value.clone()));
                }
                continue;
            }
            if READ_PRAGMAS.contains(&lower.as_str()) {
                pragmas.push((lower, value.clone()));
            } else if !WRITE_PRAGMAS.contains(&lower.as_str()) {
                // A setting this module does not know the reach of: keep every read on sqlx.
                return None;
            }
        }
        Some(Arc::new(Self {
            path: path.to_owned(),
            pragmas,
            strict: config.strict_strings,
            writable,
            // WAL readers are rarely refused; when one is, sqlx (with the configured
            // `lock_timeout`) takes the statement instead of this thread waiting. A writer
            // never waits: a held write lock sends the statement to sqlx at once.
            busy_ms: if writable { 0 } else { 10 },
            cap: if writable {
                2
            } else {
                (config.max_connections as usize).clamp(1, 8)
            },
            idle: std::sync::Mutex::new(Vec::new()),
            limits: std::sync::Mutex::new(Vec::new()),
            opened: std::sync::atomic::AtomicUsize::new(0),
            broken: std::sync::atomic::AtomicBool::new(false),
        }))
    }

    fn take(&self) -> Option<ReadConn> {
        use std::sync::atomic::Ordering::Relaxed;
        if self.broken.load(Relaxed) {
            return None;
        }
        if let Some(conn) = self.idle.lock().ok()?.pop() {
            return Some(conn);
        }
        if self.opened.fetch_add(1, Relaxed) >= self.cap {
            self.opened.fetch_sub(1, Relaxed);
            return None;
        }
        let pragmas: Vec<(&str, &str)> = self
            .pragmas
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        let open = if self.writable {
            ReadConn::open_rw
        } else {
            ReadConn::open
        };
        let opened = open(&self.path, self.busy_ms, &pragmas).and_then(|mut c| {
            if self.strict {
                c.set_strict_strings(true)?;
            }
            Ok(c)
        });
        match opened {
            Ok(conn) => Some(conn),
            Err(_) => {
                self.opened.fetch_sub(1, Relaxed);
                self.broken.store(true, Relaxed);
                None
            }
        }
    }

    fn give_back(&self, conn: ReadConn) {
        if let Ok(mut idle) = self.idle.lock() {
            idle.push(conn);
        }
    }
}

/// What a [`Statement`] needs to run on a read connection, or `None` to keep it on sqlx.
fn direct_params<'a>(binds: &'a [Bind]) -> Option<Vec<Param<'a>>> {
    let mut out = Vec::with_capacity(binds.len());
    for bind in binds {
        out.push(match bind {
            Bind::Null(_) => Param::Null,
            Bind::Bool(v) => Param::Int(i64::from(*v)),
            Bind::I16(v) => Param::Int(i64::from(*v)),
            Bind::I32(v) => Param::Int(i64::from(*v)),
            Bind::I64(v) => Param::Int(*v),
            Bind::F32(v) => Param::Real(f64::from(*v)),
            Bind::F64(v) => Param::Real(*v),
            Bind::Text(v) => Param::Text(Cow::Borrowed(v.as_str())),
            Bind::Bytes(v) => Param::Blob(v.as_slice()),
            Bind::Timestamp(v) => Param::Text(Cow::Owned(format_naive(&v.naive_utc()))),
            Bind::NaiveDateTime(v) => Param::Text(Cow::Owned(format_naive(v))),
            Bind::Date(v) => Param::Text(Cow::Owned(v.format(DATE_FORMAT).to_string())),
            Bind::Time(v) => Param::Text(Cow::Owned(if v.nanosecond() / 1000 > 0 {
                format!("2000-01-01 {}", v.format("%H:%M:%S%.6f"))
            } else {
                format!("2000-01-01 {}", v.format("%H:%M:%S"))
            })),
            Bind::Uuid(v) => Param::Text(Cow::Owned(v.hyphenated().to_string())),
            Bind::Decimal(v) => match (
                v.fract()
                    .is_zero()
                    .then(|| i64::try_from(*v).ok())
                    .flatten(),
                decimal_as_real(v),
            ) {
                (Some(whole), _) => Param::Int(whole),
                (None, Some(real)) => Param::Real(real),
                (None, None) => Param::Text(Cow::Owned(v.to_string())),
            },
            Bind::Json(v) => Param::Text(Cow::Owned(v.to_string())),
            Bind::Enum(_, label) => Param::Text(Cow::Borrowed(label.as_str())),
            // `Numeric` and the rest: left to the sqlx path, which owns their encoding.
            _ => return None,
        });
    }
    Some(out)
}

/// Set once a read asks for state of the writing connection (`last_insert_rowid()`).
static CONNECTION_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A plain INSERT / UPDATE / DELETE (not DDL, PRAGMA, ATTACH, transaction control).
fn is_plain_write(sql: &str) -> bool {
    let head = sql.trim_start().as_bytes();
    ["insert", "update", "delete", "replace"]
        .iter()
        .any(|k| head.len() > k.len() && head[..k.len()].eq_ignore_ascii_case(k.as_bytes()))
}

/// The pool: sqlx-style slots for everything, plus read connections for multi-row reads.
#[derive(Clone)]
pub(crate) struct Handle {
    pub(super) slots: super::slots::SlotPool<sqlx::SqliteConnection>,
    readers: Option<Arc<ReadPool>>,
    writers: Option<Arc<ReadPool>>,
}

impl std::ops::Deref for Handle {
    type Target = super::slots::SlotPool<sqlx::SqliteConnection>;
    fn deref(&self) -> &Self::Target {
        &self.slots
    }
}

impl Handle {
    /// Run an autocommit statement on a connection of our own: a read on a read connection, an
    /// INSERT/UPDATE/DELETE on a write connection. `None` means "use sqlx" (not eligible, no
    /// connection free, or any error: sqlx reruns the statement and reports the error; a failed
    /// statement changed nothing).
    fn direct(&self, statement: &Statement) -> Option<Arc<Rows>> {
        use std::sync::atomic::Ordering::Relaxed;
        let sql = statement.sql.as_str();
        let read = super::is_read(sql);
        let pool = if read {
            self.readers.as_ref()?
        } else if is_plain_write(sql) {
            self.writers.as_ref()?
        } else {
            return None;
        };
        if SESSION_STATE.load(Relaxed) || CONNECTION_STATE.load(Relaxed) {
            return None;
        }
        // Statements ride on a warm, open, non-saturated pool. A closed pool must answer `PoolClosed`,
        // a saturated one `PoolTimeout`, and a cold one opens its first slot: the sqlx path does all three.
        let g = self.slots.gauge();
        if g.closed || g.waiting > 0 || g.connected == 0 || g.size.is_some_and(|max| g.busy >= max)
        {
            return None;
        }
        let limited = inline_limit_shared(&pool.limits, statement);
        let (sql, binds): (&str, &[Bind]) = match &limited {
            Some((text, keep)) => (&**text, &statement.binds[..*keep]),
            None => (statement.sql.as_str(), statement.binds.as_slice()),
        };
        let params = direct_params(binds)?;
        let mut conn = pool.take()?;
        let result = conn.query(sql, &params);
        // A statement that names connection state is refused before it runs; from then on
        // `last_insert_rowid()` and friends (or TEMP / ATTACH) keep the statements on sqlx.
        let seen = conn.take_seen();
        pool.give_back(conn);
        if seen & SEEN_CONNECTION != 0 {
            CONNECTION_STATE.store(true, Relaxed);
        }
        if seen & SEEN_SESSION != 0 {
            SESSION_STATE.store(true, Relaxed);
        }
        result.ok().map(Arc::new)
    }

    pub(crate) fn try_execute(&self, statement: &Statement) -> Option<u64> {
        self.direct(statement).map(|rows| rows.changed)
    }

    pub(crate) fn try_direct(&self, statement: &Statement) -> Option<Vec<Row>> {
        let rows = self.direct(statement)?;
        let width = rows.width();
        let count = rows.cells.len().checked_div(width).unwrap_or(0);
        let local = statement.local;
        Some(
            (0..count)
                .map(|at| {
                    Row::new(RowInner::Sqlite(SRow::Direct(DirectRow {
                        rows: Arc::clone(&rows),
                        at,
                    })))
                    .with_local(local)
                })
                .collect(),
        )
    }
}
