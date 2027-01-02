//! Doctor module for health checks and diagnostics.
//!
//! This module provides health checks for various components of a Loco application.
//!
//! # Initializer Health Checks
//!
//! Initializers can now provide their own health checks by implementing the `check` method
//! on the `Initializer` trait. This allows each initializer to validate its configuration
//! and test its connections during the doctor command.
//!
//! When you run `cargo loco doctor`, any initializers that implement the `check` method
//! will have their health checks executed and displayed in the output.

mod spawn;
mod unscoped;
mod wiring;

use colored::Colorize;
use regex::Regex;
use semver::Version;
use std::fmt::Write;
use std::{
    collections::{BTreeMap, HashMap},
    process::Command,
    sync::OnceLock,
};

use crate::{
    bgworker,
    config::{self, Config, QueueConfig},
    depcheck, Error, Result,
};

const QUEUE_CONN_OK: &str = "queue connection: success";
const QUEUE_CONN_FAILED: &str = "queue connection: failed";
const QUEUE_NOT_CONFIGURED: &str = "queue not configured?";

// versions health
static MIN_DEP_VERSIONS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static RE_CRATE_VERSION: OnceLock<Regex> = OnceLock::new();

fn get_re_crate_version() -> &'static Regex {
    RE_CRATE_VERSION.get_or_init(|| Regex::new(r#"(?m)^[^"]*"([^"]+)""#).unwrap())
}

fn get_min_dep_versions() -> &'static HashMap<&'static str, &'static str> {
    MIN_DEP_VERSIONS.get_or_init(|| {
        let mut min_vers = HashMap::new();

        min_vers.insert("tokio", "1.33.0");
        min_vers.insert("validator", "0.20.0");
        min_vers.insert("axum", "0.8.1");

        min_vers
    })
}

/// Check latest crate version in crates.io
///
/// # Errors
///
/// This function will return an error if it fails
pub fn check_cratesio_version(crate_name: &str, current_version: &str) -> Result<Option<String>> {
    // Use cargo search to get the latest version
    let output = Command::new("cargo")
        .args(["search", crate_name, "--limit", "1"])
        .output()
        .map_err(|e| Error::Message(format!("Failed to run cargo search: {e}")))?;

    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Message(format!(
            "`cargo search` failed: {}",
            reason.trim()
        )));
    }

    let output_str = String::from_utf8(output.stdout)
        .map_err(|e| Error::Message(format!("Invalid output from cargo search: {e}")))?;

    // Parse the version from cargo search output
    // Output format is: crate_name = "version"
    let latest_version = get_re_crate_version()
        .captures(&output_str)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| {
            Error::Message("Could not find version in cargo search output".to_string())
        })?;

    // Parse versions for comparison
    let current = Version::parse(current_version)
        .map_err(|e| Error::Message(format!("Invalid current version: {e}")))?;
    let latest = Version::parse(latest_version)
        .map_err(|e| Error::Message(format!("Invalid latest version: {e}")))?;

    // Compare versions
    if latest > current {
        Ok(Some(latest_version.to_string()))
    } else {
        Ok(None)
    }
}

/// Represents different resources that can be checked.
#[derive(PartialOrd, PartialEq, Eq, Ord, Debug)]
#[non_exhaustive]
pub enum Resource {
    /// Settings that are safe in development and dangerous in production.
    ProductionSafety,
    Database,
    /// Migrations of the code that the database does not have.
    Migrations,
    Queue,
    Deps,
    PublishedLocoVersion,
    Initializer(String),
    /// Hand-written code that exists but is never reached
    /// (`cargo loco doctor --wiring`).
    Wiring,
    /// Which `.env*` files fed config rendering, and whether they are safe.
    Dotenv,
    /// Route conflicts (which stop the boot) and suspicious routes.
    Routes,
    /// Settings under `server:` that keep the server from starting.
    Server,
    /// Scheduled jobs that keep the scheduler from starting.
    Scheduler,
    /// A toolchain that links slowly on this platform.
    Linker,
    /// A bare `tokio::spawn` whose future reaches the ORM.
    ///
    /// The spawned task loses the database scope it was spawned from.
    Spawn,
    /// ORM statements on a path with no database scope: a thread, a
    /// `#[tokio::main]` or a `#[tokio::test]` that runs them bare.
    Unscoped,
    /// Models whose table lacks a column, or takes `NULL` where the field is
    /// not an `Option`.
    Schema,
    /// Tables of the models that the database user may not read or write
    /// (PostgreSQL).
    Rights,
    /// Variables Rails reads that are set and that this app does not read.
    RailsVariables,
}

/// Fails when a migration file exists that is not listed. See
/// [`check_wiring`].
#[cfg(loco_db)]
pub(crate) fn check_migrations(hooks: crate::app::object::AnyApp) -> Result<()> {
    wiring::check_migrations(hooks)
}

/// The models that exist and `Hooks::models` does not list.
#[cfg(all(loco_db, feature = "cli"))]
pub(crate) fn unlisted_model_notes(hooks: crate::app::object::AnyApp) -> Vec<String> {
    wiring::unlisted_model_notes(hooks)
}

/// In development, logs what is written and never used: the problems of
/// [`check_wiring`], and models that do not match their table. The app does not
/// wait for it: reading every source file takes longer than the rest of its start.
pub(crate) fn warn_at_boot(hooks: crate::app::object::AnyApp, ctx: &crate::app::AppContext) {
    warn_of_sources(hooks, ctx, wiring::source_root);
}

/// `root` finds the app's source directory, if there is one.
fn warn_of_sources(
    hooks: crate::app::object::AnyApp,
    ctx: &crate::app::AppContext,
    root: fn(crate::app::object::AnyApp) -> Option<std::path::PathBuf>,
) {
    if ctx.environment != crate::environment::Environment::Development {
        return;
    }
    let span = tracing::Span::current();
    tokio::task::spawn_blocking(move || span.in_scope(|| wiring::warn_at_boot(hooks, root)));
    #[cfg(loco_db)]
    {
        let db = ctx.db.clone();
        tokio::spawn(async move { warn_of_schema(hooks, &db).await });
    }
}

/// Logs each model that does not match its table.
#[cfg(loco_db)]
pub(crate) async fn warn_of_schema(hooks: crate::app::object::AnyApp, db: &loco_orm::Db) {
    match crate::describe::models_of(hooks).schema_problems(db).await {
        Ok(problems) => {
            for problem in problems {
                tracing::warn!("{problem}");
            }
        }
        Err(err) => tracing::debug!(error = %err, "the models were not compared with the database"),
    }
}

/// The command that creates a missing database, its tables and the queue's.
pub(crate) const PREPARE: &str = "cargo loco db prepare";

/// The message of [`check_db`] about a server or a file that takes no connection.
#[cfg(loco_db)]
const NO_CONNECTION: &str = "DB connection: fails";

/// The check of a database that is not there.
#[cfg(loco_db)]
fn missing_database(uri: &str) -> Check {
    Check {
        status: CheckStatus::NotOk,
        message: format!(
            "database: '{}' does not exist. Run `{PREPARE}` to create it and its tables",
            loco_orm::migrate::DbConfig::primary(uri).database()
        ),
        description: None,
    }
}

/// Whether the database is not there at all.
#[cfg(loco_db)]
fn no_database(err: &Error) -> bool {
    use loco_orm::error::ConnectReason;
    let Error::Orm(err) = err else { return false };
    match &**err {
        loco_orm::Error::NoDatabase { .. } => true,
        loco_orm::Error::ConnectionNotEstablished(failure) => {
            failure.reason == ConnectReason::UnknownDatabase
        }
        _ => false,
    }
}

/// Compares each model of `Hooks::models` with its table.
#[cfg(loco_db)]
pub async fn check_schema<H: crate::app::Hooks>(db: &loco_orm::Db) -> Check {
    check_schema_of(crate::app::object::hooks_of::<H>(), db).await
}

#[cfg(loco_db)]
pub(crate) fn check_schema_of(
    hooks: crate::app::object::AnyApp,
    db: &loco_orm::Db,
) -> futures_util::future::BoxFuture<'_, Check> {
    Box::pin(check_schema_in(hooks, db))
}

#[cfg(loco_db)]
async fn check_schema_in(hooks: crate::app::object::AnyApp, db: &loco_orm::Db) -> Check {
    let models = crate::describe::models_of(hooks);
    match models.schema_problems(db).await {
        Ok(problems) if problems.is_empty() => Check {
            status: CheckStatus::Ok,
            message: format!("models: {} match the database", models.list().len()),
            description: None,
        },
        Ok(problems) => Check {
            status: CheckStatus::NotOk,
            message: format!("models: {} problem(s) with the database", problems.len()),
            description: Some(problems.join("\n   ")),
        },
        Err(err) => Check {
            status: CheckStatus::NotConfigure,
            message: "models: not compared with the database".to_string(),
            description: Some(err.to_string()),
        },
    }
}

/// Whether the database user may read the table of each model of `Hooks::models`, and write to it.
/// `None` where a database has no users (SQLite), and without a model.
///
/// A table that is not readable fails the check. One that is not writable is a warning: an
/// app may read a database with a user that has no more rights than that.
#[cfg(loco_db)]
async fn check_rights(hooks: crate::app::object::AnyApp, db: &loco_orm::Db) -> Option<Check> {
    let missing = match crate::describe::models_of(hooks).missing_rights(db).await {
        Ok(missing) => missing?,
        Err(err) => {
            return Some(Check {
                status: CheckStatus::NotConfigure,
                message: "rights: not read".to_string(),
                description: Some(err.to_string()),
            })
        }
    };
    let role = &missing.role;
    let mut lines = Vec::new();
    if !missing.read.is_empty() {
        lines.push(format!(
            "`{role}` may not read {}. Run as their owner: {}",
            missing.read.join(", "),
            missing.grant("SELECT", &missing.read)
        ));
    }
    // Rights that the same tables lack go on one line.
    let mut writes: Vec<(Vec<&str>, &Vec<String>)> = Vec::new();
    for (right, tables) in &missing.write {
        match writes.iter_mut().find(|(_, same)| *same == tables) {
            Some((rights, _)) => rights.push(right),
            None => writes.push((vec![right], tables)),
        }
    }
    for (rights, tables) in writes {
        let rights = rights.join(", ");
        lines.push(format!(
            "`{role}` has no {rights} on {}. If the app writes to them: {}",
            tables.join(", "),
            missing.grant(&rights, tables)
        ));
    }
    if !missing.sequences.is_empty() {
        lines.push(format!(
            "`{role}` may insert rows and not use the sequence of their key ({}), so the insert fails: {}",
            missing.sequences.join(", "),
            missing
                .grant("USAGE", &missing.sequences)
                .replacen(" ON ", " ON SEQUENCE ", 1)
        ));
    }
    let (status, message) = if !missing.read.is_empty() {
        (
            CheckStatus::NotOk,
            format!("rights: {} table(s) cannot be read", missing.read.len()),
        )
    } else if !(missing.write.is_empty() && missing.sequences.is_empty()) {
        (
            CheckStatus::NotConfigure,
            format!("rights: `{role}` may read every table, and not write to all"),
        )
    } else {
        (
            CheckStatus::Ok,
            format!(
                "rights: `{role}` may read and write {} table(s)",
                missing.tables
            ),
        )
    };
    Some(Check {
        status,
        message,
        description: (!lines.is_empty()).then(|| lines.join("\n   ")),
    })
}

/// The boot-time route check, without booting: every conflict the router
/// would refuse, and the routes that are probably a mistake.
#[must_use]
pub fn check_routes<H: crate::app::Hooks>() -> Check {
    check_routes_of(crate::app::object::hooks_of::<H>())
}

pub(crate) fn check_routes_of(hooks: crate::app::object::AnyApp) -> Check {
    let routes = crate::boot::drawn_routes_of(hooks);
    let report = routes.check();
    if !report.is_ok() {
        return Check {
            status: CheckStatus::NotOk,
            message: format!("routes: {} conflict(s)", report.errors().len()),
            description: Some(report.error_message()),
        };
    }
    Check {
        status: CheckStatus::Ok,
        message: format!("routes: {} routed, no conflicts", routes.len()),
        description: (!report.warnings().is_empty()).then(|| report.warning_message()),
    }
}

/// Represents the status of a resource check.
#[derive(Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    NotOk,
    NotConfigure,
}

/// Represents the result of a resource check.
#[derive(Debug)]
pub struct Check {
    /// The status of the check.
    pub status: CheckStatus,
    /// A message describing the result of the check.
    pub message: String,
    /// Additional information or instructions related to the check.
    pub description: Option<String>,
}

impl Check {
    #[must_use]
    pub fn valid(&self) -> bool {
        self.status != CheckStatus::NotOk
    }
    /// Convert to a Result type
    ///
    /// # Errors
    ///
    /// This function will return an error if Check fails
    pub fn to_result(&self) -> Result<()> {
        if self.valid() {
            Ok(())
        } else {
            Err(Error::Message(format!(
                "{} {}",
                self.message,
                self.description.clone().unwrap_or_default()
            )))
        }
    }
}

impl std::fmt::Display for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let icon = match self.status {
            CheckStatus::Ok => "✅",
            CheckStatus::NotOk => "❌",
            CheckStatus::NotConfigure => "⚠️",
        };

        write!(
            f,
            "{} {}{}",
            icon,
            self.message,
            self.description
                .as_ref()
                .map(|d| format!("\n   {d}"))
                .unwrap_or_default()
        )
    }
}

/// Runs checks for all configured resources.
/// # Errors
/// Error when one of the checks fail
pub async fn run_all<H: crate::app::Hooks>(
    app_context: &crate::app::AppContext,
    production: bool,
) -> Result<BTreeMap<Resource, Check>> {
    run_all_of(crate::app::object::hooks_of::<H>(), app_context, production).await
}

pub(crate) fn run_all_of(
    hooks: crate::app::object::AnyApp,
    app_context: &crate::app::AppContext,
    production: bool,
) -> futures_util::future::BoxFuture<'_, Result<BTreeMap<Resource, Check>>> {
    Box::pin(run_all_in(hooks, app_context, production))
}

async fn run_all_in(
    hooks: crate::app::object::AnyApp,
    app_context: &crate::app::AppContext,
    production: bool,
) -> Result<BTreeMap<Resource, Check>> {
    let mut checks = BTreeMap::new();
    #[cfg(loco_db)]
    let prepared = check_database(hooks, app_context, &mut checks).await;
    #[cfg(not(loco_db))]
    let prepared = true;

    if app_context.config.workers.mode == config::WorkerMode::BackgroundQueue {
        let check = check_queue(&app_context.config).await;
        // `db prepare`, which the first line asks for, makes its tables too.
        let same = |text: &String| text.contains(PREPARE);
        if prepared || !check.description.as_ref().is_some_and(same) {
            checks.insert(Resource::Queue, check);
        }
    }

    // Add initializer checks
    if let Ok(initializers) = hooks.initializers(app_context).await {
        for initializer in initializers {
            if let Ok(Some(mut check)) = initializer.check(app_context).await {
                // Format the message to include "Initializer [name]: " prefix
                check.message = format!("Initializer {}: {}", initializer.name(), check.message);
                checks.insert(Resource::Initializer(initializer.name()), check);
            }
        }
    }

    let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    checks.insert(Resource::Dotenv, check_dotenv(&dir, production));
    checks.insert(Resource::Routes, check_routes_of(hooks));
    if let Some(check) = check_rails_variables(&app_context.config) {
        checks.insert(Resource::RailsVariables, check);
    }
    checks.insert(Resource::Server, check_server(hooks, app_context).await);

    if let Some(check) = check_scheduler(hooks, app_context) {
        checks.insert(Resource::Scheduler, check);
    }

    if production {
        checks.insert(
            Resource::ProductionSafety,
            check_production_safety(&app_context.config),
        );
    } else {
        checks.insert(Resource::Deps, check_deps()?);
        #[cfg(loco_db)]
        checks.insert(Resource::Spawn, check_spawn(&dir));
        #[cfg(loco_db)]
        checks.insert(Resource::Unscoped, check_unscoped(&dir));
        if let Some(check) = check_linker() {
            checks.insert(Resource::Linker, check);
        }
        checks.insert(
            Resource::PublishedLocoVersion,
            check_published_loco_version()?,
        );
    }

    Ok(checks)
}

/// What `doctor` says about the database: the connection, and with one what is in it. `false` when
/// it was never prepared, which is then all it says.
#[cfg(loco_db)]
async fn check_database(
    hooks: crate::app::object::AnyApp,
    app_context: &crate::app::AppContext,
    checks: &mut BTreeMap<Resource, Check>,
) -> bool {
    let connection = check_db(&app_context.config.database).await;
    let missing = connection.message.contains(PREPARE);
    let connected = connection.message != NO_CONNECTION;
    checks.insert(Resource::Database, connection);
    // The other checks would say that they found no connection either.
    if missing || !connected {
        return !missing;
    }
    let asked = crate::db::to_ask(app_context).await;
    let db = asked.as_ref().unwrap_or(&app_context.db);
    if crate::db::is_unprepared(hooks, db).await {
        let check = Check {
            status: CheckStatus::NotOk,
            message: format!("database: never prepared, it has no tables yet. Run `{PREPARE}`"),
            description: None,
        };
        checks.insert(Resource::Migrations, check);
        return false;
    }
    let migrations = crate::db::check_unapplied(hooks, db).await;
    checks.insert(Resource::Migrations, migrations);
    checks.insert(Resource::Schema, check_schema_of(hooks, db).await);
    if let Some(check) = check_rights(hooks, db).await {
        checks.insert(Resource::Rights, check);
    }
    true
}

/// Whether the server would start with what `server:` says: the address it listens on, and the
/// middleware, which is built here as `start` builds it.
async fn check_server(
    hooks: crate::app::object::AnyApp,
    app_context: &crate::app::AppContext,
) -> Check {
    let mut problems = Vec::new();
    let server = &app_context.config.server;
    let address = format!("{}:{}", server.binding, server.port);
    if let Err(err) = tokio::net::lookup_host(&address).await {
        problems.push(format!("cannot listen on {address}: {err}"));
    }
    match crate::controller::middleware::build_stack_of(hooks, app_context) {
        Ok(stack) => {
            for layer in stack.into_layers() {
                if !layer.is_enabled() {
                    continue;
                }
                let built = layer.step().and_then(|step| {
                    if step.is_some() {
                        return Ok(());
                    }
                    layer.apply(axum::Router::new()).map(drop)
                });
                if let Err(err) = built {
                    problems.push(err.to_string());
                }
            }
        }
        Err(err) => problems.push(err.to_string()),
    }
    if problems.is_empty() {
        Check {
            status: CheckStatus::Ok,
            message: "server settings: ok".to_string(),
            description: None,
        }
    } else {
        Check {
            status: CheckStatus::NotOk,
            message: "server settings: the server does not start".to_string(),
            description: Some(problems.join("\n   ")),
        }
    }
}

/// Whether the scheduler would start; `None` when no job is scheduled.
fn check_scheduler(
    hooks: crate::app::object::AnyApp,
    app_context: &crate::app::AppContext,
) -> Option<Check> {
    let scheduler = crate::boot::scheduler(hooks, app_context, None, None, None);
    let checked = scheduler.and_then(|scheduler| Ok(scheduler.check_schedules()?));
    match checked {
        Err(Error::Scheduler(crate::scheduler::Error::Empty)) => None,
        Ok(()) => Some(Check {
            status: CheckStatus::Ok,
            message: "Scheduler: every schedule can be read".to_string(),
            description: None,
        }),
        Err(err) => Some(Check {
            status: CheckStatus::NotOk,
            message: "Scheduler: would not start".to_string(),
            description: Some(err.to_string()),
        }),
    }
}

/// Finds code that exists but is never reached.
///
/// That is a file under `src/controllers`,
/// `jobs`, `tasks`, `mailers`, `initializers` or `models` that its `mod.rs`
/// does not declare, and a job, task, model or migration that the app's hooks
/// ([`Hooks::jobs`](crate::app::Hooks::jobs),
/// [`tasks`](crate::app::Hooks::tasks), `models` and `migrations`) never
/// register. Each problem names
/// the line to add. This is `cargo loco doctor --wiring`; it is not part of
/// [`run_all`].
///
/// The hooks are called once to see what they register; nothing connects to
/// the queue or the database.
///
/// `root` is the app directory (the one holding `src/`).
///
/// # Errors
/// Reserved for failures that stop the checks from running at all; problems
/// found in the app are returned as [`Check`]s.
#[allow(clippy::unused_async)] // public signature
pub async fn check_wiring<H: crate::app::Hooks>(
    _ctx: &crate::app::AppContext,
    root: &std::path::Path,
) -> Result<Vec<Check>> {
    Ok(wiring::check(crate::app::object::hooks_of::<H>(), root))
}

/// [`check_wiring`] for the command line, which has no context to give.
#[cfg(feature = "cli")]
pub(crate) fn wiring_checks(
    hooks: crate::app::object::AnyApp,
    root: &std::path::Path,
) -> Vec<Check> {
    wiring::check(hooks, root)
}

/// Records that a job was registered in `Hooks::jobs`. Does nothing outside
/// `check_wiring`.
pub(crate) fn record_job(type_name: &str) {
    wiring::record(|recorded| recorded.jobs.push(type_name.to_string()));
}

/// Records that a model was registered in `Hooks::models`. Does nothing outside
/// `check_wiring`.
#[cfg(loco_db)]
pub(crate) fn record_model(type_name: &str) {
    wiring::record(|recorded| recorded.models.push(type_name.to_string()));
}

/// Records that a task was registered. Does nothing outside `check_wiring`.
pub(crate) fn record_task(type_name: &str) {
    wiring::record(|recorded| recorded.tasks.push(type_name.to_string()));
}

/// Finds each bare `tokio::spawn` whose future reaches the ORM.
///
/// The spawned task loses the database scope of the request, job or task that
/// spawned it. Each one is listed as `file:line`, with `loco_rs::spawn` as the
/// fix.
///
/// A source scan of `root/src` (`root` is the app directory): it sees a
/// future that names the database, `Current`, a transaction or a model, not
/// one that reaches the ORM only through a function it calls.
#[must_use]
pub fn check_spawn(root: &std::path::Path) -> Check {
    spawn::check(root)
}

/// Finds ORM statements on a path with no database scope.
///
/// That is a `std::thread::spawn` closure that reaches the ORM, or a `#[tokio::main]` /
/// `#[tokio::test]` function that runs a model statement with no scope around
/// it and no `.on(..)` on it.
///
/// A source scan of `root/src`, `root/tests` and `root/examples`.
#[must_use]
pub fn check_unscoped(root: &std::path::Path) -> Check {
    unscoped::check(root)
}

/// Flags configuration that is fine in development and harmful in production.
///
/// The checks skipped in production — the dependency audit and the
/// crates.io version lookup — are all about the machine you develop
/// on, and they have nothing to say about a server. Dropping them without
/// putting anything in their place left `doctor` doing *less* work in the one
/// environment where being wrong is expensive. These are the settings that make
/// a production app unreachable, wipe its data, or leak its internals.
#[must_use]
pub fn check_production_safety(config: &Config) -> Check {
    let mut problems = Vec::new();

    // Loopback inside a container or VM is unreachable from anywhere else, and
    // the symptom — connection refused through the proxy — points at the proxy.
    let binding = config.server.binding.as_str();
    if binding == "localhost" || binding == "127.0.0.1" || binding == "::1" {
        problems.push(
            "server.binding is a loopback address, which only accepts connections from the \
             machine itself. Use `0.0.0.0` to serve traffic from outside it."
                .to_string(),
        );
    }

    if config.logger.pretty_backtrace {
        problems.push(
            "logger.pretty_backtrace works as RUST_BACKTRACE=1: it costs performance and puts \
             source paths into your logs."
                .to_string(),
        );
    }

    #[cfg(loco_db)]
    {
        if config.database.dangerously_truncate {
            problems
                .push("database.dangerously_truncate empties every table on startup.".to_string());
        }
        if config.database.dangerously_recreate {
            problems.push("database.dangerously_recreate drops the schema on startup.".to_string());
        }
    }

    if config
        .queue
        .as_ref()
        .is_some_and(QueueConfig::dangerously_flush)
    {
        problems.push("the queue is configured to flush all jobs on startup.".to_string());
    }

    problems.extend(config::problems(config));
    let warnings = config::warnings(config);

    let (status, message) = if !problems.is_empty() {
        (CheckStatus::NotOk, "production settings: unsafe")
    } else if !warnings.is_empty() {
        (
            CheckStatus::NotConfigure,
            "production settings: a protection is off",
        )
    } else {
        (CheckStatus::Ok, "production settings: safe")
    };
    problems.extend(warnings);
    Check {
        status,
        message: message.to_string(),
        description: (!problems.is_empty()).then(|| problems.join("\n   ")),
    }
}

/// What Loco reads in place of a variable of Rails: the setting, and what new
/// apps read it from.
const RAILS_VARIABLES: &[(&str, &str)] = &[
    (
        "RAILS_LOG_LEVEL",
        "logger.level: write `level: <%= get_env(name=\"RAILS_LOG_LEVEL\", default=\"info\") %>` \
         to use it",
    ),
    #[cfg(loco_db)]
    (
        "RAILS_MAX_THREADS",
        "database.max_connections: write `max_connections: <%= get_env(name=\"RAILS_MAX_THREADS\", \
         default=\"5\") %>` to use it",
    ),
    (
        "SECRET_KEY_BASE",
        "auth.session.secret, which new apps set from SESSION_SECRET (and auth.jwt.secret, from \
         JWT_SECRET, for tokens)",
    ),
    (
        "RAILS_MASTER_KEY",
        "the key of the credentials from LOCO_MASTER_KEY",
    ),
];

/// Names each variable of Rails that is set and that the configuration does
/// not read, with the setting Loco has for it; `None` when there is none.
#[must_use]
pub fn check_rails_variables(config: &Config) -> Option<Check> {
    unread_rails_variables(config, |name| {
        crate::env_vars::var(name).is_some_and(|value| !value.is_empty())
    })
}

fn unread_rails_variables(config: &Config, is_set: impl Fn(&str) -> bool) -> Option<Check> {
    let unread: Vec<String> = RAILS_VARIABLES
        .iter()
        .filter(|(name, _)| is_set(name) && !config.sources.read(name))
        .map(|(name, instead)| format!("{name} is set and has no effect. Loco reads {instead}."))
        .collect();
    (!unread.is_empty()).then(|| Check {
        status: CheckStatus::NotConfigure,
        message: "variables of Rails: some are not read".to_string(),
        description: Some(unread.join("\n   ")),
    })
}

/// Reports which `.env*` files config rendering read, and warns when `.env`
/// exists in production (it is skipped there unless `LOCO_DOTENV=1`) or is
/// not listed in the app's `.gitignore`.
///
/// `dir` is the app directory (where `.env` and `.gitignore` live).
#[must_use]
pub fn check_dotenv(dir: &std::path::Path, production: bool) -> Check {
    let loaded: Vec<String> = crate::env_vars::loaded()
        .map(|dotenv| {
            dotenv
                .files()
                .iter()
                .map(|file| {
                    file.file_name().map_or_else(
                        || file.display().to_string(),
                        |n| n.to_string_lossy().into(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let mut problems = Vec::new();
    let dotenv_exists = dir.join(".env").is_file();
    if dotenv_exists && production {
        problems.push(
            ".env exists, but production reads only the real environment (set LOCO_DOTENV=1 to \
             read it anyway). Set these variables on the server instead."
                .to_string(),
        );
    }
    if dotenv_exists && !gitignores_dotenv(dir) {
        problems.push(
            ".env is not in .gitignore; it usually holds secrets. Add `.env` and \
             `.env.*.local` to .gitignore."
                .to_string(),
        );
    }

    let message = if loaded.is_empty() {
        ".env files: none loaded".to_string()
    } else {
        format!(".env files: loaded {}", loaded.join(", "))
    };
    Check {
        status: if problems.is_empty() {
            CheckStatus::Ok
        } else {
            CheckStatus::NotConfigure
        },
        message,
        description: (!problems.is_empty()).then(|| problems.join("\n   ")),
    }
}

/// Whether the app's `.gitignore` has a line that ignores `.env`.
fn gitignores_dotenv(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(dir.join(".gitignore")).is_ok_and(|content| {
        content
            .lines()
            .map(str::trim)
            .any(|line| matches!(line, ".env" | "/.env" | ".env*" | "/.env*" | "*.env"))
    })
}

/// The `Cargo.lock` nearest to `dir`, going up, or the one `dir` should have.
fn lock_file(dir: &std::path::Path) -> std::path::PathBuf {
    dir.ancestors()
        .map(|dir| dir.join("Cargo.lock"))
        .find(|file| file.is_file())
        .unwrap_or_else(|| dir.join("Cargo.lock"))
}

/// Checks "blessed" / major dependencies in a Loco app Cargo.toml, and
/// recommend to update.
///
/// Only if a dep exists, we check it against a min version. In a cargo
/// workspace the `Cargo.lock` is in a folder above the app's. One that is
/// missing or cannot be read is a failed check.
///
/// # Errors
/// Returns error if fails
pub fn check_deps() -> Result<Check> {
    let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let crate_statuses =
        match depcheck::check_crate_versions(lock_file(&dir), get_min_dep_versions().clone()) {
            Ok(statuses) => statuses,
            Err(err @ depcheck::VersionCheckError::LockfileError(_)) => {
                return Ok(Check {
                    status: CheckStatus::NotOk,
                    message: "Dependencies: not checked".to_string(),
                    description: Some(format!(
                        "{err}\n   `cargo generate-lockfile` writes the file."
                    )),
                })
            }
            Err(err) => return Err(err.into()),
        };
    let mut report = String::new();
    let _ = write!(report, "Dependencies");
    let mut all_ok = true;

    for status in &crate_statuses {
        if let depcheck::VersionStatus::Invalid {
            version,
            min_version,
        } = &status.status
        {
            let _ = writeln!(
                report,
                "     {}: version {} does not meet minimum version {}",
                status.crate_name.yellow(),
                version.red(),
                min_version.green()
            );

            all_ok = false;
        }
    }
    Ok(Check {
        status: if all_ok {
            CheckStatus::Ok
        } else {
            CheckStatus::NotOk
        },
        message: report,
        description: None,
    })
}

/// The first stable release that links with `rust-lld` by default on
/// `x86_64-unknown-linux-gnu`.
const RUST_LLD_DEFAULT_MINOR: u32 = 90;

/// Advice for a toolchain whose default linker is slow, `None` when there is
/// nothing to say. Only `x86_64` Linux with a stable older than 1.90 is
/// affected: newer releases link with `rust-lld`, and other platforms already
/// use a fast linker.
fn linker_advice(os: &str, arch: &str, rustc_minor: Option<u32>) -> Option<String> {
    if os != "linux" || arch != "x86_64" {
        return None;
    }
    let minor = rustc_minor?;
    (minor < RUST_LLD_DEFAULT_MINOR).then(|| {
        format!(
            "rustc 1.{minor} links with the system linker. Run `rustup update stable` \
             (1.{RUST_LLD_DEFAULT_MINOR}+ uses rust-lld), or install lld or mold and add \
             `rustflags = [\"-C\", \"link-arg=-fuse-ld=lld\"]` under `[target.x86_64-unknown-linux-gnu]` \
             in .cargo/config.toml"
        )
    })
}

fn rustc_minor() -> Option<u32> {
    let out = std::process::Command::new("rustc")
        .arg("-V")
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    // "rustc 1.97.0 (...)"
    text.split_whitespace()
        .nth(1)?
        .split('.')
        .nth(1)?
        .parse()
        .ok()
}

/// Warns when the toolchain's default linker is slow. See `linker_advice`.
#[must_use]
pub fn check_linker() -> Option<Check> {
    linker_advice(std::env::consts::OS, std::env::consts::ARCH, rustc_minor()).map(|advice| Check {
        status: CheckStatus::NotConfigure,
        message: "linker: slow default".to_string(),
        description: Some(advice),
    })
}

/// Checks the database connection.
#[cfg(loco_db)]
pub async fn check_db(config: &crate::config::Database) -> Check {
    let db_connection_success = "DB connection: success";
    // Connecting would create a missing SQLite file.
    if crate::db::refuse_missing_file(&config.uri).await.is_err() {
        return missing_database(&config.uri);
    }
    let outcome = match crate::db::connect_to_ask(config, &crate::clock::Clock::system()).await {
        Ok(db) => match db.ping().await {
            Ok(()) => crate::db::unconverted_values(&db).await,
            Err(err) => Err(err.into()),
        },
        Err(err) => Err(err),
    };
    match outcome {
        Ok(Some(old_values)) => Check {
            status: CheckStatus::NotOk,
            message: "DB values: written by Loco 1.x".to_string(),
            description: Some(old_values),
        },
        Ok(None) => Check {
            status: CheckStatus::Ok,
            message: db_connection_success.to_string(),
            description: None,
        },
        Err(err) if no_database(&err) => missing_database(&config.uri),
        Err(err) => Check {
            status: CheckStatus::NotOk,
            message: NO_CONNECTION.to_string(),
            description: Some(err.to_string()),
        },
    }
}

/// Why the queue cannot be read, with the command that makes its tables when
/// they are what is missing.
fn queue_advice(err: &str) -> String {
    let missing = [
        "no such table",
        "does not exist",
        "unable to open database file",
    ];
    if missing.iter().any(|text| err.contains(text)) {
        format!("{err}\n   Run `{PREPARE}` to create the queue's tables.")
    } else {
        err.to_string()
    }
}

/// [`queue_advice`], or what to do about a queue that takes no connection.
fn queue_connect_advice(err: &crate::Error) -> String {
    #[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
    if let Some(failure) = bgworker::unreachable::QueueUnreachable::of(err) {
        return format!("{failure}\n   {}", failure.hint());
    }
    queue_advice(&err.to_string())
}

/// Checks the queue's connection.
pub async fn check_queue(config: &Config) -> Check {
    match bgworker::create_queue_provider(config).await {
        Ok(Some(queue)) => match queue.ping().await {
            Ok(()) => Check {
                status: CheckStatus::Ok,
                message: format!("{}: {}", queue.describe(), QUEUE_CONN_OK),
                description: None,
            },
            Err(err) => Check {
                status: CheckStatus::NotOk,
                message: format!("{}: {}", queue.describe(), QUEUE_CONN_FAILED),
                description: Some(queue_connect_advice(&err)),
            },
        },
        Err(err) => Check {
            status: CheckStatus::NotOk,
            message: QUEUE_CONN_FAILED.to_string(),
            description: Some(queue_connect_advice(&err)),
        },
        Ok(None) => Check {
            status: CheckStatus::NotConfigure,
            message: QUEUE_NOT_CONFIGURED.to_string(),
            description: None,
        },
    }
}

/// Check for the latest Loco version
///
/// # Errors
///
/// This function will return an error if it fails
pub fn check_published_loco_version() -> Result<Check> {
    let compiled_version = env!("CARGO_PKG_VERSION");
    Ok(published_version_check(
        compiled_version,
        check_cratesio_version("loco-rs", compiled_version),
    ))
}

/// The version check from what crates.io answered. No answer says nothing about the app, so it is a
/// warning and does not fail `doctor`.
fn published_version_check(compiled_version: &str, latest: Result<Option<String>>) -> Check {
    match latest {
        Ok(Some(v)) => Check {
            status: CheckStatus::NotOk,
            message: format!("Loco version: `{compiled_version}`, latest version: `{v}`"),
            description: Some("It is recommended to upgrade your main Loco version.".to_string()),
        },
        Ok(None) => Check {
            status: CheckStatus::Ok,
            message: "Loco version: latest".to_string(),
            description: None,
        },
        Err(e) => Check {
            status: CheckStatus::NotConfigure,
            message: format!("Loco version: could not ask crates.io for the latest: {e}"),
            description: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{check_production_safety, published_version_check, CheckStatus};
    use crate::config::Config;

    #[test]
    fn no_answer_from_crates_io_is_a_warning() {
        let check = |latest| published_version_check("2.0.0", latest);

        let unanswered = check(Err(crate::Error::Message("no network".to_string())));
        assert_eq!(unanswered.status, CheckStatus::NotConfigure);
        assert!(
            unanswered.message.contains("no network"),
            "{}",
            unanswered.message
        );
        assert_eq!(
            check(Ok(Some("2.1.0".to_string()))).status,
            CheckStatus::NotOk
        );
        assert_eq!(check(Ok(None)).status, CheckStatus::Ok);
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_queue_that_takes_no_connection_is_a_failure() {
        let mut config = crate::tests_cfg::config::test_config();
        config.workers.mode = crate::config::WorkerMode::BackgroundQueue;
        config.queue = Some(
            serde_json::from_value(serde_json::json!({
                "kind": "Sqlite", "uri": "sqlite://no/such/folder/queue.sqlite?mode=rwc",
            }))
            .unwrap(),
        );
        let check = super::check_queue(&config).await;
        assert_eq!(check.status, CheckStatus::NotOk, "{check:?}");
        let advice = check.description.unwrap();
        assert!(advice.contains("sqlite://no/such/folder/queue.sqlite"));
        assert!(advice.contains("folder of the file"), "{advice}");
    }

    /// What stops `start` is not only found there.
    #[cfg(loco_db)]
    #[tokio::test]
    async fn a_setting_the_server_refuses_is_a_failed_check() {
        let check = |yaml: &'static str| async move {
            let mut ctx = crate::tests_cfg::app::get_app_context().await;
            ctx.config.server.middlewares = serde_yaml::from_str(yaml).unwrap();
            let hooks = crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>();
            super::check_server(hooks, &ctx).await
        };
        assert!(check("{}").await.valid());
        for (yaml, named) in [
            ("secure_headers: {preset: githbu}", "`githbu`"),
            ("cors: {enable: true}", "cors"),
            ("spa: {enable: true, path: no/such}", "no/such"),
        ] {
            let check = check(yaml).await;
            assert!(!check.valid(), "{yaml}");
            assert!(check.to_string().contains(named), "{check}");
        }
        // Every one of them is said, and a middleware that is off stops nothing.
        let both = check("{secure_headers: {preset: a}, spa: {enable: true, path: no/such}}").await;
        assert!(both.to_string().contains("`a`") && both.to_string().contains("no/such"));
        assert!(check("spa: {enable: false, path: no/such}").await.valid());

        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.config.server.hosts = Some(vec!["https://a.example".to_string()]);
        let hooks = crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>();
        let check = super::check_server(hooks, &ctx).await;
        assert!(check.to_string().contains("server.hosts"), "{check}");
        ctx.config.server.hosts = None;
        ctx.config.server.binding = "300.1.1.1".to_string();
        let check = super::check_server(hooks, &ctx).await;
        assert!(check.to_string().contains("300.1.1.1"), "{check}");
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn the_start_does_not_wait_for_the_development_checks() {
        use std::{
            sync::Mutex,
            thread::{current, ThreadId},
            time::Duration,
        };

        static LISTED_ON: Mutex<Vec<ThreadId>> = Mutex::new(Vec::new());
        struct Checked;
        impl crate::app::Hooks for Checked {
            fn app_name() -> &'static str {
                "loco_rs"
            }
            fn routes(_routes: &mut crate::controller::RouteSet) {}
            fn migrations() -> loco_orm::migrate::Migrations {
                loco_orm::migrate::Migrations::new()
            }
            fn models(_models: &mut crate::describe::Models) {
                LISTED_ON.lock().unwrap().push(current().id());
            }
        }

        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.environment = crate::environment::Environment::Development;
        super::warn_of_sources(crate::app::object::hooks_of::<Checked>(), &ctx, |_| {
            Some(concat!(env!("CARGO_MANIFEST_DIR"), "/..").into())
        });
        let here = current().id();
        assert!(!LISTED_ON.lock().unwrap().contains(&here));
        // Both checks still run: one on this thread's runtime, one beside it.
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let listed_on = LISTED_ON.lock().unwrap().clone();
                if listed_on.contains(&here) && listed_on.iter().any(|id| *id != here) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }

    #[test]
    fn the_lock_file_of_a_workspace_is_found_from_a_member() {
        let root = tree_fs::TreeBuilder::default()
            .drop(true)
            .add_file("Cargo.lock", "")
            .add_file("apps/blog/Cargo.toml", "")
            .create()
            .unwrap();
        let app = root.root.join("apps/blog");
        assert_eq!(super::lock_file(&app), root.root.join("Cargo.lock"));
        std::fs::write(app.join("Cargo.lock"), "").unwrap();
        assert_eq!(super::lock_file(&app), app.join("Cargo.lock"));
    }

    /// Rails' name for a setting works when the config reads it, and is never
    /// ignored without a word.
    #[test]
    fn a_variable_of_rails_that_nothing_reads_is_named() {
        // A build without a database refuses the block.
        let database = if cfg!(any(feature = "sqlite", feature = "postgres")) {
            "
database:
  uri: 'sqlite::memory:'
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
"
        } else {
            ""
        };
        let folder = tree_fs::TreeBuilder::default()
            .drop(true)
            .add_file(
                "test.yaml",
                &("
logger:
  enable: true
  level: <%= get_env(name=\"LOG_LEVEL\", default=get_env(name=\"PATH\", default=\"info\")) | \
                 replace(from=get_env(name=\"PATH\"), to=\"fatal\") %>
server: { port: 5150, host: http://localhost, middlewares: {} }
"
                .to_owned()
                    + database),
            )
            .create()
            .unwrap();
        let config =
            Config::from_folder(&crate::environment::Environment::Test, &folder.root).unwrap();
        assert!(matches!(
            config.logger.level,
            crate::logger::LogLevel::Error
        ));
        assert!(config.sources.read("PATH"));

        assert!(super::unread_rails_variables(&config, |_| false).is_none());
        let check = super::unread_rails_variables(&config, |name| {
            ["SECRET_KEY_BASE", "RAILS_LOG_LEVEL"].contains(&name)
        })
        .expect("both are set");
        assert_eq!(check.status, CheckStatus::NotConfigure);
        let text = check.description.unwrap();
        assert!(
            text.contains("SECRET_KEY_BASE is set and has no effect"),
            "{text}"
        );
        assert!(text.contains("auth.session.secret"), "{text}");
        assert!(text.contains("SESSION_SECRET"), "{text}");
        assert!(text.contains("logger.level"), "{text}");
        assert!(!text.contains("RAILS_MAX_THREADS"), "{text}");
    }

    /// A production config with nothing wrong with it.
    fn config(overrides: &str) -> Config {
        let base = format!(
            "
logger:
  enable: true
  pretty_backtrace: false
  level: info
  format: json
server:
  port: 5150
  binding: 0.0.0.0
  host: https://example.com
  middlewares: {{}}
database:
  uri: sqlite://app.sqlite?mode=rwc
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 10
  auto_migrate: true
  dangerously_truncate: false
  dangerously_recreate: false
cache:
  kind: InMem
auth:
  session:
    secret: a-long-random-production-secret-0123456789abcdef
{overrides}"
        );
        serde_yaml::from_str(&base).expect("test config parses")
    }

    #[test]
    fn a_sound_production_config_passes() {
        assert_eq!(check_production_safety(&config("")).status, CheckStatus::Ok);
    }

    /// The failure the deploy guide's "all green" used to hide: an app bound to
    /// loopback answers on the host and refuses every connection from outside it.
    #[test]
    fn a_loopback_binding_is_reported() {
        for binding in ["localhost", "127.0.0.1", "::1"] {
            let mut cfg = config("");
            cfg.server.binding = binding.to_string();
            let check = check_production_safety(&cfg);
            assert_eq!(
                check.status,
                CheckStatus::NotOk,
                "`{binding}` should be reported as unreachable from outside the host"
            );
            assert!(check.description.unwrap().contains("0.0.0.0"));
        }
    }

    #[cfg(loco_db)]
    #[test]
    fn destructive_database_flags_are_reported() {
        let mut cfg = config("");
        cfg.database.dangerously_truncate = true;
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("empties every table"));

        let mut cfg = config("");
        cfg.database.dangerously_recreate = true;
        assert_eq!(check_production_safety(&cfg).status, CheckStatus::NotOk);
    }

    /// The app starts with them, so `doctor` names them and does not fail.
    #[test]
    fn a_protection_that_is_off_is_named() {
        let mut cfg = config("");
        cfg.server.hosts = Some(vec!["*".to_string()]);
        cfg.server.middlewares =
            serde_yaml::from_str("forgery_protection: { enable: false }").unwrap();
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check.valid());
        let description = check.description.unwrap();
        assert!(description.contains("`server.hosts`"), "{description}");
        assert!(description.contains("forgery_protection"), "{description}");

        cfg.logger.pretty_backtrace = true;
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("`server.hosts`"));
    }

    #[test]
    fn pretty_backtrace_is_reported() {
        let mut cfg = config("");
        cfg.logger.pretty_backtrace = true;
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("RUST_BACKTRACE"));
    }

    /// Every problem is reported at once, so a deploy is not a sequence of
    /// one-at-a-time discoveries.
    #[cfg(loco_db)]
    #[test]
    fn all_problems_are_reported_together() {
        let mut cfg = config("");
        cfg.server.binding = "localhost".to_string();
        cfg.logger.pretty_backtrace = true;
        cfg.database.dangerously_truncate = true;

        let description = check_production_safety(&cfg)
            .description
            .expect("problems are described");
        assert_eq!(description.lines().count(), 3, "got:\n{description}");
    }

    #[cfg(feature = "auth")]
    #[test]
    fn a_missing_short_or_default_session_secret_is_reported() {
        use crate::config::DEV_SESSION_SECRET;

        let with_secret = |secret: Option<&str>| {
            let mut cfg = config("");
            cfg.auth.as_mut().unwrap().session.as_mut().unwrap().secret =
                secret.map(str::to_string);
            check_production_safety(&cfg)
        };

        for secret in [None, Some(""), Some(DEV_SESSION_SECRET)] {
            let check = with_secret(secret);
            assert_eq!(check.status, CheckStatus::NotOk, "{secret:?}");
            assert!(check
                .description
                .unwrap()
                .contains("auth.session.secret is not set"));
        }
        let check = with_secret(Some("short"));
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("shorter than 32"));

        let mut cfg = config("");
        cfg.auth = None;
        assert_eq!(check_production_safety(&cfg).status, CheckStatus::NotOk);
    }

    fn dotenv_dir(name: &str, gitignore: Option<&str>) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("loco-doctor-dotenv-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".env"), "A=1\n").unwrap();
        match gitignore {
            Some(content) => std::fs::write(dir.join(".gitignore"), content).unwrap(),
            None => {
                let _ = std::fs::remove_file(dir.join(".gitignore"));
            }
        }
        dir
    }

    #[test]
    fn dotenv_gitignored_in_development_is_ok() {
        let dir = dotenv_dir("ok", Some("target/\n.env\n.env.*.local\n"));
        let check = super::check_dotenv(&dir, false);
        assert_eq!(check.status, CheckStatus::Ok, "{check}");
    }

    #[test]
    fn dotenv_not_gitignored_warns() {
        let dir = dotenv_dir("not-ignored", Some("target/\n"));
        let check = super::check_dotenv(&dir, false);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check.description.unwrap_or_default().contains(".gitignore"));
    }

    #[test]
    fn dotenv_in_production_warns() {
        let dir = dotenv_dir("production", Some(".env\n"));
        let check = super::check_dotenv(&dir, true);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check
            .description
            .unwrap_or_default()
            .contains("LOCO_DOTENV"));
    }

    #[test]
    fn linker_advice_only_for_old_x86_64_linux() {
        assert!(super::linker_advice("linux", "x86_64", Some(85)).is_some());
        assert!(super::linker_advice("linux", "x86_64", Some(90)).is_none());
        assert!(super::linker_advice("linux", "x86_64", None).is_none());
        assert!(super::linker_advice("macos", "aarch64", Some(70)).is_none());
        assert!(super::linker_advice("windows", "x86_64", Some(70)).is_none());
    }
}
