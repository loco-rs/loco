//! Statements the framework runs about its own tables (the database cache, the
//! database session store) run on the app's database the way a model's do, as
//! Rails runs Solid Cache and the session store: `.on(&db)`. Inside a
//! transaction block open on the same database they join it, so they commit
//! and roll back with it, and they need no second connection (a pool of one
//! works). Outside a block each runs in autocommit.
//!
//! Two consequences the callers handle:
//!
//! - A `CREATE` that joined a block is not known to stay: the block may roll it
//!   back. [`in_block_on`] tells the cache not to take its table for granted.
//! - A statement whose failure is logged and never returned (the cache's
//!   sweep) goes through [`contained`], a savepoint inside a block, so its
//!   failure cannot abort the app's transaction on Postgres.

use std::sync::atomic::{AtomicU64, Ordering};

use loco_orm::{raw, Current, Db, Executor, Role};

/// Whether the current task is inside a transaction block on `db`'s pool, so
/// that `.on(&db)` joins it. A task in no scope at all is not.
pub fn in_block_on(db: &Db) -> bool {
    let Ok(current) = Current::get() else {
        return false;
    };
    current.transaction_uuid().is_some() && in_scope_of(db)
}

/// Whether the current task's statements run where `db`'s do: its scope is on
/// `db`'s pool and, when `db` is a test's (all on one connection, in a
/// transaction), in that transaction. A task in no scope at all is not.
pub fn runs_on(db: &Db) -> bool {
    let in_block = || Current::get().is_ok_and(|c| c.transaction_uuid().is_some());
    in_scope_of(db) && (!db.is_pinned() || in_block())
}

/// Whether the current task's scope is on `db`'s pool, in a transaction block
/// or not. A task in no scope at all is not.
fn in_scope_of(db: &Db) -> bool {
    Current::db().is_some_and(|c| c.pool_id(Role::Writing) == db.pool_id(Role::Writing))
}

/// Numbers the savepoints [`contained`] opens, so that no two share a name.
static SAVEPOINTS: AtomicU64 = AtomicU64::new(0);

/// Runs `f`, inside a savepoint when it joins a block on `db`:
/// a failure of `f` rolls back to the savepoint and leaves the block usable
/// (on Postgres a failed statement otherwise aborts the whole transaction).
/// Outside a block `f` runs as is.
///
/// The savepoint is `loco_fw_<name>_<n>`, `n` unique in the process: it never
/// clashes with another call's, nested or concurrent, nor with loco-orm's own
/// (`loco_sp_<n>`), nor with a name an app gives its own savepoint.
///
/// # Errors
///
/// `f`'s error, or the savepoint's own.
pub async fn contained<T, E>(
    db: &Db,
    name: &str,
    f: impl AsyncFnOnce() -> Result<T, E>,
) -> Result<T, E>
where
    E: From<loco_orm::Error>,
{
    if !in_block_on(db) {
        return f().await;
    }
    let name = format!(
        "loco_fw_{name}_{}",
        SAVEPOINTS.fetch_add(1, Ordering::Relaxed)
    );
    let run = async |sql: String| raw::execute(&sql).run().on(db).await.map(|_| ());
    run(format!("SAVEPOINT {name}")).await?;
    let out = f().await;
    if out.is_err() {
        run(format!("ROLLBACK TO SAVEPOINT {name}")).await?;
    }
    run(format!("RELEASE SAVEPOINT {name}")).await?;
    out
}
