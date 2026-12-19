//! Statements the framework runs about its own tables (the database cache, the
//! database session store) run on a connection of their own, in autocommit.
//! They never join the app's transaction block, so they never commit or roll
//! back with it, and a failure of theirs never aborts it.
//!
//! Inside a block on the same database, that takes a second connection. When a
//! second connection cannot work, the call fails at once with a message that
//! says why, instead of waiting out a timeout:
//!
//! - the pool has one connection (`Db::supports_concurrent_connections` is
//!   false), and the block holds it (the wait would end at `acquire_timeout`,
//!   every time);
//! - the statement writes `SQLite`, whose one write lock the block holds from
//!   `BEGIN IMMEDIATE` (the wait would end at `busy_timeout` with "database is
//!   locked").

use loco_orm::{Connection, Current, Db, Dialect, Executor, Role};

/// Whether the statements about to run write (DDL included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Write,
}

/// Whether the current task is inside a transaction block on `db`'s pool, so
/// that `.on(&db)` would join it.
fn in_block_on(db: &Db) -> bool {
    let Ok(current) = Current::get() else {
        return false;
    };
    current.transaction_uuid().is_some()
        && Current::db().is_some_and(|c| c.pool_id(Role::Writing) == db.pool_id(Role::Writing))
}

/// Why a second connection cannot serve `access` while a block holds one.
fn second_connection_blocked(db: &Db, access: Access) -> Option<&'static str> {
    if !db.supports_concurrent_connections() {
        return Some(
            "the pool has one connection (database.max_connections: 1, or an in-memory SQLite \
             database) and the block holds it",
        );
    }
    if access == Access::Write && db.dialect() == Dialect::Sqlite {
        return Some("SQLite has one writer and the block holds its write lock");
    }
    None
}

/// Fails when `who` cannot run `access` statements on a connection of its own
/// right now (see the module docs); `Ok` otherwise.
///
/// # Errors
///
/// `loco_orm::Error::Configuration` naming `who` and the reason.
pub(crate) fn check(db: &Db, who: &str, access: Access) -> loco_orm::Result<()> {
    if in_block_on(db) {
        if let Some(reason) = second_connection_blocked(db, access) {
            return Err(loco_orm::Error::Configuration(format!(
                "{who} runs on its own connection and cannot run inside a transaction block \
                 on the same database: {reason}. Call it after the block."
            )));
        }
    }
    Ok(())
}

/// A connection of `who`'s own, out of `db`'s pool, after [`check`].
///
/// # Errors
///
/// [`check`]'s error, or the pool's when no connection frees in time.
pub(crate) async fn connection(db: &Db, who: &str, access: Access) -> loco_orm::Result<Connection> {
    check(db, who, access)?;
    db.acquire().await
}
