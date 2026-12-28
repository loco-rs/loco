//! Database tasks: what Rails' `db:*` tasks do, as typed calls. Nothing
//! reads the environment: Rails' `ENV["VERSION"]`, `ENV["SCOPE"]`, `ENV["VERBOSE"]` and
//! `ENV["SCHEMA"]` are arguments here, and the output a task would print is returned.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use loco_orm_macros::boxed;

use super::{DumpOptions, Migrations, Migrator};
use crate::error::{Dialect, Error, Result};
use crate::exec::{Cached, CreateOptions, Db, Executor};
use crate::migrate::runner::Applied;
use crate::structure::{StructureDump, StructureLoad};

/// Where a database's schema is dumped (Rails `schema_dump:` in `database.yml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SchemaFile {
    /// `schema.rs`, or `<name>_schema.rs` for a database that is not `primary`.
    #[default]
    Default,
    /// `schema_dump: false`.
    Disabled,
    /// A file name under the database directory, or a path that already includes it.
    Named(String),
}

/// Rails `query_cache:` of a database config: `false`, a size, or a word (`forever`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryCacheSetting {
    /// `query_cache: false`.
    Off,
    /// `query_cache: 42`.
    Size(u64),
    /// Any other word.
    Named(String),
}

/// What a schema file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaFormat {
    /// Loco migration source, `schema.rs` (Rails `:ruby`, `schema.rb`).
    Source,
    /// The database's own DDL, `structure.sql`. Dumping it needs the database's client
    /// tools: `dump_schema` names the path and is `Unsupported`; [`structure::dump`](crate::structure::dump) runs them.
    Sql,
}

/// One configured database.
#[derive(Clone, PartialEq, Eq)]
pub struct DbConfig {
    /// `primary`, or the name of another database.
    pub name: String,
    /// `sqlite://…` or `postgres://…`.
    pub url: String,
    /// Where the schema is dumped (Rails `schema_dump:`): the default file, disabled, or a named file.
    pub schema_dump: SchemaFile,
    /// Where the schema cache is dumped (Rails `schema_cache_path`); the default beside the schema dump.
    pub schema_cache_path: Option<String>,
    /// Rails `database_tasks:`; `false` leaves this database out of the `db:*` tasks. Default `true`.
    pub database_tasks: bool,
    /// Rails `seeds:`; `None` is the default, which seeds the `primary` database only.
    pub seeds: Option<bool>,
    /// Rails `replica:`; `None` when the URL does not say.
    pub replica: Option<bool>,
    /// Rails `query_cache:`; `None` leaves the default.
    pub query_cache: Option<QueryCacheSetting>,
    /// Rails `use_metadata_table:`; default `true`.
    pub use_metadata_table: bool,
    /// The directory a relative SQLite file is under (Rails' `root` argument to
    /// `create` / `drop`); `None` leaves the path as written.
    pub root: Option<PathBuf>,
    /// The table that records the migrations, when it is not `schema_migrations`.
    pub ledger_table: Option<String>,
    /// The internal metadata table, when it is not `ar_internal_metadata`.
    pub internal_metadata_table: Option<String>,
    /// How the database is created (Rails `encoding:`, `collation:` and `ctype:`); PostgreSQL only.
    pub create_options: CreateOptions,
}

/// Without the password of the URL.
impl std::fmt::Debug for DbConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DbConfig")
            .field("name", &self.name)
            .field("url", &crate::exec::redact_url(&self.url))
            .field("schema_dump", &self.schema_dump)
            .field("schema_cache_path", &self.schema_cache_path)
            .field("database_tasks", &self.database_tasks)
            .field("seeds", &self.seeds)
            .field("replica", &self.replica)
            .field("query_cache", &self.query_cache)
            .field("use_metadata_table", &self.use_metadata_table)
            .field("root", &self.root)
            .field("ledger_table", &self.ledger_table)
            .field("internal_metadata_table", &self.internal_metadata_table)
            .field("create_options", &self.create_options)
            .finish()
    }
}

/// What a create or drop task reports (the text Rails prints).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskMessage {
    /// `Created database 'name'` (Rails writes it to stdout).
    Created(String),
    /// `Database 'name' already exists` (stderr).
    AlreadyExists(String),
    /// `Dropped database 'name'` (stdout).
    Dropped(String),
}

impl TaskMessage {
    /// Rails writes this one to stderr.
    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self, Self::AlreadyExists(_))
    }
}

impl std::fmt::Display for TaskMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Created(name) => write!(f, "Created database '{name}'"),
            Self::AlreadyExists(name) => write!(f, "Database '{name}' already exists"),
            Self::Dropped(name) => write!(f, "Dropped database '{name}'"),
        }
    }
}

impl DbConfig {
    /// The primary database at `url`.
    #[must_use]
    pub fn primary(url: &str) -> Self {
        Self::named("primary", url)
    }

    /// A database called `name` at `url`.
    #[must_use]
    pub fn named(name: &str, url: &str) -> Self {
        Self {
            name: name.to_owned(),
            url: url.to_owned(),
            schema_dump: SchemaFile::Default,
            schema_cache_path: None,
            database_tasks: true,
            seeds: None,
            replica: None,
            query_cache: None,
            use_metadata_table: true,
            root: None,
            ledger_table: None,
            internal_metadata_table: None,
            create_options: CreateOptions::default(),
        }
    }

    /// The options `create` and `purge` make the database with (Rails `collation: ja_JP.UTF8` in
    /// `database.yml`); PostgreSQL only.
    #[must_use]
    pub fn create_options(mut self, options: CreateOptions) -> Self {
        self.create_options = options;
        self
    }

    /// A database at `url` whose query string carries the Rails config keys (`UrlConfig`):
    /// `schema_dump` (`false` disables the dump, another value names the file), `query_cache`
    /// (`false`, a count, or a word), `replica` (`false` is `false`, any other value `true`),
    /// `database_tasks` and `use_metadata_table` (`false` is `false`, anything else `true`) and `seeds`
    /// (`false` / `true`).
    #[must_use]
    pub fn from_url(name: &str, url: &str) -> Self {
        let mut config = Self::named(name, url);
        let Some(query) = url.split_once('?').map(|(_, q)| q) else {
            return config;
        };
        for (key, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
            match key {
                "schema_dump" => {
                    config.schema_dump = if value == "false" {
                        SchemaFile::Disabled
                    } else {
                        SchemaFile::Named(value.to_owned())
                    };
                }
                "query_cache" => {
                    config.query_cache = Some(match value {
                        "false" => QueryCacheSetting::Off,
                        other => other.parse::<u64>().map_or_else(
                            |_| QueryCacheSetting::Named(other.to_owned()),
                            QueryCacheSetting::Size,
                        ),
                    });
                }
                "replica" => config.replica = Some(value != "false"),
                "database_tasks" => config.database_tasks = value != "false",
                "seeds" => config.seeds = Some(value != "false"),
                "use_metadata_table" => config.use_metadata_table = value != "false",
                _ => {}
            }
        }
        config
    }

    /// The table that records the migrations, affixes included, for the tasks that open this
    /// database (Rails `schema_migrations_table_name`).
    #[must_use]
    pub fn ledger_table(mut self, name: &str) -> Self {
        self.ledger_table = Some(name.to_owned());
        self
    }

    /// The internal metadata table, affixes included (Rails `internal_metadata_table_name`).
    #[must_use]
    pub fn internal_metadata_table(mut self, name: &str) -> Self {
        self.internal_metadata_table = Some(name.to_owned());
        self
    }

    /// How a task opens this database.
    fn connect_options(&self) -> crate::exec::ConnectOptions {
        let mut metadata = super::InternalMetadata::new().enabled(self.use_metadata_table);
        if let Some(table) = &self.internal_metadata_table {
            metadata = metadata.table(table);
        }
        let url = match self.sqlite_path() {
            // The file under `root`, with the options of the URL.
            Some(path) => {
                let query = self.url.split_once('?').map_or("", |(_, query)| query);
                let mark = if query.is_empty() { "" } else { "?" };
                format!("sqlite://{}{mark}{query}", path.display())
            }
            None => self.url.clone(),
        };
        let mut options = crate::exec::ConnectOptions::new(url).internal_metadata(metadata);
        if let Some(ledger) = &self.ledger_table {
            options = options.ledger_table(ledger);
        }
        options
    }

    /// Resolve a relative SQLite file under `root` (Rails `File.join(root, database)`).
    #[must_use]
    pub fn root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = Some(root.into());
        self
    }

    /// The SQLite file: an absolute path as written, a relative one under [`root`](Self::root).
    /// `None` for PostgreSQL and for an in-memory database.
    #[must_use]
    pub fn sqlite_path(&self) -> Option<PathBuf> {
        let file = crate::exec::sqlite_file(&self.url)?;
        let path = PathBuf::from(file);
        Some(match &self.root {
            Some(root) if path.is_relative() => root.join(path),
            _ => path,
        })
    }

    /// Where the dump goes.
    #[must_use]
    pub fn schema_file(mut self, file: SchemaFile) -> Self {
        self.schema_dump = file;
        self
    }

    /// Where the schema cache is dumped.
    #[must_use]
    pub fn schema_cache_path(mut self, path: &str) -> Self {
        self.schema_cache_path = Some(path.to_owned());
        self
    }

    /// Rails `database_tasks:` (`false` leaves the database out of `db:*`).
    #[must_use]
    pub const fn with_database_tasks(mut self, on: bool) -> Self {
        self.database_tasks = on;
        self
    }

    /// Rails `seeds:`.
    #[must_use]
    pub const fn with_seeds(mut self, on: bool) -> Self {
        self.seeds = Some(on);
        self
    }

    /// Rails `seeds?`: the `seeds:` setting, else whether this is the `primary` database.
    #[must_use]
    pub fn seeds(&self) -> bool {
        self.seeds.unwrap_or(self.name == "primary")
    }

    /// Rails `database_tasks?`.
    #[must_use]
    pub const fn database_tasks(&self) -> bool {
        self.database_tasks
    }

    /// The host a `postgres://` URL connects to, a `host` or `hostaddr` of its query first; `None` for
    /// SQLite and for a URL without one.
    #[must_use]
    pub fn host(&self) -> Option<String> {
        let rest = self.url.split_once("://")?.1;
        if self.url.starts_with("sqlite") {
            return None;
        }
        let named = self.url.split_once('?').and_then(|(_, query)| {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .rfind(|(key, _)| matches!(*key, "host" | "hostaddr"))
        });
        if let Some((_, host)) = named {
            let host = crate::exec::percent_decode(host);
            return (!host.is_empty()).then_some(host);
        }
        let authority = rest.split(['/', '?']).next()?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let host = host.strip_prefix('[').map_or_else(
            || host.split(':').next().unwrap_or(host),
            |h| h.split(']').next().unwrap_or(h),
        );
        (!host.is_empty()).then(|| host.to_owned())
    }

    /// The database's name: the path of a `postgres://` URL, the file of a `sqlite:` one.
    #[must_use]
    pub fn database(&self) -> String {
        if self.url.starts_with("sqlite") {
            let rest = self.url.strip_prefix("sqlite:").unwrap_or(&self.url);
            let rest = rest.strip_prefix("//").unwrap_or(rest);
            return rest.split('?').next().unwrap_or(rest).to_owned();
        }
        let url = self.url.split('?').next().unwrap_or(&self.url);
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        // A URL without a path names none: what is left would be the credentials and the host.
        let name = rest.rsplit_once('/').map_or("", |(_, name)| name);
        crate::exec::percent_decode(name)
    }

    /// The task may change it: SQLite files and servers on this machine.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.host().is_none_or(|h| {
            matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1" | "0.0.0.0")
                || h.starts_with('/')
        })
    }
}

/// What `migrate` runs and prints.
#[derive(Clone, Debug, Default)]
pub struct MigrateOptions {
    /// Rails `VERSION`: the number, or the file name (`1_001`, `001_name.rb`).
    pub version: Option<String>,
    /// Rails `SCOPE`: only migrations of this scope; empty or `None`, the unscoped ones.
    pub scope: Option<String>,
    /// Rails `VERBOSE`: collect the progress lines.
    pub verbose: bool,
}

/// What `migrate` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrateOutcome {
    /// The migrations that ran, in order.
    pub applied: Vec<Applied>,
    /// The text Rails would have printed: empty unless `verbose`.
    pub output: String,
}

/// What `create_all` / `drop_all` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateReport {
    /// Databases that were created or dropped, by name.
    pub done: Vec<String>,
    /// What Rails writes to stderr for a database left as it was: it is on a remote host, or was already there.
    pub warnings: Vec<String>,
}

/// The databases of each environment (Rails `configurations`): `development` holds its `primary`
/// and `secondary` ([`DbConfig`]s), `test` its own.
#[derive(Clone, Debug, Default)]
pub struct EnvConfigs {
    envs: Vec<(String, Vec<DbConfig>)>,
}

impl EnvConfigs {
    /// No environment yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The databases of environment `name`.
    #[must_use]
    pub fn env(mut self, name: &str, databases: Vec<DbConfig>) -> Self {
        self.envs.retain(|(n, _)| n != name);
        self.envs.push((name.to_owned(), databases));
        self
    }

    /// The databases of every environment that take part in `db:*` tasks.
    fn all(&self) -> Vec<DbConfig> {
        self.envs
            .iter()
            .flat_map(|(_, dbs)| dbs)
            .filter(|config| config.database_tasks())
            .cloned()
            .collect()
    }

    /// Open the first database of `name` (Rails `establish_connection(environment)`). `create_current` and
    /// `purge_current` end with that in Rails, whose connection is the process's; here they open none.
    ///
    /// # Errors
    /// `Error::Configuration` when the environment has no database; those of the connection.
    #[boxed]
    pub async fn connect(&self, name: &str) -> Result<Db> {
        Db::connect_with(self.one(name, None)?.connect_options()).await
    }

    /// The database called `database` of environment `name`, or its first.
    fn one(&self, name: &str, database: Option<&str>) -> Result<&DbConfig> {
        let found = self.for_env(name, database).into_iter().next();
        found.ok_or_else(|| {
            let called = database.map_or_else(String::new, |d| format!(" called `{d}`"));
            Error::Configuration(format!("the `{name}` environment has no database{called}"))
        })
    }

    /// The databases of `name` that take part in `db:*` tasks (`database_tasks?`), optionally only
    /// the one called `database`.
    #[must_use]
    pub fn for_env(&self, name: &str, database: Option<&str>) -> Vec<&DbConfig> {
        self.envs
            .iter()
            .filter(|(n, _)| n == name)
            .flat_map(|(_, dbs)| dbs)
            .filter(|c| c.database_tasks() && database.is_none_or(|d| c.name == d))
            .collect()
    }
}

/// The database tasks of one app: its `db` directory, and the calls that use it.
#[derive(Clone, Debug)]
pub struct DatabaseTasks {
    db_dir: PathBuf,
    protected: Vec<String>,
    adapters: Vec<(String, std::sync::Arc<dyn AdapterTask>)>,
    version_check: Option<fn(Option<&str>) -> Result<()>>,
}

/// The boxed future an [`AdapterTask`] method returns.
pub type TaskFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>>;

/// Rails `ActiveRecord::Tasks::*DatabaseTasks`: what one adapter does for the database tasks.
/// [`DatabaseTasks::register_task`] adds one for a URL scheme, as Rails' `register_task(pattern,
/// klass)` does for an adapter name; a task registered later wins over an earlier one and over
/// the built-in SQLite and PostgreSQL tasks. A method a task does not override is
/// `Error::Configuration` (Rails' `DatabaseNotSupported`).
pub trait AdapterTask: Send + Sync + std::fmt::Debug {
    /// Rails `create`.
    fn create<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(async move { Err(not_supported("create", config)) })
    }
    /// Rails `drop` (named `drop_db`: `drop` is `Drop`'s method).
    fn drop_db<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(async move { Err(not_supported("drop", config)) })
    }
    /// Rails `purge`.
    fn purge<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(async move { Err(not_supported("purge", config)) })
    }
    /// Rails `charset`.
    fn charset<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, String> {
        Box::pin(async move { Err(not_supported("charset", config)) })
    }
    /// Rails `collation`.
    fn collation<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, Option<String>> {
        Box::pin(async move { Err(not_supported("collation", config)) })
    }
    /// Rails `structure_dump(filename, extra_flags)`.
    fn structure_dump<'a>(
        &'a self,
        config: &'a DbConfig,
        _filename: &'a str,
        _extra_flags: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        Box::pin(async move { Err(not_supported("structure_dump", config)) })
    }
    /// Rails `structure_load(filename, extra_flags)`.
    fn structure_load<'a>(
        &'a self,
        config: &'a DbConfig,
        _filename: &'a str,
        _extra_flags: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        Box::pin(async move { Err(not_supported("structure_load", config)) })
    }
}

fn not_supported(task: &str, config: &DbConfig) -> Error {
    Error::Configuration(format!(
        "Rails couldn't infer how to {task} {}: database tasks are not supported for the '{}' adapter",
        config.database(),
        adapter_name(config)
    ))
}

/// The adapter a configuration names: its URL scheme (`postgres`, `sqlite`, ..).
fn adapter_name(config: &DbConfig) -> &str {
    config.url.split_once(':').map_or("", |(scheme, _)| scheme)
}

/// The tasks loco-orm has built in: SQLite and PostgreSQL, over the functions on
/// [`DatabaseTasks`] and [`structure`](crate::structure).
#[derive(Debug)]
struct BuiltinTask;

impl AdapterTask for BuiltinTask {
    fn create<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(DatabaseTasks::create(config))
    }
    fn drop_db<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(DatabaseTasks::drop(config))
    }
    fn purge<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(DatabaseTasks::purge(config))
    }
    fn charset<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, String> {
        Box::pin(DatabaseTasks::charset(config))
    }
    fn collation<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, Option<String>> {
        Box::pin(DatabaseTasks::collation(config))
    }
    fn structure_dump<'a>(
        &'a self,
        config: &'a DbConfig,
        filename: &'a str,
        extra_flags: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        Box::pin(async move {
            let options = StructureDump {
                extra_flags: extra_flags.into_iter().map(str::to_owned).collect(),
                ..StructureDump::default()
            };
            crate::structure::dump(&config.url, Path::new(filename), &options).await
        })
    }
    fn structure_load<'a>(
        &'a self,
        config: &'a DbConfig,
        filename: &'a str,
        extra_flags: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        Box::pin(async move {
            let options = StructureLoad {
                extra_flags: extra_flags.into_iter().map(str::to_owned).collect(),
                ..StructureLoad::default()
            };
            crate::structure::load_with(&config.url, Path::new(filename), &options).await
        })
    }
}

/// `(\d)(_?\d)*`, optionally followed by `_name.rb`.
fn valid_version_format(text: &str) -> bool {
    let stem = match text.strip_suffix(".rb") {
        // `001_name.rb`: a name after the number.
        Some(without) => match without.char_indices().find(|&(i, c)| {
            c == '_' && without[i + 1..].starts_with(|n: char| n.is_ascii_alphabetic())
        }) {
            Some((i, _)) => &without[..i],
            None => return false,
        },
        None => text,
    };
    let mut prev_underscore = true;
    if stem.is_empty() {
        return false;
    }
    for c in stem.chars() {
        match c {
            '0'..='9' => prev_underscore = false,
            '_' if !prev_underscore => prev_underscore = true,
            _ => return false,
        }
    }
    !prev_underscore
}

impl DatabaseTasks {
    /// Tasks whose files live in `db_dir` (Rails `db/`).
    #[must_use]
    pub fn new(db_dir: impl Into<PathBuf>) -> Self {
        Self {
            db_dir: db_dir.into(),
            protected: vec!["production".to_owned()],
            adapters: Vec::new(),
            version_check: None,
        }
    }

    /// Rails `register_task(pattern, klass)`: `task` handles the databases whose URL scheme
    /// contains `pattern`. A later registration wins over an earlier one and over the built-in
    /// tasks.
    #[must_use]
    pub fn register_task(mut self, pattern: &str, task: std::sync::Arc<dyn AdapterTask>) -> Self {
        self.adapters.push((pattern.to_owned(), task));
        self
    }

    /// Replace the check [`migrate`](Self::migrate) makes of `options.version` (Rails stubs
    /// `check_target_version`); the default is [`check_target_version`](Self::check_target_version).
    #[must_use]
    pub fn version_check(mut self, check: fn(Option<&str>) -> Result<()>) -> Self {
        self.version_check = Some(check);
        self
    }

    /// The latest registered task whose pattern the scheme of `config` contains.
    fn registered(&self, config: &DbConfig) -> Option<std::sync::Arc<dyn AdapterTask>> {
        let name = adapter_name(config);
        let found = self
            .adapters
            .iter()
            .rev()
            .find(|(pattern, _)| name.contains(pattern.as_str()));
        found.map(|(_, task)| task.clone())
    }

    /// The task for `config`'s adapter: the latest registered one whose pattern the scheme
    /// contains, else the built-in SQLite or PostgreSQL task.
    fn adapter_task(&self, config: &DbConfig) -> Result<std::sync::Arc<dyn AdapterTask>> {
        if let Some(task) = self.registered(config) {
            return Ok(task);
        }
        let name = adapter_name(config);
        if name.contains("sqlite") || name.contains("postgres") {
            return Ok(std::sync::Arc::new(BuiltinTask));
        }
        Err(Error::Configuration(format!(
            "database tasks are not supported for the '{name}' adapter"
        )))
    }

    /// Rails `DatabaseTasks.create(config)`, through the adapter's task.
    #[boxed]
    pub async fn create_with(&self, config: &DbConfig) -> Result<()> {
        self.adapter_task(config)?.create(config).await
    }

    /// Rails `DatabaseTasks.drop(config)`, through the adapter's task.
    #[boxed]
    pub async fn drop_with(&self, config: &DbConfig) -> Result<()> {
        self.adapter_task(config)?.drop_db(config).await
    }

    /// Rails `DatabaseTasks.purge(config)`, through the adapter's task.
    #[boxed]
    pub async fn purge_with(&self, config: &DbConfig) -> Result<()> {
        self.adapter_task(config)?.purge(config).await
    }

    /// Rails `DatabaseTasks.charset(config)`, through the adapter's task.
    #[boxed]
    pub async fn charset_with(&self, config: &DbConfig) -> Result<String> {
        self.adapter_task(config)?.charset(config).await
    }

    /// Rails `DatabaseTasks.collation(config)`, through the adapter's task.
    #[boxed]
    pub async fn collation_with(&self, config: &DbConfig) -> Result<Option<String>> {
        self.adapter_task(config)?.collation(config).await
    }

    /// Rails `DatabaseTasks.charset_current(environment, name)`: [`charset_with`](Self::charset_with) of the
    /// database called `name`, or the environment's first.
    ///
    /// # Errors
    /// `Error::Configuration` when `environment` has no such database; those of the task.
    #[boxed]
    pub async fn charset_current(
        &self,
        configs: &EnvConfigs,
        environment: &str,
        name: Option<&str>,
    ) -> Result<String> {
        self.charset_with(configs.one(environment, name)?).await
    }

    /// Rails `DatabaseTasks.collation_current(environment, name)`, as [`charset_current`](Self::charset_current).
    ///
    /// # Errors
    /// `Error::Configuration` when `environment` has no such database; those of the task.
    #[boxed]
    pub async fn collation_current(
        &self,
        configs: &EnvConfigs,
        environment: &str,
        name: Option<&str>,
    ) -> Result<Option<String>> {
        self.collation_with(configs.one(environment, name)?).await
    }

    /// Rails `DatabaseTasks.structure_dump(config, filename, extra_flags)`. For the options of a dump
    /// (ignored tables, schemas) call [`structure::dump`](crate::structure::dump).
    #[boxed]
    pub async fn structure_dump(
        &self,
        config: &DbConfig,
        filename: &str,
        extra_flags: Option<&str>,
    ) -> Result<()> {
        self.adapter_task(config)?
            .structure_dump(config, filename, extra_flags)
            .await
    }

    /// Rails `DatabaseTasks.structure_load(config, filename, extra_flags)`: the built-in
    /// tasks run [`structure::load_with`](crate::structure::load_with), with `extra_flags` as one
    /// more argument of `psql`.
    #[boxed]
    pub async fn structure_load(
        &self,
        config: &DbConfig,
        filename: &str,
        extra_flags: Option<&str>,
    ) -> Result<()> {
        self.adapter_task(config)?
            .structure_load(config, filename, extra_flags)
            .await
    }

    /// The environments a destructive task refuses to touch (Rails `protected_environments`,
    /// default `["production"]`).
    #[must_use]
    pub fn protected_environments(mut self, names: &[&str]) -> Self {
        self.protected = names.iter().map(|n| (*n).to_owned()).collect();
        self
    }

    /// The environments a destructive task refuses to touch.
    #[must_use]
    pub fn protected_environment_names(&self) -> &[String] {
        &self.protected
    }

    /// Rails `check_protected_environments!` for one database: read the environment stored in
    /// `ar_internal_metadata` and refuse when it is protected
    /// (`Error::ProtectedEnvironment`) or is not `current`
    /// (`Error::EnvironmentMismatch`). A database with no migrations has no stored
    /// environment and passes; one that has migrations but no stored environment is
    /// `Error::NoEnvironmentInSchema`.
    #[boxed]
    pub async fn check_protected_environments(&self, db: &Db, current: &str) -> Result<()> {
        let mut migrated = false;
        for (ledger, metadata) in db.own_tables().all() {
            if !metadata.is_enabled() {
                continue;
            }
            let applied = Migrator::new(db, Migrations::new())
                .ledger_table(&ledger)
                .internal_metadata(metadata.clone())
                .current_version()
                .await?;
            if applied.is_none_or(|v| v == 0) {
                continue;
            }
            migrated = true;
            self.check_stored(db, &metadata, current).await?;
        }
        if !migrated && db.internal_metadata().is_enabled() {
            // No migration, or a ledger under a name nothing told?
            db.app_tables("its environment is not known").await?;
        }
        Ok(())
    }

    /// The environment in `metadata` allows a destructive task in `current`.
    async fn check_stored(
        &self,
        db: &Db,
        metadata: &super::InternalMetadata,
        current: &str,
    ) -> Result<()> {
        if !metadata.table_exists(db).await? {
            return Err(Error::NoEnvironmentInSchema);
        }
        let Some(stored) = metadata.get(db, "environment").await? else {
            return Err(Error::NoEnvironmentInSchema);
        };
        if self.protected.contains(&stored) {
            return Err(Error::ProtectedEnvironment {
                environment: stored,
            });
        }
        if stored != current {
            return Err(Error::EnvironmentMismatch {
                current: current.to_owned(),
                stored,
            });
        }
        Ok(())
    }

    /// The check against the database `config` names. A database that does not exist yet has
    /// nothing to protect (Rails rescues `NoDatabaseError`).
    async fn check_config(&self, config: &DbConfig, current: &str) -> Result<()> {
        if config.sqlite_path().is_some_and(|file| !file.exists()) {
            return Ok(());
        }
        let db = match Db::connect_with(config.connect_options().max_connections(1)).await {
            Ok(db) => db,
            Err(Error::NoDatabase { .. }) => return Ok(()),
            Err(e) => return Err(e),
        };
        let checked = self.check_protected_environments(&db, current).await;
        // PostgreSQL drops no database that somebody is connected to.
        db.close().await;
        checked
    }

    /// Rails `check_protected_environments!(environment)`: [`check_protected_environments`](Self::check_protected_environments)
    /// for every database of `current`.
    #[boxed]
    pub async fn check_protected_databases(
        &self,
        configs: &EnvConfigs,
        current: &str,
    ) -> Result<()> {
        for config in configs.for_env(current, None) {
            self.check_config(config, current).await?;
        }
        Ok(())
    }

    /// [`check_protected_databases`](Self::check_protected_databases), and none of the databases a task for
    /// `current` takes from `others` is a protected one. Whether those have an environment, and which, is not
    /// asked: a `test` database is often made without.
    async fn check_with(
        &self,
        configs: &EnvConfigs,
        current: &str,
        others: impl Iterator<Item = &DbConfig> + Send,
    ) -> Result<()> {
        self.check_protected_databases(configs, current).await?;
        for config in others {
            match self.check_config(config, current).await {
                Err(Error::NoEnvironmentInSchema | Error::EnvironmentMismatch { .. }) => {}
                other => other?,
            }
        }
        Ok(())
    }

    /// The databases of the environments besides `current` that a `_current` task takes.
    fn taken_along<'a>(
        configs: &'a EnvConfigs,
        current: &str,
        skip_test_database: bool,
    ) -> Vec<&'a DbConfig> {
        Self::current_environments(current, skip_test_database)
            .iter()
            .filter(|env| *env != current)
            .flat_map(|env| configs.for_env(env, None))
            .collect()
    }

    /// The databases of every environment but `current` that an `_all` task takes.
    fn all_others<'a>(configs: &'a EnvConfigs, current: &str) -> Vec<&'a DbConfig> {
        configs
            .envs
            .iter()
            .filter(|(env, _)| env != current)
            .flat_map(|(_, dbs)| dbs)
            .filter(|config| config.database_tasks() && config.is_local())
            .collect()
    }

    /// `db:drop`: every database is checked, then [`drop_current`](Self::drop_current).
    #[boxed]
    pub async fn drop_current_checked(
        &self,
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
    ) -> Result<CreateReport> {
        let along = Self::taken_along(configs, environment, skip_test_database);
        self.check_with(configs, environment, along.into_iter())
            .await?;
        Self::drop_current(configs, environment, skip_test_database).await
    }

    /// `db:purge`: every database is checked, then [`purge_current`](Self::purge_current).
    #[boxed]
    pub async fn purge_current_checked(
        &self,
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
    ) -> Result<()> {
        let along = Self::taken_along(configs, environment, skip_test_database);
        self.check_with(configs, environment, along.into_iter())
            .await?;
        Self::purge_current(configs, environment, skip_test_database).await
    }

    /// `db:truncate_all`: every database is checked, then [`truncate_current`](Self::truncate_current).
    #[boxed]
    pub async fn truncate_current_checked(
        &self,
        configs: &EnvConfigs,
        environment: &str,
    ) -> Result<Vec<(String, Vec<String>)>> {
        self.check_protected_databases(configs, environment).await?;
        Self::truncate_current(configs, environment).await
    }

    /// `db:drop:all`: every database is checked, then the local ones of every environment are dropped.
    #[boxed]
    pub async fn drop_all_checked(
        &self,
        configs: &EnvConfigs,
        current: &str,
    ) -> Result<CreateReport> {
        let others = Self::all_others(configs, current);
        self.check_with(configs, current, others.into_iter())
            .await?;
        Self::drop_all(&configs.all()).await
    }

    /// `db:purge:all`: every database is checked, then the local ones of every environment are purged.
    #[boxed]
    pub async fn purge_all_checked(&self, configs: &EnvConfigs, current: &str) -> Result<()> {
        let others = Self::all_others(configs, current);
        self.check_with(configs, current, others.into_iter())
            .await?;
        let all = configs.all();
        Self::purge_all(&all.iter().collect::<Vec<_>>()).await
    }

    /// `db:drop`: the protected-environment check, then [`drop`](Self::drop).
    #[boxed]
    pub async fn drop_checked(&self, config: &DbConfig, current: &str) -> Result<()> {
        self.check_config(config, current).await?;
        Self::drop(config).await
    }

    /// `db:purge`: the protected-environment check, then [`purge`](Self::purge).
    #[boxed]
    pub async fn purge_checked(&self, config: &DbConfig, current: &str) -> Result<()> {
        self.check_config(config, current).await?;
        Self::purge(config).await
    }

    /// The database directory.
    #[must_use]
    pub fn db_dir(&self) -> &Path {
        &self.db_dir
    }

    /// Rails `target_version`: `VERSION` as a number (`042` is 42, `2000_01_01_000042`
    /// is 20000101000042); `None` when it is unset, empty, or too large for a version
    /// (`check_target_version` rejects that).
    #[must_use]
    pub fn target_version(version: Option<&str>) -> Option<i64> {
        let text = version.filter(|v| !v.is_empty())?;
        let digits: String = text
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '_')
            .filter(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }

    /// Rails `check_target_version`: a `VERSION` that is not a number or a migration
    /// file name is `Error::Configuration`.
    pub fn check_target_version(version: Option<&str>) -> Result<()> {
        match version.filter(|v| !v.is_empty()) {
            Some(v) if !valid_version_format(v) || Self::target_version(Some(v)).is_none() => Err(
                Error::Configuration(format!("Invalid format of target version: `VERSION={v}`")),
            ),
            _ => Ok(()),
        }
    }

    /// Rails `schema_dump_path`: where `config`'s schema is dumped; `schema_override`
    /// (Rails `ENV["SCHEMA"]`) wins and is used as given. `None` when the dump is off.
    #[must_use]
    pub fn schema_dump_path(
        &self,
        config: &DbConfig,
        format: SchemaFormat,
        schema_override: Option<&str>,
    ) -> Option<PathBuf> {
        if let Some(path) = schema_override.filter(|p| !p.is_empty()) {
            return Some(PathBuf::from(path));
        }
        let file = match &config.schema_dump {
            SchemaFile::Disabled => return None,
            SchemaFile::Named(name) => {
                let path = Path::new(name);
                return Some(if path.is_absolute() || path.starts_with(&self.db_dir) {
                    path.to_path_buf()
                } else {
                    self.db_dir.join(path)
                });
            }
            SchemaFile::Default => {
                let stem = match format {
                    SchemaFormat::Source => "schema.rs",
                    SchemaFormat::Sql => "structure.sql",
                };
                if config.name == "primary" {
                    stem.to_owned()
                } else {
                    format!("{}_{stem}", config.name)
                }
            }
        };
        Some(self.db_dir.join(file))
    }

    /// Rails `cache_dump_filename`: `schema_cache_path` (the argument) wins over the config's own,
    /// which wins over `<db_dir>/schema_cache.yml` (`<db_dir>/<name>_schema_cache.yml` for another
    /// database than `primary`).
    #[must_use]
    pub fn cache_dump_filename(
        &self,
        config: &DbConfig,
        schema_cache_path: Option<&str>,
    ) -> PathBuf {
        if let Some(path) = schema_cache_path.or(config.schema_cache_path.as_deref()) {
            return PathBuf::from(path);
        }
        self.db_dir.join(if config.name == "primary" {
            "schema_cache.yml".to_owned()
        } else {
            format!("{}_schema_cache.yml", config.name)
        })
    }

    /// Rails `dump_schema_cache`: write what `db` knows of its tables (columns, types, primary
    /// keys, indexes) to `path` as YAML, with the schema version it is at, creating the directory.
    #[boxed]
    pub async fn dump_schema_cache(&self, db: &Db, path: &Path) -> Result<()> {
        use super::reflect::Reflect as _;
        let mut text = format!(
            "---\nversion: {}\ntables:\n",
            db.schema_cache_version().await?
        );
        for table in db.schema().all_tables().await? {
            let key: Vec<String> = table.key_order.iter().map(|c| format!("{c:?}")).collect();
            let _ = write!(
                text,
                "  {:?}:\n    primary_key: [{}]\n    columns:\n",
                table.name,
                key.join(", ")
            );
            for column in &table.columns {
                let _ = write!(
                    text,
                    "    - name: {:?}\n      type: {:?}\n      null: {}\n",
                    column.name, column.sql_type, column.null
                );
            }
            let indexes: Vec<String> = table
                .indexes
                .iter()
                .map(|i| format!("{:?}", i.name))
                .collect();
            let _ = writeln!(text, "    indexes: [{}]", indexes.join(", "));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| super::files::io(dir, &e))?;
        }
        std::fs::write(path, text).map_err(|e| super::files::io(path, &e))
    }

    /// Rails `clear_schema_cache`: delete the dumped file; a file that is not there is fine.
    pub fn clear_schema_cache(path: &Path) -> Result<()> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(super::files::io(path, &e)),
            _ => Ok(()),
        }
    }

    /// Rails `dump_schema`: write `db`'s schema to its file, creating the directory.
    /// `None` when `config` has the dump turned off.
    #[boxed]
    pub async fn dump_schema(
        &self,
        db: &Db,
        config: &DbConfig,
        format: SchemaFormat,
        options: &DumpOptions,
    ) -> Result<Option<PathBuf>> {
        let Some(path) = self.schema_dump_path(config, format, None) else {
            return Ok(None);
        };
        if format == SchemaFormat::Sql {
            return Err(Error::Unsupported {
                feature: "structure.sql dump",
                dialect: db.dialect(),
            });
        }
        let text = db.dump_schema(options).await?.render();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| super::files::io(dir, &e))?;
        }
        std::fs::write(&path, text).map_err(|e| super::files::io(&path, &e))?;
        Ok(Some(path))
    }

    /// Rails `dump_all`: dump every database, writing a file that two databases share once.
    #[boxed]
    pub async fn dump_all(
        &self,
        targets: &[(&Db, &DbConfig)],
        format: SchemaFormat,
    ) -> Result<Vec<PathBuf>> {
        let mut written: Vec<PathBuf> = Vec::new();
        for (db, config) in targets {
            let Some(path) = self.schema_dump_path(config, format, None) else {
                continue;
            };
            let path = normalize(&path);
            if written.contains(&path) {
                continue;
            }
            if self
                .dump_schema(db, config, format, &DumpOptions::new())
                .await?
                .is_some()
            {
                written.push(path);
            }
        }
        Ok(written)
    }

    /// Rails `migrate`: migrate to `options.version` (down when it is below the current
    /// version, up otherwise), or to the latest. A scope selects the migrations of that
    /// scope; an unscoped run skips the scoped ones. With `verbose`, the output has the
    /// progress lines, and `No migrations ran. (using <scope> scope)` when a scope found nothing.
    #[boxed]
    pub async fn migrate(
        &self,
        db: &Db,
        migrations: &Migrations,
        options: &MigrateOptions,
    ) -> Result<MigrateOutcome> {
        match self.version_check {
            Some(check) => check(options.version.as_deref())?,
            None => Self::check_target_version(options.version.as_deref())?,
        }
        let scope = options.scope.as_deref().filter(|s| !s.is_empty());
        let runnable = migrations.in_scope(scope);
        let migrator = Migrator::new(db, runnable.clone()).verbose(options.verbose);
        let target = Self::target_version(options.version.as_deref());
        let current = migrator.current_version().await?.unwrap_or(0);
        let applied = match target {
            Some(target) if target < current => {
                // The highest migration at or below the target stays applied.
                let keep = Self::highest_at_or_below(&runnable, target).unwrap_or(0);
                migrator.down_to(keep).await?
            }
            Some(target) => match Self::highest_at_or_below(&runnable, target) {
                Some(upto) => migrator.up_to(upto).await?,
                None => Vec::new(),
            },
            None => migrator.up().await?,
        };
        let output = Self::migrate_output(
            migrator.take_messages(),
            options.verbose && applied.is_empty(),
            scope,
        );
        // Rails: `ActiveRecord::Base.schema_cache.clear!` after the migrations ran.
        db.clear_schema_cache();
        Ok(MigrateOutcome { applied, output })
    }

    /// The highest migration version of `runnable` at or below `target`.
    fn highest_at_or_below(runnable: &Migrations, target: i64) -> Option<i64> {
        runnable
            .list()
            .into_iter()
            .map(|m| m.0)
            .filter(|v| *v <= target)
            .max()
    }

    /// The `migrate` output: the progress lines, plus the scope note when a verbose
    /// scoped run applied nothing.
    fn migrate_output(mut lines: Vec<String>, note_scope: bool, scope: Option<&str>) -> String {
        if note_scope && let Some(scope) = scope {
            lines.push(format!("No migrations ran. (using {scope} scope)"));
        }
        if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines.join("\n"))
        }
    }

    /// Rails `migrate_status`: the table `db:migrate:status` prints.
    #[boxed]
    pub async fn migrate_status(db: &Db, migrations: &Migrations) -> Result<String> {
        let table = Migrator::new(db, migrations.clone()).status_table().await?;
        let database = if db.dialect() == Dialect::Postgres {
            let rows = db
                .__fetch(crate::ast::Statement {
                    skip_cache: true,
                    ..crate::ast::Statement::new("SELECT current_database()::text", vec![])
                })
                .await?;
            rows.first()
                .and_then(|r| r.get_string(0).ok().flatten())
                .unwrap_or_default()
        } else {
            let rows = db
                .__fetch(crate::ast::Statement {
                    skip_cache: true,
                    ..crate::ast::Statement::new("PRAGMA database_list", vec![])
                })
                .await?;
            let main = rows
                .iter()
                .find(|r| r.get_string(1).ok().flatten().as_deref() == Some("main"));
            match main.and_then(|r| r.get_string(2).ok().flatten()) {
                Some(file) if !file.is_empty() => file,
                _ => ":memory:".to_owned(),
            }
        };
        let mut out = format!("\ndatabase: {database}\n\n{table}");
        out.push('\n');
        Ok(out)
    }

    /// Rails `truncate_all`: empty every table except the migrator's two (`schema_migrations`
    /// and `ar_internal_metadata`, or the names `ConnectOptions::ledger_table` and
    /// `ConnectOptions::internal_metadata` gave, or a migrator on this `Db` used). The names of
    /// the tables emptied, in name order. A database with a migrator's table under a name nothing
    /// told is `Error::Configuration`, and nothing is emptied. SQLite runs with foreign keys off for the run
    /// and resets its `AUTOINCREMENT` counters; PostgreSQL does it in one
    /// `TRUNCATE .. RESTART IDENTITY CASCADE`.
    #[boxed]
    pub async fn truncate_all(db: &Db) -> Result<Vec<String>> {
        let mut names = db
            .app_tables(
                "no table was emptied (`DatabaseTasks::truncate_tables` empties the ones you name)",
            )
            .await?;
        let written = db.own_tables().written();
        names.retain(|name| !written.contains(name));
        Self::truncate_names(db, names).await
    }

    /// Rails `truncate(table)`: empty one table and reset its identity counter.
    #[boxed]
    pub async fn truncate(db: &Db, table: &str) -> Result<()> {
        Self::truncate_names(db, vec![table.to_owned()])
            .await
            .map(drop)
    }

    /// Rails `truncate_tables(a, b, c)`: empty the named tables together (PostgreSQL in one
    /// statement, so tables that reference each other do not need an order).
    #[boxed]
    pub async fn truncate_tables(db: &Db, tables: &[&str]) -> Result<()> {
        let names = tables.iter().map(|t| (*t).to_owned()).collect();
        Self::truncate_names(db, names).await.map(drop)
    }

    /// The typed form of `truncate(table)`: the model's own table.
    pub async fn truncate_model<M: crate::model::Model>(db: &Db) -> Result<()> {
        Self::truncate(db, M::TABLE).await
    }

    async fn truncate_names(db: &Db, names: Vec<String>) -> Result<Vec<String>> {
        if names.is_empty() {
            return Ok(names);
        }
        let quote = |n: &String| crate::render::quote::ident(n);
        let run = |sql: String| crate::ast::Statement {
            skip_cache: true,
            ..crate::ast::Statement::new(sql, vec![])
        };
        if db.dialect() == Dialect::Postgres {
            let all: Vec<String> = names.iter().map(quote).collect();
            db.__execute(run(format!(
                "TRUNCATE TABLE {} RESTART IDENTITY CASCADE",
                all.join(", ")
            )))
            .await?;
        } else {
            // The pragma belongs to one connection, so the whole run uses one.
            let conn = db.acquire().await?;
            conn.__execute(run("PRAGMA foreign_keys = OFF".to_owned()))
                .await?;
            let mut result = Ok(());
            for name in &names {
                result = conn
                    .__execute(run(format!("DELETE FROM {}", quote(name))))
                    .await
                    .map(drop);
                if result.is_err() {
                    break;
                }
            }
            if result.is_ok() {
                // No `AUTOINCREMENT` table, no `sqlite_sequence`.
                let _ = conn
                    .__execute(run("DELETE FROM sqlite_sequence".to_owned()))
                    .await;
            }
            conn.__execute(run("PRAGMA foreign_keys = ON".to_owned()))
                .await?;
            result?;
        }
        Ok(names)
    }

    /// Rails `each_current_configuration`: the environments a task for `environment` covers. In
    /// `development` the `test` databases come too, unless `skip_test_database` (Rails'
    /// `SKIP_TEST_DATABASE` or a `DATABASE_URL`) is set.
    #[must_use]
    pub(crate) fn current_environments(environment: &str, skip_test_database: bool) -> Vec<String> {
        let mut envs = vec![environment.to_owned()];
        if environment == "development" && !skip_test_database {
            envs.push("test".to_owned());
        }
        envs
    }

    /// Rails `create_current(environment)`: create the databases of the current environments, on whatever host
    /// they are.
    #[boxed]
    pub async fn create_current(
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
    ) -> Result<CreateReport> {
        Self::each_current(configs, environment, skip_test_database, true).await
    }

    /// Rails `drop_current(environment)`: drop the databases of the current environments, on whatever host they
    /// are. It asks nothing first, as in Rails; the task is [`drop_current_checked`](Self::drop_current_checked).
    #[boxed]
    pub async fn drop_current(
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
    ) -> Result<CreateReport> {
        Self::each_current(configs, environment, skip_test_database, false).await
    }

    async fn each_current(
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
        create: bool,
    ) -> Result<CreateReport> {
        let mut all = CreateReport::default();
        for env in Self::current_environments(environment, skip_test_database) {
            let dbs: Vec<DbConfig> = configs.for_env(&env, None).into_iter().cloned().collect();
            let report = Self::each_database(&dbs, create, false).await?;
            all.done.extend(report.done);
            all.warnings.extend(report.warnings);
        }
        Ok(all)
    }

    /// Rails `purge_current(environment)`: drop and create the databases of the current environments. It asks
    /// nothing first, as in Rails; the task is [`purge_current_checked`](Self::purge_current_checked).
    #[boxed]
    pub async fn purge_current(
        configs: &EnvConfigs,
        environment: &str,
        skip_test_database: bool,
    ) -> Result<()> {
        for env in Self::current_environments(environment, skip_test_database) {
            for config in configs.for_env(&env, None) {
                Self::purge(config).await?;
            }
        }
        Ok(())
    }

    /// Rails `purge_all`: purge every local database of every environment.
    #[boxed]
    pub async fn purge_all(all: &[&DbConfig]) -> Result<()> {
        for config in all {
            if config.database_tasks() && config.is_local() {
                Self::purge(config).await?;
            }
        }
        Ok(())
    }

    /// Rails `truncate_all(environment)`: empty every table of each database of the current
    /// environment. The tables emptied, by database name.
    #[boxed]
    pub async fn truncate_current(
        configs: &EnvConfigs,
        environment: &str,
    ) -> Result<Vec<(String, Vec<String>)>> {
        let mut out = Vec::new();
        for config in configs.for_env(environment, None) {
            let db = Db::connect_with(config.connect_options()).await?;
            let names = Self::truncate_all(&db).await;
            db.close().await;
            out.push((config.name.clone(), names?));
        }
        Ok(out)
    }

    /// Rails `charset(config)`: the database's character set.
    #[boxed]
    pub async fn charset(config: &DbConfig) -> Result<String> {
        let db = Db::connect_with(config.connect_options()).await?;
        let out = db.charset().await;
        db.close().await;
        out
    }

    /// Rails `collation(config)`: the database's collation (`None` where it has none).
    #[boxed]
    pub async fn collation(config: &DbConfig) -> Result<Option<String>> {
        let db = Db::connect_with(config.connect_options()).await?;
        let out = db.collation().await;
        db.close().await;
        out
    }

    /// Rails `DatabaseTasks.collation(config)` as the adapter's own tasks object answers it: SQLite's has no
    /// `collation` (Rails raises `NoMethodError`), so it is `Error::Unsupported`.
    ///
    /// # Errors
    /// `Error::Unsupported` on SQLite; otherwise as [`DatabaseTasks::collation`].
    #[boxed]
    pub async fn adapter_collation(config: &DbConfig) -> Result<Option<String>> {
        let db = Db::connect_with(config.connect_options()).await?;
        let dialect = db.dialect();
        db.close().await;
        if dialect == crate::error::Dialect::Sqlite {
            return Err(Error::Unsupported {
                feature: "collation",
                dialect,
            });
        }
        Self::collation(config).await
    }

    /// Rails `check_schema_file(file)`: a schema file that is not there is an error that says what to do.
    ///
    /// # Errors
    /// `Error::Configuration` naming `file` when it does not exist.
    pub fn check_schema_file(file: &Path) -> Result<()> {
        if file.exists() {
            Ok(())
        } else {
            Err(Error::Configuration(format!(
                "{} doesn't exist yet. Run `cargo loco db migrate` to create it, then try again.",
                file.display()
            )))
        }
    }

    /// [`create_all`](Self::create_all) through the adapters' tasks: a database of an adapter given to
    /// [`register_task`](Self::register_task) is created by its task (Rails `create_all`, which calls
    /// `create(config)`).
    #[boxed]
    pub async fn create_all_with(&self, configs: &[DbConfig]) -> Result<CreateReport> {
        self.each_local_with(configs, true).await
    }

    /// [`drop_all`](Self::drop_all) through the adapters' tasks.
    #[boxed]
    pub async fn drop_all_with(&self, configs: &[DbConfig]) -> Result<CreateReport> {
        self.each_local_with(configs, false).await
    }

    async fn each_local_with(&self, configs: &[DbConfig], create: bool) -> Result<CreateReport> {
        let mut report = CreateReport::default();
        for config in configs {
            // The built-in tasks also say which databases they leave alone.
            let registered = self
                .registered(config)
                .filter(|_| !config.database().is_empty() && config.is_local());
            if let Some(task) = registered {
                if create {
                    task.create(config).await?;
                } else {
                    task.drop_db(config).await?;
                }
                report.done.push(config.name.clone());
                continue;
            }
            let one = std::slice::from_ref(config);
            let part = if create {
                Self::create_all(one).await?
            } else {
                Self::drop_all(one).await?
            };
            report.done.extend(part.done);
            report.warnings.extend(part.warnings);
        }
        Ok(report)
    }

    /// Rails `create_all`: create each local database; one on a remote host is left
    /// alone and named in a warning.
    #[boxed]
    pub async fn create_all(configs: &[DbConfig]) -> Result<CreateReport> {
        Self::each_database(configs, true, true).await
    }

    /// Rails `drop_all`: drop each local database; one on a remote host is left alone
    /// and named in a warning.
    #[boxed]
    pub async fn drop_all(configs: &[DbConfig]) -> Result<CreateReport> {
        Self::each_database(configs, false, true).await
    }

    async fn each_database(
        configs: &[DbConfig],
        create: bool,
        only_local: bool,
    ) -> Result<CreateReport> {
        let mut report = CreateReport::default();
        for config in configs {
            // Rails: a configuration without a database is left alone (`create_all` / `drop_all`).
            if config.database().is_empty() {
                continue;
            }
            if config.is_local() || !only_local {
                if !create {
                    Self::drop(config).await?;
                } else if !Self::created(config).await? {
                    // Rails prints this and goes on.
                    let there = TaskMessage::AlreadyExists(config.database());
                    report.warnings.push(there.to_string());
                    continue;
                }
                report.done.push(config.name.clone());
            } else {
                report.warnings.push(format!(
                    "This task only modifies local databases. {} is on a remote host.",
                    config.database()
                ));
            }
        }
        Ok(report)
    }

    /// Rails `create`: a SQLite file, or a PostgreSQL database made through the server's
    /// `postgres` database. An existing database is `Error::Configuration`.
    #[boxed]
    pub async fn create(config: &DbConfig) -> Result<()> {
        if Self::created(config).await? {
            Ok(())
        } else {
            let there = TaskMessage::AlreadyExists(config.database());
            Err(Error::Configuration(there.to_string()))
        }
    }

    /// Create the database; `false` when it was there.
    async fn created(config: &DbConfig) -> Result<bool> {
        Db::create_database_options(&admin_target(config), &config.create_options).await
    }

    /// Rails `drop`: remove the SQLite file, or drop the PostgreSQL database. One that is not there is no error.
    #[boxed]
    pub async fn drop(config: &DbConfig) -> Result<()> {
        Db::drop_database(&admin_target(config)).await.map(drop)
    }

    /// Rails `purge`: drop, then create, an empty database.
    #[boxed]
    pub async fn purge(config: &DbConfig) -> Result<()> {
        Db::drop_database_forced(&admin_target(config)).await?;
        Self::created(config).await.map(drop)
    }

    /// Rails `create` as the task runs it: [`create`](Self::create), but a database that is
    /// already there is the message Rails prints to stderr, not an error. A failure to
    /// reach the server is `Couldn't create 'name' database. Please check your
    /// configuration.`
    ///
    /// # Errors
    /// `Error::Configuration` with that text.
    #[boxed]
    pub async fn create_reported(config: &DbConfig) -> Result<TaskMessage> {
        let name = config.database();
        match Self::created(config).await {
            Ok(true) => Ok(TaskMessage::Created(name)),
            Ok(false) => Ok(TaskMessage::AlreadyExists(name)),
            Err(_) => Err(Error::Configuration(format!(
                "Couldn't create '{name}' database. Please check your configuration."
            ))),
        }
    }

    /// Rails `drop` as the task runs it: remove the database and say so
    /// (`Dropped database 'name'`). A relative SQLite file is under the config's
    /// [`root`](DbConfig::root); its `-shm` and `-wal` files go with it.
    ///
    /// # Errors
    /// `Error::Configuration` when there was no such database, or the server refuses.
    #[boxed]
    pub async fn drop_reported(config: &DbConfig) -> Result<TaskMessage> {
        let name = config.database();
        if Db::drop_database(&admin_target(config)).await? {
            Ok(TaskMessage::Dropped(name))
        } else {
            Err(Error::Configuration(format!(
                "Database '{name}' does not exist"
            )))
        }
    }
}

/// The URL a create / drop acts on: a SQLite file resolved under the config's root.
fn admin_target(config: &DbConfig) -> String {
    match config.sqlite_path() {
        Some(path) => format!("sqlite://{}", path.display()),
        None => config.url.clone(),
    }
}

/// A path without `.` components and `a/..` pairs, to compare two spellings of one file.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            // `pop` runs in the guard: a `..` with nothing to pop is kept.
            Component::ParentDir if !out.pop() => out.push(".."),
            Component::CurDir | Component::ParentDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Rails' `truncate` and `truncate_tables` on a connection with the query cache on: the write
/// empties the cache, so the next read sees the empty table.
impl Cached<'_, Db> {
    /// [`DatabaseTasks::truncate`] through the cached handle, then the cache is cleared.
    pub async fn truncate(&self, table: impl AsRef<str>) -> Result<()> {
        let done = DatabaseTasks::truncate(self.inner(), table.as_ref()).await;
        self.clear();
        done
    }

    /// [`DatabaseTasks::truncate_tables`] through the cached handle, then the cache is cleared.
    #[allow(clippy::future_not_send, reason = "future borrows a non-`Send` arg")]
    pub async fn truncate_tables(&self, tables: &[impl AsRef<str>]) -> Result<()> {
        let names: Vec<&str> = tables.iter().map(AsRef::as_ref).collect();
        let done = DatabaseTasks::truncate_tables(self.inner(), &names).await;
        self.clear();
        done
    }
}
