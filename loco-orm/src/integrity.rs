//! Referential integrity switches (Rails `disable_referential_integrity` and
//! `check_all_foreign_keys_valid!`), written against the typed raw API.
//!
//! GAP (D1054): both are raw statements (`ALTER TABLE .. DISABLE TRIGGER ALL`,
//! `PRAGMA foreign_keys`): the typed DDL has no trigger switch.

use crate::error::{Dialect, Error, Result};
use crate::exec::{AsDbError, Primary};
use crate::migrate::reflect::Reflect;
use crate::model::Model;
use crate::raw;

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Run `f` with foreign keys unenforced, then enforce them again.
///
/// PostgreSQL disables the triggers of every table (`DISABLE TRIGGER ALL`), which needs a
/// superuser. Without one the switch is skipped with a warning and the block still runs,
/// so a transaction is never broken by the attempt (Rails
/// `test_does_not_break_transactions`); a [`Error::ForeignKeyViolation`] from the block is
/// re-raised after the warning. SQLite flips `PRAGMA foreign_keys`. Errors that are not database errors bubble up untouched.
pub async fn disable_referential_integrity<E, T, Er, F>(db: &E, f: F) -> core::result::Result<T, Er>
where
    E: Primary,
    F: AsyncFnOnce() -> core::result::Result<T, Er>,
    Er: From<Error> + AsDbError,
{
    let dialect = db.dialect();
    let mut tables = Vec::new();
    let mut switched = true;
    match dialect {
        Dialect::Postgres => {
            let superuser = raw::query::<(i64,)>(
                "SELECT CASE WHEN rolsuper THEN 1 ELSE 0 END::bigint \
                 FROM pg_roles WHERE rolname = current_user",
            )
            .first(db)
            .await?
            .is_some_and(|(n,)| n == 1);
            if superuser {
                tables = db.schema().tables().await?;
                for table in &tables {
                    raw::execute(&format!("ALTER TABLE {} DISABLE TRIGGER ALL", quote(table)))
                        .run(db)
                        .await?;
                }
            } else {
                switched = false;
            }
        }
        Dialect::Sqlite => {
            raw::execute("PRAGMA foreign_keys = OFF").run(db).await?;
        }
    }
    let outcome = f().await;
    match dialect {
        Dialect::Postgres => {
            for table in &tables {
                raw::execute(&format!("ALTER TABLE {} ENABLE TRIGGER ALL", quote(table)))
                    .run(db)
                    .await?;
            }
        }
        Dialect::Sqlite => {
            raw::execute("PRAGMA foreign_keys = ON").run(db).await?;
        }
    }
    if !switched
        && let Err(e) = &outcome
        && matches!(e.as_db_error(), Some(Error::ForeignKeyViolation(_)))
    {
        tracing::warn!(
            "WARNING: unable to disable referential integrity: the role is not a \
                     superuser. Foreign keys stay enforced inside the block."
        );
    }
    outcome
}

/// Fail with [`Error::ForeignKeyViolation`] if any row of any table breaks a foreign key
/// (Rails `check_all_foreign_keys_valid!`). PostgreSQL validates every foreign-key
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
            .all(db)
            .await?;
            for (schema, table, name) in constraints {
                raw::execute(&format!(
                    "ALTER TABLE {}.{} VALIDATE CONSTRAINT {}",
                    quote(&schema),
                    quote(&table),
                    quote(&name)
                ))
                .run(db)
                .await?;
            }
            Ok(())
        }
        Dialect::Sqlite => {
            let bad = raw::query::<(String,)>("SELECT \"table\" FROM pragma_foreign_key_check()")
                .first(db)
                .await?;
            match bad {
                None => Ok(()),
                Some((table,)) => Err(Error::ForeignKeyViolation(crate::error::Violation {
                    constraint: None,
                    message: format!("rows of `{table}` reference missing rows"),
                    table: Some(table),
                    column: None,
                })),
            }
        }
    }
}

// ---- truncate / truncate_tables (D1457) ----

/// Empty the table of `M` (Rails `connection.truncate(table)`).
pub async fn truncate<M: Model, E: Primary>(db: &E) -> Result<()> {
    truncate_tables(db, &[M::TABLE]).await
}

/// Empty every table in `tables` in one go (Rails `connection.truncate_tables(*names)`).
/// Names come from `Model::TABLE`. An empty list does nothing.
pub async fn truncate_tables<E: Primary>(db: &E, tables: &[&'static str]) -> Result<()> {
    if tables.is_empty() {
        return Ok(());
    }
    match db.dialect() {
        Dialect::Postgres => {
            let all: Vec<String> = tables.iter().map(|t| quote(t)).collect();
            raw::execute(&format!("TRUNCATE TABLE {}", all.join(", ")))
                .run(db)
                .await?;
        }
        Dialect::Sqlite => {
            for table in tables {
                raw::execute(&format!("DELETE FROM {}", quote(table)))
                    .run(db)
                    .await?;
                // `sqlite_sequence` exists only once an AUTOINCREMENT table has been made.
                let has_sequence = raw::query::<(i64,)>(
                    "SELECT COUNT(*) FROM sqlite_master WHERE name = 'sqlite_sequence'",
                )
                .first(db)
                .await?
                .is_some_and(|(n,)| n > 0);
                if has_sequence {
                    raw::execute("DELETE FROM sqlite_sequence WHERE name = $1")
                        .bind(*table)
                        .run(db)
                        .await?;
                }
            }
        }
    }
    Ok(())
}
