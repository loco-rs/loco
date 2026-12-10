//! Structure dump, load and purge (`db:structure:dump`, `db:structure:load`, `db:purge`;
//! unit ST, D1003).
//!
//! SQLite is dumped from `sqlite_master` and loaded statement by statement, so it needs no
//! `sqlite3` binary. PostgreSQL runs `pg_dump` and `psql`, as Rails does, with typed options
//! instead of an `ENV` / hash of flags; the dump's header comments and `\restrict` lines are
//! removed so two dumps of one schema are byte-identical.

use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};
use crate::exec::{Db, Dialect};
use crate::raw;

/// A table left out of a structure dump.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IgnoreTable {
    /// This table.
    Named(String),
    /// Every table whose name starts with this.
    Prefix(String),
}

impl IgnoreTable {
    fn matches(&self, table: &str) -> bool {
        match self {
            Self::Named(name) => name == table,
            Self::Prefix(prefix) => table.starts_with(prefix.as_str()),
        }
    }
}

/// Options of a structure dump.
#[derive(Clone, Debug, Default)]
pub struct StructureDump {
    /// Tables to leave out.
    pub ignore_tables: Vec<IgnoreTable>,
    /// PostgreSQL schemas to dump (`pg_dump -n`); empty dumps every schema, as Rails does without a `schema_search_path`.
    pub schemas: Vec<String>,
    /// The connection's schema search path; dumped like `schemas` when `schemas` is empty
    /// (Rails' `schema_search_path` with `dump_schemas: :schema_search_path`).
    pub search_path: Vec<String>,
    /// Dump every schema, whatever `schemas` / `search_path` say (`dump_schemas: :all`).
    pub all_schemas: bool,
    /// Extra `pg_dump` flags (ignored on SQLite).
    pub extra_flags: Vec<String>,
    /// Extra flags keyed by driver (Rails' `structure_dump_flags: {postgresql: [..]}`): only
    /// the entry for this database's dialect is used, the others are ignored.
    pub driver_flags: Vec<(Dialect, Vec<String>)>,
    /// Environment variables for `pg_dump` (`PGSSLMODE`, `PGSSLCERT`, ..); ignored on SQLite.
    pub env: Vec<(String, String)>,
}

impl StructureDump {
    /// Dump the schemas named by a comma-separated list, as Rails reads `schema_search_path`
    /// or a `dump_schemas` string (`"foo, bar"`); blanks are ignored. `"all"` and an empty
    /// string select every schema, like `dump_schemas: :all`.
    #[must_use]
    pub fn schemas_from(mut self, list: &str) -> Self {
        self.schemas = list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(str::to_owned)
            .collect();
        self
    }

    /// Set `extra_flags` from per-driver flag lists, as Rails' `structure_dump_flags` hash
    /// (`{ mysql2: [..], postgresql: [..] }`): only the entry for this database's driver
    /// (`postgresql` / `postgres`, `sqlite3` / `sqlite`) is used; the others are ignored.
    #[must_use]
    pub fn flags_by_driver<I, S>(mut self, url: &str, flags: I) -> Self
    where
        I: IntoIterator<Item = (S, Vec<String>)>,
        S: AsRef<str>,
    {
        self.extra_flags = driver_flags(url, flags);
        self
    }
}

fn driver_flags<I, S>(url: &str, flags: I) -> Vec<String>
where
    I: IntoIterator<Item = (S, Vec<String>)>,
    S: AsRef<str>,
{
    let names: &[&str] = match crate::driver::dialect_of(url) {
        Ok(Dialect::Postgres) => &["postgresql", "postgres"],
        Ok(Dialect::Sqlite) => &["sqlite3", "sqlite"],
        Err(_) => &[],
    };
    flags
        .into_iter()
        .find(|(k, _)| names.iter().any(|n| k.as_ref().eq_ignore_ascii_case(n)))
        .map(|(_, v)| v)
        .unwrap_or_default()
}

impl StructureLoad {
    /// Set `extra_flags` from per-driver flag lists; see [`StructureDump::flags_by_driver`].
    #[must_use]
    pub fn flags_by_driver<I, S>(mut self, url: &str, flags: I) -> Self
    where
        I: IntoIterator<Item = (S, Vec<String>)>,
        S: AsRef<str>,
    {
        self.extra_flags = driver_flags(url, flags);
        self
    }
}

/// Options of a structure load.
#[derive(Clone, Debug, Default)]
pub struct StructureLoad {
    /// Extra `psql` flags (ignored on SQLite).
    pub extra_flags: Vec<String>,
    /// Extra flags keyed by driver (`structure_load_flags: {postgresql: [..]}`): only this
    /// database's dialect's entry is used.
    pub driver_flags: Vec<(Dialect, Vec<String>)>,
    /// Environment variables for `psql` (`PGSSLMODE`, ..); ignored on SQLite.
    pub env: Vec<(String, String)>,
}

fn flags_for(
    by_driver: &[(Dialect, Vec<String>)],
    dialect: Dialect,
) -> impl Iterator<Item = &String> {
    by_driver
        .iter()
        .filter(move |(d, _)| *d == dialect)
        .flat_map(|(_, flags)| flags)
}

fn failure(message: impl Into<String>) -> Error {
    Error::Configuration(message.into())
}

/// Remove what makes two dumps of one schema differ: the leading comment block and blank
/// lines, and the `\restrict` / `\unrestrict` lines newer `pg_dump` writes.
#[must_use]
pub fn clean_pg_dump(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut header = true;
    let mut skip_blank = false;
    for line in text.lines() {
        if line.starts_with("\\restrict ") {
            continue;
        }
        if line.starts_with("\\unrestrict ") {
            skip_blank = true;
            continue;
        }
        if header && (line.is_empty() || line.starts_with("--")) {
            continue;
        }
        if skip_blank && line.is_empty() {
            skip_blank = false;
            continue;
        }
        skip_blank = false;
        header = false;
        out.push_str(line);
        out.push('\n');
    }
    out
}

impl Db {
    /// The database's character set (`db:charset`): PostgreSQL `SHOW server_encoding`,
    /// SQLite `PRAGMA encoding`.
    ///
    /// # Errors
    /// The database's.
    pub async fn charset(&self) -> Result<String> {
        let sql = match self.dialect() {
            Dialect::Postgres => "SHOW server_encoding",
            Dialect::Sqlite => "PRAGMA encoding",
        };
        Ok(raw::query::<(String,)>(sql).one(self).await?.0)
    }

    /// The database's collation (`db:collation`): PostgreSQL's `datcollate`; SQLite has no
    /// database-wide one and answers `None`.
    ///
    /// # Errors
    /// The database's.
    pub async fn collation(&self) -> Result<Option<String>> {
        match self.dialect() {
            Dialect::Sqlite => Ok(None),
            Dialect::Postgres => Ok(Some(
                raw::query::<(String,)>(
                    "SELECT datcollate FROM pg_database WHERE datname = current_database()",
                )
                .one(self)
                .await?
                .0,
            )),
        }
    }
}

/// `db:purge`: drop the database and create it again, empty. `true` when it existed.
/// Other sessions on a PostgreSQL database are ended first (Rails clears its active
/// connections before it drops), so a pool the app still holds does not block the purge.
///
/// # Errors
/// When the URL is unusable or the server refuses.
pub async fn purge(url: &str) -> Result<bool> {
    let existed = Db::drop_database_forced(url).await?;
    Db::create_database(url, None).await?;
    Ok(existed)
}

/// `db:structure:dump`: write the schema (no data) of the database at `url` to `path`.
///
/// # Errors
/// The database's, a missing `pg_dump`, or `pg_dump` failing (its status and stderr).
pub async fn dump(url: &str, path: &Path, options: &StructureDump) -> Result<()> {
    match crate::driver::dialect_of(url)? {
        Dialect::Sqlite => {
            let db = Db::connect(url).await?;
            let rows = raw::query::<(String, String)>(
                "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL \
                 AND name NOT LIKE 'sqlite_%' ORDER BY rowid",
            )
            .all(&db)
            .await;
            db.close().await;
            let mut text = String::new();
            for (name, sql) in rows? {
                // An index or trigger belongs to its table's ignore rule through its own name
                // only; Rails' `.schema` filter works the same way.
                if options.ignore_tables.iter().any(|i| i.matches(&name)) {
                    continue;
                }
                text.push_str(&sql);
                text.push_str(";\n");
            }
            std::fs::write(path, text).map_err(|e| failure(e.to_string()))
        }
        Dialect::Postgres => {
            let mut command = Command::new("pg_dump");
            command.args(["-s", "-x", "-O", "-f"]).arg(path);
            for table in &options.ignore_tables {
                match table {
                    IgnoreTable::Named(name) => command.args(["-T", name]),
                    // `pg_dump -T` takes a pattern; `_` is literal there, `*` is the wildcard.
                    IgnoreTable::Prefix(prefix) => command.args(["-T", &format!("{prefix}*")]),
                };
            }
            let schemas = if options.all_schemas {
                &[][..]
            } else if options.schemas.is_empty() {
                &options.search_path[..]
            } else {
                &options.schemas[..]
            };
            for schema in schemas {
                command.args(["-n", schema]);
            }
            command
                .args(&options.extra_flags)
                .args(flags_for(&options.driver_flags, Dialect::Postgres))
                .arg(url);
            command.envs(options.env.iter().map(|(k, v)| (k, v)));
            let out = command
                .output()
                .map_err(|e| failure(format!("could not run pg_dump: {e}")))?;
            if !out.status.success() {
                return Err(failure(format!(
                    "failed to dump the structure: {}",
                    String::from_utf8_lossy(&out.stderr)
                )));
            }
            let text = std::fs::read_to_string(path).map_err(|e| failure(e.to_string()))?;
            std::fs::write(path, clean_pg_dump(&text)).map_err(|e| failure(e.to_string()))
        }
    }
}

/// The statements of a SQLite structure file: a line ending in `;` closes a statement, except
/// inside a `CREATE TRIGGER` body, which closes at `END;`.
fn sqlite_statements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        current.push_str(line);
        current.push('\n');
        let done = line.trim_end().ends_with(';')
            && (!current.to_ascii_uppercase().contains("CREATE TRIGGER")
                || line.trim_end().to_ascii_uppercase().ends_with("END;"));
        if done {
            out.push(std::mem::take(&mut current).trim().to_owned());
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_owned());
    }
    out.retain(|s| s != ";");
    out
}

/// `db:structure:load`: run the file at `path` against the database at `url`. SQLite reads a
/// file written by [`dump`] (statements end in `;` and a blank line); PostgreSQL runs `psql`.
///
/// # Errors
/// The database's, a missing `psql`, or `psql` failing.
pub async fn load(url: &str, path: &Path) -> Result<()> {
    load_with(url, path, &StructureLoad::default()).await
}

/// [`load`] with `psql` flags and environment.
///
/// # Errors
/// As [`load`].
pub async fn load_with(url: &str, path: &Path, options: &StructureLoad) -> Result<()> {
    match crate::driver::dialect_of(url)? {
        Dialect::Sqlite => {
            let text = std::fs::read_to_string(path).map_err(|e| failure(e.to_string()))?;
            let db = Db::connect(url).await?;
            for statement in sqlite_statements(&text) {
                if let Err(e) = raw::execute(&statement).run(&db).await {
                    db.close().await;
                    return Err(e);
                }
            }
            db.close().await;
            Ok(())
        }
        Dialect::Postgres => {
            let out = Command::new("psql")
                .args(["-v", "ON_ERROR_STOP=1", "-q", "-X", "-f"])
                .arg(path)
                .args(&options.extra_flags)
                .args(flags_for(&options.driver_flags, Dialect::Postgres))
                .arg(url)
                .envs(options.env.iter().map(|(k, v)| (k, v)))
                .output()
                .map_err(|e| failure(format!("could not run psql: {e}")))?;
            if out.status.success() {
                Ok(())
            } else {
                Err(failure(format!(
                    "failed to load the structure: {}",
                    String::from_utf8_lossy(&out.stderr)
                )))
            }
        }
    }
}
