//! Strict strings applied while the connection opens, with no `lock_handle`.
//!
//! sqlx 0.9.1's `lock_handle()` can deadlock: the worker's `UnlockDb` re-lock can miss its
//! wake-up (`worker.rs` ~365). Calling it once per new connection meant roughly one hung
//! connect in 2000. Instead, a SQLite auto-extension, registered once per process, runs
//! inside `sqlite3_open_v2` for every connection. sqlx opens each connection on its own
//! worker thread, named by `SqliteConnectOptions::thread_name`. The hook turns
//! double-quoted string literals off only when that thread's name starts with
//! [`STRICT_THREAD_PREFIX`], so connections opened by any other code keep SQLite's
//! default.

use std::ffi::{c_char, c_int};
use std::sync::OnceLock;

use libsqlite3_sys::{
    sqlite3, sqlite3_api_routines, sqlite3_auto_extension, sqlite3_db_config,
    SQLITE_DBCONFIG_DQS_DDL, SQLITE_DBCONFIG_DQS_DML, SQLITE_OK,
};

/// A connection opened on a thread whose name starts with this gets strict strings.
///
/// Hand `|id| format!("{STRICT_THREAD_PREFIX}{id}")` to `SqliteConnectOptions::thread_name`.
/// It starts with [`crate::interrupt::THREAD_PREFIX`].
pub const STRICT_THREAD_PREFIX: &str = "loco-orm-sqlite-strict-";

/// Register the strict-strings auto-extension.
///
/// It registers once per process; later calls return the first call's result. Afterwards every SQLite connection opened on a thread named with
/// [`STRICT_THREAD_PREFIX`] starts with double-quoted string literals off, in both DML and
/// DDL.
///
/// # Errors
/// SQLite's result code when `sqlite3_auto_extension` refuses the registration.
pub fn install_strict_strings_hook() -> Result<(), i32> {
    static INSTALLED: OnceLock<c_int> = OnceLock::new();
    // SAFETY: `sqlite3_auto_extension` only stores the function pointer in SQLite's
    // process-wide list, under SQLite's own mutex, and is safe to call from any thread.
    // `strict_on_open` has exactly the entry-point signature SQLite calls
    // (`int(sqlite3*, char**, const sqlite3_api_routines*)`, as libsqlite3-sys declares it),
    // and is a plain `fn` item, so the pointer stays valid for the life of the process.
    let rc = *INSTALLED.get_or_init(|| unsafe { sqlite3_auto_extension(Some(strict_on_open)) });
    if rc == SQLITE_OK {
        Ok(())
    } else {
        Err(rc)
    }
}

/// The auto-extension entry point. SQLite runs it on the thread calling `sqlite3_open*`,
/// right after the connection is set up. A non-OK return makes that open fail.
///
/// # Safety
/// Only SQLite may call it, as an auto-extension: `db` must be an open connection that no other
/// thread uses during the call. `_err` and `_api` are not read.
unsafe extern "C" fn strict_on_open(
    db: *mut sqlite3,
    _err: *mut *mut c_char,
    _api: *const sqlite3_api_routines,
) -> c_int {
    // `extern "C"` aborts on unwind. Nothing here can panic: `thread::current()` only panics
    // during thread-local teardown, and an opening connection's thread is alive.
    let current = std::thread::current();
    if !current
        .name()
        .is_some_and(|name| name.starts_with(STRICT_THREAD_PREFIX))
    {
        return SQLITE_OK;
    }
    for op in [SQLITE_DBCONFIG_DQS_DML, SQLITE_DBCONFIG_DQS_DDL] {
        // SAFETY: SQLite passes the connection being opened as `db`. It is valid and used only
        // by this thread until `sqlite3_open*` returns, and that call is still on the stack.
        // The DQS options take an int flag (0 = off) and an optional out-pointer, null here.
        // Both match the C varargs signature (`c_int`, `*mut c_int`).
        let rc = unsafe { sqlite3_db_config(db, op, 0 as c_int, std::ptr::null_mut::<c_int>()) };
        if rc != SQLITE_OK {
            return rc;
        }
    }
    SQLITE_OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Connection, SqliteConnection};
    use std::str::FromStr;
    use std::time::Duration;

    async fn dq_select(c: &mut SqliteConnection) -> Result<String, sqlx::Error> {
        sqlx::query_scalar::<_, String>(r#"SELECT "nosuchcolumn""#)
            .fetch_one(c)
            .await
    }

    fn opts(strict: bool) -> SqliteConnectOptions {
        let o = SqliteConnectOptions::from_str("sqlite::memory:").unwrap();
        if strict {
            o.thread_name(|id| format!("{STRICT_THREAD_PREFIX}{id}"))
        } else {
            o
        }
    }

    /// The hook marks only connections opened on a marked thread, and a fresh connection
    /// carries the setting with no `lock_handle`. Thousands of opens, each bounded by a
    /// timeout, so a hang fails the test instead of stalling it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn many_connections_open_strict_without_lock_handle() {
        install_strict_strings_hook().unwrap();
        install_strict_strings_hook().unwrap(); // idempotent
        for i in 0..5000 {
            let strict = i % 2 == 0;
            let fut = async {
                let mut c = SqliteConnection::connect_with(&opts(strict)).await.unwrap();
                let got = dq_select(&mut c).await;
                c.close().await.unwrap();
                got
            };
            let got = tokio::time::timeout(Duration::from_secs(20), fut)
                .await
                .unwrap_or_else(|_| panic!("connection {i} hung"));
            if strict {
                let e = got.unwrap_err().to_string();
                assert!(e.contains("no such column"), "connection {i}: {e}");
            } else {
                assert_eq!(got.unwrap(), "nosuchcolumn", "connection {i}");
            }
        }
    }
}
