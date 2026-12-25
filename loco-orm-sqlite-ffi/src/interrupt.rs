//! Interrupting a connection's running statement from another thread, with no `lock_handle`.
//!
//! A SQLite auto-extension (registered once per process, as in `strict`) runs inside
//! `sqlite3_open_v2` for connections opened on a thread named with [`THREAD_PREFIX`]. It gives
//! the connection a token, records the connection under it, and adds the SQL function
//! [`TOKEN_FUNCTION`], which returns the token. Closing the connection drops the function,
//! and the function's destructor removes the record. [`interrupt`] calls `sqlite3_interrupt`
//! while holding the same lock as that destructor, so it only ever reaches an open connection.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use libsqlite3_sys::{
    sqlite3, sqlite3_api_routines, sqlite3_auto_extension, sqlite3_context,
    sqlite3_create_function_v2, sqlite3_interrupt, sqlite3_result_int64, sqlite3_user_data,
    sqlite3_value, SQLITE_OK, SQLITE_UTF8,
};

/// Connections opened on a thread whose name starts with this get a token. It is also the
/// start of `STRICT_THREAD_PREFIX`.
pub const THREAD_PREFIX: &str = "loco-orm-sqlite-";

/// The SQL function that returns the connection's token: `SELECT loco_orm_interrupt_token()`.
pub const TOKEN_FUNCTION: &str = "loco_orm_interrupt_token";

static NEXT: AtomicI64 = AtomicI64::new(1);

/// Open connections by token. The pointer is kept as an address so the map is `Send`.
fn open() -> MutexGuard<'static, HashMap<i64, usize>> {
    static OPEN: OnceLock<Mutex<HashMap<i64, usize>>> = OnceLock::new();
    OPEN.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Register the token auto-extension (once per process; later calls return the first call's
/// result).
///
/// # Errors
/// SQLite's result code when `sqlite3_auto_extension` refuses the registration.
pub fn install_interrupt_hook() -> Result<(), i32> {
    static INSTALLED: OnceLock<c_int> = OnceLock::new();
    // SAFETY: as in `install_strict_strings_hook`: SQLite only stores the pointer, under its own
    // mutex, and `token_on_open` is a plain `fn` item with the entry-point signature.
    let rc = *INSTALLED.get_or_init(|| unsafe { sqlite3_auto_extension(Some(token_on_open)) });
    if rc == SQLITE_OK {
        Ok(())
    } else {
        Err(rc)
    }
}

/// Interrupt the statement running on the connection with this token (`sqlite3_interrupt`).
/// Returns whether that connection is still open. Safe from any thread.
#[must_use]
pub fn interrupt(token: i64) -> bool {
    let open = open();
    let Some(&db) = open.get(&token) else {
        return false;
    };
    // SAFETY: the entry exists, so the connection's `forget` destructor has not run. SQLite runs
    // it while closing, before it frees the connection, and it takes the lock held here, so the
    // connection stays allocated for this call. `sqlite3_interrupt` is documented as safe to call
    // from any thread on an open connection; it takes no connection mutex, so it cannot wait on
    // a close that waits on this lock.
    unsafe { sqlite3_interrupt(db as *mut sqlite3) };
    drop(open);
    true
}

/// Use the connection with this token, which cannot close meanwhile. `None` when it is closed.
pub(crate) fn with_open<T>(token: i64, work: impl FnOnce(*mut sqlite3) -> T) -> Option<T> {
    let open = open();
    open.get(&token).map(|db| work(*db as *mut sqlite3))
}

/// The auto-extension entry point: gives the connection its token.
///
/// # Safety
/// Only SQLite may call it, as an auto-extension: `db` must be an open connection that no other
/// thread uses during the call. `_err` and `_api` are not read.
unsafe extern "C" fn token_on_open(
    db: *mut sqlite3,
    _err: *mut *mut c_char,
    _api: *const sqlite3_api_routines,
) -> c_int {
    // `extern "C"` aborts on unwind; nothing here panics (see `strict_on_open`).
    let current = std::thread::current();
    if !current
        .name()
        .is_some_and(|name| name.starts_with(THREAD_PREFIX))
    {
        return SQLITE_OK;
    }
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    open().insert(token, db as usize);
    let app = Box::into_raw(Box::new(token)).cast::<c_void>();
    // SAFETY: `db` is the connection being opened, used only by this thread until
    // `sqlite3_open*` returns. The name is a NUL-terminated literal. `app` is a live `Box<i64>`
    // that SQLite hands to `token_value` and, when the function is dropped (at close, or at once
    // if this call fails), to `forget`, which frees it. The callbacks match SQLite's signatures.
    unsafe {
        sqlite3_create_function_v2(
            db,
            c"loco_orm_interrupt_token".as_ptr(),
            0,
            SQLITE_UTF8,
            app,
            Some(token_value),
            None,
            None,
            Some(forget),
        );
    }
    // A connection without the function has no token; it opens all the same.
    SQLITE_OK
}

/// The SQL function that returns the connection's token.
///
/// # Safety
/// Only SQLite may call it, as the function `token_on_open` registers: `ctx` must be the context
/// of that call, with the `Box<i64>` made there as its user data. The arguments are not read.
unsafe extern "C" fn token_value(
    ctx: *mut sqlite3_context,
    _argc: c_int,
    _argv: *mut *mut sqlite3_value,
) {
    // SAFETY: SQLite passes the context of a call to the function registered in
    // `token_on_open`, whose user data is the `Box<i64>` freed only by `forget`, after the
    // function can no longer be called.
    unsafe {
        let token = *sqlite3_user_data(ctx).cast::<i64>();
        sqlite3_result_int64(ctx, token);
    }
}

/// The destructor of that function: frees the token.
///
/// # Safety
/// `app` must be the `Box<i64>` made in `token_on_open`, and must not be used again. SQLite calls
/// this once, when it drops the function.
unsafe extern "C" fn forget(app: *mut c_void) {
    // SAFETY: `app` is the `Box<i64>` made in `token_on_open`; SQLite calls this once.
    let token = unsafe { Box::from_raw(app.cast::<i64>()) };
    open().remove(&token);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Connection, SqliteConnection};
    use std::str::FromStr;
    use std::time::{Duration, Instant};

    const SLOW: &str = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c \
                        WHERE x < 300000000) SELECT count(*) FROM c";

    async fn marked() -> SqliteConnection {
        let o = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .thread_name(|id| format!("{THREAD_PREFIX}{id}"));
        SqliteConnection::connect_with(&o).await.unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn interrupt_stops_a_running_statement_and_forgets_closed_connections() {
        install_interrupt_hook().unwrap();
        let mut c = marked().await;
        let sql = format!("SELECT {TOKEN_FUNCTION}()");
        let token: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
            .fetch_one(&mut c)
            .await
            .unwrap();
        let started = Instant::now();
        let stop = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            interrupt(token)
        });
        let e = sqlx::query_scalar::<_, i64>(SLOW)
            .fetch_one(&mut c)
            .await
            .unwrap_err();
        assert!(stop.await.unwrap());
        assert!(e.to_string().contains("interrupt"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(5));
        c.close().await.unwrap();
        assert!(!interrupt(token), "a closed connection is forgotten");
        // An unmarked connection has no token function.
        let mut plain = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        assert!(sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
            .fetch_one(&mut plain)
            .await
            .is_err());
    }
}
