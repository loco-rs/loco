//! The only `unsafe` in the loco-orm family. `loco-orm` itself keeps
//! `#![forbid(unsafe_code)]` and calls the safe functions here: [`install_strict_strings_hook`]
//! (what loco-orm uses: applied while a connection opens) and [`set_strict_strings`] (on an
//! open connection, through sqlx's `lock_handle`), and [`interrupt::interrupt`] (a running
//! statement stopped from another thread).
//!
//! Rails' `SQLite3` `strict: true` option makes SQLite stop reading a double-quoted token that
//! names no column as a string literal. SQLite exposes that only per connection, through
//! `sqlite3_db_config(SQLITE_DBCONFIG_DQS_DML / DQS_DDL)`; sqlx has no option for it.

pub mod interrupt;
pub mod memory;
mod strict;
pub use strict::{install_strict_strings_hook, STRICT_THREAD_PREFIX};

use libsqlite3_sys::{
    sqlite3_db_config, SQLITE_DBCONFIG_DQS_DDL, SQLITE_DBCONFIG_DQS_DML, SQLITE_OK,
};
use sqlx::sqlite::LockedSqliteHandle;

pub mod direct;
mod watch;

/// Turn double-quoted string literals off (`strict = true`) or on (`false`) for the connection
/// behind `handle`, in both DML and DDL. Errors with SQLite's result code.
///
/// # Errors
/// The `sqlite3_db_config` result code when SQLite refuses the setting.
pub fn set_strict_strings(handle: &mut LockedSqliteHandle<'_>, strict: bool) -> Result<(), i32> {
    let raw = handle.as_raw_handle().as_ptr();
    let allow: i32 = i32::from(!strict);
    for op in [SQLITE_DBCONFIG_DQS_DML, SQLITE_DBCONFIG_DQS_DDL] {
        // SAFETY: `raw` is the open `sqlite3*` of the connection that `handle` locks. The
        // exclusive `&mut LockedSqliteHandle` borrow keeps the connection alive and unused by
        // any other thread for the whole call, so the pointer is valid and not aliased.
        // `sqlite3_db_config(db, op, int, int*)` for the DQS options takes an int flag and an
        // optional out-pointer, which is null here. Both arguments match the C varargs
        // signature (`c_int`, `*mut c_int`).
        let rc = unsafe { sqlite3_db_config(raw, op, allow, std::ptr::null_mut::<i32>()) };
        if rc != SQLITE_OK {
            return Err(rc);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{Connection, SqliteConnection};

    async fn dq_select(c: &mut SqliteConnection) -> Result<String, sqlx::Error> {
        sqlx::query_scalar::<_, String>(r#"SELECT "nosuchcolumn""#)
            .fetch_one(c)
            .await
    }

    #[tokio::test]
    async fn strict_turns_double_quoted_strings_into_errors() {
        let mut c = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // SQLite's default keeps the legacy reading.
        assert_eq!(dq_select(&mut c).await.unwrap(), "nosuchcolumn");
        set_strict_strings(&mut c.lock_handle().await.unwrap(), true).unwrap();
        let e = dq_select(&mut c).await.unwrap_err().to_string();
        assert!(e.contains("no such column"), "{e}");
        set_strict_strings(&mut c.lock_handle().await.unwrap(), false).unwrap();
        assert_eq!(dq_select(&mut c).await.unwrap(), "nosuchcolumn");
    }
}
