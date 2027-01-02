//! SQLite through sqlx.

use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqliteRow};
use sqlx::{ConnectOptions as _, Row as _};
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use super::write_queue::{self, Turn, WriteQueue, Writer};
use super::{sqlite_decimal, translate, JournalMode, PoolConfig, Row, RowInner, Synchronous};
use crate::ast::Statement;
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{
    quoted_date, quoted_date_buf, quoted_time, Bind, Date, Decimal, NaiveDateTime, Time, Timestamp,
    Uuid,
};

const DATE_FORMAT: &str = "%Y-%m-%d";

/// Whether the file a `sqlite:` URL names exists; an in-memory database always does.
pub(super) fn file_exists(url: &str) -> bool {
    if super::is_in_memory(url) {
        return true;
    }
    SqliteConnectOptions::from_str(url).is_ok_and(|o| o.get_filename().exists())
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

/// How long a statement waits for the write lock: the `busy_timeout` the connections are opened with.
fn lock_wait(config: &PoolConfig) -> Duration {
    let pragma = config
        .pragmas
        .iter()
        .rev()
        .find(|(name, _)| name.eq_ignore_ascii_case("busy_timeout"))
        .and_then(|(_, ms)| ms.parse().ok())
        .map(Duration::from_millis);
    pragma
        .or(config.lock_timeout)
        .unwrap_or(Duration::from_secs(5))
}

/// Open a connection and set its pragmas. The switch to WAL needs the file to itself and SQLite answers
/// "locked" at once, without the `busy_timeout`, while another process creates or switches the same
/// file: it is tried again until `wait` is over.
///
/// # Errors
/// [`Error::DatabaseFile`] when the file cannot be used.
async fn open_file(
    options: &SqliteConnectOptions,
    wait: Duration,
) -> Result<sqlx::SqliteConnection> {
    use sqlx::Connection as _;
    let started = std::time::Instant::now();
    let mut pause = Duration::from_millis(1);
    loop {
        let error = match sqlx::SqliteConnection::connect_with(options).await {
            Ok(conn) => return Ok(conn),
            Err(e) => {
                let error = translate(e, Dialect::Sqlite);
                super::locked_for(about_file(options.get_filename(), error), started.elapsed())
            }
        };
        let locked = matches!(
            error,
            Error::StatementTimeout {
                by: crate::error::TimeoutSource::DatabaseLocked { .. }
            }
        );
        if !locked || started.elapsed() >= wait {
            return Err(error);
        }
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(Duration::from_millis(50));
    }
}

/// Creates the folder of the database file `path`, as Rails does.
fn create_folder_of(path: &std::path::Path) -> Result<()> {
    let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    std::fs::create_dir_all(folder).map_err(|e| Error::DatabaseFile {
        path: path.display().to_string(),
        message: format!("its folder `{}` cannot be created: {e}", folder.display()),
    })
}

/// `error` of opening the database at `path`, naming the file when that is what is wrong:
/// `SQLITE_READONLY`, `SQLITE_CANTOPEN` and `SQLITE_NOTADB`, which say no more than that.
fn about_file(path: &std::path::Path, error: Error) -> Error {
    let Error::Database(said) = &error else {
        return error;
    };
    let code = said
        .code
        .as_deref()
        .and_then(|code| code.parse::<i32>().ok());
    if !matches!(code.map(|code| code & 0xff), Some(8 | 14 | 26)) {
        return error;
    }
    let message = if path.is_dir() {
        "it is a folder".to_owned()
    } else {
        said.message.clone()
    };
    Error::DatabaseFile {
        path: path.display().to_string(),
        message,
    }
}

/// Whether the URL says the file must be there already (`?mode=rw`, as SQLite's own URIs have it).
fn must_exist(url: &str) -> bool {
    url.split_once('?')
        .is_some_and(|(_, query)| query.split('&').any(|pair| pair == "mode=rw"))
}

#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
pub(super) async fn connect(config: &PoolConfig) -> Result<Handle> {
    // Before SQLite's first use, or it stays on: other connections would wait for its lock.
    loco_orm_sqlite_ffi::memory::turn_off_statistics();
    let in_memory = super::is_in_memory(&config.url);
    let mut options = SqliteConnectOptions::from_str(&config.url)
        .map_err(|e| Error::Configuration(e.to_string()))?
        .foreign_keys(true)
        .statement_cache_capacity(config.statement_cache_capacity)
        .row_buffer_size(config.row_buffer_size)
        // The driver would log every statement with its literals; `loco_orm::sql` logs them.
        .disable_statement_logging();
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
        let create = !config.read_only && !must_exist(&config.url);
        if must_exist(&config.url) && !options.get_filename().exists() {
            let name = options.get_filename().display().to_string();
            return Err(Error::NoDatabase {
                name,
                server: "SQLite".to_owned(),
            });
        }
        if create {
            create_folder_of(options.get_filename())?;
        }
        options = options.create_if_missing(create);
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
        // (it hangs with strict strings).
        loco_orm_sqlite_ffi::install_strict_strings_hook().map_err(|code| {
            Error::Configuration(format!("sqlite3_auto_extension failed: {code}"))
        })?;
        options =
            options.thread_name(|id| format!("{}{id}", loco_orm_sqlite_ffi::STRICT_THREAD_PREFIX));
    } else {
        options = options
            .thread_name(|id| format!("{}{id}", loco_orm_sqlite_ffi::interrupt::THREAD_PREFIX));
    }
    loco_orm_sqlite_ffi::interrupt::install_interrupt_hook()
        .map_err(|code| Error::Configuration(format!("sqlite3_auto_extension failed: {code}")))?;
    let configure = config.configure_connection.clone();
    let connect: super::slots::Connector<super::SqliteLink> = {
        let options = options.clone();
        let wait = lock_wait(config);
        std::sync::Arc::new(move || {
            let options = options.clone();
            let configure = configure.clone();
            Box::pin(async move {
                let conn = open_file(&options, wait).await?;
                if let Some(hook) = &configure {
                    (hook.0)().await?;
                }
                Ok(super::SqliteLink::new(conn))
            })
        })
    };
    // Every connection to `:memory:` is its own database: keep exactly one and never retire it.
    let mut settings = super::slots::Settings::for_config(config);
    if in_memory {
        settings = super::slots::Settings {
            max: Some(1),
            min: 1,
            idle_timeout: None,
            max_age: None,
            keepalive: None,
            max_jitter: 0.0,
            ..settings
        };
    }
    // The first checkout opens the file now, so an unreadable one fails here.
    let started = std::time::Instant::now();
    let pool = super::slots::SlotPool::open(
        settings,
        connect,
        super::slots::Wire {
            file: true,
            ..super::slots::Wire::default()
        },
        config,
        in_memory,
        started,
    )
    .await?;
    if in_memory {
        pool.marks()
            .fetch_or(IN_MEMORY, std::sync::atomic::Ordering::Relaxed);
    }
    // The first checkout above created the file: read connections can open it now.
    let readers = ReadPool::for_config(config, &db_path, false);
    let writers = ReadPool::for_config(config, &db_path, true);
    Ok(Handle {
        queue: (!in_memory && !config.read_only)
            .then(|| WriteQueue::of_file(&db_path, lock_wait(config))),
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
#[allow(clippy::items_after_statements, reason = "helper by its single use")]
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
    let written =
        || inline_limit_view(statement).map(|(text, keep)| (Arc::<str>::from(text), keep));
    if statement.sql.is_one_off() {
        // The memo finds a text by its address, which no other statement will have.
        return written();
    }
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
    let out = written();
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

/// A pool's mark (`SlotPool::marks`): a statement touched connection-local state (TEMP objects,
/// ATTACH/DETACH). A read connection of its own cannot see that state, so from then on every read of
/// that pool stays on sqlx. Never cleared: the cheap, conservative choice. Other pools are untouched.
const SESSION_STATE: u8 = 1;
/// A pool's mark: a read asked for state of the writing connection (`last_insert_rowid()`).
const CONNECTION_STATE: u8 = 2;
/// A pool's mark: its one connection is the database (`:memory:`), which goes when the connection closes.
const IN_MEMORY: u8 = 4;

/// Whether the connection of the pool with `marks` is the database itself.
pub(super) fn is_the_database(marks: &std::sync::atomic::AtomicU8) -> bool {
    marks.load(std::sync::atomic::Ordering::Relaxed) & IN_MEMORY != 0
}

/// Mark `marks` (the pool the statement runs on) when `sql` makes connection-local state.
pub(super) fn note_session_state(marks: &std::sync::atomic::AtomicU8, sql: &str) {
    use std::sync::atomic::Ordering::Relaxed;
    if marks.load(Relaxed) & SESSION_STATE != 0 || super::is_read(sql) {
        return;
    }
    let lower = sql.to_ascii_lowercase();
    if ["temp", "attach", "detach"]
        .iter()
        .any(|k| lower.contains(k))
    {
        marks.fetch_or(SESSION_STATE, Relaxed);
    }
}

/// [`note_session_state`] on the pool of a transaction's connection.
pub(super) fn note_tx_state(tx: &super::opentx::SqliteTx, sql: &str) {
    if let Some(marks) = tx.marks() {
        note_session_state(marks, sql);
    }
}

/// Whether the columns of `sql` are those its tables have (`*`, `t.*`, `RETURNING *`). (`count(*)` and a
/// multiplication are no list.)
///
/// SQLite compiles a statement for the tables this connection knows, and again at its first step
/// when another connection has changed them. sqlx reads the rows with the columns of the first
/// compilation: wrong names, or a panic when there are more of them. So such a statement is not kept,
/// and [`CHECKED`] goes before it.
fn selects_star(sql: &str) -> bool {
    sql.match_indices('*').any(|(at, _)| {
        let before = sql[..at].trim_end();
        let word = before
            .rfind(|c: char| !c.is_ascii_alphabetic())
            .map_or(before, |end| &before[end..])
            .trim_start_matches(|c: char| !c.is_ascii_alphabetic());
        // Neither end of a comment is a list.
        !sql[at + 1..].starts_with('/')
            && (before.ends_with(['.', ','])
                || before.ends_with("*/")
                || ["select", "all", "distinct", "returning"]
                    .iter()
                    .any(|known| word.eq_ignore_ascii_case(known)))
    })
}

#[cfg(test)]
#[test]
fn a_star_list_is_told_from_other_stars() {
    for sql in [
        "SELECT * FROM t",
        "select\n*\nfrom t",
        "SELECT \"t\".* FROM \"t\"",
        "SELECT 1, * FROM t",
        "SELECT DISTINCT t.* FROM t",
        "UPDATE t SET a = ? RETURNING *",
        "SELECT /* all of it */ * FROM t",
        "SELECT a FROM (SELECT * FROM t)",
    ] {
        assert!(selects_star(sql), "{sql}");
    }
    for sql in [
        "SELECT COUNT(*) FROM t",
        "SELECT a * 2, b*c, (a) * 3 FROM t",
        "SELECT a FROM t /* controller:posts, action:show */",
        "UPDATE t SET a = a * ? RETURNING id",
    ] {
        assert!(!selects_star(sql), "{sql}");
    }
}

/// A read of nothing that has the connection learn what its tables are now.
const CHECKED: &str = "SELECT 1 FROM sqlite_master LIMIT 0; ";

/// What becomes of the rows a statement returns.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Nothing: only the count of changes is wanted.
    No,
    /// They are read, but no read of the schema may go before the statement: it may be the first
    /// write of a `BEGIN DEFERRED`, and would be refused if another process wrote in between.
    AsIs,
    /// They are read.
    Checked,
}

fn prepare(mut statement: Statement, answer: Answer) -> Result<(Query, Kept)> {
    let mut kept = Kept::room(&statement.binds);
    // A limit and an offset leave the binds when they are written into the text.
    let all = statement.binds.len();
    let count = |back: usize| match statement.binds.get(all.checked_sub(back)?)? {
        Bind::I64(n) => Some(Sent::Other(Bind::I64(*n))),
        _ => None,
    };
    let last = [count(2), count(1)];
    let text = match inline_limit(&mut statement) {
        Some(text) => std::sync::Arc::<str>::from(text),
        None => statement.sql.shared(),
    };
    let star = answer != Answer::No && selects_star(&text);
    let cached = !star && super::keeps_prepared(&text, !statement.binds.is_empty());
    let text = if star && answer == Answer::Checked {
        Arc::<str>::from([CHECKED, &text].concat())
    } else {
        text
    };
    let text = super::statement_text(text).map_err(|e| translate(e, Dialect::Sqlite))?;
    let mut query: Query = sqlx::query(text).persistent(cached);
    let written = all - statement.binds.len();
    for bind in statement.binds {
        let bind = match bind {
            Bind::Text(text) if !kept.left_out => {
                let text = Arc::<str>::from(text);
                kept.push(Sent::Text(Arc::clone(&text)));
                query = query.bind(text);
                continue;
            }
            other => other,
        };
        if !kept.left_out {
            kept.push(Sent::Other(bind.clone()));
        }
        query = match bind {
            Bind::Null(_) => query.bind(None::<i64>),
            Bind::Bool(v) => query.bind(v),
            Bind::I16(v) => query.bind(i64::from(v)),
            Bind::I32(v) => query.bind(i64::from(v)),
            Bind::I64(v) => query.bind(v),
            Bind::F32(v) => query.bind(f64::from(v)),
            Bind::F64(v) => query.bind(v),
            Bind::Text(v) | Bind::Numeric(v) => query.bind(v),
            Bind::Bytes(v) => query.bind(v),
            Bind::Timestamp(v) => query.bind(sortable(quoted_date(&v.naive_utc()))),
            Bind::NaiveDateTime(v) => query.bind(sortable(quoted_date(&v))),
            Bind::Date(v) => query.bind(sortable(v.format(DATE_FORMAT).to_string())),
            // Rails stores a time of day as a datetime on 2000-01-01 (`quoted_time`).
            Bind::Time(v) => query.bind(quoted_time(v)),
            Bind::Uuid(v) => query.bind(v.hyphenated().to_string()),
            // A whole decimal is an integer (Rails binds an Integer `BigDecimal` as one: `2**62` reads back exact).
            Bind::Decimal(v) => match sqlite_decimal::whole(&v) {
                Some(whole) => query.bind(whole),
                None => match sqlite_decimal::as_real(&v) {
                    Some(real) => query.bind(real),
                    None => query.bind(v.to_string()),
                },
            },
            Bind::Json(v) => query.bind(crate::types::json_text(&v)),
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
    if !kept.left_out {
        for sent in last.into_iter().skip(2 - written).flatten() {
            kept.push(sent);
        }
    }
    Ok((query, kept))
}

/// The error of the statement `sql` sent at `started`: a lock that never came free says how long that
/// was, and an expression too big for its integer column names the column.
pub(super) fn failed(
    error: sqlx::Error,
    sql: &std::sync::Arc<str>,
    binds: &Kept,
    read: bool,
    started: std::time::Instant,
) -> Error {
    let error = super::locked_for(
        super::translate_for(error, Dialect::Sqlite, read),
        started.elapsed(),
    );
    let past_the_range = matches!(&error, Error::Database(e) if e.message == "integer overflow")
        && sql.contains(crate::render::NARROW_FAILS);
    if !past_the_range {
        return sent_with(super::attach(error, sql, None), binds);
    }
    let mut parts = sql.split(crate::render::NARROW_FAILS);
    let column = match (parts.next(), parts.next(), parts.next()) {
        // `.. "copies" = CASE WHEN (..) NOT BETWEEN ..`
        (Some(before), Some(_), None) => before
            .rsplit_once("\" = CASE WHEN (")
            .and_then(|(head, _)| head.rsplit_once('"'))
            .map(|(_, name)| name.to_owned()),
        _ => None,
    };
    Error::ValueOutOfRange {
        column,
        message: "integer out of range".to_owned(),
    }
}

/// A value handed to the driver, kept for the error its statement may end in.
enum Sent {
    /// Shared with the driver, so a text is not copied again for this.
    Text(Arc<str>),
    Other(Bind),
}

/// The values a statement sends, for the error it may end in: the driver takes them. The first two, all that most
/// reads send, take no allocation.
pub(super) struct Kept {
    first: [Option<Sent>; 2],
    more: Vec<Sent>,
    /// The copy would be large.
    left_out: bool,
}

impl Kept {
    fn room(binds: &[Bind]) -> Self {
        let small = |bind: &Bind| match bind {
            Bind::Text(text) | Bind::Numeric(text) => text.len() <= 4096,
            Bind::Bytes(bytes) => bytes.len() <= 4096,
            _ => true,
        };
        let left_out = binds.len() > 100 || !binds.iter().all(small);
        let more = if left_out {
            0
        } else {
            binds.len().saturating_sub(2)
        };
        Self {
            first: [None, None],
            more: Vec::with_capacity(more),
            left_out,
        }
    }

    fn push(&mut self, sent: Sent) {
        match &mut self.first {
            [slot @ None, _] | [_, slot @ None] => *slot = Some(sent),
            _ => self.more.push(sent),
        }
    }

    pub(super) fn of(binds: &[Bind]) -> Self {
        let mut kept = Self::room(binds);
        if !kept.left_out {
            for bind in binds {
                kept.push(Sent::Other(bind.clone()));
            }
        }
        kept
    }

    fn values(&self) -> impl Iterator<Item = crate::types::Value> + '_ {
        let sent = self.first.iter().flatten().chain(&self.more);
        sent.filter_map(|sent| match sent {
            Sent::Text(text) => Some(crate::types::Value::Text(text.to_string())),
            Sent::Other(bind) => bind.to_value(),
        })
    }
}

/// `error` with the values its statement was sent with.
fn sent_with(mut error: Error, binds: &Kept) -> Error {
    if let Error::Database(e) = &mut error
        && !binds.left_out
    {
        e.sent_with(binds.values());
    }
    error
}

pub(super) async fn fetch<'c, X>(
    executor: X,
    statement: Statement,
    answer: Answer,
) -> Result<Vec<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let read = super::is_read(&statement.sql);
    let local = statement.local;
    let sql = statement.sql.shared();
    let mut statement = statement;
    let receiver = statement.receiver.take();
    let (query, binds) = prepare(statement, answer)?;
    let started = std::time::Instant::now();
    super::read_all!(query.fetch(executor), receiver, |row| {
        Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local)
    })
    .map_err(|e| failed(e, &sql, &binds, read, started))
}

/// Run a read and hand its rows over one at a time: the receiver sets the pace, the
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
    let (query, binds) = match prepare(statement, Answer::Checked) {
        Ok(prepared) => prepared,
        Err(error) => {
            out.send(Err(error)).await.ok();
            return;
        }
    };
    let started = std::time::Instant::now();
    let mut rows = query.fetch(executor);
    while let Some(next) = std::future::poll_fn(|cx| rows.as_mut().poll_next(cx)).await {
        let item = match next {
            Ok(row) => Ok(Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local)),
            Err(e) => Err(failed(e, &sql, &binds, read, started)),
        };
        let last = item.is_err();
        if out.send(item).await.is_err() || last {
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
    let (query, binds) = prepare(statement, Answer::Checked)?;
    let started = std::time::Instant::now();
    let row = query
        .fetch_optional(executor)
        .await
        .map_err(|e| failed(e, &sql, &binds, read, started))?;
    Ok(row.map(|row| Row::new(RowInner::Sqlite(SRow::Sqlx(row))).with_local(local)))
}

pub(super) async fn execute<'c, X>(executor: X, statement: Statement) -> Result<u64>
where
    X: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let sql = statement.sql.shared();
    let (query, binds) = prepare(statement, Answer::No)?;
    let started = std::time::Instant::now();
    let done = query
        .execute(executor)
        .await
        .map_err(|e| failed(e, &sql, &binds, false, started))?;
    // `sqlite3_changes` is still that of the statement before one that changes no row.
    Ok(if crate::exec::counts_changes(&sql) {
        done.rows_affected()
    } else {
        0
    })
}

fn fail(index: usize, error: impl std::fmt::Display) -> Error {
    Error::decode(index, error.to_string())
}

#[inline]
pub(super) fn get_i64(row: &SRow, index: usize) -> Result<Option<i64>> {
    row.i64_at(index)
}

/// The value of a key column as a [`Bind`], by the storage class it holds (`disable_joins`,
/// The links of a chain are read without a model for the table).
pub(super) fn get_key(row: &SRow, index: usize) -> Result<Option<Bind>> {
    let Some(name) = row.kind_at(index)? else {
        return Ok(None);
    };
    let null = || fail(index, "a key column read as NULL");
    Ok(Some(match &*name {
        "TEXT" => Bind::Text(get_string(row, index)?.ok_or_else(null)?),
        "REAL" | "FLOAT" | "DOUBLE" => Bind::F64(get_f64(row, index)?.ok_or_else(null)?),
        "BLOB" => Bind::Bytes(get_bytes(row, index)?.ok_or_else(null)?),
        _ => Bind::I64(get_i64(row, index)?.ok_or_else(null)?),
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

#[inline]
pub(super) fn get_f64(row: &SRow, index: usize) -> Result<Option<f64>> {
    row.f64_at(index)
}

// SQLite stores every REAL as f64; an f32 column narrows back to what was written.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn get_f32(row: &SRow, index: usize) -> Result<Option<f32>> {
    Ok(get_f64(row, index)?.map(|v| v as f32))
}

#[inline]
pub(super) fn get_string(row: &SRow, index: usize) -> Result<Option<String>> {
    if let SRow::Direct(direct) = row
        && let CellRef::Text(text) = direct.cell(index)?
    {
        return Ok(Some(text.to_owned()));
    }
    Ok(row.str_at(index)?.map(Cow::into_owned))
}

pub(super) fn get_bytes(row: &SRow, index: usize) -> Result<Option<Vec<u8>>> {
    row.bytes_at(index)
}

/// Fixed-offset parser for `YYYY-MM-DD[ T]HH:MM:SS[.f{1,9}]` with nothing trailing: the shape
/// SQLite stores. chrono's strftime parser re-reads its format string for every cell, which was
/// ~25% of the instructions of a 100-row read. `None` means "not this shape": the caller falls
/// back to the general parsers, so the set of accepted inputs does not change.
#[allow(clippy::inline_always, reason = "hot path; inlining is deliberate")]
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
    const fn pairs(d: u64) -> u64 {
        d.wrapping_mul(10).wrapping_add(d >> 8)
    }
    #[inline(always)]
    const fn lane(v: u64, i: u32) -> u32 {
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

/// The text of a date to compare with: chrono writes a year past 9999 as `+10000`, which is before
/// every stored date. `:` comes right after `9`.
fn sortable(mut date: String) -> String {
    if date.starts_with('+') {
        date.replace_range(..1, ":");
    }
    date
}

/// The date [`sortable`] wrote, when an expression hands it back.
fn unsorted(date: &str) -> Cow<'_, str> {
    date.strip_prefix(':')
        .map_or(Cow::Borrowed(date), |rest| Cow::Owned(format!("+{rest}")))
}

fn parse_naive(index: usize, value: &str) -> Result<NaiveDateTime> {
    if let Some(fast) = parse_naive_fast(value) {
        return Ok(fast);
    }
    let value = &*unsorted(value);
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

#[inline]
pub(super) fn get_timestamp(row: &SRow, index: usize, local: bool) -> Result<Option<Timestamp>> {
    match row.str_at(index)? {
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
    match row.str_at(index)? {
        None => Ok(None),
        Some(value) => Ok(Some(parse_naive(index, &value)?)),
    }
}

pub(super) fn get_date(row: &SRow, index: usize) -> Result<Option<Date>> {
    match get_string(row, index)? {
        None => Ok(None),
        Some(value) => Date::parse_from_str(&unsorted(&value), DATE_FORMAT)
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a date: {e}"))),
    }
}

/// SQLite has no array type.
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

arrays!(no_arrays);
number_arrays!(no_arrays);
no_arrays! {
    get_array_timestamp -> Vec<Timestamp>;
    get_array_opt_timestamp -> Vec<Option<Timestamp>>;
}

pub(super) const fn get_array_dims(
    _row: &SRow,
    _index: usize,
) -> Result<Option<(Vec<usize>, Vec<Option<Vec<u8>>>)>> {
    Err(NO_ARRAYS)
}

pub(super) fn get_time(row: &SRow, index: usize) -> Result<Option<Time>> {
    match get_string(row, index)? {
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
    match get_string(row, index)? {
        None => Ok(None),
        Some(value) => Uuid::parse_str(&value)
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a UUID: {e}"))),
    }
}

pub(super) fn get_decimal(row: &SRow, index: usize) -> Result<Option<Decimal>> {
    // A `decimal` SQLite keeps as a float (`REAL`) reads as the float's shortest decimal form
    // (Rails: `2.718281828459045`), not the 17 digits the text conversion of the double gives.
    {
        let real = row
            .kind_at(index)?
            .is_some_and(|k| k.eq_ignore_ascii_case("REAL"));
        if real && let Some(f) = get_f64(row, index)? {
            if let Some(d) = sqlite_decimal::from_real(f) {
                return Ok(Some(d));
            }
            return Decimal::from_str(&format!("{f}"))
                .or_else(|_| Decimal::from_scientific(&format!("{f:e}")))
                .map(Some)
                .map_err(|e| fail(index, format!("`{f}` is not a decimal: {e}")));
        }
    }
    match get_string(row, index)? {
        None => Ok(None),
        Some(value) => Decimal::from_str(&value)
            .or_else(|_| Decimal::from_scientific(&value))
            .map(Some)
            .map_err(|e| fail(index, format!("`{value}` is not a decimal: {e}"))),
    }
}

pub(super) fn get_numeric(row: &SRow, index: usize) -> Result<Option<String>> {
    Ok(get_decimal(row, index)?.map(|d| d.to_string()))
}

pub(super) const fn get_raw(_row: &SRow, _index: usize) -> Result<Option<Vec<u8>>> {
    Err(Error::Unsupported {
        feature: "PostgreSQL value types",
        dialect: Dialect::Sqlite,
    })
}

pub(super) fn get_json(row: &SRow, index: usize) -> Result<Option<serde_json::Value>> {
    // A `json` column has numeric affinity: a document that is one float is stored as a REAL.
    let real = row
        .kind_at(index)?
        .is_some_and(|k| k.eq_ignore_ascii_case("REAL"));
    if real && let Some(f) = get_f64(row, index)? {
        return serde_json::Number::from_f64(f)
            .map(|n| Some(serde_json::Value::Number(n)))
            .ok_or_else(|| fail(index, format!("`{f}` is not a JSON number")));
    }
    match get_string(row, index)? {
        None => Ok(None),
        Some(value) => serde_json::from_str(&value)
            .map(Some)
            .map_err(|e| fail(index, format!("stored text is not JSON: {e}"))),
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod fast_timestamp_tests {
    use super::parse_naive_fast;
    use chrono::Timelike as _;

    #[test]
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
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
    fn quoted_date_matches_chrono() {
        use chrono::NaiveDate;
        let at =
            |y, n| NaiveDate::from_ymd_opt(y, 3, 5).and_then(|d| d.and_hms_nano_opt(6, 7, 8, n));
        for (v, want) in [
            (at(2024, 0), "2024-03-05 06:07:08"),
            (at(2024, 500_000_000), "2024-03-05 06:07:08.500000"),
            (at(2024, 1_000), "2024-03-05 06:07:08.000001"),
            (at(2024, 999), "2024-03-05 06:07:08"),
            (at(1, 0), "0001-03-05 06:07:08"),
        ] {
            assert_eq!(v.map(|v| super::quoted_date(&v)).as_deref(), Some(want));
        }
        let mut cases = Vec::new();
        for y in [
            1, 99, 999, 1000, 1970, 2024, 9999, 0, -1, -4712, 10000, 262_000,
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
                    NaiveDate::from_ymd_opt(y, 12, 31).and_then(|x| x.and_hms_nano_opt(h, mi, s, n))
                {
                    cases.push(v);
                }
            }
        }
        assert!(cases.len() > 50);
        for v in cases {
            assert_eq!(
                super::quoted_date(&v),
                v.format(if v.nanosecond() < 1000 {
                    "%F %T"
                } else {
                    "%F %T%.6f"
                })
                .to_string(),
                "{v:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Own-connection reads.
//
// A multi-row read outside a transaction, on a file database in WAL mode, runs on a read-only
// connection of our own (`loco_orm_sqlite_ffi::direct::ReadConn`) on the calling thread instead
// of the sqlx worker thread: no channel message per row, no `sqlite3_value_dup` per cell, and
// a prepared-statement cache of its own. A statement that works for more than a few milliseconds
// leaves the calling thread: a read with many rows goes on on a blocking thread, anything else is
// interrupted (it then changed nothing) and runs on sqlx. The statements of a transaction run on
// the calling thread too, on the transaction's own connection (`sqlite_link.rs`). Everything else
// (pinned connections, `:memory:`, errors) stays on sqlx.
// ---------------------------------------------------------------------------------------------

use loco_orm_sqlite_ffi::direct::{
    CellRef, Failure, Param, ReadConn, RowReader, Rows, StopOnDrop, SEEN_CONNECTION, SEEN_SESSION,
};

/// A SQLite row: decoded by sqlx, or copied out by a [`ReadConn`].
pub enum SRow {
    Sqlx(SqliteRow),
    Direct(DirectRow),
}

/// One row of a [`Rows`] result: the result is shared by its rows.
pub struct DirectRow {
    rows: Arc<Rows>,
    at: usize,
}

#[allow(clippy::inline_always, reason = "hot path; inlining is deliberate")]
impl DirectRow {
    #[inline(always)]
    fn cell(&self, index: usize) -> Result<CellRef<'_>> {
        let width = self.rows.width();
        if index >= width {
            return Err(out_of_bounds(index, width));
        }
        Ok(self.rows.get(self.at * width + index))
    }
}

#[cold]
#[inline(never)]
fn out_of_bounds(index: usize, width: usize) -> Error {
    fail(
        index,
        format!("column index {index} out of bounds (len {width})"),
    )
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
            Self::Direct(row) => row
                .rows
                .names
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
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
    #[inline]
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
    #[inline]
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
    #[inline]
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
pub struct ReadPool {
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
            // `lock_timeout`) takes the statement instead of this thread waiting. A writer has its
            // turn, so only another process can hold the write lock: sqlx waits for that one.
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

    #[allow(clippy::significant_drop_in_scrutinee, reason = "guard spans the body")]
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
        if let Ok(conn) = opened {
            Some(conn)
        } else {
            self.opened.fetch_sub(1, Relaxed);
            self.broken.store(true, Relaxed);
            None
        }
    }

    fn give_back(&self, conn: ReadConn) {
        if let Ok(mut idle) = self.idle.lock() {
            idle.push(conn);
        }
    }
}

fn date_param(v: &NaiveDateTime) -> Param<'static> {
    quoted_date_buf(v).map_or_else(
        |s| Param::Text(Cow::Owned(sortable(s))),
        |(b, n)| Param::Inline(b, n),
    )
}

/// What a [`Statement`] needs to run on a read connection, or `None` to keep it on sqlx.
pub(super) fn direct_params(binds: &[Bind]) -> Option<Vec<Param<'_>>> {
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
            Bind::Timestamp(v) => date_param(&v.naive_utc()),
            Bind::NaiveDateTime(v) => date_param(v),
            Bind::Date(v) => Param::Text(Cow::Owned(sortable(v.format(DATE_FORMAT).to_string()))),
            Bind::Time(v) => Param::Text(Cow::Owned(quoted_time(*v))),
            Bind::Uuid(v) => Param::Text(Cow::Owned(v.hyphenated().to_string())),
            Bind::Decimal(v) => match sqlite_decimal::whole(v) {
                Some(whole) => Param::Int(whole),
                None => sqlite_decimal::as_real(v)
                    .map_or_else(|| Param::Text(Cow::Owned(v.to_string())), Param::Real),
            },
            Bind::Json(v) => Param::Text(Cow::Owned(crate::types::json_text(v))),
            Bind::Enum(_, label) => Param::Text(Cow::Borrowed(label.as_str())),
            // `Numeric` and the rest: left to the sqlx path, which owns their encoding.
            _ => return None,
        });
    }
    Some(out)
}

/// A plain INSERT / UPDATE / DELETE (not DDL, PRAGMA, ATTACH, transaction control).
fn is_plain_write(sql: &str) -> bool {
    let head = sql.trim_start().as_bytes();
    ["insert", "update", "delete", "replace"]
        .iter()
        .any(|k| head.len() > k.len() && head[..k.len()].eq_ignore_ascii_case(k.as_bytes()))
}

/// The pool: sqlx-style slots for everything, plus read connections for multi-row reads.
#[derive(Clone)]
pub struct Handle {
    pub(super) slots: super::slots::SlotPool<super::SqliteLink>,
    readers: Option<Arc<ReadPool>>,
    writers: Option<Arc<ReadPool>>,
    queue: Option<WriteQueue>,
}

impl std::ops::Deref for Handle {
    type Target = super::slots::SlotPool<super::SqliteLink>;
    fn deref(&self) -> &Self::Target {
        &self.slots
    }
}

impl Handle {
    /// Run an autocommit statement on a connection of our own: a read on a read connection, an
    /// INSERT/UPDATE/DELETE on a write connection. `None` means "use sqlx" (not eligible, no
    /// connection free, or any error: sqlx reruns the statement and reports the error; a failed
    /// statement changed nothing).
    ///
    /// # Errors
    /// The turn to write did not come within the `lock_timeout`.
    async fn direct(&self, statement: &Statement, waited: &mut Duration) -> Result<Option<Rows>> {
        let sql = statement.sql.as_str();
        if super::is_read(sql) {
            return match self
                .readers
                .as_ref()
                .and_then(|pool| self.direct_on(pool, statement))
            {
                Some(Direct::Whole(rows)) => Ok(Some(rows)),
                // On the heap: a short read should not carry the room for it.
                Some(Direct::Paused(held)) => Ok(Box::pin(finish(held)).await),
                None => Ok(None),
            };
        }
        let Some(pool) = self.writers.as_ref().filter(|_| is_plain_write(sql)) else {
            return Ok(None);
        };
        if !self.takes_direct(false) {
            return Ok(None);
        }
        // No pooled connection is held while waiting here, and the turn is over before one is waited
        // for: whoever has one may be waiting for the turn.
        let _turn = match &self.queue {
            Some(queue) => Some(queue.turn(waited, false).await?),
            None => None,
        };
        // A write is never paused: it ends here or is interrupted.
        Ok(match self.direct_on(pool, statement) {
            Some(Direct::Whole(rows)) => Some(rows),
            _ => None,
        })
    }

    /// Whether statements may leave the slots now. A read may also when writers wait for their turn
    /// with the connections of a pool that has none left: it does not have to wait for them.
    fn takes_direct(&self, read: bool) -> bool {
        if !self.may_leave_slots() {
            return false;
        }
        // Statements ride on a warm, open, non-saturated pool. A closed pool must answer `PoolClosed`,
        // a saturated one `PoolTimeout`, and a cold one opens its first slot: the sqlx path does all three.
        let g = self.slots.gauge();
        let full = g.waiting > 0 || g.size.is_some_and(|max| g.busy >= max);
        !(g.closed || g.connected == 0 || (full && !(read && self.has_waiting_writers())))
    }

    /// Whether writers in the queue have connections of this pool.
    pub(super) fn has_waiting_writers(&self) -> bool {
        self.queue.as_ref().is_some_and(WriteQueue::is_seated)
    }

    /// See [`WriteQueue::seated_for`].
    pub(super) fn writers_waited(&self) -> Duration {
        self.queue
            .as_ref()
            .map_or(Duration::ZERO, WriteQueue::seated_for)
    }

    /// Whether nothing ties the statements to the pool's own connections.
    fn may_leave_slots(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        self.slots.marks().load(Relaxed) & (SESSION_STATE | CONNECTION_STATE) == 0
            && !self.slots.is_sealed()
            && !self.slots.is_tracked()
    }

    /// Stream a read from a read connection, stepped as its rows are asked for. `lease` is the pool
    /// connection the stream counts for; it comes back when sqlx is to run the statement (not
    /// eligible, no read connection free, or it failed before its first row).
    ///
    /// # Errors
    /// The lease, unused.
    pub(super) fn stream_direct(
        &self,
        statement: &Statement,
        lease: super::SqliteLease,
    ) -> Result<DirectCursor, super::SqliteLease> {
        let Some(pool) = self
            .readers
            .as_ref()
            .filter(|_| super::is_read(statement.sql.as_str()) && self.may_leave_slots())
        else {
            return Err(lease);
        };
        let limited = inline_limit_shared(&pool.limits, statement);
        let (sql, binds): (&str, &[Bind]) = match &limited {
            Some((text, keep)) => (&**text, &statement.binds[..*keep]),
            None => (statement.sql.as_str(), statement.binds.as_slice()),
        };
        let Some((params, conn)) =
            direct_params(binds).and_then(|params| Some((params, pool.take()?)))
        else {
            return Err(lease);
        };
        let reader = match conn.read(sql, &params) {
            Ok(reader) => reader,
            Err(mut conn) => {
                self.note_seen(conn.take_seen());
                pool.give_back(conn);
                return Err(lease);
            }
        };
        let mut held = Held {
            it: Some(reader),
            pool: Arc::clone(pool),
        };
        // Nothing is handed out yet, so sqlx can still take a read that is slow from the start.
        let (rows, failure) = held.get().chunk(FIRST_CHUNK, FIRST_ROWS);
        if failure.is_some() && (rows.cells.is_empty() || held.get().is_interrupted()) {
            return Err(lease);
        }
        let mut cursor = DirectCursor {
            reader: std::sync::Mutex::new(Reading::on(held, FIRST_CHUNK)),
            lease,
            rows: Vec::new().into_iter(),
            failed: None,
            sql: statement.sql.shared(),
            binds: Kept::of(&statement.binds),
            local: statement.local,
            size: FIRST_CHUNK,
        };
        cursor.take_over(rows, failure, Duration::ZERO);
        Ok(cursor)
    }

    /// A statement that names connection state is refused before it runs; from then on
    /// `last_insert_rowid()` and friends (or TEMP / ATTACH) keep the statements on sqlx.
    fn note_seen(&self, seen: u8) {
        use std::sync::atomic::Ordering::Relaxed;
        let marks = self.slots.marks();
        if seen & SEEN_CONNECTION != 0 {
            marks.fetch_or(CONNECTION_STATE, Relaxed);
        }
        if seen & SEEN_SESSION != 0 {
            marks.fetch_or(SESSION_STATE, Relaxed);
        }
    }

    fn direct_on(&self, pool: &Arc<ReadPool>, statement: &Statement) -> Option<Direct> {
        if !self.takes_direct(super::is_read(statement.sql.as_str())) {
            return None;
        }
        let limited = inline_limit_shared(&pool.limits, statement);
        let (sql, binds): (&str, &[Bind]) = match &limited {
            Some((text, keep)) => (&**text, &statement.binds[..*keep]),
            None => (statement.sql.as_str(), statement.binds.as_slice()),
        };
        let params = direct_params(binds)?;
        let mut conn = pool.take()?;
        let result = conn.try_query(sql, &params);
        let seen = conn.take_seen();
        if matches!(result, Ok(None)) {
            return Some(Direct::Paused(Held {
                it: Some(conn),
                pool: Arc::clone(pool),
            }));
        }
        pool.give_back(conn);
        self.note_seen(seen);
        Some(Direct::Whole(result.ok()??))
    }

    /// A turn to write on `conn`, if `statement` writes. It `waited` that long before.
    ///
    /// # Errors
    /// The turn did not come within the `lock_timeout`.
    pub(super) async fn turn_for(
        &self,
        statement: &Statement,
        conn: &mut super::SqliteLease,
        mut waited: Duration,
    ) -> Result<Option<Turn>> {
        match &self.queue {
            Some(queue) if write_queue::writes(statement.sql.as_str()) => {
                let turn = queue.turn(&mut waited, true).await?;
                conn.hurry(queue.left(waited), queue.limit()).await?;
                Ok(Some(turn))
            }
            _ => Ok(None),
        }
    }

    /// Lets SQLite wait on `conn` as long as it was told to when the connection was opened.
    pub(super) async fn unhurried(&self, conn: &mut super::SqliteLease) -> Result<()> {
        match &self.queue {
            Some(queue) => conn.hurry(None, queue.limit()).await,
            None => Ok(()),
        }
    }

    /// The place among the writers of a connection leased from this pool, for which a `BEGIN` has
    /// `waited`.
    pub(super) fn writer(&self, waited: Duration) -> Writer {
        Writer::new(self.queue.clone(), waited)
    }

    pub(crate) async fn try_execute(
        &self,
        statement: &Statement,
        waited: &mut Duration,
    ) -> Result<Option<u64>> {
        Ok(self
            .direct(statement, waited)
            .await?
            .map(|rows| rows.changed))
    }

    pub(crate) async fn try_direct(
        &self,
        statement: &Statement,
        waited: &mut Duration,
    ) -> Result<Option<Vec<Row>>> {
        let rows = self.direct(statement, waited).await?;
        Ok(rows.map(|rows| gather(rows, statement)))
    }
}

/// The rows of a statement that ran on a connection of our own; its receiver, if it has one, has
/// taken all but the last part.
pub(super) fn gather(mut rows: Rows, statement: &Statement) -> Vec<Row> {
    let before = std::mem::take(&mut rows.before);
    let mut out = Vec::new();
    if let Some(receiver) = &statement.receiver {
        receiver.restart();
    }
    for part in before {
        rows_into(&mut out, part, statement.local);
        if let Some(receiver) = &statement.receiver {
            receiver.take(&mut out);
        }
    }
    rows_into(&mut out, rows, statement.local);
    out
}

/// The rows a statement of the calling thread changed, as [`execute`] counts them.
pub(super) fn changed(rows: Option<Rows>, statement: &Statement) -> u64 {
    rows.filter(|_| crate::exec::counts_changes(statement.sql.as_str()))
        .map_or(0, |rows| rows.changed)
}

/// What the calling thread made of a statement.
enum Direct {
    Whole(Rows),
    /// A read that has more rows than the thread should wait for.
    Paused(Held<ReadConn>),
}

/// A connection of `pool` (or the read it is busy with) that goes back when dropped.
struct Held<T: IntoConn> {
    /// `None` only while it is dropped.
    it: Option<T>,
    pool: Arc<ReadPool>,
}

trait IntoConn {
    fn into_conn(self) -> ReadConn;
}

impl IntoConn for ReadConn {
    fn into_conn(self) -> ReadConn {
        self
    }
}

impl IntoConn for RowReader {
    fn into_conn(self) -> ReadConn {
        Self::into_conn(self)
    }
}

impl<T: IntoConn> Held<T> {
    fn get(&mut self) -> &mut T {
        match &mut self.it {
            Some(it) => it,
            None => unreachable!("only `drop` empties it"),
        }
    }
}

impl<T: IntoConn> Drop for Held<T> {
    fn drop(&mut self) {
        if let Some(it) = self.it.take() {
            self.pool.give_back(it.into_conn());
        }
    }
}

/// The rest of a paused read, on a blocking thread. A caller that goes away interrupts it.
/// `None` as in [`Handle::direct`].
async fn finish(mut held: Held<ReadConn>) -> Option<Rows> {
    let _stop = held.get().unhurried();
    tokio::task::spawn_blocking(move || held.get().finish().ok())
        .await
        .ok()?
}

/// Append the rows of one part of a result.
fn rows_into(out: &mut Vec<Row>, rows: Rows, local: bool) {
    let count = rows.cells.len().checked_div(rows.width()).unwrap_or(0);
    let rows = Arc::new(rows);
    out.extend((0..count).map(|at| {
        Row::new(RowInner::Sqlite(SRow::Direct(DirectRow {
            rows: Arc::clone(&rows),
            at,
        })))
        .with_local(local)
    }));
}

/// Rows of the first chunk of a stream. Each later one may have twice as many as the one before:
/// going to a blocking thread for a chunk costs as much as a few hundred rows.
const FIRST_CHUNK: usize = 1 << 10;
const FULL_CHUNK: usize = 1 << 13;
/// The first chunk is read on the calling thread, and ends early after this time.
const FIRST_ROWS: Duration = Duration::from_micros(200);
/// A later chunk ends early after this time: rows that are slow to find are not kept waiting.
const LATER_ROWS: Duration = Duration::from_millis(5);

/// A chunk, what stopped the read after it, and the time it took.
type Chunk = (Held<RowReader>, Rows, Option<Failure>, Duration);

/// Where the read of a stream is.
enum Reading {
    /// On a blocking thread. Dropped, the guard interrupts it.
    Working(
        tokio::task::JoinHandle<Chunk>,
        #[allow(dead_code, reason = "held for its drop")] StopOnDrop,
    ),
    /// The last row is read.
    Over,
}

impl Reading {
    /// Read the next chunk while the rows of the last one are used. On a blocking thread: a step
    /// may take long (a filter that few rows pass), and a stream cannot start over elsewhere.
    fn on(mut held: Held<RowReader>, rows: usize) -> Self {
        if held.get().is_done() {
            return Self::Over;
        }
        let stop = held.get().unhurried();
        let task = tokio::task::spawn_blocking(move || {
            let started = std::time::Instant::now();
            let (rows, failure) = held.get().chunk(rows, LATER_ROWS);
            (held, rows, failure, started.elapsed())
        });
        Self::Working(task, stop)
    }
}

/// An open stream on a read connection.
pub struct DirectCursor {
    /// In a mutex only to be `Sync`: every use has `&mut self`.
    reader: std::sync::Mutex<Reading>,
    /// The pool connection the stream counts for.
    #[allow(dead_code, reason = "held for its drop")]
    lease: super::SqliteLease,
    rows: std::vec::IntoIter<Row>,
    /// What stopped the read after `rows`.
    failed: Option<Error>,
    sql: Arc<str>,
    binds: Kept,
    local: bool,
    /// Rows of the last chunk asked for.
    size: usize,
}

impl DirectCursor {
    pub(super) async fn next(&mut self) -> Result<Option<Row>> {
        loop {
            if let Some(row) = self.rows.next() {
                return Ok(Some(row));
            }
            if let Some(error) = self.failed.take() {
                return Err(error);
            }
            // The next chunk is often there already: other tasks get their turn between two.
            tokio::task::yield_now().await;
            if !self.read_on().await? {
                return Ok(None);
            }
        }
    }

    /// Take the next chunk; `false` when there is none. A caller that stops waiting here finds the
    /// chunk at its next call.
    async fn read_on(&mut self) -> Result<bool> {
        let reading = self
            .reader
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Reading::Working(task, _) = reading else {
            return Ok(false);
        };
        let done = task.await;
        *reading = Reading::Over;
        // The task ends without a result only with its runtime.
        let (held, rows, failure, took) = done.map_err(|_| Error::ConnectionLost {
            phase: crate::error::Phase::BeforeSend,
        })?;
        self.size = (self.size * 2).min(FULL_CHUNK);
        *reading = Reading::on(held, self.size);
        self.take_over(rows, failure, took);
        Ok(true)
    }

    /// Hand out `rows`, then what stopped the read.
    fn take_over(&mut self, rows: Rows, failure: Option<Failure>, took: Duration) {
        let mut out = Vec::new();
        rows_into(&mut out, rows, self.local);
        self.rows = out.into_iter();
        self.failed = failure.map(|Failure { code, message }| {
            let error = super::by_code(Some(code.to_string()), message, Dialect::Sqlite);
            let error = super::attach(super::locked_for(error, took), &self.sql, None);
            sent_with(error, &self.binds)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{atof_prefix, atoi_prefix};

    /// What `SELECT CAST(? AS REAL)` and `CAST(? AS INTEGER)` answer for the same texts.
    #[test]
    fn a_number_stored_as_text_is_read_as_sqlite_casts_it() {
        for (text, real, integer) in [
            ("", 0.0, 0),
            ("abc", 0.0, 0),
            (".", 0.0, 0),
            ("-", 0.0, 0),
            ("7", 7.0, 7),
            ("3.25", 3.25, 3),
            ("1234.5", 1234.5, 1234),
            ("-12.0625kg", -12.0625, -12),
            ("+8.5", 8.5, 8),
            (".125", 0.125, 0),
            ("12.", 12.0, 12),
            (" \t42.75 ", 42.75, 42),
            ("1.5e3", 1500.0, 1),
            ("25E-2x", 0.25, 25),
            ("2e+2", 200.0, 2),
            ("6e", 6.0, 6),
            ("6e+", 6.0, 6),
            ("6.5e-", 6.5, 6),
            ("9223372036854775807", 9_223_372_036_854_775_807.0, i64::MAX),
            ("99999999999999999999", 1e20, i64::MAX),
            ("-99999999999999999999", -1e20, i64::MIN),
        ] {
            assert_eq!(atof_prefix(text.as_bytes()), real, "{text:?} as a real");
            assert_eq!(
                atoi_prefix(text.as_bytes()),
                integer,
                "{text:?} as an integer"
            );
        }
    }
}
