//! # Database operations
//!
//! A thin layer over [`loco_orm`], Loco's ORM: connecting from the app's
//! `database:` config, running the app's migrations (from [`Hooks::migrations`]),
//! the boot-time convergence switches, seeding from YAML fixtures and dumping the
//! schema.
//!
//! Loco supports **PostgreSQL** and **SQLite** (features `postgres` and
//! `sqlite`).

use std::{collections::HashMap, path::Path, time::Duration};

use futures_util::future::BoxFuture;
use loco_orm::{
    migrate::{DatabaseTasks, DbConfig, EnvConfigs, MigrationState, Migrator, Status},
    Db, Writable,
};

mod clock;
mod dump;
pub mod encryption;
pub(crate) mod own;
mod owner;
#[cfg(test)]
mod run_tests;
mod runs;
#[cfg(test)]
mod scope_tests;
mod selector;

pub use clock::OrmClock;
pub use dump::dump;
pub(crate) use owner::mark_queue_database;
#[cfg(feature = "cli")]
pub(crate) use owner::{production_database, Belongs};

pub(crate) use runs::explain_queue_refusal;
#[cfg(feature = "cli")]
pub(crate) use runs::is_denied;
pub use runs::MigrationFailed;
pub(crate) use runs::{repair, rollback, show_status, Runs};
pub use selector::SelectDatabase;

use crate::{
    app::{
        object::{hooks_of, AnyApp},
        AppContext, Hooks,
    },
    config, env_vars,
    environment::Environment,
    errors::Error,
    Result,
};

/// Tables Loco itself owns (cache, queue, session store): left out of `cargo loco db schema`.
/// The migrator's own two are known to the `Db`, under the names it was given.
pub(crate) const IGNORED_TABLES: &[&str] = &[
    // Where Loco 1.x recorded migrations.
    "seaql_migrations",
    "loco_cache",
    "loco_sessions",
    "pg_loco_queue",
    "pg_loco_queue_processes",
    "sqlt_loco_queue",
    "sqlt_loco_queue_processes",
    "sqlt_loco_queue_lock",
];

/// Several named databases, opened from a `name: database-config` map (the
/// `multi_db` initializer puts one in the router as an `Extension`).
#[derive(Clone, Debug, Default)]
pub struct MultiDb {
    pub db: HashMap<String, Db>,
}

impl MultiDb {
    /// Open every database in `dbs_config`, on the system clock.
    ///
    /// In a transactional test each one is part of the test (see [`connect`]).
    ///
    /// # Errors
    ///
    /// When one of the databases cannot be opened.
    pub async fn new(dbs_config: HashMap<String, config::Database>) -> Result<Self> {
        let clock = crate::clock::Clock::system();
        let mut multi_db = Self::default();
        for (name, cfg) in dbs_config {
            multi_db.db.insert(name, connect(&cfg, &clock).await?);
        }
        Ok(multi_db)
    }

    /// The database called `name`.
    ///
    /// # Errors
    ///
    /// When there is no database by that name.
    pub fn get(&self, name: &str) -> Result<&Db> {
        self.db
            .get(name)
            .ok_or_else(|| Error::Message(format!("db `{name}` not found")))
    }
}

/// Rails' `secret_key_base`: `auth.session.secret`, the development default
/// outside production when it is unset, and nothing in production.
pub(crate) fn signing_secret<'a>(
    config: &'a config::Config,
    environment: &crate::environment::Environment,
) -> Option<&'a str> {
    static WARNED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if config::uses_default_session_secret(config) {
        if *environment == crate::environment::Environment::Production {
            WARNED.get_or_init(|| {
                tracing::warn!(
                    "auth.session.secret is not set; signed ids, generated tokens and \
                     attachment URLs are off"
                );
            });
            return None;
        }
        WARNED.get_or_init(|| {
            tracing::warn!(
                "auth.session.secret is not set; signing ids and tokens with the development \
                 default"
            );
        });
        Some(config::DEV_SESSION_SECRET)
    } else {
        config
            .auth
            .as_ref()
            .and_then(|auth| auth.session.as_ref())
            .and_then(|session| session.secret.as_deref())
            .or(Some(config::DEV_SESSION_SECRET))
    }
}

/// Rails' `ActiveRecord.message_verifiers`, derived from `secret_key_base` at boot: install the
/// process-wide verifiers that signed ids and `generate_token_for` sign with, keyed off
/// `auth.session.secret`, so token code needs no database in scope. Returns whether it did.
///
/// With the secret unset, empty or left at the development default, it follows the cookie
/// policy (`auth::cookies::key_for`'s): outside production it installs verifiers built from
/// the development default and warns once; in production it installs nothing, so signing
/// answers a configuration error naming `auth.session.secret` rather than minting tokens
/// anyone could forge.
///
/// # Errors
///
/// When the verifiers cannot be built from the secret.
pub(crate) fn install_message_verifiers(
    config: &config::Config,
    environment: &crate::environment::Environment,
) -> Result<bool> {
    let Some(secret) = signing_secret(config, environment) else {
        return Ok(false);
    };
    loco_orm::MessageVerifiers::new(secret)?.install();
    Ok(true)
}

/// Open the pool described by `config`, with the app's clock.
///
/// Applies `min/max_connections`, `acquire_timeout` (falling back to `connect_timeout`),
/// `idle_timeout` and `enable_logging` (an `on_statement` hook logging at DEBUG under the
/// target `loco_rs::db`), then runs `run_on_start`.
///
/// `replica_uri` becomes `ConnectOptions::replica_url`: a second pool with the same
/// settings that reads go to.
///
/// `sqlite.pragmas` go to `ConnectOptions::pragma`, run on every new SQLite connection
/// after loco-orm's own defaults.
///
/// Called by the app in a transactional test (`testing::prelude`), the database is
/// part of the test, as in Rails: it is pinned to one connection inside a transaction
/// that is rolled back when the test ends ([`Db::pinned`]). A `SQLite` file is copied
/// for the test first.
///
/// Called by the app in a console session that may not write (`--read-only`,
/// `--sandbox`, `eval` without `--write`), the database is held as the app's own is, also in
/// a task the app spawned and while the app starts.
///
/// # Errors
///
/// When the URI is not usable, the pool cannot be opened, or `run_on_start` fails.
pub async fn connect(config: &config::Database, clock: &crate::clock::Clock) -> Result<Db> {
    let current = loco_orm::Current::db();
    if let Some(session) = current.as_ref().filter(|db| db.protection().is_some()) {
        return Ok(session.__protect(open(config, clock).await?).await?);
    }
    #[cfg(feature = "cli")]
    if let Some(held) = crate::held::held() {
        return held.database(open(config, clock).await?).await;
    }
    if let Some(test) = current.filter(Db::is_pinned)
        && let Some(open) = NAMED.get()
    {
        return open(test, config.clone(), clock.clone()).await;
    }
    open(config, clock).await
}

/// [`connect`] for what the framework itself asks about the migrations and the schema. That
/// changes nothing. The session of a process that may not write (see [`crate::held`]) answers only
/// some of it: it has one connection, and refuses what comes by a cast that the database defines
/// with a function of its own. So there it is asked outside of that session.
pub(crate) async fn connect_to_ask(
    config: &config::Database,
    clock: &crate::clock::Clock,
) -> Result<Db> {
    #[cfg(feature = "cli")]
    if crate::held::held().is_some() {
        return open(config, clock).await;
    }
    connect(config, clock).await
}

/// The app's database, to ask about the migrations and the schema: see [`connect_to_ask`].
pub(crate) async fn to_ask(ctx: &AppContext) -> Result<Db> {
    #[cfg(feature = "cli")]
    if crate::held::held().is_some() {
        return open(&ctx.config.database, &ctx.clock).await;
    }
    Ok(ctx.db.clone())
}

/// Opens a database besides the app's own for the test that runs on the given one. The test
/// helpers set it: they know how to keep such a database inside the test.
#[doc(hidden)]
pub static NAMED: std::sync::OnceLock<OpenNamed> = std::sync::OnceLock::new();

/// See [`NAMED`].
#[doc(hidden)]
pub type OpenNamed = fn(
    Db,
    config::Database,
    crate::clock::Clock,
) -> std::pin::Pin<Box<dyn Future<Output = Result<Db>> + Send>>;

/// [`connect`], in a test too.
#[doc(hidden)]
pub async fn open(config: &config::Database, clock: &crate::clock::Clock) -> Result<Db> {
    open_for(None, config, clock).await
}

/// [`open`] for the app of `environment`, which its migrator stores in the database.
pub(crate) async fn open_for(
    environment: Option<&Environment>,
    config: &config::Database,
    clock: &crate::clock::Clock,
) -> Result<Db> {
    let mut options = loco_orm::ConnectOptions::new(config.uri.clone())
        .max_connections(config.max_connections)
        .min_connections(config.min_connections)
        .acquire_timeout(Duration::from_millis(
            config.acquire_timeout.unwrap_or(config.connect_timeout),
        ))
        .idle_timeout(Some(Duration::from_millis(config.idle_timeout)))
        .session_pooler(config.session_pooler)
        .clock(OrmClock(clock.clone()));
    if config.query_log_tags && config.query_log_request_id {
        // A comment with the request's id makes each statement a new
        // one, which a cache of prepared statements would fill up with.
        options = options.prepared_statements(false);
    }
    if let Some(environment) = environment {
        options = options.environment(environment.to_string());
    }
    if let Some(replica) = &config.replica_uri {
        options = options.replica_url(replica.clone());
    }
    // loco-orm refuses it for SQLite, which has no server to wait for.
    if let Some(limit) = config.client_timeout
        && config.uri.starts_with("postgres")
    {
        options = options.client_timeout(Duration::from_millis(limit));
    }
    #[cfg(feature = "sqlite")]
    crate::sqlite_pragmas::validate(&config.sqlite.pragmas)?;
    for (name, value) in &config.sqlite.pragmas {
        options = options.pragma(name.clone(), value.clone());
    }
    if config.enable_logging {
        options = options.on_statement(|event| {
            tracing::debug!(
                target: "loco_rs::db",
                sql = %event.loggable_sql(),
                elapsed_ms = u64::try_from(event.elapsed().as_millis()).unwrap_or(u64::MAX),
                "statement"
            );
        });
    }
    let db = Db::connect_with(options).await?;
    if let Some(run_on_start) = &config.run_on_start {
        loco_orm::raw::execute(run_on_start).run().on(&db).await?;
    }
    Ok(db)
}

/// A handle that never connects, for a command that reads the app while its
/// database is down. A query on it fails.
pub(crate) async fn offline(config: &config::Database) -> Result<Db> {
    Ok(Db::connect_with(
        loco_orm::ConnectOptions::new(config.uri.clone())
            .max_connections(0)
            .acquire_timeout(Duration::from_millis(1)),
    )
    .await?)
}

/// The database name of a connection string (`postgres://u:p@host/name?x=y` → `name`).
///
/// # Errors
///
/// When the string has no database name.
pub fn extract_db_name(conn_str: &str) -> Result<&str> {
    let after_scheme = conn_str
        .split_once("://")
        .map_or(conn_str, |(_, rest)| rest);
    let without_query = after_scheme.split(['?', '#']).next().unwrap_or("");
    without_query
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::string("could not extract db_name"))
}

/// `CREATE DATABASE` for the URI's database on PostgreSQL (through the `postgres` admin
/// database); on SQLite the file is created (an existing file is not an error).
///
/// The statement's options come from `LOCO_POSTGRES_DB_OPTIONS` (default
/// `ENCODING='UTF8'`).
///
/// # Errors
///
/// When a PostgreSQL database already exists, the URI has no database name, or the
/// server refuses.
pub async fn create(db_uri: &str) -> Result<()> {
    let options = std::env::var(env_vars::POSTGRES_DB_OPTIONS).ok();
    let created = Db::create_database(db_uri, options.as_deref()).await?;
    if !created && !db_uri.starts_with("sqlite:") {
        tracing::info!(db_uri = %crate::credentials::mask_passwords(db_uri), "database already exists");
        return Err(Error::string("database already exists"));
    }
    Ok(())
}

/// Create the database unless it is there (`db prepare`).
///
/// Returns Rails' `Created database 'name'` when it was created, `None` when it
/// already existed.
///
/// It connects to the database first, so a role that may not create databases is only refused
/// when there is one to create.
///
/// # Errors
///
/// When the URI has no database name, or the server refuses.
pub async fn create_if_missing(db_uri: &str) -> Result<Option<String>> {
    if !db_uri.starts_with("sqlite:") {
        match Db::connect(db_uri).await {
            Ok(db) => {
                db.close().await;
                return Ok(None);
            }
            Err(loco_orm::Error::NoDatabase { .. }) => {}
            Err(err) => return Err(err.into()),
        }
    }
    let options = std::env::var(env_vars::POSTGRES_DB_OPTIONS).ok();
    let created = Db::create_database(db_uri, options.as_deref()).await?;
    Ok(created.then(|| {
        loco_orm::migrate::TaskMessage::Created(DbConfig::primary(db_uri).database()).to_string()
    }))
}

/// Rails' line for `db create` when there is nothing to create.
#[cfg(feature = "cli")]
pub(crate) fn already_exists(db_uri: &str) -> String {
    loco_orm::migrate::TaskMessage::AlreadyExists(DbConfig::primary(db_uri).database()).to_string()
}

/// An error when the URI names a SQLite file that is not there: connecting would create it.
pub(crate) async fn refuse_missing_file(db_uri: &str) -> Result<()> {
    if db_uri.starts_with("sqlite:") && !Db::database_exists(db_uri).await? {
        return Err(Error::coded(
            "database_unreachable",
            format!(
                "the database '{}' does not exist",
                DbConfig::primary(db_uri).database()
            ),
            "run `cargo loco db prepare` to create it and its tables",
        ));
    }
    Ok(())
}

/// Create the queue's database unless it is there or is the app's own.
///
/// # Errors
///
/// When the URI has no database name, or the server refuses.
#[doc(hidden)]
pub async fn create_queue_database(config: &config::Config) -> Result<Option<String>> {
    match queue_database(config) {
        Some(uri) => create_if_missing(uri).await,
        None => Ok(None),
    }
}

/// The URI of the queue's database, when it is not the app's own.
fn queue_database(config: &config::Config) -> Option<&str> {
    config
        .queue
        .as_ref()
        .and_then(config::QueueConfig::database_uri)
        .filter(|uri| *uri != config.database.uri)
}

/// Whether the user turned the check of the stored environment off.
fn environment_check_disabled() -> bool {
    std::env::var_os(env_vars::DISABLE_ENVIRONMENT_CHECK).is_some()
}

/// Rails' `db:check_protected_environments` for databases that are not open: refuse them unless each was
/// last migrated in `environment`, and that is not production.
async fn check_databases(uris: &[&str], environment: &Environment) -> Result<()> {
    if environment_check_disabled() {
        return Ok(());
    }
    let environment = environment.to_string();
    let databases = uris.iter().map(|uri| DbConfig::primary(uri)).collect();
    let configs = EnvConfigs::new().env(&environment, databases);
    DatabaseTasks::new("db")
        .check_protected_databases(&configs, &environment)
        .await?;
    Ok(())
}

/// Rails' `db:check_protected_environments`, before a command empties `db`: refuse it unless it was last
/// migrated in `environment`, and that is not production.
///
/// # Errors
///
/// [`loco_orm::Error::ProtectedEnvironment`], [`loco_orm::Error::EnvironmentMismatch`] or
/// [`loco_orm::Error::NoEnvironmentInSchema`], or when the database cannot be read.
pub(crate) async fn check_environment(db: &Db, environment: &Environment) -> Result<()> {
    if environment_check_disabled() {
        return Ok(());
    }
    DatabaseTasks::new("db")
        .check_protected_environments(db, &environment.to_string())
        .await?;
    Ok(())
}

/// [`check_environment`] for the switches of the config that empty the database at boot: the config
/// says it for this environment, so a database of another one is refused, and one whose migrations ran
/// without storing their environment: it may be production's.
async fn check_environment_of_boot(db: &Db, environment: &Environment) -> Result<()> {
    if environment_check_disabled() {
        return Ok(());
    }
    DatabaseTasks::new("db")
        .protected_environments(&[])
        .check_protected_environments(db, &environment.to_string())
        .await?;
    Ok(())
}

/// Drop the database (Rails `db:drop`): `Dropped database 'name'`.
///
/// Refused in production, for a database that was last migrated in another environment, and while another session is
/// connected to a PostgreSQL database.
///
/// # Errors
///
/// In production, for a database of another environment, when there is no such database, or the
/// server refuses.
pub async fn drop(db_uri: &str, environment: &Environment) -> Result<String> {
    refuse_in_production(environment, "db drop")?;
    check_databases(&[db_uri], environment).await?;
    Ok(DatabaseTasks::drop_reported(&DbConfig::primary(db_uri))
        .await?
        .to_string())
}

/// Drop the app's database, and the queue's when it has one of its own, as Rails
/// drops every database of the environment. One line for each that was dropped.
///
/// # Errors
///
/// As [`drop`], for either database, before one of them goes. The queue's database goes also when
/// there is no database of the app, but not when the server refuses to drop the app's.
#[cfg(any(feature = "cli", test))]
pub(crate) async fn drop_all(
    config: &config::Config,
    environment: &Environment,
) -> Result<Vec<String>> {
    refuse_in_production(environment, "db drop")?;
    let queue = queue_database(config);
    let all: Vec<&str> = [Some(config.database.uri.as_str()), queue]
        .into_iter()
        .flatten()
        .collect();
    check_databases(&all, environment).await?;
    // The one of the queue has no migrations, so that check lets it pass.
    owner::refuse_production_queue(config).await?;
    let app = Db::drop_database(&config.database.uri).await?;
    let queue = match queue {
        Some(uri) => Db::drop_database(uri).await?.then_some(uri),
        None => None,
    };
    if !app {
        return Err(Error::coded(
            "database_not_found",
            format!(
                "Database '{}' does not exist",
                DbConfig::primary(&config.database.uri).database()
            ),
            "there is nothing to drop; `cargo loco db prepare` creates it",
        ));
    }
    Ok([Some(config.database.uri.as_str()), queue]
        .into_iter()
        .flatten()
        .map(|uri| {
            loco_orm::migrate::TaskMessage::Dropped(DbConfig::primary(uri).database()).to_string()
        })
        .collect())
}

/// Rails' protected environments: a command that destroys data does not run in production.
///
/// # Errors
///
/// In production.
pub fn refuse_in_production(environment: &Environment, command: &str) -> Result<()> {
    if *environment == Environment::Production {
        return Err(Error::coded(
            crate::errors::PROTECTED,
            format!("`{command}` destroys data and is refused in the production environment"),
            "`--write` does not allow it; use the tools of the database itself if you mean it",
        ));
    }
    Ok(())
}

/// Load the fixture folder `dir` (`tests/fixtures/<table>.yml`, Rails' fixture files) in
/// one transaction, replacing the rows of each table that has a file; how many rows.
///
/// # Errors
///
/// When a file does not parse, names an unknown column, or a row does not insert.
pub async fn load_fixtures(db: &Db, dir: &Path) -> Result<usize> {
    let fixtures = loco_orm::fixtures::FixtureFolder::read(dir)?;
    if fixtures.table_names().is_empty() {
        return Ok(0);
    }
    Ok(db
        .transaction(async |tx| fixtures.load().on(tx).await)
        .await?)
}

/// Leaves a database marked as production marked so, whatever the environment of the run is
/// called: the commands ask it whether they may write. With `run` off, a run of another
/// environment ends with an error before it migrates one.
fn keep_production(migrator: Migrator<'_>, run: bool) -> Migrator<'_> {
    if environment_check_disabled() {
        return migrator;
    }
    migrator.__keep_environments(&[&Environment::Production.to_string()], run)
}

/// The app's migrator: `Migrator::new(db, H::migrations())`, logging each migration at INFO.
/// It does not migrate a production database for another environment.
pub fn migrator<H: Hooks>(db: &Db) -> Migrator<'_> {
    migrator_of(hooks_of::<H>(), db)
}

pub(crate) fn migrator_of(hooks: AnyApp, db: &Db) -> Migrator<'_> {
    use loco_orm::migrate::Event;
    // Not a command, which would have asked for `--write`: this is the app that starts.
    let migrator = Migrator::new(db, hooks.migrations()).for_one_command();
    keep_production(migrator, false).on_event(|event| match event {
        Event::MigrationStarted {
            version,
            name,
            direction,
        } => tracing::info!(
            version,
            name = name.as_str(),
            ?direction,
            "migration started"
        ),
        Event::MigrationFinished(applied) => tracing::info!(
            version = applied.version,
            name = applied.name.as_str(),
            direction = ?applied.direction,
            elapsed_ms = u64::try_from(applied.elapsed.as_millis()).unwrap_or(u64::MAX),
            "migration finished"
        ),
        Event::Message { version, line } => tracing::info!(version, "{line}"),
        Event::ObjectLeft { version, line, .. } => tracing::warn!(version, "{line}"),
        Event::MigrationUnknown { version, name } => tracing::warn!(
            version,
            name = name.as_str(),
            "{}",
            unknown_line(*version, name)
        ),
        _ => {}
    })
}

/// The line `cargo loco db migrate|rollback|redo|reset` prints for each migration that ran,
/// as Rails does: `== 20240101000001 create_posts: migrated (0.0012s)` (`reverted` when
/// rolled back).
pub(crate) fn progress_line(applied: &loco_orm::migrate::Applied) -> String {
    let verb = match applied.direction {
        loco_orm::migrate::Direction::Up => "migrated",
        loco_orm::migrate::Direction::Down => "reverted",
    };
    format!(
        "== {} {}: {verb} ({:.4}s)",
        applied.version,
        applied.name,
        applied.elapsed.as_secs_f64()
    )
}

/// What `migrate` and `prepare` say of a migration the database has and the code does not:
/// Rails shows it as `NO FILE` in `db:migrate:status` only.
fn unknown_line(version: i64, name: &str) -> String {
    let name = if name.is_empty() {
        String::new()
    } else {
        format!(" {name}")
    };
    format!(
        "warning: migration {version}{name} is applied to the database but is not in the code: \
         the database is ahead of this version of the app"
    )
}

/// `migrator` hands [`progress_line`] of each finished migration, the messages migrations write
/// and [`unknown_line`] of each one the code does not have to `report`, and nothing else: the CLI's migrator, which prints the
/// lines instead of logging them.
pub(crate) fn with_progress<F>(migrator: Migrator<'_>, report: F) -> Migrator<'_>
where
    F: Fn(&str) + Send + Sync + 'static,
{
    migrator.on_event(move |event| match event {
        loco_orm::migrate::Event::MigrationFinished(applied) => report(&progress_line(applied)),
        loco_orm::migrate::Event::Message { line, .. }
        | loco_orm::migrate::Event::ObjectLeft { line, .. } => report(line),
        loco_orm::migrate::Event::MigrationUnknown { version, name } => {
            report(&unknown_line(*version, name));
        }
        _ => {}
    })
}

/// The migrator `cargo loco db` uses: one plain [`progress_line`] per migration on stdout.
pub(crate) fn cli_migrator(hooks: AnyApp, db: &Db) -> Migrator<'_> {
    let migrator = Migrator::new(db, hooks.migrations()).for_one_command();
    with_progress(keep_production(migrator, true), |line| {
        // One line on stdout (stderr under `--json`).
        crate::say::say_args(format_args!("{line}"));
    })
}

/// [`cli_migrator`], with failures that name the migration.
pub(crate) fn cli_runs(hooks: AnyApp, db: &Db) -> Runs<'_> {
    Runs::new(db, cli_migrator(hooks, db))
}

/// Apply every pending migration.
///
/// # Errors
///
/// When a migration fails or another process holds the migration lock.
pub async fn migrate<H: Hooks>(db: &Db) -> Result<()> {
    migrate_of(hooks_of::<H>(), db).await
}

pub(crate) fn migrate_of(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<()>> {
    Box::pin(migrate_in(hooks, db))
}

async fn migrate_in(hooks: AnyApp, db: &Db) -> Result<()> {
    migrate_with(&Runs::new(db, migrator_of(hooks, db))).await
}

async fn migrate_with(runs: &Runs<'_>) -> Result<()> {
    runs.finish(runs.migrator.up()).await?;
    Ok(())
}

/// Roll back the last `steps` migrations.
///
/// # Errors
///
/// When a migration cannot be reversed or fails.
pub async fn down<H: Hooks>(db: &Db, steps: u32) -> Result<()> {
    down_of(hooks_of::<H>(), db, steps).await
}

pub(crate) fn down_of(hooks: AnyApp, db: &Db, steps: u32) -> BoxFuture<'_, Result<()>> {
    Box::pin(down_in(hooks, db, steps))
}

async fn down_in(hooks: AnyApp, db: &Db, steps: u32) -> Result<()> {
    let runs = Runs::new(db, migrator_of(hooks, db));
    runs.finish(runs.migrator.down(steps)).await?;
    Ok(())
}

/// Roll back the last `steps` migrations and apply them again.
///
/// # Errors
///
/// When a migration cannot be reversed or fails.
pub async fn redo<H: Hooks>(db: &Db, steps: u32) -> Result<()> {
    redo_of(hooks_of::<H>(), db, steps).await
}

pub(crate) fn redo_of(hooks: AnyApp, db: &Db, steps: u32) -> BoxFuture<'_, Result<()>> {
    Box::pin(redo_in(hooks, db, steps))
}

async fn redo_in(hooks: AnyApp, db: &Db, steps: u32) -> Result<()> {
    let runs = Runs::new(db, migrator_of(hooks, db));
    runs.finish(runs.migrator.redo(steps)).await?;
    Ok(())
}

/// Drop every table, then apply every migration.
///
/// # Errors
///
/// When dropping or a migration fails.
pub async fn reset<H: Hooks>(db: &Db) -> Result<()> {
    reset_of(hooks_of::<H>(), db).await
}

pub(crate) fn reset_of(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<()>> {
    Box::pin(reset_in(hooks, db))
}

async fn reset_in(hooks: AnyApp, db: &Db) -> Result<()> {
    let runs = Runs::new(db, migrator_of(hooks, db));
    runs.finish(runs.migrator.reset()).await?;
    Ok(())
}

/// Every migration in the code or the database, in version order.
///
/// # Errors
///
/// When the migration table cannot be read.
pub async fn status<H: Hooks>(db: &Db) -> Result<Vec<Status>> {
    status_of(hooks_of::<H>(), db).await
}

pub(crate) fn status_of(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<Vec<Status>>> {
    Box::pin(status_in(hooks, db))
}

async fn status_in(hooks: AnyApp, db: &Db) -> Result<Vec<Status>> {
    Ok(migrator_of(hooks, db).status().await?)
}

/// The table `cargo loco db status` prints: `Migrator::status_table`.
///
/// # Errors
///
/// When the migration table cannot be read.
pub async fn status_table<H: Hooks>(db: &Db) -> Result<String> {
    status_table_of(hooks_of::<H>(), db).await
}

pub(crate) fn status_table_of(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<String>> {
    Box::pin(status_table_in(hooks, db))
}

async fn status_table_in(hooks: AnyApp, db: &Db) -> Result<String> {
    Ok(migrator_of(hooks, db).status_table().await?)
}

/// Refuse a database in which a migration stopped half way: no other one runs until
/// `Migrator::repair` says what became of it.
pub(crate) async fn refuse_dirty(hooks: AnyApp, db: &Db) -> Result<()> {
    match migrator_of(hooks, db).check_pending().await {
        Err(dirty @ loco_orm::Error::MigrationDirty { .. }) => Err(dirty.into()),
        Err(loco_orm::Error::PendingMigrations { .. }) | Ok(()) => Ok(()),
        Err(other) => Err(other.into()),
    }
}

/// Refuse a database Loco 1.x migrated whose records `cargo loco db migrations import` has not
/// carried over. The migrator checks this itself; what empties tables without it calls this.
///
/// # Errors
///
/// [`loco_orm::Error::UnimportedMigrations`], or when the database cannot be read.
pub async fn check_imported<H: Hooks>(db: &Db) -> Result<()> {
    check_imported_of(hooks_of::<H>(), db).await
}

pub(crate) fn check_imported_of(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<()>> {
    Box::pin(check_imported_in(hooks, db))
}

async fn check_imported_in(hooks: AnyApp, db: &Db) -> Result<()> {
    Ok(migrator_of(hooks, db).check_imported().await?)
}

/// What to tell about values Loco 1.x wrote to a `SQLite` database in a form this version reads or
/// compares wrongly; `None` when there are none. Names every column that holds one.
///
/// A database without a `seaql_migrations` table is not looked at.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn unconverted_values(db: &Db) -> Result<Option<String>> {
    unconverted_in(&Migrator::new(db, loco_orm::migrate::Migrations::new())).await
}

/// [`unconverted_values`] of the database of `migrator`, which may know that there is no
/// `seaql_migrations`: a command looks for it once.
async fn unconverted_in(migrator: &Migrator<'_>) -> Result<Option<String>> {
    let columns: Vec<String> = migrator
        .unconverted_columns()
        .await?
        .into_iter()
        // The queue's own table: it keeps the form 1.x used.
        .filter(|column| !column.starts_with("sqlt_loco_"))
        .collect();
    if columns.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} hold{} values written by Loco 1.x. Reading them fails, or they compare and sort \
         wrongly without an error: users whose `pid` is one of them cannot sign in. Convert them \
         with the migration of step 3 of the upgrade guide, then run `cargo loco db migrate`. If \
         that migration has run already, it does not run again: make a new one with `cargo loco \
         generate migration ConvertOldValues`, give it the same code for these columns, and run \
         `cargo loco db migrate`. \
         https://loco.rs/docs/extras/upgrades/#step-3-values-stored-by-1x-on-sqlite",
        columns.join(", "),
        if columns.len() == 1 { "s" } else { "" },
    )))
}

/// Print [`unconverted_values`] after a `cargo loco db` command.
pub(crate) async fn say_unconverted_values(migrator: &Migrator<'_>) -> Result<()> {
    if let Some(message) = unconverted_in(migrator).await? {
        crate::say::say_args(format_args!("Warning: {message}"));
    }
    Ok(())
}

/// `cargo loco db migrations import`: print what carrying the records of `seaql_migrations`
/// over to the ledger does, then do it unless `dry_run` is set.
///
/// # Errors
///
/// When `seaql_migrations` names a migration the app does not have; nothing is changed then.
pub(crate) async fn import_migrations(hooks: AnyApp, db: &Db, dry_run: bool) -> Result<()> {
    let migrator = migrator_of(hooks, db);
    let plan = migrator.import_plan().await?;
    crate::say::say_args(format_args!("{plan}"));
    if !plan.unmatched.is_empty() {
        return Err(loco_orm::Error::UnmatchedMigrations {
            names: plan.unmatched,
        }
        .into());
    }
    if dry_run {
        crate::say::say_args(format_args!("Dry run: nothing was changed"));
    } else {
        let count = migrator.import().await?.imported.len();
        crate::say::say_args(format_args!(
            "Recorded {count} migration{} in {}",
            if count == 1 { "" } else { "s" },
            migrator.ledger_table_name()
        ));
    }
    say_unconverted_values(&migrator).await
}

/// `migrate <version>_<name>` for each migration that has not run.
fn pending(all: &[Status]) -> Vec<String> {
    all.iter()
        .filter(|migration| migration.state == MigrationState::Pending)
        .map(|migration| format!("migrate {}_{}", migration.version, migration.name))
        .collect()
}

/// Adds what boot does to a production database to the audit file. Without the
/// `cli` feature there is none.
fn record_start(ctx: &AppContext, changes: impl FnOnce() -> Vec<String>) {
    #[cfg(feature = "cli")]
    crate::cli::record_start(&ctx.environment, &changes());
    #[cfg(not(feature = "cli"))]
    let _ = (ctx, changes);
}

/// The migrations of the code that `db` does not have, or has half of: one sentence that names
/// them and the command to run. `None` when there are none.
///
/// # Errors
///
/// [`loco_orm::Error::UnimportedMigrations`], or when the database cannot be read.
pub async fn unapplied_migrations<H: Hooks>(db: &Db) -> Result<Option<String>> {
    unapplied_migrations_of(hooks_of::<H>(), db).await
}

pub(crate) fn unapplied_migrations_of(
    hooks: AnyApp,
    db: &Db,
) -> BoxFuture<'_, Result<Option<String>>> {
    Box::pin(unapplied_migrations_in(hooks, db))
}

async fn unapplied_migrations_in(hooks: AnyApp, db: &Db) -> Result<Option<String>> {
    Ok(unapplied_line(&migrator_of(hooks, db).status().await?))
}

fn unapplied_line(status: &[Status]) -> Option<String> {
    let named = |state: MigrationState| -> Vec<String> {
        status
            .iter()
            .filter(|s| s.state == state)
            .map(|s| format!("{} {}", s.version, s.name))
            .collect()
    };
    if let Some(stopped) = named(MigrationState::Dirty).first() {
        return Some(format!(
            "migration {stopped} stopped half way: no migration runs until `cargo loco db \
             migrations repair` clears it"
        ));
    }
    if let Some(reused) = status.iter().find_map(|s| s.reused.as_ref()) {
        return Some(reused.to_string());
    }
    let pending = named(MigrationState::Pending);
    (!pending.is_empty()).then(|| {
        format!(
            "{} not applied to the database: {}. Run `cargo loco db migrate`",
            if pending.len() == 1 {
                "1 migration is".to_string()
            } else {
                format!("{} migrations are", pending.len())
            },
            pending.join(", ")
        )
    })
}

/// Boot without `auto_migrate`: refuse a database of Loco 1.x, and log what is not applied. A
/// database that cannot be read is left to whoever needs it.
async fn warn_of_unapplied(migrator: &Migrator<'_>) -> Result<()> {
    match migrator.status().await {
        Ok(status) => {
            if let Some(message) = unapplied_line(&status) {
                tracing::warn!("{message}");
            }
        }
        Err(err @ loco_orm::Error::UnimportedMigrations { .. }) => return Err(err.into()),
        Err(err) => tracing::warn!(error = %err, "could not read which migrations are applied"),
    }
    Ok(())
}

/// `cargo loco doctor`: whether every migration of the code is applied.
pub(crate) async fn check_unapplied(hooks: AnyApp, db: &Db) -> crate::doctor::Check {
    use crate::doctor::{Check, CheckStatus};
    let (status, message, description) = match unapplied_migrations_of(hooks, db).await {
        Ok(None) => (CheckStatus::Ok, "migrations: all applied", None),
        Ok(problem) => (CheckStatus::NotOk, "migrations: not all applied", problem),
        Err(err) => (
            CheckStatus::NotOk,
            "migrations: not read",
            Some(err.to_string()),
        ),
    };
    Check {
        status,
        message: message.to_string(),
        description,
    }
}

/// Boot-time convergence, with the config switches Loco has always had.
///
/// `dangerously_recreate` resets the schema; otherwise `auto_migrate` migrates and
/// `dangerously_truncate` calls [`Hooks::truncate`]. Each of them first refuses a database
/// Loco 1.x migrated whose records were not carried over ([`check_imported`]), and the two
/// `dangerously_` ones a database that was last migrated in another environment, or does not say in which.
///
/// With `auto_migrate` off, such a database is refused too, and a warning names the migrations
/// that are not applied. A database whose columns still hold values in the form of 1.x
/// ([`unconverted_values`]) is refused at the end, once a migration had the chance to convert them.
///
/// # Errors
///
/// When a migration or the app's `truncate` fails.
pub async fn converge<H: Hooks>(ctx: &AppContext, config: &config::Database) -> Result<()> {
    converge_of(hooks_of::<H>(), ctx, config).await
}

#[doc(hidden)]
pub fn converge_of<'a>(
    hooks: AnyApp,
    ctx: &'a AppContext,
    config: &'a config::Database,
) -> BoxFuture<'a, Result<()>> {
    Box::pin(converge_in(hooks, ctx, config))
}

async fn converge_in(hooks: AnyApp, ctx: &AppContext, config: &config::Database) -> Result<()> {
    if config.dangerously_recreate || config.dangerously_truncate {
        // Before the migrations, which store this environment.
        check_environment_of_boot(&ctx.db, &ctx.environment).await?;
        if let Some(warning) = emptied_at_start(config, &ctx.environment) {
            config::warn_at_start(&warning);
        }
    }
    if config.dangerously_recreate {
        record_start(ctx, || vec!["recreate the schema".to_string()]);
        tracing::info!("recreating schema");
        reset_of(hooks, &ctx.db).await?;
        return Ok(());
    }

    let runs = Runs::new(&ctx.db, migrator_of(hooks, &ctx.db));
    if config.auto_migrate {
        tracing::info!("auto migrating");
        crate::doctor::check_migrations(hooks)?;
        // `migrate` says what is wrong when the status cannot be read.
        if ctx.environment == Environment::Production
            && let Ok(all) = status_of(hooks, &ctx.db).await
        {
            record_start(ctx, || pending(&all));
        }
        migrate_with(&runs).await?;
    } else {
        warn_of_unapplied(&runs.migrator).await?;
    }

    if config.dangerously_truncate {
        tracing::info!("truncating tables");
        runs.migrator.check_imported().await?;
        record_start(ctx, || vec!["truncate the tables".to_string()]);
        ctx.db_scope(|| hooks.truncate(ctx)).await?;
    }

    refuse_old_values(&runs.migrator).await
}

/// What a start says before it empties the database. Not in development and
/// test, where that is usual.
fn emptied_at_start(config: &config::Database, environment: &Environment) -> Option<String> {
    let (switch, what) = if config.dangerously_recreate {
        ("dangerously_recreate", "drops every table")
    } else if config.dangerously_truncate {
        ("dangerously_truncate", "empties every table")
    } else {
        return None;
    };
    if matches!(environment, Environment::Development | Environment::Test) {
        return None;
    }
    Some(format!(
        "all data is deleted now and at every start: `database.{switch}: true` {what} in the \
         {environment} environment. Remove that line to keep the data"
    ))
}

/// Refuse a database that holds [`unconverted_values`]: the app reads them wrongly, and what it
/// writes beside them compares wrongly to them. One that cannot be read is left to whoever needs it.
async fn refuse_old_values(migrator: &Migrator<'_>) -> Result<()> {
    match unconverted_in(migrator).await {
        Ok(Some(message)) => return Err(Error::Message(message)),
        Ok(None) => {}
        Err(err) => tracing::debug!(error = %err, "did not look for values of Loco 1.x"),
    }
    Ok(())
}

/// What the app's own code is kept from, outside of the server too: a database of Loco 1.x whose
/// migration records or values were not carried over. Changes nothing, and lets a database pass that
/// cannot be read: a task may not need it.
pub(crate) fn refuse_old(hooks: AnyApp, db: &Db) -> BoxFuture<'_, Result<()>> {
    Box::pin(async move {
        let migrator = migrator_of(hooks, db);
        match migrator.check_imported().await {
            Err(err @ loco_orm::Error::UnimportedMigrations { .. }) => return Err(err.into()),
            Err(err) => tracing::debug!(error = %err, "did not look for records of Loco 1.x"),
            Ok(()) => {}
        }
        refuse_old_values(&migrator).await
    })
}

/// Whether the app has migrations and the database has run none: its tables are not there yet. A
/// database that cannot be read, or that has records of Loco 1.x, is another matter.
pub(crate) fn is_unprepared(hooks: AnyApp, db: &Db) -> BoxFuture<'_, bool> {
    Box::pin(async move {
        status_of(hooks, db).await.is_ok_and(|all| {
            !all.is_empty() && all.iter().all(|s| s.state == MigrationState::Pending)
        })
    })
}

/// Whether `message` is SQLite's about a file, or a folder, that this user may not write to.
#[cfg(feature = "cli")]
pub(crate) fn names_readonly_file(message: &str) -> bool {
    message.contains("attempt to write a readonly database")
}

/// Whether `message` is a database's error about a table it does not have.
#[cfg(any(feature = "cli", test))]
pub(crate) fn names_missing_table(message: &str) -> bool {
    message.contains("no such table")
        || (message.contains("relation \"") && message.contains("does not exist"))
}

/// The live schema, to write as loco-orm migration source with
/// [`SchemaDump::render`](loco_orm::migrate::SchemaDump::render) (Rails' `schema.rb`).
///
/// One `pub fn schema(s: &mut Schema)` that, run on an empty database, builds the same
/// tables. It imports the DSL from `loco_rs::orm` and names the migrations it holds. Loco's
/// own tables (`IGNORED_TABLES`) are left out; `not_dumped` names what the file cannot hold.
///
/// # Errors
///
/// When the catalog cannot be read.
pub async fn dump_schema(db: &Db) -> Result<loco_orm::migrate::SchemaDump> {
    let mut options = loco_orm::migrate::DumpOptions::new()
        .crate_path("loco_rs::orm")
        .versions();
    for table in IGNORED_TABLES {
        options = options.ignore(table);
    }
    Ok(db.dump_schema(&options).await?)
}

/// Delete every row of `M` with one `DELETE` (no hooks, no callbacks) and say how many.
///
/// # Errors
///
/// When the statement fails.
pub async fn truncate<M: Writable>(db: &Db) -> Result<u64>
where
    Db: loco_orm::Writes<M>,
    loco_orm::Current: loco_orm::Writes<M>,
{
    Ok(M::query().all_rows().delete_all().on(db).await?)
}

/// Load a YAML file (a list of rows) into `M`; [`dump`] writes one.
///
/// The rows are read through `M`'s own
/// `Deserialize`, inserted whole (keys and timestamps as written) with one
/// `M::insert_all(rows).run().on(db)`, then the key sequence moves past the largest key on
/// PostgreSQL, so a later default insert does not collide. The key may be a UUID, a text or several
/// columns, and `M` may have none.
///
/// The rows go in as the file lists them. A table without a key keeps no order, so they may be read in another.
///
/// # Errors
///
/// When the file cannot be read or parsed, or the insert fails.
pub async fn seed<M>(db: &Db, path: &Path) -> Result<()>
where
    M: Writable + serde::de::DeserializeOwned + loco_orm::write::NewRow<M>,
    Db: loco_orm::Writes<M>,
    loco_orm::Current: loco_orm::Writes<M>,
{
    let text = std::fs::read_to_string(path)?;
    let rows: Vec<M> = serde_yaml::from_str(&text)?;
    if rows.is_empty() {
        return Ok(());
    }
    loco_orm::InsertMany::<M>::new(rows).run().on(db).await?;
    db.reset_key_sequence::<M>().await?;
    Ok(())
}

#[cfg(test)]
mod replica_tests {
    use loco_orm::Role;

    use crate::{clock::Clock, tests_cfg::config::get_database_config};

    /// A server that says nothing is given up after `client_timeout`; SQLite has no server.
    #[tokio::test]
    async fn client_timeout_ends_the_wait_for_a_silent_server() {
        let mut config = get_database_config();
        config.client_timeout = Some(300);
        let db = super::connect(&config, &Clock::default()).await.unwrap();
        loco_orm::raw::execute("SELECT 1")
            .run()
            .on(&db)
            .await
            .unwrap();

        let Ok(server) = std::env::var("LOCO_TEST_POSTGRES_URL") else {
            println!("skipped: LOCO_TEST_POSTGRES_URL is not set");
            return;
        };
        config.uri = format!("{server}/postgres");
        let db = super::connect(&config, &Clock::default()).await.unwrap();
        let started = std::time::Instant::now();
        let silent = loco_orm::raw::execute("SELECT pg_sleep(5)")
            .run()
            .on(&db)
            .await;
        assert!(
            matches!(silent, Err(loco_orm::Error::ConnectionLost { .. })),
            "{silent:?}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
    }

    #[tokio::test]
    async fn replica_uri_opens_a_reading_pool_of_its_own() {
        let clock = Clock::default();
        let mut config = get_database_config();
        let db = super::connect(&config, &clock).await.unwrap();
        assert_eq!(db.pool_id(Role::Reading), db.pool_id(Role::Writing));

        config.replica_uri = Some("sqlite::memory:".to_string());
        let db = super::connect(&config, &clock).await.unwrap();
        assert_ne!(db.pool_id(Role::Reading), db.pool_id(Role::Writing));
    }
}

#[cfg(test)]
mod emptied_tests {
    use crate::environment::Environment;

    #[test]
    fn a_start_that_deletes_the_data_warns_outside_development_and_test() {
        let mut config = crate::tests_cfg::config::get_database_config();
        config.dangerously_recreate = false;
        config.dangerously_truncate = false;
        let warning = super::emptied_at_start;
        let staging = Environment::Any("staging".to_string());
        assert_eq!(warning(&config, &Environment::Production), None);

        config.dangerously_truncate = true;
        for environment in [&Environment::Production, &staging] {
            let said = warning(&config, environment).unwrap();
            assert!(said.contains("`database.dangerously_truncate: true`"));
        }
        config.dangerously_recreate = true;
        let said = warning(&config, &Environment::Production).unwrap();
        assert!(said.contains("`database.dangerously_recreate: true`"));
        for environment in [Environment::Development, Environment::Test] {
            assert_eq!(warning(&config, &environment), None);
        }
    }
}

#[cfg(test)]
mod progress_tests {
    use std::sync::{Arc, Mutex};

    use loco_orm::migrate::{prelude::*, Applied, Direction, Migrator};

    use super::{connect, progress_line, with_progress};

    struct CreatePosts;
    impl Change for CreatePosts {
        fn change(&self, s: &mut Schema) {
            s.create_table("posts", |t| {
                t.id();
                t.string("title");
            });
        }
    }

    struct CreateComments;
    impl Change for CreateComments {
        fn change(&self, s: &mut Schema) {
            s.create_table("comments", |t| {
                t.id();
                t.text("content");
            });
        }
    }

    fn migrations() -> Migrations {
        Migrations::new()
            .add(20_240_101_000_001, "create_posts", CreatePosts)
            .add(20_240_101_000_002, "create_comments", CreateComments)
    }

    /// `== <version> <name>: migrated|reverted (<seconds, 4 places>s)`.
    fn assert_progress_line(line: &str, version: i64, name: &str, verb: &str) {
        let prefix = format!("== {version} {name}: {verb} (");
        let seconds = line
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix("s)"))
            .unwrap_or_else(|| panic!("`{line}` is not `{prefix}<secs>s)`"));
        let (whole, fraction) = seconds.split_once('.').expect("a decimal point");
        assert!(whole.parse::<u64>().is_ok(), "line: {line}");
        assert_eq!(fraction.len(), 4, "line: {line}");
        assert!(fraction.chars().all(|c| c.is_ascii_digit()), "line: {line}");
    }

    #[test]
    fn progress_line_is_rails_banner_without_padding() {
        let mut applied = Applied {
            version: 20_240_101_000_001,
            name: "create_posts".to_string(),
            direction: Direction::Up,
            elapsed: std::time::Duration::from_micros(1_234),
        };
        assert_eq!(
            progress_line(&applied),
            "== 20240101000001 create_posts: migrated (0.0012s)"
        );
        applied.direction = Direction::Down;
        applied.elapsed = std::time::Duration::from_millis(2_500);
        assert_eq!(
            progress_line(&applied),
            "== 20240101000001 create_posts: reverted (2.5000s)"
        );
    }

    #[tokio::test]
    async fn the_cli_migrator_reports_one_line_per_migration() {
        let db = connect(
            &crate::tests_cfg::config::test_config().database,
            &crate::clock::Clock::system(),
        )
        .await
        .unwrap();
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let report = {
            let lines = lines.clone();
            move |line: &str| lines.lock().unwrap().push(line.to_string())
        };
        let take = || std::mem::take(&mut *lines.lock().unwrap());

        with_progress(Migrator::new(&db, migrations()), report.clone())
            .up()
            .await
            .unwrap();
        let up = take();
        assert_eq!(up.len(), 2, "one line per migration: {up:?}");
        assert_progress_line(&up[0], 20_240_101_000_001, "create_posts", "migrated");
        assert_progress_line(&up[1], 20_240_101_000_002, "create_comments", "migrated");

        // Nothing pending: nothing printed.
        with_progress(Migrator::new(&db, migrations()), report.clone())
            .up()
            .await
            .unwrap();
        assert!(take().is_empty());

        with_progress(Migrator::new(&db, migrations()), report.clone())
            .down(1)
            .await
            .unwrap();
        let down = take();
        assert_eq!(down.len(), 1, "{down:?}");
        assert_progress_line(&down[0], 20_240_101_000_002, "create_comments", "reverted");

        with_progress(Migrator::new(&db, migrations()), report)
            .redo(1)
            .await
            .unwrap();
        let redo = take();
        assert_eq!(redo.len(), 2, "{redo:?}");
        assert_progress_line(&redo[0], 20_240_101_000_001, "create_posts", "reverted");
        assert_progress_line(&redo[1], 20_240_101_000_001, "create_posts", "migrated");
        db.close().await;
    }

    struct Talkative;
    impl Change for Talkative {
        fn change(&self, s: &mut Schema) {
            s.say("Making drafts");
            s.say_subitem("empty");
        }
    }

    #[tokio::test]
    async fn the_cli_migrator_prints_what_a_migration_says() {
        let db = connect(
            &crate::tests_cfg::config::test_config().database,
            &crate::clock::Clock::system(),
        )
        .await
        .unwrap();
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let heard = lines.clone();
        let migrations = Migrations::new().add(20_240_101_000_001, "talkative", Talkative);
        with_progress(Migrator::new(&db, migrations), move |line| {
            heard.lock().unwrap().push(line.to_string());
        })
        .up()
        .await
        .unwrap();
        let lines = lines.lock().unwrap().clone();
        assert_eq!(lines[..2], ["-- Making drafts", "   -> empty"]);
        assert_progress_line(&lines[2], 20_240_101_000_001, "talkative", "migrated");
        db.close().await;
    }

    #[tokio::test]
    async fn the_cli_migrator_names_a_migration_the_code_does_not_have() {
        let db = connect(
            &crate::tests_cfg::config::test_config().database,
            &crate::clock::Clock::system(),
        )
        .await
        .unwrap();
        Migrator::new(&db, migrations()).up().await.unwrap();

        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = lines.clone();
        let older = Migrations::new().add(20_240_101_000_001, "create_posts", CreatePosts);
        with_progress(Migrator::new(&db, older), move |line: &str| {
            sink.lock().unwrap().push(line.to_string());
        })
        .up()
        .await
        .unwrap();
        let lines = lines.lock().unwrap().clone();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("warning: migration 20240101000002 create_comments is applied"),
            "{lines:?}"
        );
        db.close().await;
    }
}

#[cfg(test)]
mod verifier_tests {
    use crate::{
        config::{Auth, SessionConfig, DEV_SESSION_SECRET},
        environment::Environment,
    };

    fn with_secret(secret: Option<&str>) -> crate::config::Config {
        let mut config = crate::tests_cfg::config::test_config();
        config.auth = Some(Auth {
            session: Some(SessionConfig {
                secret: secret.map(str::to_owned),
                ..SessionConfig::default()
            }),
            ..Auth::default()
        });
        config
    }

    #[test]
    fn verifiers_follow_the_cookie_secret_policy() {
        let mut bare = crate::tests_cfg::config::test_config();
        bare.auth = None;
        let defaults = [None, Some(""), Some(DEV_SESSION_SECRET)];
        for env in [Environment::Development, Environment::Test] {
            assert!(super::install_message_verifiers(&bare, &env).unwrap());
            for secret in defaults {
                assert!(super::install_message_verifiers(&with_secret(secret), &env).unwrap());
            }
        }
        let production = Environment::Production;
        assert!(!super::install_message_verifiers(&bare, &production).unwrap());
        for secret in defaults {
            assert!(!super::install_message_verifiers(&with_secret(secret), &production).unwrap());
        }
        for env in [Environment::Development, Environment::Production] {
            assert!(
                super::install_message_verifiers(&with_secret(Some("an app secret")), &env)
                    .unwrap()
            );
        }
    }
}

#[cfg(test)]
mod create_tests {
    use crate::config::{Config, QueueConfig};

    fn config(database: &str, kind: &str, queue: &str) -> Config {
        let mut config = crate::tests_cfg::config::test_config();
        config.database.uri = database.to_string();
        let queue = format!("{{ kind: {kind}, uri: '{queue}' }}");
        config.queue = Some(serde_yaml::from_str::<QueueConfig>(&queue).unwrap());
        config
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn the_queue_gets_a_database_of_its_own() {
        let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let path = dir.root.join("queue.sqlite");
        let queue = format!("sqlite://{}?mode=rwc", path.display());

        let same = config(&queue, "Sqlite", &queue);
        assert_eq!(super::create_queue_database(&same).await.unwrap(), None);
        assert!(!path.exists());

        let own = config("sqlite::memory:", "Sqlite", &queue);
        assert!(super::create_queue_database(&own).await.unwrap().is_some());
        assert!(path.exists());
        assert_eq!(super::create_queue_database(&own).await.unwrap(), None);
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn drop_takes_the_database_of_the_queue_too() {
        use crate::environment::Environment;
        let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let [app, queue] = ["app", "queue"].map(|name| dir.root.join(format!("{name}.sqlite")));
        let uri = |path: &std::path::Path| format!("sqlite://{}?mode=rwc", path.display());
        let own = config(&uri(&app), "Sqlite", &uri(&queue));
        let same = config(&uri(&app), "Sqlite", &uri(&app));
        let create = || [&app, &queue].map(|path| std::fs::write(path, "").unwrap());

        create();
        super::drop_all(&own, &Environment::Production)
            .await
            .unwrap_err();
        assert!(app.exists() && queue.exists());

        let dropped = super::drop_all(&own, &Environment::Test).await.unwrap();
        let line = |path: &std::path::Path| format!("Dropped database '{}'", path.display());
        assert_eq!(dropped, [line(&app), line(&queue)]);
        assert!(!app.exists() && !queue.exists());

        // One database for both is dropped once.
        create();
        let dropped = super::drop_all(&same, &Environment::Test).await.unwrap();
        assert_eq!(dropped, [line(&app)]);

        // The app's is gone, which is an error; the queue's goes nevertheless.
        assert!(queue.exists());
        let missing = super::drop_all(&own, &Environment::Test).await.unwrap_err();
        assert!(missing.to_string().contains("does not exist"), "{missing}");
        assert!(!queue.exists());
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn drop_takes_the_postgres_database_of_the_queue_too() {
        use crate::environment::Environment;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let names = [format!("loco_app_{id}"), format!("loco_jobs_{id}")];
        let (Some(app), Some(queue)) = (postgres(None, &names[0]), postgres(None, &names[1]))
        else {
            println!("skipped: LOCO_TEST_POSTGRES_URL is not set");
            return;
        };
        super::create(&app).await.unwrap();
        let own = config(&app, "Postgres", &queue);
        super::create_queue_database(&own).await.unwrap();

        let dropped = super::drop_all(&own, &Environment::Test).await.unwrap();
        assert_eq!(
            dropped,
            names.map(|name| format!("Dropped database '{name}'"))
        );
        assert!(!loco_orm::Db::database_exists(&queue).await.unwrap());
    }

    /// `LOCO_TEST_POSTGRES_URL` with another user and database.
    #[cfg(feature = "postgres")]
    fn postgres(user: Option<&str>, database: &str) -> Option<String> {
        let server = std::env::var("LOCO_TEST_POSTGRES_URL").ok()?;
        let (scheme, rest) = server.split_once("://").unwrap();
        let (own, host) = rest.rsplit_once('@').unwrap();
        let host = host.split(['/', '?']).next().unwrap();
        let user = user.unwrap_or(own);
        Some(format!("{scheme}://{user}@{host}/{database}"))
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn a_role_without_createdb_prepares_an_existing_database() {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (name, role) = (format!("loco_queue_{id}"), format!("loco_role_{id}"));
        let Some(admin) = postgres(None, "postgres") else {
            println!("skipped: LOCO_TEST_POSTGRES_URL is not set");
            return;
        };
        let admin = loco_orm::Db::connect(&admin).await.unwrap();
        let sql = format!("CREATE ROLE {role} LOGIN PASSWORD 'secret'");
        admin.raw_connection().execute(&sql).await.unwrap();

        let created = {
            let own = postgres(None, &name).unwrap();
            super::create_queue_database(&config("sqlite::memory:", "Postgres", &own)).await
        };
        let limited = postgres(Some(&format!("{role}:secret")), &name).unwrap();
        let there = super::create_if_missing(&limited).await;

        for sql in [
            format!("DROP DATABASE IF EXISTS {name}"),
            format!("DROP ROLE {role}"),
        ] {
            admin.raw_connection().execute(&sql).await.unwrap();
        }
        assert_eq!(created.unwrap(), Some(format!("Created database '{name}'")));
        assert_eq!(there.unwrap(), None);
    }
}
