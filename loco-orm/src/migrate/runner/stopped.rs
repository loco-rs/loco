//! A migration outside a transaction that stopped half way: what it did, what is left of it, and
//! the invalid indexes a failed `CREATE INDEX CONCURRENTLY` leaves behind.

use loco_orm_macros::boxed;

use super::{Migrator, Session};
use crate::error::{Dialect, Result};
use crate::migrate::Direction;
use crate::render::ddl::quote;
use crate::types::Bind;

/// A migration recorded as stopped half way ([`Migrator::stopped`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StoppedMigration {
    /// The migration's version number.
    pub version: i64,
    /// The migration's name (`create_posts`), as recorded.
    pub name: String,
    /// The operations that ran (`add_index posts`).
    pub completed: Vec<String>,
    /// The operations that did not run to their end; the first is the one that failed. Empty,
    /// as `completed` is, when the migration is not in the code.
    pub remaining: Vec<String>,
    /// The indexes the failed operation left invalid: PostgreSQL maintains them and never reads
    /// them. [`Migrator::drop_invalid_indexes`] drops them.
    pub invalid_indexes: Vec<String>,
    /// Once the invalid indexes are dropped, nothing the migration did is in the database: its
    /// first operation failed, and was one statement or built an index.
    pub nothing_ran: bool,
}

impl Migrator<'_> {
    /// The migration that is recorded as stopped half way, if there is one. The ledger does not
    /// say which way it was run: `direction` does, and decides what its operations are.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or the migration cannot be run in `direction`.
    #[boxed]
    pub async fn stopped(&self, direction: Direction) -> Result<Option<StoppedMigration>> {
        let entries = self.entries()?;
        self.with_session(async |s| {
            let rows = s.rows().await?;
            let Some((version, row)) = rows.iter().find(|(_, r)| r.dirty) else {
                return Ok(None);
            };
            let mut stopped = StoppedMigration {
                version: *version,
                name: row.name.clone(),
                completed: Vec::new(),
                remaining: Vec::new(),
                invalid_indexes: Vec::new(),
                nothing_ran: false,
            };
            let Some(entry) = entries.iter().find(|e| e.version == *version) else {
                return Ok(Some(stopped));
            };
            let planned = self.planned_again(s, entry, direction, &rows).await?;
            let done = usize::try_from(row.completed_operations).unwrap_or(usize::MAX);
            for (at, op) in planned.into_iter().enumerate() {
                if at < done {
                    stopped.completed.push(op.description);
                    continue;
                }
                stopped.remaining.push(op.description.clone());
                if at == done {
                    let one = op.statements.len() == 1 && op.data.is_empty();
                    let mut built = false;
                    for index in &op.concurrent_indexes {
                        match s.index_state(index).await? {
                            Some(false) => stopped.invalid_indexes.push(index.clone()),
                            Some(true) => built = true,
                            None => {}
                        }
                    }
                    // An index with a comment is two statements; the comment needs the index.
                    let index_only = !op.concurrent_indexes.is_empty() && !built;
                    stopped.nothing_ran = done == 0 && (one || index_only);
                }
            }
            Ok(Some(stopped))
        })
        .await
    }

    /// `DROP INDEX CONCURRENTLY` of the [`invalid_indexes`](StoppedMigration::invalid_indexes)
    /// of `stopped`. An index that has become valid since is left alone.
    ///
    /// # Errors
    ///
    /// When an index cannot be dropped.
    #[boxed]
    pub async fn drop_invalid_indexes(&self, stopped: &StoppedMigration) -> Result<()> {
        self.with_session(async |s| {
            for index in &stopped.invalid_indexes {
                if s.index_state(index).await? == Some(false) {
                    s.execute(format!("DROP INDEX CONCURRENTLY {}", quote(index)))
                        .await?;
                }
            }
            Ok(())
        })
        .await
    }
}

impl Session {
    /// Whether the index is valid: `Some(false)` when `CREATE INDEX CONCURRENTLY` left it
    /// unfinished, `None` when there is none. SQLite has no invalid indexes and is not asked.
    async fn index_state(&self, index: &str) -> Result<Option<bool>> {
        if self.dialect != Dialect::Postgres {
            return Ok(None);
        }
        let rows = self
            .fetch(
                "SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass($1)",
                vec![Bind::Text(quote(index))],
            )
            .await?;
        match rows.first() {
            Some(row) => row.get_bool(0),
            None => Ok(None),
        }
    }
}
