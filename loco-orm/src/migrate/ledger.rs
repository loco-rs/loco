//! The names of the tables the migrator keeps in a database, held by the `Db` (Rails'
//! `pool.schema_migration` and `pool.internal_metadata`), so that every task on it leaves them alone
//! and reads the right one.

use std::sync::{Mutex, PoisonError};

use super::reflect::Reflect as _;
use super::InternalMetadata;
use crate::error::{Dialect, Error, Result};
use crate::exec::{Db, Executor as _};
use crate::render::ddl::quote;

pub const LEDGER: &str = "schema_migrations";

/// What `ConnectOptions` says, and what the migrators on this database use.
#[derive(Debug, Default)]
pub struct OwnTables {
    ledger: Option<String>,
    metadata: Option<InternalMetadata>,
    environment: Option<String>,
    /// Each pair a migrator worked with, oldest first. Only migrators and tasks lock it.
    used: Mutex<Vec<(String, InternalMetadata)>>,
    /// The tables a `SchemaMigration` or an `InternalMetadata` of the app wrote here.
    written: Mutex<Vec<String>>,
}

impl OwnTables {
    pub(crate) fn new(
        ledger: Option<String>,
        metadata: Option<InternalMetadata>,
        environment: Option<String>,
    ) -> Self {
        Self {
            ledger,
            metadata,
            environment,
            used: Mutex::default(),
            written: Mutex::default(),
        }
    }

    pub(super) const fn configured_ledger(&self) -> Option<&String> {
        self.ledger.as_ref()
    }

    pub(super) const fn configured_metadata(&self) -> Option<&InternalMetadata> {
        self.metadata.as_ref()
    }

    pub(super) const fn environment(&self) -> Option<&String> {
        self.environment.as_ref()
    }

    /// A migrator works with these.
    pub(super) fn record(&self, ledger: &str, metadata: &InternalMetadata) {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        if !used
            .iter()
            .any(|(l, m)| l == ledger && m.table == metadata.table)
        {
            used.push((ledger.to_owned(), metadata.clone()));
        }
    }

    /// The app keeps versions or metadata of its own in `table`.
    pub(super) fn note_written(&self, table: &str) {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if !written.iter().any(|name| name == table) {
            written.push(table.to_owned());
        }
    }

    pub(super) fn written(&self) -> Vec<String> {
        let written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        written.clone()
    }

    /// Every pair known: the configured one first, then the used ones, newest first.
    pub(super) fn all(&self) -> Vec<(String, InternalMetadata)> {
        let mut all = vec![(
            self.ledger.clone().unwrap_or_else(|| LEDGER.to_owned()),
            self.metadata.clone().unwrap_or_default(),
        )];
        let used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        for (ledger, metadata) in used.iter().rev() {
            if !all
                .iter()
                .any(|(l, m)| l == ledger && m.table == metadata.table)
            {
                all.push((ledger.clone(), metadata.clone()));
            }
        }
        drop(used);
        all
    }

    /// The names in [`all`](Self::all), of either table, and what the app wrote.
    pub(super) fn names(&self) -> Vec<String> {
        self.all()
            .into_iter()
            .flat_map(|(ledger, metadata)| [ledger, metadata.table])
            .chain(self.written())
            .collect()
    }

    /// The ledgers the schema version can be in, the likeliest first: only the configured one when
    /// there is one.
    pub(super) fn ledgers(&self) -> Vec<String> {
        if let Some(ledger) = &self.ledger {
            return vec![ledger.clone()];
        }
        let mut names: Vec<String> = Vec::new();
        for (ledger, _) in self.all() {
            if !names.contains(&ledger) {
                names.push(ledger);
            }
        }
        names
    }
}

/// Whether a table with these columns, in order, is the ledger of a [`Migrator`](super::Migrator).
pub(super) fn is_ledger<'a>(columns: impl IntoIterator<Item = &'a str>) -> bool {
    let columns: Vec<_> = columns.into_iter().collect();
    // One made before conditional operations were recorded has no column for them.
    let columns = columns
        .strip_suffix(&["conditional_operations"])
        .unwrap_or(&columns);
    columns
        == [
            "version",
            "name",
            "applied_at",
            "dirty",
            "completed_operations",
        ]
}

/// The error for a table that is a ledger or metadata by its columns, under a name nothing gave.
pub(super) fn unknown(table: &str, what: &str) -> Error {
    Error::Configuration(format!(
        "`{table}` looks like a table the migrator keeps, but this database was not told its name, \
         so {what}. Name it with `ConnectOptions::ledger_table` or \
         `ConnectOptions::internal_metadata`"
    ))
}

/// The error for a table with the name of the ledger and other columns: one the app or another
/// tool keeps.
pub(super) fn foreign(table: &str, columns: &[String]) -> Error {
    Error::Configuration(format!(
        "`{table}` has the columns {}: it is not the table the migrator keeps its records in \
         (version, name, applied_at, dirty, completed_operations). Nothing was changed. If this is \
         the wrong database, correct the connection URL. If another tool keeps `{table}`, name \
         another one for the migrator with `ConnectOptions::ledger_table`",
        columns.join(", ")
    ))
}

impl Db {
    /// The table that records the migrations: `ConnectOptions::ledger_table`, else
    /// `schema_migrations` (Rails `schema_migrations_table_name`, affixes included).
    #[must_use]
    pub fn ledger_table_name(&self) -> &str {
        self.own_tables()
            .configured_ledger()
            .map_or(LEDGER, String::as_str)
    }

    /// Where the internal metadata is kept: `ConnectOptions::internal_metadata`, else
    /// `ar_internal_metadata`.
    #[must_use]
    pub fn internal_metadata(&self) -> InternalMetadata {
        self.own_tables()
            .configured_metadata()
            .cloned()
            .unwrap_or_default()
    }

    /// The ledger this database has: the configured one, else `schema_migrations`, else the one a
    /// migrator used last. With one candidate nothing is asked.
    pub(super) async fn ledger_in_use(&self) -> Result<String> {
        let mut names = self.own_tables().ledgers();
        if names.len() > 1 {
            for name in &names {
                if self.schema().table_exists(name).await? {
                    return Ok(name.clone());
                }
            }
        }
        Ok(names.swap_remove(0))
    }

    /// Every table that is the app's, in name order: all but the migrator's own. A table that
    /// must be a migrator's, but whose name nothing told, is `Error::Configuration`: `what` says what
    /// was not done.
    pub(super) async fn app_tables(&self, what: &str) -> Result<Vec<String>> {
        let sql = match self.dialect() {
            Dialect::Postgres => {
                "SELECT c.relname::text, \
                 (SELECT string_agg(a.attname::text, ',' ORDER BY a.attnum) FROM pg_attribute a \
                  WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped) \
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = ANY (current_schemas(false)) AND c.relkind IN ('r', 'p') \
                 ORDER BY c.relname"
            }
            Dialect::Sqlite => {
                "SELECT t.name, (SELECT group_concat(c.name, ',') FROM \
                 (SELECT name FROM pragma_table_info(t.name) ORDER BY cid) c) \
                 FROM pragma_table_list t WHERE t.schema <> 'temp' AND t.type = 'table' \
                 AND t.name NOT IN ('sqlite_sequence', 'sqlite_schema') ORDER BY t.name"
            }
        };
        let rows = self
            .__fetch(crate::ast::Statement {
                skip_cache: true,
                ..crate::ast::Statement::new(sql, vec![])
            })
            .await?;
        let mut tables = Vec::with_capacity(rows.len());
        for row in &rows {
            if let Some(name) = row.get_string(0)? {
                tables.push((name, row.get_string(1)?.unwrap_or_default()));
            }
        }
        let known = self.own_tables().all();
        let has_ledger = known.iter().any(|(l, _)| tables.iter().any(|t| t.0 == *l));
        let has_metadata = known
            .iter()
            .any(|(_, m)| tables.iter().any(|t| t.0 == m.table));
        tables.retain(|(name, _)| !known.iter().any(|(l, m)| l == name || m.table == *name));
        // Rails' ledger is one `version`: with a known ledger beside it, such a table is the app's.
        if let Some((name, _)) = tables.iter().find(|(_, columns)| {
            is_ledger(columns.split(',')) || (!has_ledger && columns == "version")
        }) {
            return Err(unknown(name, what));
        }
        if !has_metadata {
            for (name, columns) in &tables {
                if columns == "key,value,created_at,updated_at"
                    && self.holds_environment(name).await?
                {
                    return Err(unknown(name, what));
                }
            }
        }
        Ok(tables.into_iter().map(|(name, _)| name).collect())
    }

    async fn holds_environment(&self, table: &str) -> Result<bool> {
        let rows = self
            .__fetch(crate::ast::Statement {
                skip_cache: true,
                ..crate::ast::Statement::new(
                    format!("SELECT 1 FROM {} WHERE key = 'environment'", quote(table)),
                    vec![],
                )
            })
            .await?;
        Ok(!rows.is_empty())
    }
}
