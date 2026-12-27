//! Referential integrity switches (Rails `disable_referential_integrity` and
//! `check_all_foreign_keys_valid!`), written against the typed raw API.
//!
//! GAP: both are raw statements (`ALTER TABLE .. DISABLE TRIGGER ALL`,
//! `PRAGMA foreign_keys`): the typed DDL has no trigger switch.

use crate::error::{Dialect, Error, Result};
use crate::exec::{AsDbError, Primary};
use crate::migrate::reflect::Reflect;
use crate::raw;
use crate::render::quote::{dollar_block, ident as quote, text as lit};

/// Run `f` with foreign keys unenforced, then enforce them again.
///
/// PostgreSQL disables the triggers of every table (`DISABLE TRIGGER ALL`), which needs a
/// superuser. Without one the switch is skipped with a warning and the block still runs,
/// so a transaction is never broken by the attempt (Rails
/// `test_does_not_break_transactions`); a [`Error::ForeignKeyViolation`] from the block is
/// re-raised after the warning. SQLite flips `PRAGMA foreign_keys`, which belongs to one connection: on a pool use [`disable_referential_integrity_pinned`] (or pass a pinned `Connection` from `db.acquire()` and run the block on it), or the block's statements may use a connection that still enforces the keys. Errors that are not database errors bubble up untouched.
pub async fn disable_referential_integrity<E, T, Er, F>(db: &E, f: F) -> core::result::Result<T, Er>
where
    E: Primary,
    F: AsyncFnOnce() -> core::result::Result<T, Er>,
    Er: From<Error> + AsDbError,
{
    let (tables, switched) = switch_off(db).await?;
    let outcome = f().await;
    switch_on(db, &tables).await?;
    // Rails warns whenever the block raises `InvalidForeignKey`, whether or not the switch
    // worked, and names why it did not (`cause:`), then re-raises.
    if let Err(e) = &outcome
        && matches!(e.as_db_error(), Some(Error::ForeignKeyViolation(_)))
    {
        warn_not_disabled(switched);
    }
    outcome
}

/// Turn foreign-key enforcement off. The tables whose triggers were disabled (PostgreSQL) and
/// whether the switch worked (it does not without a superuser).
async fn switch_off<E: Primary>(db: &E) -> Result<(Vec<String>, bool)> {
    match db.dialect() {
        Dialect::Postgres => {
            let superuser = raw::query::<(i64,)>(
                "SELECT CASE WHEN rolsuper THEN 1 ELSE 0 END::bigint \
                 FROM pg_roles WHERE rolname = current_user",
            )
            .__in_first(db)
            .await?
            .is_some_and(|(n,)| n == 1);
            if !superuser {
                return Ok((Vec::new(), false));
            }
            let tables = db.schema().tables().await?;
            for table in &tables {
                raw::execute(&format!("ALTER TABLE {} DISABLE TRIGGER ALL", quote(table)))
                    .__in_run(db)
                    .await?;
            }
            Ok((tables, true))
        }
        Dialect::Sqlite => {
            raw::execute("PRAGMA foreign_keys = OFF")
                .__in_run(db)
                .await?;
            Ok((Vec::new(), true))
        }
    }
}

/// Turn foreign-key enforcement back on for what [`switch_off`] switched.
async fn switch_on<E: Primary>(db: &E, tables: &[String]) -> Result<()> {
    match db.dialect() {
        Dialect::Postgres => {
            for table in tables {
                raw::execute(&format!("ALTER TABLE {} ENABLE TRIGGER ALL", quote(table)))
                    .__in_run(db)
                    .await?;
            }
        }
        Dialect::Sqlite => {
            raw::execute("PRAGMA foreign_keys = ON")
                .__in_run(db)
                .await?;
        }
    }
    Ok(())
}

/// Rails' warning when a block raised a foreign-key error with the switch off or unavailable.
fn warn_not_disabled(switched: bool) {
    let cause = if switched {
        ""
    } else {
        "PG::InsufficientPrivilege: ERROR: permission denied: the role is not a superuser"
    };
    tracing::warn!(
        "WARNING: Rails was not able to disable referential integrity.\n\n\
         This is most likely caused due to missing permissions.\n\
         Rails needs superuser privileges to disable referential integrity.\n\n    \
         cause: {cause}\n"
    );
}

/// [`disable_referential_integrity`] on one connection taken from `db`: the block gets that
/// connection and runs every statement on it, so SQLite's per-connection `PRAGMA foreign_keys`
/// switch covers them (Rails' `disable_referential_integrity` is a method of one connection).
///
/// # Errors
/// The block's, or `Error::PoolTimeout` when no connection is free.
pub async fn disable_referential_integrity_pinned<T, Er, F>(
    db: &crate::exec::Db,
    f: F,
) -> core::result::Result<T, Er>
where
    F: AsyncFnOnce(&crate::exec::Connection) -> core::result::Result<T, Er>,
    Er: From<Error> + AsDbError,
{
    let conn = db.acquire().await?;
    disable_referential_integrity::<_, _, Er, _>(&conn, async || {
        crate::exec::scoped(&conn, async { f(&conn).await }).await
    })
    .await
}

/// Fail if any row of any table breaks a foreign key
/// (Rails `check_all_foreign_keys_valid!`): `Error::ForeignKeyViolation` on PostgreSQL, a
/// `Database` error (Rails `StatementInvalid`) on SQLite. PostgreSQL validates every foreign-key
/// constraint of every schema but the system ones, partitions excluded: a partitioned
/// table's constraint is validated through its parent.
pub async fn check_all_foreign_keys_valid<E: Primary>(db: &E) -> Result<()> {
    match db.dialect() {
        Dialect::Postgres => {
            let constraints = raw::query::<(String, String, String)>(
                "SELECT n.nspname::text, c.relname::text, con.conname::text \
                 FROM pg_constraint con \
                 JOIN pg_class c ON c.oid = con.conrelid \
                 JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE con.contype = 'f' AND NOT c.relispartition \
                 AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
                 ORDER BY 1, 2, 3",
            )
            .__in_all(db)
            .await?;
            // Rails' statement: mark the constraint not validated, then validate it, so a constraint
            // that PostgreSQL already holds valid is checked against the rows anyway. One `DO`
            // block is atomic: a failing validation leaves the flag as it was.
            for (schema, table, name) in constraints {
                let body = format!(
                    " BEGIN \
                     UPDATE pg_catalog.pg_constraint SET convalidated = false \
                     WHERE conname = {name_lit} AND connamespace = {schema_lit}::regnamespace \
                     AND conrelid = {rel_lit}::regclass; \
                     ALTER TABLE {schema}.{table} VALIDATE CONSTRAINT {name}; END ",
                    name_lit = lit(&name),
                    schema_lit = lit(&schema),
                    rel_lit = lit(&format!("{}.{}", quote(&schema), quote(&table))),
                    schema = quote(&schema),
                    table = quote(&table),
                    name = quote(&name),
                );
                raw::execute(&format!("DO {}", dollar_block(&body)))
                    .__in_run(db)
                    .await?;
            }
            Ok(())
        }
        Dialect::Sqlite => {
            // Rails raises `StatementInvalid` ("Foreign key violations found: a, b", a table once per
            // violating row), not `InvalidForeignKey`.
            let bad = raw::query::<(String,)>("SELECT \"table\" FROM pragma_foreign_key_check()")
                .__in_all(db)
                .await?;
            if bad.is_empty() {
                return Ok(());
            }
            let tables: Vec<String> = bad.into_iter().map(|(t,)| t).collect();
            Err(Error::Database(crate::error::DatabaseError {
                code: None,
                message: format!("Foreign key violations found: {}", tables.join(", ")),
                dialect: Dialect::Sqlite,
                statement: Some("PRAGMA foreign_key_check".into()),
                connection_pool: None,
                binds: None,
            }))
        }
    }
}
