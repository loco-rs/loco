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

use loco_orm::{raw, Current, Db, Executor, Primary, Role};

/// Writes the async methods of an `#[async_trait]` trait that run a statement, each as a call of
/// the function that has its body: `fn get['a](key: &'a str) -> T = get_boxed;`, with one lifetime
/// for each reference among the arguments.
///
/// `#[async_trait]` gives each method bounds of its own on those lifetimes, and the compiler then
/// proves again for each that the future of a statement is `Send`. The functions have one lifetime
/// and no bounds, so it proves that once. The box is the one the trait asks for.
macro_rules! boxed_methods {
    ($(fn $name:ident[$($l:lifetime),*]($($arg:ident: $ty:ty),*) -> $ret:ty = $body:ident;)*) => {$(
        fn $name<'s, $($l,)* 'f>(
            &'s self,
            $($arg: $ty),*
        ) -> futures_util::future::BoxFuture<'f, $ret>
        where
            's: 'f,
            $($l: 'f,)*
            Self: 'f,
        {
            self.$body($($arg),*)
        }
    )*};
}
pub(crate) use boxed_methods;

/// Whether PostgreSQL has the table or index `name` on its search path.
pub async fn pg_relation_exists<E: Primary>(conn: &E, name: &str) -> loco_orm::Result<bool> {
    let (there,) = raw::query::<(bool,)>("SELECT to_regclass(?) IS NOT NULL")
        .portable()
        .bind(name)
        .one()
        .on(conn)
        .await?;
    Ok(there)
}

/// Whether the current task is inside a transaction block on `db`'s pool, so
/// that `.on(&db)` joins it. A task in no scope at all is not.
pub fn in_block_on(db: &Db) -> bool {
    let Some(current) = Current::__peek() else {
        return false;
    };
    current.transaction_uuid().is_some() && in_scope_of(db)
}

/// Whether the current task's statements run where `db`'s do: its scope is on
/// `db`'s pool and, when `db` is a test's (all on one connection, in a
/// transaction), in that transaction. A task in no scope at all is not.
pub fn runs_on(db: &Db) -> bool {
    let in_block = || Current::__peek().is_some_and(|c| c.transaction_uuid().is_some());
    in_scope_of(db) && (!db.is_pinned() || in_block())
}

/// [`runs_on`] for the code that runs in `scope`.
pub fn runs_in(scope: &Db, db: &Db) -> bool {
    scope.pool_id(Role::Writing) == db.pool_id(Role::Writing)
        && (!db.is_pinned() || scope.transaction_uuid().is_some())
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
    // In a test every task shares the connection: a transaction keeps the
    // others' statements out of the savepoint.
    if db.is_pinned() {
        let block = db.begin().await?;
        let out = f().await;
        if out.is_ok() {
            block.commit().await?;
        } else {
            block.rollback().await?;
        }
        return out;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A test's tasks share one connection: what another task writes while
    /// `contained` runs is not undone with it.
    async fn contained_undoes_only_its_own_writes_in_a_test(url: &str) {
        let db = Db::connect(url).await.unwrap().pinned().await.unwrap();
        let insert = async |n: i32, db: &Db| {
            raw::execute(&format!("INSERT INTO contained_rows (n) VALUES ({n})"))
                .run()
                .on(db)
                .await
        };
        raw::execute("CREATE TABLE contained_rows (n integer)")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.scope(async {
            let mut other = None;
            let failed: loco_orm::Result<()> = contained(&db, "test", async || {
                insert(1, &db).await?;
                other = Some(crate::spawn(async move {
                    raw::execute("INSERT INTO contained_rows (n) VALUES (2)")
                        .run()
                        .await
                }));
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                raw::execute("INSERT INTO no_such_table (n) VALUES (1)")
                    .run()
                    .on(&db)
                    .await
                    .map(|_| ())
            })
            .await;
            assert!(failed.is_err());
            other.unwrap().await.unwrap().unwrap();
        })
        .await;
        let rows: Vec<(i32,)> = raw::query("SELECT n FROM contained_rows")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows, [(2,)]);
    }

    #[tokio::test]
    async fn contained_undoes_only_its_own_writes_in_a_test_sqlite() {
        contained_undoes_only_its_own_writes_in_a_test("sqlite::memory:").await;
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn contained_undoes_only_its_own_writes_in_a_test_postgres() {
        let (url, _guard) = crate::tests_cfg::postgres::setup_postgres_database().await;
        contained_undoes_only_its_own_writes_in_a_test(&url).await;
    }
}
