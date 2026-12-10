//! SQLite through sqlx.

use std::str::FromStr;
use std::time::Duration;

use chrono::Timelike as _;
use sqlx::sqlite::{SqliteConnectOptions, SqliteRow};
use sqlx::Row as _;

use super::{translate, JournalMode, PoolConfig, Row, RowInner, Synchronous};
use crate::ast::Statement;
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{Bind, Date, Decimal, NaiveDateTime, Time, Timestamp, Uuid};

const TIMESTAMP_FORMAT: &str = "%Y-%m-%d %H:%M:%S%.6f";
const DATE_FORMAT: &str = "%Y-%m-%d";

/// An in-memory SQLite database lives in one connection, so the pool is capped at one.
pub(super) fn is_in_memory(url: &str) -> bool {
    url.contains(":memory:") || url.contains("mode=memory")
}

/// Whether the file a `sqlite:` URL names exists; an in-memory database always does.
pub(super) fn file_exists(url: &str) -> bool {
    if is_in_memory(url) {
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

pub(super) async fn connect(config: &PoolConfig) -> Result<super::SqlitePool> {
    let in_memory = is_in_memory(&config.url);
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
    let strict = config.strict_strings;
    let connect: super::slots::Connector<sqlx::SqliteConnection> = {
        let options = options.clone();
        std::sync::Arc::new(move || {
            let options = options.clone();
            Box::pin(async move {
                use sqlx::Connection as _;
                let mut conn = sqlx::SqliteConnection::connect_with(&options)
                    .await
                    .map_err(|e| translate(e, Dialect::Sqlite))?;
                if strict {
                    let mut handle = conn
                        .lock_handle()
                        .await
                        .map_err(|e| translate(e, Dialect::Sqlite))?;
                    loco_orm_sqlite_ffi::set_strict_strings(&mut handle, true).map_err(|code| {
                        Error::Configuration(format!("sqlite3_db_config failed: {code}"))
                    })?;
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
        }
    };
    let pool = super::slots::SlotPool::new(settings, connect, super::slots::monotonic());
    let started = std::time::Instant::now();
    // The first connection opens now, so a bad URL or an unreadable file fails here.
    match pool.checkout().await {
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
    if config.lazy {
        pool.set_activated(false);
    } else {
        // The pool is wanted now: it makes `min_connections` slots (Rails `prepopulate`).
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
        pool.start_reaper(every.max(Duration::from_millis(10)));
    }
    Ok(pool)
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
    let ints: Vec<i64> = statement.binds[at..]
        .iter()
        .map(|b| match b {
            Bind::I64(v) => Some(*v),
            _ => None,
        })
        .collect::<Option<_>>()?;
    // The placeholders left in the head must be exactly the binds left.
    if head.bytes().filter(|&c| c == b'?').count() != at {
        return None;
    }
    let mut text = String::with_capacity(sql.len() + 24);
    text.push_str(head);
    text.push_str(" LIMIT ");
    text.push_str(&ints[0].to_string());
    if let Some(offset) = ints.get(1) {
        text.push_str(" OFFSET ");
        text.push_str(&offset.to_string());
    }
    statement.binds.truncate(at);
    Some(text)
}

fn prepare(mut statement: Statement) -> Result<Query> {
    let text = match inline_limit(&mut statement) {
        Some(text) => std::sync::Arc::<str>::from(text),
        None => statement.sql.shared(),
    };
    let cached = super::is_cached_read(&text);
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
            Bind::Timestamp(v) => query.bind(v.naive_utc().format(TIMESTAMP_FORMAT).to_string()),
            Bind::NaiveDateTime(v) => query.bind(v.format(TIMESTAMP_FORMAT).to_string()),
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
        .map(|row| Row::new(RowInner::Sqlite(row)).with_local(local))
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
            Some(Ok(row)) => Ok(Row::new(RowInner::Sqlite(row)).with_local(local)),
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
    Ok(row.map(|row| Row::new(RowInner::Sqlite(row)).with_local(local)))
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

fn text(row: &SqliteRow, index: usize) -> Result<Option<String>> {
    row.try_get_unchecked::<Option<String>, _>(index)
        .map_err(|e| fail(index, e))
}

pub(super) fn get_i64(row: &SqliteRow, index: usize) -> Result<Option<i64>> {
    row.try_get_unchecked::<Option<i64>, _>(index)
        .map_err(|e| fail(index, e))
}

/// The value of a key column as a [`Bind`], by the storage class it holds (`disable_joins`,
/// D231: the links of a chain are read without a model for the table).
pub(super) fn get_key(row: &SqliteRow, index: usize) -> Result<Option<Bind>> {
    use sqlx::{TypeInfo, ValueRef};
    let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
    if raw.is_null() {
        return Ok(None);
    }
    let name = raw.type_info().name().to_ascii_uppercase();
    drop(raw);
    Ok(Some(match name.as_str() {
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

pub(super) fn get_bool(row: &SqliteRow, index: usize) -> Result<Option<bool>> {
    Ok(get_i64(row, index)?.map(|v| v != 0))
}

pub(super) fn get_i16(row: &SqliteRow, index: usize) -> Result<Option<i16>> {
    match get_i64(row, index)? {
        None => Ok(None),
        Some(v) => i16::try_from(v)
            .map(Some)
            .map_err(|_| fail(index, format!("{v} does not fit i16"))),
    }
}

pub(super) fn get_i32(row: &SqliteRow, index: usize) -> Result<Option<i32>> {
    match get_i64(row, index)? {
        None => Ok(None),
        Some(v) => i32::try_from(v)
            .map(Some)
            .map_err(|_| fail(index, format!("{v} does not fit i32"))),
    }
}

pub(super) fn get_f64(row: &SqliteRow, index: usize) -> Result<Option<f64>> {
    row.try_get_unchecked::<Option<f64>, _>(index)
        .map_err(|e| fail(index, e))
}

// SQLite stores every REAL as f64; an f32 column narrows back to what was written.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn get_f32(row: &SqliteRow, index: usize) -> Result<Option<f32>> {
    Ok(get_f64(row, index)?.map(|v| v as f32))
}

pub(super) fn get_string(row: &SqliteRow, index: usize) -> Result<Option<String>> {
    text(row, index)
}

pub(super) fn get_bytes(row: &SqliteRow, index: usize) -> Result<Option<Vec<u8>>> {
    row.try_get_unchecked::<Option<Vec<u8>>, _>(index)
        .map_err(|e| fail(index, e))
}

fn parse_naive(index: usize, value: &str) -> Result<NaiveDateTime> {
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

pub(super) fn get_timestamp(
    row: &SqliteRow,
    index: usize,
    local: bool,
) -> Result<Option<Timestamp>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => {
            if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(&value) {
                return Ok(Some(parsed.with_timezone(&chrono::Utc)));
            }
            let naive = parse_naive(index, &value)?;
            Ok(Some(if local {
                local_instant(naive)
            } else {
                naive.and_utc()
            }))
        }
    }
}

/// A wall time in the process zone as an instant (Ruby `Time.local`): a time that happens twice
/// (the clocks went back) is the later one, as Ruby's `Time.local` reads it; one that does not happen (the clocks went forward)
/// is read with the offset in force before the change, so it lands an hour later on the clock.
fn local_instant(naive: NaiveDateTime) -> Timestamp {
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

pub(super) fn get_naive_datetime(row: &SqliteRow, index: usize) -> Result<Option<NaiveDateTime>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => Ok(Some(parse_naive(index, &value)?)),
    }
}

pub(super) fn get_date(row: &SqliteRow, index: usize) -> Result<Option<Date>> {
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
    _row: &SqliteRow,
    _index: usize,
    _element: crate::types::Element,
) -> Result<Option<Vec<Option<Bind>>>> {
    Err(NO_ARRAYS)
}

macro_rules! no_arrays {
    ($($name:ident -> $t:ty;)+) => {
        $(
            pub(super) const fn $name(_row: &SqliteRow, _index: usize) -> Result<Option<$t>> {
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
    _row: &SqliteRow,
    _index: usize,
) -> Result<Option<(Vec<usize>, Vec<Option<Vec<u8>>>)>> {
    Err(NO_ARRAYS)
}

pub(super) fn get_time(row: &SqliteRow, index: usize) -> Result<Option<Time>> {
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

pub(super) fn get_uuid(row: &SqliteRow, index: usize) -> Result<Option<Uuid>> {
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

pub(super) fn get_decimal(row: &SqliteRow, index: usize) -> Result<Option<Decimal>> {
    // A `decimal` SQLite keeps as a float (`REAL`) reads as the float's shortest decimal form
    // (Rails: `2.718281828459045`), not the 17 digits the text conversion of the double gives.
    {
        use sqlx::{TypeInfo, ValueRef};
        let raw = row.try_get_raw(index).map_err(|e| fail(index, e))?;
        let real = !raw.is_null() && raw.type_info().name().eq_ignore_ascii_case("REAL");
        drop(raw);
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

pub(super) fn get_raw(_row: &SqliteRow, _index: usize) -> Result<Option<Vec<u8>>> {
    Err(Error::Unsupported {
        feature: "PostgreSQL value types",
        dialect: Dialect::Sqlite,
    })
}

pub(super) fn get_json(row: &SqliteRow, index: usize) -> Result<Option<serde_json::Value>> {
    match text(row, index)? {
        None => Ok(None),
        Some(value) => serde_json::from_str(&value)
            .map(Some)
            .map_err(|e| fail(index, format!("stored text is not JSON: {e}"))),
    }
}
