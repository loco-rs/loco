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

use loco_orm::{raw, Current, Db, Executor, Role};

/// Whether the current task is inside a transaction block on `db`'s pool, so
/// that `.on(&db)` joins it. A task in no scope at all is not.
pub(crate) fn in_block_on(db: &Db) -> bool {
    let Ok(current) = Current::get() else {
        return false;
    };
    current.transaction_uuid().is_some()
        && Current::db().is_some_and(|c| c.pool_id(Role::Writing) == db.pool_id(Role::Writing))
}

/// Runs `f`, inside a savepoint named `name` when it joins a block on `db`:
/// a failure of `f` rolls back to the savepoint and leaves the block usable
/// (on Postgres a failed statement otherwise aborts the whole transaction).
/// Outside a block `f` runs as is.
///
/// # Errors
///
/// `f`'s error, or the savepoint's own.
pub(crate) async fn contained<T, E>(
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
    let run = async |sql: String| raw::execute(&sql).run().on(db).await.map(|_| ());
    run(format!("SAVEPOINT {name}")).await?;
    let out = f().await;
    if out.is_err() {
        run(format!("ROLLBACK TO SAVEPOINT {name}")).await?;
    }
    run(format!("RELEASE SAVEPOINT {name}")).await?;
    out
}
