//! Rails `truncate` / `truncate_tables`: empty tables without a `WHERE`, resetting their
//! key counters where the database does so (D1457).
//!
//! PostgreSQL runs one `TRUNCATE TABLE a, b` (the key sequences are left alone, as in Rails;
//! use `schema().reset_pk_sequence` to rewind one). SQLite has no `TRUNCATE`: each table is
//! emptied with `DELETE FROM` and its `AUTOINCREMENT` counter is cleared.

use crate::error::{Dialect, Result};
use crate::exec::Primary;
use crate::model::Model;
use crate::raw;

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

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
