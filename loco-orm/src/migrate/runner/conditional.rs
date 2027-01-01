//! Operations with `if_exists` or `if_not_exists`: what the database has of them before they
//! run, and where the ledger keeps what they did.

use super::{quote, text, Migrator, Session};
use crate::ast::ddl::{DdlOp, ForeignKeyDef, IndexDef};
use crate::error::{Dialect, Error, Result};
use crate::exec::Erased;
use crate::migrate::catalog::{acts_on, asked, undoes, Catalog};
use crate::migrate::schema::Op;
use crate::migrate::{live, missing_index_column};
use crate::render::ddl::{quote_table, split_table_name};

/// The ledger's column for them: a line for each, in order (`ran column notes.body`), as
/// [`lines`](crate::migrate::catalog::lines) writes it.
pub(super) const COLUMN: &str = "conditional_operations";

/// Whether the database has to be asked about `step`, of `op`.
fn is_probed(op: &Op, dialect: Dialect) -> bool {
    asked(op).any(|step| dialect == Dialect::Postgres || !postgres_only(step))
}

/// A schema, a type or an extension: SQLite has none, and nothing runs there.
const fn postgres_only(step: &DdlOp) -> bool {
    matches!(
        step,
        DdlOp::CreateSchema { .. }
            | DdlOp::DropSchema { .. }
            | DdlOp::CreateEnum { .. }
            | DdlOp::DropEnum { .. }
            | DdlOp::EnableExtension { .. }
            | DdlOp::DisableExtension { .. }
    )
}

/// Where the operations are cut: what comes before a conditional operation runs first, and only
/// then is the database asked about it. SQLite reads a table again before it undoes a conditional
/// operation on it, when an `execute()` came first. The first part starts at 0.
pub(super) fn parts(ops: &[Op], dialect: Dialect) -> Vec<std::ops::Range<usize>> {
    let executes = |op: &Op| op.steps.iter().any(|s| matches!(s, DdlOp::Execute(_)));
    let mut starts = vec![0];
    let mut read_old = ops.first().is_some_and(executes);
    for (at, op) in ops.iter().enumerate().skip(1) {
        let read_again = dialect == Dialect::Sqlite && read_old && op.steps.iter().any(undoes);
        if read_again || is_probed(op, dialect) {
            starts.push(at);
            read_old = false;
        }
        read_old |= executes(op);
    }
    let ends = starts.iter().skip(1).copied().chain([ops.len()]);
    starts
        .iter()
        .copied()
        .zip(ends)
        .map(|(a, b)| a..b)
        .collect()
}

/// The table a step on a table's columns, indexes or constraints is about.
fn table_of(step: &DdlOp) -> Option<&str> {
    match step {
        DdlOp::AddIndex(IndexDef { table, .. })
        | DdlOp::RemoveIndex(IndexDef { table, .. })
        | DdlOp::AddForeignKey(ForeignKeyDef { table, .. })
        | DdlOp::RemoveForeignKey(ForeignKeyDef { table, .. })
        | DdlOp::AddCheck { table, .. }
        | DdlOp::RemoveCheck { table, .. }
        | DdlOp::AddColumn { table, .. }
        | DdlOp::RemoveColumn { table, .. } => Some(table),
        _ => None,
    }
}

impl Migrator<'_> {
    /// Ask the database about the conditional steps of `ops`, which run next.
    pub(super) async fn ask(&self, s: &Session, ops: &[Op], catalog: &mut Catalog) -> Result<()> {
        for step in ops.iter().flat_map(asked) {
            if s.dialect != Dialect::Postgres && postgres_only(step) {
                continue;
            }
            let acts = s.has_work(step).await?;
            catalog.told(step, acts);
        }
        Ok(())
    }
}

impl Session {
    async fn finds(&self, sql: String) -> Result<bool> {
        Ok(!self.fetch(sql, Vec::new()).await?.is_empty())
    }

    /// Whether the conditional `step` has something to do in this database.
    async fn has_work(&self, step: &DdlOp) -> Result<bool> {
        if let Some(table) = table_of(step) {
            if let DdlOp::AddIndex(index) = step
                && self.has_index(index).await?
            {
                return Ok(false);
            }
            let live = live::read(Erased::new(&self.conn), table, false, &[]).await?;
            return Ok(acts_on(step, live, self.dialect));
        }
        let pg = self.dialect == Dialect::Postgres;
        Ok(match step {
            DdlOp::CreateTable { def, .. } if pg => {
                let (schema, name) = split_table_name(&def.name);
                let schema = match schema {
                    _ if def.temporary => "pg_my_temp_schema()".to_owned(),
                    Some(schema) => format!("to_regnamespace({})", text(&quote(&schema))),
                    None => "to_regnamespace(quote_ident(current_schema()))".to_owned(),
                };
                !self
                    .finds(format!(
                        "SELECT 1::bigint FROM pg_class WHERE relname = {} AND relnamespace = {schema}",
                        text(&name)
                    ))
                    .await?
            }
            DdlOp::CreateTable { def, .. } => {
                let master = if def.temporary {
                    "sqlite_temp_master"
                } else {
                    "sqlite_master"
                };
                !self.finds(sqlite_object(master, &def.name)).await?
            }
            DdlOp::DropTable { name, .. } if pg => {
                self.finds(format!(
                    "SELECT 1::bigint WHERE to_regclass({}) IS NOT NULL",
                    text(&quote_table(name))
                ))
                .await?
            }
            DdlOp::DropTable { name, .. } => {
                self.finds(sqlite_object("sqlite_master", name)).await?
                    || self
                        .finds(sqlite_object("sqlite_temp_master", name))
                        .await?
            }
            // With `force` the schema there is dropped first.
            DdlOp::CreateSchema { force: true, .. } => true,
            DdlOp::CreateSchema { name, .. } => !self.has_schema(name).await?,
            DdlOp::DropSchema { name, .. } => self.has_schema(name).await?,
            DdlOp::CreateEnum { name, .. } => {
                let (schema, name) = split_table_name(name);
                let schema = schema.map_or_else(|| "current_schema()".to_owned(), |s| text(&s));
                !self
                    .finds(format!(
                        "SELECT 1::bigint FROM pg_type t JOIN pg_namespace n \
                         ON t.typnamespace = n.oid WHERE t.typname = {} AND n.nspname = {schema}",
                        text(&name)
                    ))
                    .await?
            }
            DdlOp::DropEnum { name, .. } => {
                self.finds(format!(
                    "SELECT 1::bigint WHERE to_regtype({}) IS NOT NULL",
                    text(&quote_table(name))
                ))
                .await?
            }
            DdlOp::EnableExtension { name, .. } => !self.has_extension(name).await?,
            DdlOp::DisableExtension { name, .. } => self.has_extension(name).await?,
            _ => true,
        })
    }

    async fn has_schema(&self, name: &str) -> Result<bool> {
        self.finds(format!(
            "SELECT 1::bigint FROM pg_namespace WHERE nspname = {}",
            text(name)
        ))
        .await
    }

    async fn has_extension(&self, name: &str) -> Result<bool> {
        self.finds(format!(
            "SELECT 1::bigint FROM pg_extension WHERE extname = {}",
            text(name.rsplit('.').next().unwrap_or(name))
        ))
        .await
    }

    /// Whether `CREATE INDEX IF NOT EXISTS` finds the name taken. An index has its name for
    /// itself in the whole schema, not only on its table.
    async fn has_index(&self, index: &IndexDef) -> Result<bool> {
        self.finds(match self.dialect {
            Dialect::Postgres => format!(
                "SELECT 1::bigint FROM pg_class i JOIN pg_class t ON i.relnamespace = t.relnamespace \
                 WHERE t.oid = to_regclass({}) AND i.relname = {}",
                text(&quote_table(&index.table)),
                text(&index.name)
            ),
            Dialect::Sqlite => format!(
                "SELECT 1 FROM (SELECT type, name FROM sqlite_master UNION ALL \
                 SELECT type, name FROM sqlite_temp_master) \
                 WHERE type = 'index' AND name = {} COLLATE NOCASE",
                text(&index.name)
            ),
        })
        .await
    }

    /// SQLite reads the quoted name of a column that is not there as a text, and makes the
    /// index: refuse it, as PostgreSQL does.
    pub(super) async fn check_index_columns(&self, index: &IndexDef) -> Result<()> {
        let rows = self
            .fetch(
                format!(
                    "SELECT name FROM pragma_table_xinfo({})",
                    text(&index.table)
                ),
                Vec::new(),
            )
            .await?;
        let mut columns = Vec::new();
        for row in &rows {
            columns.extend(row.get_string(0)?);
        }
        if columns.is_empty() {
            return Ok(()); // no such table: SQLite says so
        }
        let columns: Vec<_> = columns.iter().map(String::as_str).collect();
        missing_index_column(index, &columns)
    }

    /// Whether the ledger has [`COLUMN`]. One made before there was such a column gets it with
    /// the first migration that needs it ([`keep_outcomes`](Self::keep_outcomes)).
    pub(super) async fn keeps_outcomes(&self) -> Result<bool> {
        if self.outcomes.get().is_none() && self.ledger_columns().await?.iter().any(|c| c == COLUMN)
        {
            let _ = self.outcomes.set(());
        }
        Ok(self.outcomes.get().is_some())
    }

    /// Give the ledger its [`COLUMN`], outside any transaction. `Some` is why it has none.
    pub(super) async fn keep_outcomes(&self) -> Result<Option<Error>> {
        if self.keeps_outcomes().await? {
            return Ok(None);
        }
        let added = self
            .execute(format!(
                "ALTER TABLE {} ADD COLUMN {} text",
                quote(&self.table),
                quote(COLUMN)
            ))
            .await;
        // Another run may have been first.
        if self.keeps_outcomes().await? {
            return Ok(None);
        }
        Ok(added.err())
    }
}

/// A table or view of SQLite by its name, which has no case there.
fn sqlite_object(master: &str, name: &str) -> String {
    format!(
        "SELECT 1 FROM {} WHERE type IN ('table', 'view') AND name = {} COLLATE NOCASE",
        quote(master),
        text(name)
    )
}
