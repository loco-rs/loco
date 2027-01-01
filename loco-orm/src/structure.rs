//! Structure dump, load and purge (`db:structure:dump`, `db:structure:load`,
//! `db:purge`).
//!
//! SQLite is dumped from `sqlite_master` and loaded statement by statement, so it needs no
//! `sqlite3` binary. PostgreSQL runs `pg_dump` and `psql`, as Rails does, with typed options
//! instead of an `ENV` / hash of flags; the dump's header comments and `\restrict` lines are
//! removed so two dumps of one schema are byte-identical.

use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};
use crate::exec::{Db, Dialect};
use crate::migrate::reflect::Reflect;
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
#[derive(Clone, Default)]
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

/// Without a password in `env`.
impl std::fmt::Debug for StructureDump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StructureDump")
            .field("ignore_tables", &self.ignore_tables)
            .field("schemas", &self.schemas)
            .field("search_path", &self.search_path)
            .field("all_schemas", &self.all_schemas)
            .field("extra_flags", &self.extra_flags)
            .field("driver_flags", &self.driver_flags)
            .field("env", &crate::exec::Settings(&self.env))
            .finish()
    }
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
#[derive(Clone, Default)]
pub struct StructureLoad {
    /// Extra `psql` flags (ignored on SQLite).
    pub extra_flags: Vec<String>,
    /// Extra flags keyed by driver (`structure_load_flags: {postgresql: [..]}`): only this
    /// database's dialect's entry is used.
    pub driver_flags: Vec<(Dialect, Vec<String>)>,
    /// Environment variables for `psql` (`PGSSLMODE`, ..); ignored on SQLite.
    pub env: Vec<(String, String)>,
}

/// Without a password in `env`.
impl std::fmt::Debug for StructureLoad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StructureLoad")
            .field("extra_flags", &self.extra_flags)
            .field("driver_flags", &self.driver_flags)
            .field("env", &crate::exec::Settings(&self.env))
            .finish()
    }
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
    pub async fn charset(&self) -> Result<String> {
        match self.dialect() {
            Dialect::Postgres => self.schema().encoding().await,
            Dialect::Sqlite => Ok(raw::query::<(String,)>("PRAGMA encoding")
                .__in_one(self)
                .await?
                .0),
        }
    }

    /// The database's collation (`db:collation`): PostgreSQL's `datcollate`; SQLite has no
    /// database-wide one and answers `None`.
    pub async fn collation(&self) -> Result<Option<String>> {
        match self.dialect() {
            Dialect::Sqlite => Ok(None),
            Dialect::Postgres => self.schema().collation().await.map(Some),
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
            // Rails runs `sqlite3 .. .schema --nosys`; when that does not succeed the error is the
            // command line.
            let failed = |_: Error| {
                let command = dump_command(url, path, options).unwrap_or_default();
                let (tool, rest) = command.split_once(' ').unwrap_or(("sqlite3", ""));
                failure(execution_failed(tool, &[rest.to_owned()], ""))
            };
            let db = Db::connect(url).await.map_err(failed)?;
            let rows = raw::query::<(String, String)>(
                "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL \
                 AND name NOT LIKE 'sqlite_%' AND tbl_name NOT IN \
                 (SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'shadow') \
                 ORDER BY rowid",
            )
            .__in_all(&db)
            .await;
            db.close().await;
            let rows = rows.map_err(failed)?;
            let mut text = String::new();
            for (name, sql) in rows {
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
            let (env, args) = pg_dump_args(url, path, options)?;
            let mut command = Command::new("pg_dump");
            command.args(&args);
            command.envs(env.iter().map(|(k, v)| (k, v)));
            command.envs(options.env.iter().map(|(k, v)| (k, v)));
            let out = command
                .output()
                .map_err(|e| failure(execution_failed("pg_dump", &args, &e.to_string())))?;
            if !out.status.success() {
                // Rails lets the tool's own output reach the terminal; the error is the command.
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
                return Err(failure(execution_failed("pg_dump", &args, "")));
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

/// The message Rails raises when a structure tool does not succeed: the command line it ran
/// and where to look.
fn execution_failed(tool: &str, args: &[String], cause: &str) -> String {
    let _ = cause;
    format!(
        "failed to execute:\n{tool} {}\n\nPlease check the output above for any errors and make sure that `{tool}` is installed in your PATH and has proper permissions.\n\n",
        args.join(" ")
    )
}

/// What the tools of PostgreSQL read from the environment (Rails `psql_env`): where the server is, who connects, and the
/// `ssl..` keys of the URL. Never an argument: every user of the machine can read the arguments of a process.
fn psql_env(parts: &crate::database_url::DatabaseUrl) -> Vec<(String, String)> {
    let param = |names: &[&str]| names.iter().find_map(|name| parts.param(name));
    let of_params = [
        ("PGOPTIONS", &["options"][..]),
        ("PGAPPNAME", &["application_name"]),
        ("PGSSLMODE", &["sslmode", "ssl-mode"]),
        ("PGSSLCERT", &["sslcert", "ssl-cert"]),
        ("PGSSLKEY", &["sslkey", "ssl-key"]),
        ("PGSSLROOTCERT", &["sslrootcert", "ssl-root-cert", "ssl-ca"]),
    ];
    let host = parts.host.clone();
    let port = parts.port.map(|p| p.to_string());
    [
        (
            "PGHOST",
            host.or_else(|| param(&["host"]).map(str::to_owned)),
        ),
        ("PGHOSTADDR", param(&["hostaddr"]).map(str::to_owned)),
        (
            "PGPORT",
            port.or_else(|| param(&["port"]).map(str::to_owned)),
        ),
        ("PGUSER", parts.user.clone()),
        ("PGPASSWORD", parts.password.clone()),
    ]
    .into_iter()
    .chain(of_params.map(|(key, names)| (key, param(names).map(str::to_owned))))
    .filter_map(|(key, value)| Some((key.to_owned(), value?)))
    .collect()
}

/// The `pg_dump` arguments Rails builds (`--schema-only --no-privileges --no-owner --file F`, then
/// ignored tables, schemas, extra flags, and the database name) and the environment that carries
/// the connection ([`psql_env`]).
fn pg_dump_args(
    url: &str,
    path: &Path,
    options: &StructureDump,
) -> Result<(Vec<(String, String)>, Vec<String>)> {
    let parts = crate::database_url::DatabaseUrl::parse(url)?;
    let env = psql_env(&parts);
    let mut args: Vec<String> = ["--schema-only", "--no-privileges", "--no-owner", "--file"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    args.push(path.display().to_string());
    for table in &options.ignore_tables {
        args.push("-T".to_owned());
        args.push(match table {
            IgnoreTable::Named(name) => name.clone(),
            // `pg_dump -T` takes a pattern; `_` is literal there, `*` is the wildcard.
            IgnoreTable::Prefix(prefix) => format!("{prefix}*"),
        });
    }
    let schemas = if options.all_schemas {
        &[][..]
    } else if options.schemas.is_empty() {
        &options.search_path[..]
    } else {
        &options.schemas[..]
    };
    for schema in schemas {
        args.push(format!("--schema={schema}"));
    }
    args.extend(options.extra_flags.iter().cloned());
    args.extend(flags_for(&options.driver_flags, Dialect::Postgres).cloned());
    args.push(parts.database_name().unwrap_or_default().to_owned());
    Ok((env, args))
}

/// The command line a structure dump of `url` to `path` runs, as Rails shows it when it fails:
/// `pg_dump --schema-only --no-privileges --no-owner --file F .. DB` (the connection goes in the
/// environment), or `sqlite3 [flags] DB .schema --nosys` (SQLite is read in process; the line is
/// what Rails runs).
///
/// # Errors
/// When the URL is unusable.
pub fn dump_command(url: &str, path: &Path, options: &StructureDump) -> Result<String> {
    match crate::driver::dialect_of(url)? {
        Dialect::Postgres => {
            let (_, args) = pg_dump_args(url, path, options)?;
            Ok(format!("pg_dump {}", args.join(" ")))
        }
        Dialect::Sqlite => {
            let parts = crate::database_url::DatabaseUrl::parse(url)?;
            let mut args: Vec<String> = options.extra_flags.clone();
            args.push(parts.database.unwrap_or_default());
            args.push(".schema --nosys".to_owned());
            Ok(format!("sqlite3 {}", args.join(" ")))
        }
    }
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
pub async fn load_with(url: &str, path: &Path, options: &StructureLoad) -> Result<()> {
    match crate::driver::dialect_of(url)? {
        Dialect::Sqlite => {
            let text = std::fs::read_to_string(path).map_err(|e| failure(e.to_string()))?;
            let db = Db::connect(url).await?;
            for statement in sqlite_statements(&text) {
                if let Err(e) = raw::execute(&statement).__in_run(&db).await {
                    db.close().await;
                    return Err(e);
                }
            }
            db.close().await;
            Ok(())
        }
        Dialect::Postgres => {
            let parts = crate::database_url::DatabaseUrl::parse(url)?;
            let out = Command::new("psql")
                .args(["--set", "ON_ERROR_STOP=1", "--quiet", "--no-psqlrc"])
                .args(["--output", "/dev/null"])
                .args(&options.extra_flags)
                .args(flags_for(&options.driver_flags, Dialect::Postgres))
                .arg("--file")
                .arg(path)
                .arg(parts.database_name().unwrap_or_default())
                .envs(psql_env(&parts))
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn env_of(url: &str) -> Vec<String> {
        let parts = crate::database_url::DatabaseUrl::parse(url).unwrap();
        let env = psql_env(&parts).into_iter();
        env.map(|(key, value)| format!("{key}={value}")).collect()
    }

    #[test]
    fn the_connection_goes_in_the_environment() {
        assert_eq!(
            env_of("postgres://jane:s3%40t@db.example:6432/app?sslmode=verify-full&sslrootcert=root.crt"),
            [
                "PGHOST=db.example",
                "PGPORT=6432",
                "PGUSER=jane",
                "PGPASSWORD=s3@t",
                "PGSSLMODE=verify-full",
                "PGSSLROOTCERT=root.crt",
            ]
        );
        assert_eq!(
            env_of("postgres:///app?host=/run/postgresql&port=6432&options=-c%20search_path%3Dx&ssl-mode=require"),
            [
                "PGHOST=/run/postgresql",
                "PGPORT=6432",
                "PGOPTIONS=-c search_path=x",
                "PGSSLMODE=require",
            ]
        );
        assert_eq!(env_of("postgres:///app"), [""; 0]);
    }
}
