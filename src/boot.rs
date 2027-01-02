//! # Application Bootstrapping and Logic
//! This module contains functions and structures for bootstrapping and running
//! your application.
use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::Router;
use futures_util::future::BoxFuture;
use tokio::{select, signal, task::JoinHandle};
use tracing::{debug, error, info, warn};

#[cfg(loco_db)]
use crate::db;
use crate::say::say;
use crate::{
    app::{
        object::{hooks_of, AnyApp},
        AppContext, Hooks, Initializer,
    },
    banner::print_banner,
    bgworker, cache,
    config::{Config, WorkerMode},
    controller::{routing::RouteRow, RouteSet, RouteTable},
    env_vars,
    environment::Environment,
    errors::Error,
    scheduler::{self, Scheduler},
    storage,
    task::{self, Tasks},
    Result,
};
#[cfg(feature = "mailer")]
use crate::{config, mailer::EmailSender};
#[cfg(loco_db)]
use loco_orm::migrate::Direction;

/// Represents the application startup mode.
#[derive(Debug, PartialEq, Eq)]
pub enum StartMode {
    /// Run the application as a server only. when running web server only,
    /// workers job will not handle.
    ServerOnly,
    /// Run the application web server and the worker in the same process.
    ServerAndWorker,
    /// Run the server and scheduler without workers.
    ServerAndScheduler,
    /// Pulling job worker and execute them
    WorkerOnly {
        /// Specifies that the worker should only handle jobs associated with one of these tags.
        /// If empty, the worker handles all jobs.
        tags: Vec<String>,
    },
    /// Run workers and scheduler without the HTTP server.
    WorkerAndScheduler {
        /// Specifies that the worker should only handle jobs associated with one of these tags.
        /// If empty, the worker handles all jobs.
        tags: Vec<String>,
    },
    /// Run the app with all available components in the same process.
    All,
}

pub struct BootResult {
    /// Application Context
    pub app_context: AppContext,
    /// Web server routes
    pub router: Option<Router>,
    /// worker processor
    pub worker: Option<Vec<String>>,
    /// scheduler processor
    pub run_scheduler: bool,
}

/// Configuration structure for serving an application.
#[derive(Debug)]
pub struct ServeParams {
    /// The port number on which the server will listen for incoming
    /// connections.
    pub port: i32,
    /// The network address to which the server will bind. It specifies the
    /// interface to listen on.
    pub binding: String,
}

/// Runs the application based on the provided `BootResult`.
///
/// This function is responsible for starting the application, including the
/// server and/or workers.
///
/// # Errors
///
/// When could not initialize the application.
pub async fn start<H: Hooks>(
    boot: BootResult,
    server_config: ServeParams,
    no_banner: bool,
) -> Result<()> {
    start_of(hooks_of::<H>(), boot, server_config, no_banner).await
}

pub(crate) fn start_of(
    hooks: AnyApp,
    boot: BootResult,
    server_config: ServeParams,
    no_banner: bool,
) -> BoxFuture<'static, Result<()>> {
    Box::pin(start_in(hooks, boot, server_config, no_banner))
}

async fn start_in(
    hooks: AnyApp,
    boot: BootResult,
    server_config: ServeParams,
    no_banner: bool,
) -> Result<()> {
    let scheduler = if boot.run_scheduler {
        let scheduler = scheduler(hooks, &boot.app_context, None, None, None)?;
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let stop = async {
                select! {
                    () = shutdown_signal() => {}
                    _ = stopped => {}
                }
            };
            if let Err(err) = scheduler.run_until(stop).await {
                error!(err = err.to_string(), "error while running scheduler");
            }
        });
        Some((stop, handle))
    } else {
        None
    };

    crate::say::write_json_log(&boot.app_context.config.logger);
    if !no_banner {
        print_banner(&boot, &server_config);
    }
    let _lines = crate::logger::batch();

    let BootResult {
        router,
        worker,
        run_scheduler: _,
        app_context,
    } = boot;

    match (router, worker) {
        (Some(router), None) => {
            hooks.serve(router, &app_context, &server_config).await?;
        }
        (Some(router), Some(tags)) => {
            if app_context.config.workers.mode == WorkerMode::BackgroundQueue {
                let handle = start_queue_worker(&app_context, tags)?;
                // An override of `Hooks::serve` may return without a signal.
                let served = tokio::sync::Notify::new();
                let serve = async {
                    hooks.serve(router, &app_context, &server_config).await?;
                    served.notify_one();
                    Ok(())
                };
                // The worker stops at the signal, not after the last request:
                // both then have the same `shutdown_timeout`.
                let work = async {
                    select! {
                        () = shutdown_signal() => {}
                        () = served.notified() => {}
                    }
                    shutdown_and_await_queue_worker(&app_context, handle).await
                };
                tokio::try_join!(serve, work)?;
            } else {
                hooks.serve(router, &app_context, &server_config).await?;
            }
        }
        (None, Some(tags)) => {
            let handle = if app_context.config.workers.mode == WorkerMode::BackgroundQueue {
                Some(start_queue_worker(&app_context, tags)?)
            } else {
                None
            };

            shutdown_signal().await;
            let hook = async {
                let hook =
                    await_shutdown_then_run_hook(hooks, &app_context, std::future::ready(()));
                if tokio::time::timeout(shutdown_limit(&app_context), hook)
                    .await
                    .is_err()
                {
                    tracing::warn!("the shutdown limit has passed; on_shutdown did not finish");
                }
                Ok(())
            };
            let work = async {
                match handle {
                    Some(handle) => shutdown_and_await_queue_worker(&app_context, handle).await,
                    None => Ok(()),
                }
            };
            tokio::try_join!(hook, work)?;
        }
        _ => {}
    }
    // An override of `Hooks::serve` may return without a signal, which the
    // scheduler then has to be told. It stops its own jobs at the limit.
    if let Some((stop, handle)) = scheduler {
        let _ = stop.send(());
        let _ = handle.await;
    }
    // The transactions of requests and jobs that were cut short.
    #[cfg(loco_db)]
    select! {
        biased;
        () = finish_database_work(&app_context) => {}
        () = shutdown_signal() => {}
    }
    Ok(())
}

/// Before the process exits: waits for the commit and rollback callbacks whose
/// caller is gone, then for the attachment deletes a commit queued.
#[cfg(loco_db)]
async fn finish_database_work(app_context: &AppContext) {
    app_context.db.finish_callbacks().await;
    crate::attachments::finish_deletes().await;
}

/// Waits for `shutdown` to resolve, then runs [`Hooks::on_shutdown`].
///
/// This is used by the worker-only / worker-and-scheduler start modes, which
/// (unlike the server modes) have no Axum graceful-shutdown hook of their own
/// to invoke `on_shutdown` from. Extracted out of [`start`] purely so the
/// "wait, then hook" sequence can be exercised in tests with an
/// already-resolved `shutdown` future, instead of the real
/// [`shutdown_signal`] (which blocks on OS signals).
async fn await_shutdown_then_run_hook(
    hooks: AnyApp,
    app_context: &AppContext,
    shutdown: impl std::future::Future<Output = ()>,
) {
    shutdown.await;
    app_context
        .db_scope(|| hooks.on_shutdown(app_context))
        .await;
}

fn start_queue_worker(app_context: &AppContext, tags: Vec<String>) -> Result<JoinHandle<()>> {
    debug!("note: worker is run in-process (tokio spawn)");

    if let Some(queue) = &app_context.queue_provider {
        let cloned_queue = queue.clone();
        let handle = tokio::spawn(async move {
            if let Err(err) = cloned_queue.run(tags).await {
                error!(err = err.to_string(), "error while running worker");
            }
        });
        return Ok(handle);
    }

    Err(Error::QueueProviderMissing)
}

/// The time a process has to stop, from the signal: the config's
/// [`shutdown_timeout`](Config::shutdown_timeout), for requests and jobs alike.
fn shutdown_limit(app_context: &AppContext) -> std::time::Duration {
    std::time::Duration::from_millis(app_context.config.shutdown_timeout)
}

/// How long a worker has after [`shutdown_limit`] to return the jobs it stopped
/// to the queue.
const RETURN_JOBS_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Tells the queue worker to take no more jobs and waits for the ones it is
/// running. The worker stops what is left at [`shutdown_limit`] and returns it to
/// the queue; one that takes longer than [`RETURN_JOBS_LIMIT`] is left behind.
async fn shutdown_and_await_queue_worker(
    app_context: &AppContext,
    handle: JoinHandle<()>,
) -> Result<(), Error> {
    let limit = shutdown_limit(app_context);
    if let Some(queue) = &app_context.queue_provider {
        queue.shutdown()?;
    }

    say!("press ctrl-c again to force quit");
    select! {
        _ = handle => {}
        () = shutdown_signal() => {}
        () = tokio::time::sleep(limit + RETURN_JOBS_LIMIT) => tracing::warn!(
            limit_ms = limit.as_millis(),
            "the shutdown limit has passed and the queue worker is still busy; leaving it"
        ),
    }
    Ok(())
}

/// Run task
///
/// # Errors
///
/// When running could not run the task.
pub async fn run_task<H: Hooks>(
    app_context: &AppContext,
    task: Option<&String>,
    vars: &task::Vars,
) -> Result<()> {
    run_task_of(hooks_of::<H>(), app_context, task, vars).await
}

pub(crate) fn run_task_of<'a>(
    hooks: AnyApp,
    app_context: &'a AppContext,
    task: Option<&'a String>,
    vars: &'a task::Vars,
) -> BoxFuture<'a, Result<()>> {
    Box::pin(run_task_in(hooks, app_context, task, vars))
}

async fn run_task_in(
    hooks: AnyApp,
    app_context: &AppContext,
    task: Option<&String>,
    vars: &task::Vars,
) -> Result<()> {
    let mut tasks = Tasks::default();
    hooks.tasks(&mut tasks);

    if let Some(task) = task {
        let task_span = tracing::span!(tracing::Level::DEBUG, "task", task,);
        let _guard = task_span.enter();
        #[cfg(loco_db)]
        db::refuse_old(hooks, &app_context.db).await?;
        let ran = app_context
            .db_scope(|| tasks.run(app_context, task, vars))
            .await;
        #[cfg(loco_db)]
        finish_database_work(app_context).await;
        ran?;
    } else {
        let list = tasks.list();
        for item in &list {
            say!("{:<30}[{}]", item.name, item.detail);
        }
    }
    Ok(())
}

/// Whether there is anything to schedule, in the config or by the environment.
fn has_schedule(app_context: &AppContext) -> bool {
    app_context
        .config
        .scheduler
        .as_ref()
        .is_some_and(|scheduler| !scheduler.jobs.is_empty())
        || env::var_os(env_vars::SCHEDULER_CONFIG).is_some()
}

/// Initializes a new scheduler instance based on the provided configuration and context.
pub(crate) fn scheduler(
    hooks: AnyApp,
    app_context: &AppContext,
    config: Option<&PathBuf>,
    name: Option<String>,
    tag: Option<String>,
) -> Result<Scheduler> {
    let configured = || Ok(app_context.config.scheduler.clone());
    let scheduler = scheduler_of(
        hooks,
        &app_context.environment,
        configured,
        config,
        name,
        tag,
    )?;
    Ok(scheduler.shutdown_timeout(shutdown_limit(app_context)))
}

/// The same without the app's context. `configured` reads the `scheduler:` of the app's config, and
/// is called when no other file is named.
pub(crate) fn scheduler_of(
    hooks: AnyApp,
    environment: &Environment,
    configured: impl FnOnce() -> Result<Option<scheduler::Config>>,
    config: Option<&PathBuf>,
    name: Option<String>,
    tag: Option<String>,
) -> Result<Scheduler> {
    let env_config_path = env::var(env_vars::SCHEDULER_CONFIG).ok();

    let config_path: Option<&Path> = config.map_or_else(
        || env_config_path.as_deref().map(Path::new),
        |path| Some(path.as_path()),
    );

    let scheduler = match config_path {
        Some(path) => Scheduler::from_config_of(hooks, path, environment)?,
        None => {
            if let Some(config) = configured()? {
                Scheduler::new_of(hooks, &config, environment)?
            } else {
                return Err(Error::Scheduler(scheduler::Error::Empty));
            }
        }
    };

    let nothing = match (&name, &tag) {
        (Some(name), _) => Some(format!("no scheduled job named `{name}`")),
        (None, Some(tag)) => Some(format!("no scheduled job with the tag `{tag}`")),
        (None, None) => None,
    };
    let scheduler = scheduler.by_spec(&scheduler::Spec { name, tag });
    if let Some(nothing) = nothing.filter(|_| scheduler.jobs.is_empty()) {
        return Err(Error::IO(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            nothing,
        )));
    }
    Ok(scheduler)
}

/// Runs the scheduler with the given configuration and context. in case if list
/// args is true prints scheduler job configuration
///
/// This function initializes the scheduler, registers tasks through the
/// provided [`Hooks`], and executes the scheduler based on the specified
/// configuration or context. The scheduler continuously runs, managing and
/// executing scheduled tasks until a signal is received to shut down.
/// Upon receiving this signal, the function gracefully shuts down all running
/// tasks and exits safely.
///
/// # Errors
///
/// When running could not run the scheduler.
pub async fn run_scheduler<H: Hooks>(
    app_context: &AppContext,
    config: Option<&PathBuf>,
    name: Option<String>,
    tag: Option<String>,
    list: bool,
) -> Result<()> {
    run_scheduler_of(hooks_of::<H>(), app_context, config, name, tag, list).await
}

pub(crate) fn run_scheduler_of<'a>(
    hooks: AnyApp,
    app_context: &'a AppContext,
    config: Option<&'a PathBuf>,
    name: Option<String>,
    tag: Option<String>,
    list: bool,
) -> BoxFuture<'a, Result<()>> {
    Box::pin(run_scheduler_in(
        hooks,
        app_context,
        config,
        name,
        tag,
        list,
    ))
}

async fn run_scheduler_in(
    hooks: AnyApp,
    app_context: &AppContext,
    config: Option<&PathBuf>,
    name: Option<String>,
    tag: Option<String>,
    list: bool,
) -> Result<()> {
    let task_span = tracing::span!(tracing::Level::DEBUG, "scheduler_jobs");
    let _guard = task_span.enter();

    let scheduler = scheduler(hooks, app_context, config, name, tag)?;
    if list {
        say!("{scheduler}");
        Ok(())
    } else {
        #[cfg(loco_db)]
        {
            db::refuse_old(hooks, &app_context.db).await?;
            // A job may not need a table, and what one prints may be hidden.
            if db::is_unprepared(hooks, &app_context.db).await {
                tracing::warn!(
                    "the database is not prepared: no migration has run. Run `cargo loco db prepare`"
                );
            }
        }
        Ok(scheduler.run().await?)
    }
}

/// Represents commands for handling database-related operations.
#[derive(Debug)]
pub enum RunDbCommand {
    /// Apply pending migrations.
    Migrate,
    /// Migrate up or down to a version (Rails `db:migrate VERSION=x`).
    MigrateTo(i64),
    /// Apply one migration (Rails `db:migrate:up VERSION=x`).
    MigrateUp(i64),
    /// Roll back one migration (Rails `db:migrate:down VERSION=x`).
    MigrateDown(i64),
    /// Drop all tables and reapply all migrations, without seeds (Rails `db:migrate:reset`).
    MigrateReset,
    /// Apply the next `n` migrations (Rails `db:forward`).
    Forward(u32),
    /// Print the version of the last applied migration (Rails `db:version`).
    Version,
    /// Fail when a migration is pending (Rails `db:abort_if_pending_migrations`).
    AbortIfPendingMigrations,
    /// Roll back the last `n` migrations. `None` is one, and is refused right after a
    /// migration failed and was undone: the last one applied is then another.
    Down(Option<u32>),
    /// Roll back the last `n` migrations and apply them again.
    Redo(u32),
    /// Drop all tables, reapply all migrations and seed (Rails `db:reset`).
    Reset,
    /// Check the status of all migrations.
    Status,
    /// Truncate tables, by executing the implementation in [`Hooks::truncate`]
    /// (without dropping).
    Truncate,
    /// Seed database.
    Seed {
        reset: bool,
        from: PathBuf,
        dump: bool,
    },
    /// Dump the database schema as loco-orm migration source ([`SCHEMA_DUMP_FILE`]).
    Schema,
    /// Empty the database and build it from [`Hooks::schema`], recording the
    /// migrations the dump holds as applied (Rails `db:schema:load`).
    SchemaLoad,
    /// Load the schema (or migrate) and seed an empty database; migrate one that has
    /// recorded migrations (Rails `db:prepare`, once the database exists). It drops nothing:
    /// a database with tables and no recorded migration is an error.
    Prepare,
    /// Replace the rows of every table that has a fixture file in the folder (Rails
    /// `db:fixtures:load`).
    FixturesLoad(PathBuf),
    /// Record in `schema_migrations` the migrations Loco 1.x applied, or only print them.
    MigrationsImport { dry_run: bool },
    /// Clear the migration that stopped half way. Without a mark, only when nothing it did is
    /// in the database.
    #[cfg(loco_db)]
    MigrationsRepair(Option<loco_orm::migrate::Mark>),
}

/// The file `cargo loco db schema` writes (Rails' `db/schema.rb`).
#[cfg(loco_db)]
pub const SCHEMA_DUMP_FILE: &str = "db/schema.rs";

/// A deployed app has no seed directory (`db/seeds` holds development
/// data): a seed that only missed its files had nothing to load.
#[cfg(loco_db)]
fn unless_no_seeds(seeded: Result<()>, seeds: &Path) -> Result<()> {
    match seeded {
        Err(Error::IO(err)) if err.kind() == std::io::ErrorKind::NotFound && !seeds.is_dir() => {
            info!(dir = %seeds.display(), "no seed directory: nothing to seed");
            Ok(())
        }
        other => other,
    }
}

/// A folder named with `--from` exists. The default one may not: an app need
/// not have seeds or fixtures.
#[cfg(loco_db)]
fn must_be_folder(from: &Path, default: &str) -> Result<()> {
    if from.is_dir() || from == Path::new(default) {
        return Ok(());
    }
    Err(Error::IO(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("no folder `{}`", from.display()),
    )))
}

/// Where `cargo loco db prepare` seeds from: the default of `cargo loco db seed --from`.
#[cfg(loco_db)]
const SEED_DIR: &str = "db/seeds";

/// Where seed files were before 2.0.
#[cfg(loco_db)]
const OLD_SEED_DIR: &str = "src/fixtures";

/// Refuse to seed `from` while seed files are left in the old folder, where
/// nothing reads them.
#[cfg(loco_db)]
fn refuse_old_seeds(root: &Path, from: &Path) -> Result<()> {
    if from != Path::new(SEED_DIR) && from != Path::new(OLD_SEED_DIR) {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(root.join(OLD_SEED_DIR)) else {
        return Ok(());
    };
    let mut left: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "yaml" || ext == "yml")
        })
        .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    left.sort();
    Err(Error::coded(
        "old_seed_files",
        format!(
            "seed files are read from `{SEED_DIR}`, but `{OLD_SEED_DIR}` still has {}",
            left.join(", ")
        ),
        format!("move them to `{SEED_DIR}` (test fixtures go in `tests/fixtures`)"),
    ))
}

/// Handles database commands.
#[cfg(loco_db)]
///
/// # Errors
///
/// Return an error when the given command fails.
pub async fn run_db<H: Hooks>(app_context: &AppContext, cmd: RunDbCommand) -> Result<()> {
    run_db_of(hooks_of::<H>(), app_context, cmd).await
}

#[cfg(loco_db)]
pub(crate) fn run_db_of(
    hooks: AnyApp,
    app_context: &AppContext,
    cmd: RunDbCommand,
) -> BoxFuture<'_, Result<()>> {
    Box::pin(run_db_in(hooks, app_context, cmd))
}

#[cfg(loco_db)]
async fn run_db_in(hooks: AnyApp, app_context: &AppContext, cmd: RunDbCommand) -> Result<()> {
    // Migrations, seeds and the rest run with the app's database in scope, so
    // model code inside them finds it as a request would.
    app_context
        .db_scope(|| Box::pin(run_db_scoped(hooks, app_context, cmd)))
        .await
}

/// Creates the tables of the queue, the database cache and the database session store, when the app
/// has them: jobs can then be enqueued before a worker has started, and the app can run as a
/// database user who may not create tables.
#[cfg(loco_db)]
async fn set_up_tables(app_context: &AppContext) -> Result<()> {
    if let Some(queue) = &app_context.queue_provider {
        let set_up = queue.setup().await;
        set_up.map_err(|err| db::explain_queue_refusal(err, &app_context.config))?;
        db::mark_queue_database(&app_context.config, &app_context.environment).await;
    }
    cache::converge(app_context).await?;
    #[cfg(feature = "auth")]
    crate::auth::session_store::set_up(app_context).await?;
    Ok(())
}

/// `db prepare`: create or migrate the database, and seed a new one.
#[cfg(loco_db)]
async fn prepare_database(hooks: AnyApp, app_context: &AppContext) -> Result<()> {
    let runs = db::cli_runs(hooks, &app_context.db);
    let prepared = runs
        .finish(runs.migrator.prepare(hooks.schema(), db::IGNORED_TABLES))
        .await?;
    if prepared.loaded {
        say!("Loaded the schema from `Hooks::schema`");
    }
    // The seeds can enqueue jobs.
    set_up_tables(app_context).await?;
    if prepared.first {
        let seeds = Path::new(SEED_DIR);
        refuse_old_seeds(Path::new(""), seeds)?;
        let seeded = app_context
            .db_scope(|| hooks.seed(app_context, seeds))
            .await;
        unless_no_seeds(seeded, seeds)?;
    }
    Ok(())
}

/// What every command that applies migrations does after them.
#[cfg(loco_db)]
async fn after_migrating(
    hooks: AnyApp,
    app_context: &AppContext,
    migrator: &loco_orm::migrate::Migrator<'_>,
) -> Result<()> {
    db::say_unconverted_values(migrator).await?;
    set_up_tables(app_context).await?;
    crate::doctor::warn_of_schema(hooks, &app_context.db).await;
    Ok(())
}

/// `db migrate --to`: down when the database is past `version`, else up.
#[cfg(loco_db)]
async fn migrate_to(hooks: AnyApp, app_context: &AppContext, version: i64) -> Result<()> {
    let runs = db::cli_runs(hooks, &app_context.db);
    let migrator = &runs.migrator;
    if migrator.current_version().await?.unwrap_or(0) > version {
        runs.finish(migrator.down_to(version)).await?;
        return Ok(());
    }
    runs.finish(migrator.up_to(version)).await?;
    after_migrating(hooks, app_context, migrator).await
}

/// `db migrate --up` and `--down`.
#[cfg(loco_db)]
async fn migrate_one(
    hooks: AnyApp,
    app_context: &AppContext,
    version: i64,
    direction: Direction,
) -> Result<()> {
    let runs = db::cli_runs(hooks, &app_context.db);
    let migrator = &runs.migrator;
    let ran = runs
        .finish(migrator.run(version, direction))
        .await?
        .is_some();
    match direction {
        Direction::Up if ran => after_migrating(hooks, app_context, migrator).await?,
        Direction::Up => say!("Nothing to do: migration {version} is already applied"),
        Direction::Down if ran => {}
        Direction::Down => say!("Nothing to do: migration {version} is not applied"),
    }
    Ok(())
}

/// `db forward`: to the version `steps` migrations after the current one.
#[cfg(loco_db)]
async fn migrate_forward(hooks: AnyApp, app_context: &AppContext, steps: u32) -> Result<()> {
    let runs = db::cli_runs(hooks, &app_context.db);
    let migrator = &runs.migrator;
    let current = migrator.current_version().await?.unwrap_or(0);
    let mut later: Vec<i64> = migrator
        .status()
        .await?
        .into_iter()
        .map(|migration| migration.version)
        .filter(|version| *version > current)
        .collect();
    let left = later.len();
    later.truncate(steps as usize);
    if let Some(version) = later.last() {
        runs.finish(migrator.up_to(*version)).await?;
        after_migrating(hooks, app_context, migrator).await?;
    }
    if left == 0 {
        say!("Nothing to apply: the last migration is applied");
    } else if left < steps as usize {
        say!("Applied {left} of the {steps} migrations asked for: there is no later one");
    }
    Ok(())
}

/// Says so when fewer migrations than asked for could be run again.
#[cfg(loco_db)]
fn say_redone(done: usize, asked: u32) {
    if asked == 0 || done >= asked as usize {
        return;
    }
    if done == 0 {
        say!("Nothing to roll back: no migration is applied");
    } else {
        say!("Ran {done} of the {asked} migrations asked for again: no more are applied");
    }
}

/// `db seed`.
#[cfg(loco_db)]
async fn run_seeds(
    hooks: AnyApp,
    app_context: &AppContext,
    from: &Path,
    reset: bool,
    dump: bool,
) -> Result<()> {
    tracing::warn!(reset = reset, from = %from.display(), "seed:");
    // Before `--reset` empties the database.
    refuse_old_seeds(Path::new(""), from)?;
    if !dump {
        must_be_folder(from, SEED_DIR)?;
    }

    if dump {
        hooks.dump(app_context, from).await?;
    } else {
        if reset {
            db::check_environment(&app_context.db, &app_context.environment).await?;
            let runs = db::cli_runs(hooks, &app_context.db);
            runs.finish(runs.migrator.reset()).await?;
            set_up_tables(app_context).await?;
        }
        db::refuse_old(hooks, &app_context.db).await?;
        hooks.seed(app_context, from).await?;
        finish_database_work(app_context).await;
    }
    Ok(())
}

/// `db schema dump`.
#[cfg(loco_db)]
async fn write_schema(app_context: &AppContext) -> Result<()> {
    let schema = db::dump_schema(&db::to_ask(app_context).await?).await?;
    if let Some(dir) = Path::new(SCHEMA_DUMP_FILE).parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(SCHEMA_DUMP_FILE, schema.render())?;
    say!("Database schema dumped to '{SCHEMA_DUMP_FILE}'");
    for object in &schema.not_dumped {
        say!(
            "warning: {object} is not in '{SCHEMA_DUMP_FILE}': a database loaded from it \
             lacks it"
        );
    }
    Ok(())
}

#[cfg(loco_db)]
#[allow(clippy::cognitive_complexity)]
async fn run_db_scoped(hooks: AnyApp, app_context: &AppContext, cmd: RunDbCommand) -> Result<()> {
    match cmd {
        // One line per migration on stdout (`db::cli_migrator`), as Rails prints it.
        RunDbCommand::Migrate => {
            crate::doctor::check_migrations(hooks)?;
            let runs = db::cli_runs(hooks, &app_context.db);
            runs.finish(runs.migrator.up()).await?;
            after_migrating(hooks, app_context, &runs.migrator).await?;
        }
        RunDbCommand::MigrateTo(version) => {
            crate::doctor::check_migrations(hooks)?;
            migrate_to(hooks, app_context, version).await?;
        }
        RunDbCommand::MigrateUp(version) => {
            crate::doctor::check_migrations(hooks)?;
            migrate_one(hooks, app_context, version, Direction::Up).await?;
        }
        RunDbCommand::MigrateDown(version) => {
            migrate_one(hooks, app_context, version, Direction::Down).await?;
        }
        RunDbCommand::Forward(steps) => {
            crate::doctor::check_migrations(hooks)?;
            migrate_forward(hooks, app_context, steps).await?;
        }
        RunDbCommand::MigrateReset => {
            crate::doctor::check_migrations(hooks)?;
            db::check_environment(&app_context.db, &app_context.environment).await?;
            let runs = db::cli_runs(hooks, &app_context.db);
            runs.finish(runs.migrator.reset()).await?;
            set_up_tables(app_context).await?;
        }
        RunDbCommand::Version => {
            let db = db::to_ask(app_context).await?;
            let migrator = db::cli_migrator(hooks, &db);
            let version = migrator.current_version().await?;
            say!("Current version: {}", version.unwrap_or(0));
        }
        RunDbCommand::AbortIfPendingMigrations => {
            crate::doctor::check_migrations(hooks)?;
            let db = db::to_ask(app_context).await?;
            db::cli_migrator(hooks, &db).check_pending().await?;
        }
        RunDbCommand::Down(steps) => {
            db::rollback(hooks, &app_context.db, steps).await?;
        }
        RunDbCommand::Redo(steps) => {
            let runs = db::cli_runs(hooks, &app_context.db);
            let done = runs.finish(runs.migrator.redo(steps)).await?.len();
            // Each one went down and up.
            say_redone(done / 2, steps);
        }
        RunDbCommand::Reset => {
            reset_and_seed(hooks, app_context).await?;
        }
        RunDbCommand::Status => {
            tracing::warn!("status:");
            crate::doctor::check_migrations(hooks)?;
            db::show_status(hooks, &db::to_ask(app_context).await?).await?;
        }
        RunDbCommand::Truncate => {
            tracing::warn!("truncate:");
            db::check_imported_of(hooks, &app_context.db).await?;
            db::check_environment(&app_context.db, &app_context.environment).await?;
            hooks.truncate(app_context).await?;
        }
        RunDbCommand::Seed { reset, from, dump } => {
            run_seeds(hooks, app_context, &from, reset, dump).await?;
        }
        RunDbCommand::Schema => {
            write_schema(app_context).await?;
        }
        RunDbCommand::SchemaLoad => {
            load_schema(hooks, app_context).await?;
        }
        RunDbCommand::Prepare => {
            prepare_database(hooks, app_context).await?;
        }
        RunDbCommand::FixturesLoad(from) => {
            db::refuse_old(hooks, &app_context.db).await?;
            must_be_folder(&from, "tests/fixtures")?;
            let loaded = db::load_fixtures(&app_context.db, &from).await?;
            say!("Loaded {loaded} fixture rows from '{}'", from.display());
        }
        RunDbCommand::MigrationsImport { dry_run } => {
            let db = if dry_run {
                db::to_ask(app_context).await?
            } else {
                app_context.db.clone()
            };
            db::import_migrations(hooks, &db, dry_run).await?;
        }
        RunDbCommand::MigrationsRepair(mark) => {
            db::repair(hooks, &app_context.db, mark).await?;
        }
    }
    Ok(())
}

/// `db reset`.
#[cfg(loco_db)]
async fn reset_and_seed(hooks: AnyApp, app_context: &AppContext) -> Result<()> {
    // Before the reset empties the database.
    let seeds = Path::new(SEED_DIR);
    refuse_old_seeds(Path::new(""), seeds)?;
    db::check_environment(&app_context.db, &app_context.environment).await?;
    let runs = db::cli_runs(hooks, &app_context.db);
    runs.finish(runs.migrator.reset()).await?;
    set_up_tables(app_context).await?;
    unless_no_seeds(hooks.seed(app_context, seeds).await, seeds)?;
    crate::attachments::finish_deletes().await;
    Ok(())
}

/// `db schema load`: empties the database and builds it from `Hooks::schema`.
#[cfg(loco_db)]
async fn load_schema(hooks: AnyApp, app_context: &AppContext) -> Result<()> {
    db::refuse_in_production(&app_context.environment, "db schema load")?;
    db::check_environment(&app_context.db, &app_context.environment).await?;
    let schema = hooks.schema().ok_or_else(|| {
        Error::coded(
            "no_schema",
            "no schema to load: `Hooks::schema` returns none",
            format!(
                "write {SCHEMA_DUMP_FILE} with `cargo loco db schema dump`, which also returns it \
                 from `Hooks::schema` in src/app.rs"
            ),
        )
    })?;
    let runs = db::cli_runs(hooks, &app_context.db);
    runs.finish(runs.migrator.load_schema(schema)).await?;
    if let Some(message) = db::unapplied_migrations_of(hooks, &app_context.db).await? {
        say!("Warning: the schema is older than the code. {message}");
    }
    set_up_tables(app_context).await
}

/// Initializes the application context by loading configuration and
/// establishing connections.
///
/// # Errors
/// When has an error to create DB connection.
pub async fn create_context<H: Hooks>(
    environment: &Environment,
    config: Config,
) -> Result<AppContext> {
    create_context_of(hooks_of::<H>(), environment, config).await
}

#[doc(hidden)]
pub fn create_context_of(
    hooks: AnyApp,
    environment: &Environment,
    config: Config,
) -> BoxFuture<'_, Result<AppContext>> {
    Box::pin(create_context_in(hooks, environment, config))
}

async fn create_context_in(
    hooks: AnyApp,
    environment: &Environment,
    config: Config,
) -> Result<AppContext> {
    #[cfg(feature = "cli")]
    crate::bgworker::in_process::set_limit(config.shutdown_timeout);
    Box::pin(create_context_on(hooks, environment, config, Pinned::No)).await
}

/// How the context's database is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Pinned {
    /// A pool.
    No,
    /// Not at all: the server cannot be reached. For a command that reads the
    /// app and not its database (`middleware`, `doctor`).
    #[cfg(all(loco_db, feature = "cli"))]
    Offline,
    /// One transaction that is never committed: a test's database
    /// ([`loco_orm::Db::pinned`]).
    #[cfg(loco_db)]
    Yes,
    /// One transaction that also refuses what it cannot undo, or every write: the
    /// console's database ([`loco_orm::Db::pinned_protected`]).
    #[cfg(all(loco_db, feature = "cli"))]
    Protected(loco_orm::Protection),
}

impl Pinned {
    const fn is_offline(self) -> bool {
        #[cfg(all(loco_db, feature = "cli"))]
        return matches!(self, Self::Offline);
        #[cfg(not(all(loco_db, feature = "cli")))]
        return false;
    }

    #[cfg(loco_db)]
    async fn open(
        self,
        environment: &Environment,
        config: &crate::config::Database,
        clock: &crate::clock::Clock,
    ) -> Result<loco_orm::Db> {
        if self.is_offline() {
            db::offline(config).await
        } else {
            db::open_for(Some(environment), config, clock).await
        }
    }

    /// `db` as this says.
    #[cfg(loco_db)]
    #[allow(clippy::unused_async)]
    async fn pin(self, db: loco_orm::Db) -> Result<loco_orm::Db> {
        Ok(match self {
            Self::No => db,
            #[cfg(feature = "cli")]
            Self::Offline => db,
            Self::Yes => db.pinned().await?,
            #[cfg(feature = "cli")]
            Self::Protected(protection) => match crate::held::held() {
                Some(held) => held.database(db).await?,
                None => db.pinned_protected(protection).await?,
            },
        })
    }
}

/// Warn about a configuration that works badly, and refuse one that cannot work.
#[cfg_attr(
    not(feature = "auth"),
    allow(unused_variables, clippy::unnecessary_wraps)
)]
fn check_context(hooks: AnyApp, ctx: &AppContext) -> Result<()> {
    if let Some(warning) = ctx.config.server.host_warning() {
        tracing::warn!("{warning}");
    }
    #[cfg(feature = "auth")]
    if let Some(warning) = crate::auth::cookies::plain_http_warning(&ctx.config, &ctx.environment) {
        tracing::warn!("{warning}");
    }

    // Refuse a session configuration that cannot work. The server-side store
    // itself opens on first use, so commands that never touch a session
    // (migrations, tasks) need neither its table nor Redis.
    #[cfg(feature = "auth")]
    crate::auth::session_store::validate(&ctx.config)?;
    #[cfg(feature = "auth")]
    ctx.shared_store.insert(hooks.authentication());
    #[cfg(feature = "oauth")]
    crate::auth::oauth::validate(&ctx.config)?;
    Ok(())
}

/// [`create_context`], with `ctx.db` held as `pinned` says.
#[doc(hidden)]
pub async fn create_context_on(
    hooks: AnyApp,
    environment: &Environment,
    config: Config,
    pinned: Pinned,
) -> Result<AppContext> {
    if config.logger.pretty_backtrace {
        crate::backtrace::enable();
        warn!(
            "pretty backtraces are enabled (this is great for development but has a runtime cost \
             for production. disable with `logger.pretty_backtrace` in your config yaml)"
        );
    }
    // Built before the database (and the cache) so every one of them reads the
    // app's clock.
    let clock = crate::clock::Clock::system();
    let offline = pinned.is_offline();
    #[cfg(loco_db)]
    let db = pinned.open(environment, &config.database, &clock).await?;
    // Signed ids and generated tokens sign with the app's secret, not the database's.
    #[cfg(loco_db)]
    db::install_message_verifiers(&config, environment)?;
    // Rails' railtie: password digests are as cheap as bcrypt allows in tests.
    #[cfg(loco_db)]
    loco_orm::password::set_min_cost(matches!(environment, crate::environment::Environment::Test));
    #[cfg(loco_db)]
    db::encryption::install(&[&config.credentials, &db::encryption::MasterKey])?;
    // Everything built from here on (the cache, the hooks, the router) holds
    // the pinned handle, so all of it runs inside its transaction.
    #[cfg(loco_db)]
    let db = pinned.pin(db).await?;
    #[cfg(not(loco_db))]
    let _ = pinned;

    #[cfg(feature = "mailer")]
    let mailer = match config.mailer.as_ref() {
        Some(cfg) => create_mailer(cfg)?,
        None => None,
    }
    .unwrap_or_else(EmailSender::unconfigured);
    #[cfg(not(feature = "mailer"))]
    if config
        .mailer
        .as_ref()
        .is_some_and(|cfg| cfg.stub || cfg.smtp.as_ref().is_some_and(|smtp| smtp.enable))
    {
        return Err(Error::coded(
            "feature_off",
            "the config enables a mailer, but loco-rs was built without the `mailer` feature",
            "add `mailer` to the features of `loco-rs` in Cargo.toml",
        ));
    }

    // The queue is often in the same database.
    let queue_provider = if offline {
        None
    } else {
        bgworker::create_queue_provider(&config).await?
    };
    #[cfg(loco_db)]
    let cache = cache::create_cache_provider_with_clock(&config, &db, &clock).await?;
    #[cfg(not(loco_db))]
    let cache = cache::create_cache_provider_with_clock(&config, &clock).await?;
    let storage = storage::create_storage_provider(&config)?;
    // Also for an app that sets up its own logger: request records, SQL binds
    // and error reports are filtered with the same list.
    crate::logger::filter::install(config.logger.filter_parameters.as_deref());
    #[cfg(loco_db)]
    crate::logger::filter::add_encrypted_columns(hooks);
    crate::instrumentation::scrub::filter_panics();
    let errors = crate::error_reporter::ErrorReporter::new(config.errors.sinks.clone());
    #[cfg(loco_db)]
    crate::instrumentation::sql::install(&db, &config, environment);
    // A transaction whose request is gone still ends, and its callbacks run in
    // that request's context; what they fail with has no caller to go to.
    #[cfg(loco_db)]
    {
        db.__carry_context(crate::spawn::context);
        let errors = errors.clone();
        db.on_callback_error(move |err| {
            errors.report(err, crate::context!(source = "transaction callback"));
        });
    }
    // Every process has the route table, not just the server: a task, a seed,
    // the scheduler or the playground sends the same mail with the same
    // `ctx.url_for(..)` links.
    let routes = route_table(hooks, &config, environment);
    let ctx = AppContext::from(crate::app::Components {
        environment: environment.clone(),
        #[cfg(loco_db)]
        db,
        queue_provider,
        storage: storage.into(),
        cache,
        config,
        #[cfg(feature = "mailer")]
        mailer,
        shared_store: Arc::new(crate::app::SharedStore::default()),
        clock,
        routes,
        errors,
    });

    check_context(hooks, &ctx)?;
    crate::jobs::keep_listed(hooks, &ctx);

    // Scoped to this app's database: there is no process default.
    #[cfg(loco_db)]
    let ctx = {
        // Attachment methods take no `ctx`: they find the storage as the ORM
        // finds the database.
        let service = Arc::new(crate::attachments::Service::of(&ctx));
        let scope_db = ctx.db.clone();
        let ctx = service
            .scope(scope_db.scope_with(|| hooks.after_context(ctx)))
            .await?;
        // `after_context` may have replaced the storage.
        crate::attachments::register(&ctx.db, Arc::new(crate::attachments::Service::of(&ctx)));
        ctx
    };
    #[cfg(not(loco_db))]
    let ctx = hooks.after_context(ctx).await?;
    // Last: `after_context` may have replaced the reporter.
    #[cfg(loco_db)]
    ctx.errors.take_unseen_scope_errors();
    Ok(ctx)
}

/// Creates an application based on the specified mode and environment: builds
/// the context, converges the database (with a database driver) and the queue, then runs
/// the app. The default [`Hooks::boot`].
///
/// # Errors
///
/// When could not create the application
pub async fn create_app<H: Hooks>(
    mode: StartMode,
    environment: &Environment,
    config: Config,
) -> Result<BootResult> {
    create_app_of(hooks_of::<H>(), mode, environment, config).await
}

pub(crate) fn create_app_of(
    hooks: AnyApp,
    mode: StartMode,
    environment: &Environment,
    config: Config,
) -> BoxFuture<'_, Result<BootResult>> {
    Box::pin(create_app_in(hooks, mode, environment, config))
}

/// Whether the process answers requests.
const fn serves(mode: &StartMode) -> bool {
    !matches!(
        mode,
        StartMode::WorkerOnly { .. } | StartMode::WorkerAndScheduler { .. }
    )
}

async fn create_app_in(
    hooks: AnyApp,
    mode: StartMode,
    environment: &Environment,
    config: Config,
) -> Result<BootResult> {
    crate::config::refuse_unsafe(&config, environment)?;
    // Each step is boxed: inline, their futures add up to more than clippy's
    // `large_futures` limit, and every app awaits this one in `app.rs`.
    let app_context = Box::pin(create_context_of(hooks, environment, config)).await?;
    // A bad `Hooks::middleware` anchor fails here, before the database is
    // migrated, not at the first request.
    crate::controller::middleware::build_stack_of(hooks, &app_context)?;
    // So does a mistake in the routes, which the warnings are logged with later.
    if serves(&mode) {
        app_context.routes.check()?;
    }
    #[cfg(loco_db)]
    app_context
        .db_scope(|| {
            Box::pin(async {
                db::converge_of(hooks, &app_context, &app_context.config.database).await?;
                crate::describe::models_of(hooks)
                    .report_wrong_keys(&app_context.db)
                    .await;
                cache::converge(&app_context).await
            })
        })
        .await?;

    if let (Some(queue), Some(config)) = (&app_context.queue_provider, &app_context.config.queue) {
        Box::pin(bgworker::converge(queue, config)).await?;
        #[cfg(loco_db)]
        Box::pin(db::mark_queue_database(&app_context.config, environment)).await;
    }

    Box::pin(run_app_of(hooks, &mode, app_context)).await
}

/// Run the application with the  given mode
/// # Errors
///
/// When could not create the application, or in production when a secret or
/// `server.hosts` is unsafe
pub async fn run_app<H: Hooks>(mode: &StartMode, app_context: AppContext) -> Result<BootResult> {
    run_app_of(hooks_of::<H>(), mode, app_context).await
}

#[doc(hidden)]
pub fn run_app_of(
    hooks: AnyApp,
    mode: &StartMode,
    app_context: AppContext,
) -> BoxFuture<'_, Result<BootResult>> {
    Box::pin(run_app_in(hooks, mode, app_context))
}

async fn run_app_in(
    hooks: AnyApp,
    mode: &StartMode,
    mut app_context: AppContext,
) -> Result<BootResult> {
    crate::config::refuse_unsafe(&app_context.config, &app_context.environment)?;
    if app_context.environment == Environment::Production {
        for warning in crate::config::warnings(&app_context.config) {
            crate::config::warn_at_start(&warning);
        }
    }
    // A context made with the builder has no route table yet.
    if app_context.routes.is_empty() {
        app_context.routes = route_table(hooks, &app_context.config, &app_context.environment);
    }
    app_context
        .db_scope(|| hooks.before_run(&app_context))
        .await?;
    let initializers = app_context
        .db_scope(|| hooks.initializers(&app_context))
        .await?;

    info!(
        initializers = ?initializers.iter().map(|init| init.name()).collect::<Vec<_>>().join(","),
        "initializers loaded"
    );

    for initializer in &initializers {
        app_context
            .db_scope(|| initializer.before_run(&app_context))
            .await?;
    }

    let result: Result<BootResult> = match mode {
        StartMode::ServerOnly => {
            let router = setup_routes(hooks, &app_context, &initializers).await?;
            Ok(BootResult {
                app_context,
                router: Some(router),
                worker: None,
                run_scheduler: false,
            })
        }
        StartMode::ServerAndWorker => {
            register_workers(hooks, &app_context).await?;
            let router = setup_routes(hooks, &app_context, &initializers).await?;
            Ok(BootResult {
                app_context,
                router: Some(router),
                worker: Some(vec![]),
                run_scheduler: false,
            })
        }
        StartMode::ServerAndScheduler => {
            let router = setup_routes(hooks, &app_context, &initializers).await?;
            Ok(BootResult {
                app_context,
                router: Some(router),
                worker: None,
                run_scheduler: true,
            })
        }
        StartMode::All => {
            register_workers(hooks, &app_context).await?;
            let router = setup_routes(hooks, &app_context, &initializers).await?;
            // `--all` is everything the app has: with nothing scheduled, there
            // is no scheduler to start. `--scheduler` still insists on one.
            let run_scheduler = has_schedule(&app_context);
            Ok(BootResult {
                app_context,
                router: Some(router),
                worker: Some(vec![]),
                run_scheduler,
            })
        }
        StartMode::WorkerOnly { tags } => {
            register_workers(hooks, &app_context).await?;
            Ok(BootResult {
                app_context,
                router: None,
                worker: Some(tags.clone()),
                run_scheduler: false,
            })
        }
        StartMode::WorkerAndScheduler { tags } => {
            register_workers(hooks, &app_context).await?;
            Ok(BootResult {
                app_context,
                router: None,
                worker: Some(tags.clone()),
                run_scheduler: true,
            })
        }
    };
    let result = result?;
    crate::doctor::warn_at_boot(hooks, &result.app_context);
    // `/up` answers 200 from here on.
    result
        .app_context
        .shared_store
        .insert(crate::controller::monitoring::Booted);
    Ok(result)
}

/// Sets up the application's routes based on the provided initializers and hooks.
async fn setup_routes(
    hooks: AnyApp,
    app_context: &AppContext,
    initializers: &[Box<dyn Initializer>],
) -> Result<Router> {
    app_context
        .db_scope(|| setup_routes_scoped(hooks, app_context, initializers))
        .await
}

async fn setup_routes_scoped(
    hooks: AnyApp,
    app_context: &AppContext,
    initializers: &[Box<dyn Initializer>],
) -> Result<Router> {
    let app = hooks.before_routes(app_context).await?;
    let mounted = mount_routes(
        hooks,
        drawn_routes_in(hooks, &app_context.environment),
        app_context.clone(),
        app,
        false,
    )?;
    let mut router = hooks.after_routes(mounted, app_context).await?;

    for initializer in initializers {
        router = initializer.after_routes(router, app_context).await?;
    }

    // Around everything, what the `after_routes` hooks added included: the
    // clock, `errors:`, the route table and the database.
    let router = crate::controller::scope_requests(router, app_context);
    if app_context.environment == Environment::Development {
        let watch = axum::middleware::from_fn(crate::controller::blocking::warn_when_blocking);
        return Ok(router.layer(watch));
    }
    Ok(router)
}

#[doc(hidden)]
pub async fn register_workers(hooks: AnyApp, app_context: &AppContext) -> Result<()> {
    if app_context.config.workers.mode == WorkerMode::BackgroundQueue {
        if let Some(queue) = &app_context.queue_provider {
            queue.scope_jobs_to(app_context);
            #[cfg(feature = "mailer")]
            {
                use crate::mailer::{DeliverMailJob, MailerWorker, MultiMailerWorker};
                queue.register_job::<MailerWorker>(app_context).await?;
                queue.register_job::<MultiMailerWorker>(app_context).await?;
                queue.register_job::<DeliverMailJob>(app_context).await?;
            }
            #[cfg(feature = "notifications")]
            crate::notifications::register_worker(app_context, queue).await?;
            app_context
                .db_scope(|| async {
                    let mut jobs = crate::jobs::Jobs::new();
                    hooks.jobs(&mut jobs);
                    jobs.connect(queue, app_context).await
                })
                .await?;
        } else {
            return Err(Error::QueueProviderMissing);
        }

        debug!("done registering jobs");
    }
    Ok(())
}

/// The routes boot serves in development: what [`Hooks::routes`] draws, and the
/// framework's own, the monitoring routes and the jobs dashboard. Elsewhere it
/// serves them without the dashboard.
#[must_use]
pub fn drawn_routes<H: Hooks>() -> RouteSet {
    drawn_routes_of(hooks_of::<H>())
}

pub(crate) fn drawn_routes_of(hooks: AnyApp) -> RouteSet {
    drawn_routes_in(hooks, &Environment::Development)
}

/// The routes boot serves in `environment`.
pub(crate) fn drawn_routes_in(hooks: AnyApp, environment: &Environment) -> RouteSet {
    let mut routes = RouteSet::new();
    hooks.routes(&mut routes);
    routes.with_framework_routes(environment)
}

/// The table of [`drawn_routes`], building URLs on the configured host. It is
/// drawn when it is first read: at start in a server or worker ([`run_app`]
/// looks whether it is empty), in a command only if it builds a URL.
fn route_table(hooks: AnyApp, config: &Config, environment: &Environment) -> RouteTable {
    let environment = environment.clone();
    RouteTable::lazy(
        move || drawn_routes_in(hooks, &environment),
        config.server.full_url(),
    )
}

/// Serves `routes` alone the way boot serves an app's.
///
/// They are mounted on `app`, behind the middleware of `H`, with `ctx` as the state. `ctx.routes` is the
/// table of `routes`, so `path()` finds them. For a test that needs a router
/// without booting an app.
///
/// # Errors
///
/// When a route check fails (every failure is in the one error), or a
/// middleware cannot be built.
pub fn build_router<H: Hooks>(
    routes: RouteSet,
    ctx: AppContext,
    app: Router<AppContext>,
) -> Result<Router> {
    build_router_of(hooks_of::<H>(), routes, ctx, app)
}

pub(crate) fn build_router_of(
    hooks: AnyApp,
    routes: RouteSet,
    mut ctx: AppContext,
    app: Router<AppContext>,
) -> Result<Router> {
    ctx.routes = RouteTable::from_routes(&routes).with_host(ctx.config.server.full_url());
    mount_routes(hooks, routes, ctx, app, true)
}

/// Mounts `routes` on `app` behind the middleware stack, and in the scope of
/// `ctx` if `scoped`. Without it the caller has to add it.
fn mount_routes(
    hooks: AnyApp,
    routes: RouteSet,
    ctx: AppContext,
    app: Router<AppContext>,
    scoped: bool,
) -> Result<Router> {
    let drawn = !app.has_routes();
    let rows: Vec<RouteRow> = routes.entries().iter().map(RouteRow::of).collect();
    // Fails on any route conflict, all of them in one error, before the
    // router panics on the first.
    let app = app.merge(routes.into_router(&ctx)?);
    for row in rows {
        tracing::info!("[{}] {}", row.verb, row.uri);
    }

    #[cfg(feature = "mailer")]
    let app = crate::mailer::preview::mount(app, &ctx);

    // IMPORTANT: `Router::layer` wraps what is already there, so the last
    // layer added is the first a request meets ("LIFO"). The routes are the
    // core of the onion and come first here; the request id is among the last
    // because a request gets its id before anything else happens to it.
    let layers = crate::controller::middleware::build_stack_of(hooks, &ctx)?.into_layers();
    // Always there, and around the whole configured stack: every handler,
    // extractor and middleware (the session store writes after the handler
    // returns) reads `clock::now()` off the app's clock, and the same goes for
    // the `errors:` config, the route table and the database. Not a
    // configurable `MiddlewareLayer`, because correctness must not depend on
    // config. Boot applies it after `after_routes`, for routes and layers
    // added there.
    let scope = scoped
        .then(|| Box::new(crate::controller::request_scope::RequestScope::of(&ctx)) as Box<_>);
    Ok(crate::controller::middleware::steps::mount(app, layers, scope, drawn)?.with_state(ctx))
}

/// Waits for a shutdown signal, either via Ctrl+C or termination signal.
///
/// # Panics
///
/// This function will panic if it fails to install the signal handlers for
/// Ctrl+C or the terminate signal on Unix-based systems.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

pub struct MiddlewareInfo {
    pub id: String,
    pub enabled: bool,
    pub detail: String,
}

/// The layers the app serves, outermost first, as `cargo loco middleware`
/// lists them.
///
/// # Errors
/// When `Hooks::middleware` names a layer that is not in the stack.
pub fn list_middlewares<H: Hooks>(ctx: &AppContext) -> Result<Vec<MiddlewareInfo>> {
    list_middlewares_of(hooks_of::<H>(), ctx)
}

pub(crate) fn list_middlewares_of(hooks: AnyApp, ctx: &AppContext) -> Result<Vec<MiddlewareInfo>> {
    // The layers are innermost first; the listing is outermost first.
    Ok(crate::controller::middleware::build_stack_of(hooks, ctx)?
        .into_layers()
        .iter()
        .rev()
        .map(|m| MiddlewareInfo {
            id: m.name().to_string(),
            enabled: m.is_enabled(),
            detail: m.config().unwrap_or_default().to_string(),
        })
        .collect::<Vec<_>>())
}

#[cfg(feature = "mailer")]
/// Initializes an [`EmailSender`] based on the mailer configuration settings
/// ([`config::Mailer`]).
fn create_mailer(config: &config::Mailer) -> Result<Option<EmailSender>> {
    if config.stub {
        return Ok(Some(EmailSender::stub()));
    }
    if let Some(smtp) = config.smtp.as_ref()
        && smtp.enable
    {
        return Ok(Some(EmailSender::smtp(smtp)?));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    #[cfg(loco_db)]
    #[test]
    fn a_missing_seed_directory_is_nothing_to_seed() {
        let missing = || {
            Err(crate::Error::IO(std::io::Error::from(
                std::io::ErrorKind::NotFound,
            )))
        };
        let here = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        assert!(super::unless_no_seeds(missing(), &here.root.join("fixtures")).is_ok());
        // With the directory there, a missing file is a mistake.
        assert!(super::unless_no_seeds(missing(), &here.root).is_err());
    }

    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::tests_cfg::app::get_app_context;

    /// A `Hooks` impl whose only interesting behavior is `on_shutdown`: it
    /// flips a flag stashed in the `AppContext`'s `shared_store` so tests can
    /// observe whether the hook actually ran. Every other method is an
    /// unreachable stub because `await_shutdown_then_run_hook` never calls
    /// them.
    struct ShutdownFlagHooks;

    impl Hooks for ShutdownFlagHooks {
        fn app_name() -> &'static str {
            "shutdown_flag_hooks_test"
        }

        #[cfg(loco_db)]
        fn migrations() -> loco_orm::migrate::Migrations {
            loco_orm::migrate::Migrations::new()
        }

        async fn boot(
            _mode: StartMode,
            _environment: &Environment,
            _config: Config,
        ) -> Result<BootResult> {
            unreachable!("not exercised by this test")
        }

        fn tasks(_tasks: &mut task::Tasks) {
            unreachable!("not exercised by this test")
        }

        #[cfg(loco_db)]
        async fn truncate(_ctx: &AppContext) -> Result<()> {
            unreachable!("not exercised by this test")
        }

        #[cfg(loco_db)]
        async fn seed(_ctx: &AppContext, _path: &Path) -> Result<()> {
            unreachable!("not exercised by this test")
        }

        fn routes(_routes: &mut RouteSet) {
            unreachable!("not exercised by this test")
        }

        async fn on_shutdown(ctx: &AppContext) {
            if let Some(flag) = ctx.shared_store.get::<Arc<AtomicBool>>() {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    /// A `Hooks` impl with one routed handler, to boot a context the way a
    /// task, a seed or the scheduler does: `create_context`, no router.
    struct RoutedHooks;

    async fn verify() -> Result<axum::response::Response> {
        crate::controller::format::empty()
    }

    impl Hooks for RoutedHooks {
        fn app_name() -> &'static str {
            "routed_hooks_test"
        }

        async fn boot(
            _mode: StartMode,
            _environment: &Environment,
            _config: Config,
        ) -> Result<BootResult> {
            unreachable!("not exercised by this test")
        }

        fn tasks(_tasks: &mut task::Tasks) {
            unreachable!("not exercised by this test")
        }

        #[cfg(loco_db)]
        fn migrations() -> loco_orm::migrate::Migrations {
            loco_orm::migrate::Migrations::new()
        }

        #[cfg(loco_db)]
        async fn truncate(_ctx: &AppContext) -> Result<()> {
            unreachable!("not exercised by this test")
        }

        #[cfg(loco_db)]
        async fn seed(_ctx: &AppContext, _path: &Path) -> Result<()> {
            unreachable!("not exercised by this test")
        }

        fn routes(routes: &mut RouteSet) {
            routes.get("/auth/verify/{token}", verify);
        }
    }

    #[cfg(loco_db)]
    #[test]
    fn seed_files_in_the_old_folder_are_refused_with_the_new_path() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/fixtures/users.yaml", "---")
            .create()
            .unwrap();
        for from in [SEED_DIR, OLD_SEED_DIR] {
            let err = refuse_old_seeds(&tree.root, Path::new(from))
                .unwrap_err()
                .to_string();
            assert!(err.contains("users.yaml"), "{err}");
            assert!(err.contains("move them to `db/seeds`"), "{err}");
        }
        // A folder named on the command line is the app's own choice.
        assert!(refuse_old_seeds(&tree.root, Path::new("db/seeds/staging")).is_ok());

        let moved = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("db/seeds/users.yaml", "---")
            .create()
            .unwrap();
        assert!(refuse_old_seeds(&moved.root, Path::new(SEED_DIR)).is_ok());
    }

    #[tokio::test]
    async fn a_context_without_a_router_can_build_urls() {
        // `cargo loco task`, seeds, the scheduler and the playground all boot
        // through `create_context` and never build a router; a mail they send
        // still needs `ctx.url_for(..)`.
        let mut config = crate::tests_cfg::config::test_config();
        config.logger.pretty_backtrace = false;
        let ctx = create_context::<RoutedHooks>(&Environment::Test, config)
            .await
            .expect("create_context");
        assert_eq!(ctx.path(verify, "abc").unwrap(), "/auth/verify/abc");
        assert_eq!(
            ctx.url_for(verify, "abc").unwrap(),
            format!("{}/auth/verify/abc", ctx.config.server.full_url())
        );

        // Outside the server too, `path()` needs no `ctx` inside the app's
        // scope, which is what a job or a task runs in.
        let bare = ctx
            .db_scope(|| async { crate::controller::path(verify, "abc") })
            .await;
        assert_eq!(bare.unwrap(), "/auth/verify/abc");
    }

    #[test]
    fn framework_routes_come_first_and_the_app_can_replace_them() {
        struct Drawn;
        impl Drawn {
            fn set(draw: impl FnOnce(&mut RouteSet), environment: &Environment) -> Vec<String> {
                let mut routes = RouteSet::new();
                draw(&mut routes);
                routes
                    .with_framework_routes(environment)
                    .entries()
                    .iter()
                    .map(|route| {
                        format!(
                            "{} {} {}",
                            route.path(),
                            route.route_name().unwrap_or("-"),
                            route.layers().len()
                        )
                    })
                    .collect()
            }
        }
        // The app's layer covers its own routes, not the health checks.
        let paths = Drawn::set(
            |routes| {
                routes.layer(tower::layer::util::Identity::new());
                routes.get("/mine", verify);
            },
            &Environment::Development,
        );
        // Loco's own: three health checks, `/up` and the two dashboard pages.
        assert_eq!(paths.len(), 7, "{paths:?}");
        assert!(
            paths.contains(&"/_ping loco_ping 0".to_string()),
            "{paths:?}"
        );
        assert!(
            paths[6].starts_with("/mine ") && paths[6].ends_with(" 1"),
            "{paths:?}"
        );

        let paths = Drawn::set(
            |routes| {
                routes.get("/_health", verify);
            },
            &Environment::Development,
        );
        let health: Vec<_> = paths.iter().filter(|p| p.starts_with("/_health")).collect();
        assert_eq!(health.len(), 1, "{paths:?}");
        assert!(!health[0].contains("loco_health"), "{paths:?}");

        // The dashboard exists in development only, unless the app draws it.
        let paths = Drawn::set(|_| {}, &Environment::Production);
        assert_eq!(paths.len(), 4, "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("jobs")), "{paths:?}");
        let paths = Drawn::set(
            |routes| _ = routes.get("/_loco/jobs", verify),
            &Environment::Production,
        );
        assert_eq!(paths.len(), 5, "{paths:?}");
    }

    #[tokio::test]
    async fn conflicts_fail_the_boot_with_one_error_and_no_panic() {
        let mut routes = RouteSet::new();
        routes.get("/a", verify);
        routes.get("/a", verify);
        routes.get("/posts/{id}", verify);
        routes.post("/posts/{slug}", verify);
        let err = build_router::<RoutedHooks>(routes, get_app_context().await, Router::new())
            .unwrap_err()
            .to_string();
        assert!(err.contains("/a") && err.contains("/posts/{slug}"), "{err}");
    }

    /// A form's method is honoured where the routes are drawn, whichever of
    /// the two ways `method_override` takes.
    #[tokio::test]
    async fn a_form_reaches_the_route_of_the_method_it_names() {
        use axum::{
            body::Body,
            extract::Path,
            http::{header, Method, Request, StatusCode},
        };
        use tower::ServiceExt;

        async fn said(method: Method, Path(id): Path<String>, body: String) -> String {
            format!("{method} {id} {body}")
        }
        async fn plain(method: Method) -> String {
            method.to_string()
        }
        let draw = || {
            let mut routes = RouteSet::new();
            routes.get("/both/{id}", said);
            routes.post("/both/{id}", said);
            routes.delete("/both/{id}", said);
            routes.get("/unposted/{id}", said);
            routes.put("/unposted/{id}", said);
            routes.get("/read/{id}", said);
            routes
                .delete("/digits/{id}", said)
                .constraint("id", "[0-9]+");
            routes.mount(
                "/mounted",
                Router::new().route("/{id}", axum::routing::delete(said)),
            );
            routes
        };
        let ctx = get_app_context().await;
        let drawn = build_router::<RoutedHooks>(draw(), ctx.clone(), Router::new()).unwrap();
        // Routes that were not drawn have the form's method before they route.
        let before = Router::new().route("/before", axum::routing::patch(plain));
        let mixed = build_router::<RoutedHooks>(draw(), ctx, before).unwrap();

        let send = |app: &Router, method: &str, path: &str, form: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_string()))
                .unwrap();
            let answer = app.clone().oneshot(request);
            async move {
                let answer = answer.await.unwrap();
                let allow = answer
                    .headers()
                    .get(header::ALLOW)
                    .map(|v| v.to_str().unwrap().to_string());
                let status = answer.status();
                let body = axum::body::to_bytes(answer.into_body(), usize::MAX);
                let body = String::from_utf8(body.await.unwrap().to_vec()).unwrap();
                (status, allow, body)
            }
        };
        for app in [&drawn, &mixed] {
            for (method, path, form, want) in [
                (
                    "POST",
                    "/both/7",
                    "_method=delete",
                    "DELETE 7 _method=delete",
                ),
                ("POST", "/both/7", "a=1", "POST 7 a=1"),
                ("POST", "/unposted/7", "_method=put", "PUT 7 _method=put"),
                (
                    "POST",
                    "/digits/7",
                    "_method=delete",
                    "DELETE 7 _method=delete",
                ),
                (
                    "POST",
                    "/mounted/7",
                    "_method=delete",
                    "DELETE 7 _method=delete",
                ),
                // Only a POST names another method.
                ("GET", "/both/7", "_method=delete", "GET 7 _method=delete"),
                ("DELETE", "/both/7", "_method=put", "DELETE 7 _method=put"),
                ("GET", "/both/7?_method=delete", "", "GET 7 "),
            ] {
                let got = send(app, method, path, form).await;
                let want = (StatusCode::OK, None, want.to_string());
                assert_eq!(got, want, "{method} {path} {form}");
            }
            for (method, path, form, allow) in [
                ("POST", "/both/7", "_method=patch", "GET,HEAD,POST,DELETE"),
                ("POST", "/unposted/7", "_method=delete", "GET,HEAD,PUT"),
                ("POST", "/unposted/7", "a=1", "GET,HEAD,PUT"),
                ("DELETE", "/unposted/7", "", "GET,HEAD,PUT"),
                ("POST", "/read/7", "_method=delete", "GET,HEAD"),
            ] {
                let (status, allowed, _) = send(app, method, path, form).await;
                assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{path} {form}");
                assert_eq!(allowed.as_deref(), Some(allow), "{path} {form}");
            }
            let missing = send(app, "POST", "/digits/x", "_method=delete").await;
            assert_eq!(missing.0, StatusCode::NOT_FOUND);
        }
        let (status, _, body) = send(&mixed, "POST", "/before", "_method=patch").await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "PATCH"));
    }

    #[tokio::test]
    async fn a_route_default_sets_the_format() {
        use crate::controller::middleware::format::RespondTo;
        use tower::ServiceExt;

        async fn which(format: RespondTo) -> String {
            format!("{format:?}")
        }
        let mut routes = RouteSet::new();
        routes.get("/page", which);
        routes.scope("/api", |api| {
            api.defaults([("format", "json")]);
            api.get("/page", which);
        });
        let router = build_router::<RoutedHooks>(routes, get_app_context().await, Router::new())
            .expect("router");
        let mut bodies = Vec::new();
        for path in ["/page", "/api/page"] {
            let request = axum::http::Request::get(path)
                .header("accept", "text/html")
                .body(axum::body::Body::empty())
                .expect("request");
            let response = router.clone().oneshot(request).await.expect("response");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("body");
            bodies.push(String::from_utf8_lossy(&body).into_owned());
        }
        assert_eq!(bodies, ["Html", "Json"]);
    }

    #[tokio::test]
    async fn test_await_shutdown_then_run_hook_invokes_on_shutdown() {
        let app_context = get_app_context().await;
        let shutdown_hook_fired = Arc::new(AtomicBool::new(false));
        app_context.shared_store.insert(shutdown_hook_fired.clone());

        // An already-resolved future stands in for `shutdown_signal()`, so
        // the test doesn't have to wait on (or fake) an OS signal.
        await_shutdown_then_run_hook(
            crate::app::object::hooks_of::<ShutdownFlagHooks>(),
            &app_context,
            std::future::ready(()),
        )
        .await;

        assert!(
            shutdown_hook_fired.load(Ordering::SeqCst),
            "on_shutdown should fire once the shutdown future resolves"
        );
    }

    #[tokio::test]
    async fn test_await_shutdown_then_run_hook_waits_for_shutdown_before_running_hook() {
        let app_context = get_app_context().await;
        let shutdown_hook_fired = Arc::new(AtomicBool::new(false));
        app_context.shared_store.insert(shutdown_hook_fired.clone());

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = async move {
            let _ = rx.await;
        };

        let fut = await_shutdown_then_run_hook(
            crate::app::object::hooks_of::<ShutdownFlagHooks>(),
            &app_context,
            shutdown,
        );
        futures_util::pin_mut!(fut);

        // Poll once: the shutdown future hasn't resolved yet, so the hook
        // must not have run.
        let still_pending = futures_util::poll!(&mut fut);
        assert!(matches!(still_pending, std::task::Poll::Pending));
        assert!(
            !shutdown_hook_fired.load(Ordering::SeqCst),
            "on_shutdown must not fire before shutdown resolves"
        );

        tx.send(()).expect("receiver dropped");
        fut.await;

        assert!(
            shutdown_hook_fired.load(Ordering::SeqCst),
            "on_shutdown should fire after shutdown resolves"
        );
    }

    /// Stops a real process while it runs a job, for a worker alone and for a
    /// server with a worker: the job has `shutdown_timeout` from the signal and
    /// then goes back to the queue, whether it waits or blocks its thread.
    #[cfg(all(unix, feature = "sqlite"))] // stops a process with SIGTERM
    #[test]
    fn a_stopping_process_returns_its_jobs_at_the_shutdown_limit() {
        use std::time::{Duration, Instant};

        use crate::bgworker::{self, JobStatus, Queue};

        const CHILD: &str = "LOCO_TEST_STOPPING_PROCESS";
        const LIMIT: Duration = Duration::from_millis(1500);

        struct Endless;

        impl crate::jobs::Job for Endless {
            type Args = crate::jobs::Json<bool>;

            async fn perform(
                _ctx: &AppContext,
                crate::jobs::Json(blocks): Self::Args,
            ) -> Result<()> {
                if blocks {
                    std::thread::sleep(Duration::from_secs(60));
                }
                std::future::pending().await
            }
        }

        async fn context(uri: &str) -> (AppContext, Arc<Queue>) {
            let mut ctx = get_app_context().await;
            ctx.config.shutdown_timeout = u64::try_from(LIMIT.as_millis()).unwrap();
            ctx.config.workers.mode = WorkerMode::BackgroundQueue;
            ctx.config.queue = serde_json::from_value(serde_json::json!({
                "kind": "Sqlite", "uri": uri, "num_workers": 1,
            }))
            .unwrap();
            let queue = bgworker::create_queue_provider(&ctx.config)
                .await
                .unwrap()
                .unwrap();
            queue.setup().await.unwrap();
            ctx.queue_provider = Some(queue.clone());
            (ctx, queue)
        }

        let runtime = tokio::runtime::Runtime::new().unwrap();

        // The process that is stopped: this test again, with its part given.
        if let Ok(part) = env::var(CHILD) {
            let (kind, uri) = part.split_once(' ').unwrap();
            runtime.block_on(async {
                let (app_context, queue) = context(uri).await;
                queue.register_job::<Endless>(&app_context).await.unwrap();
                let boot = BootResult {
                    app_context,
                    router: kind.contains("server").then(Router::new),
                    worker: Some(vec![]),
                    run_scheduler: false,
                };
                let params = ServeParams {
                    port: 0,
                    binding: "127.0.0.1".to_string(),
                };
                start::<ShutdownFlagHooks>(boot, params, true)
                    .await
                    .unwrap();
            });
            // The blocked thread is the command line's to deal with.
            std::process::exit(0);
        }

        let check = |kind: &'static str| {
            let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
            let uri = format!("sqlite://{}?mode=rwc", dir.root.join("queue").display());
            let (_ctx, queue) = runtime.block_on(context(&uri));
            let status = || {
                let jobs = runtime.block_on(queue.get_jobs(None, None)).unwrap();
                jobs[0].status.clone()
            };
            runtime
                .block_on(queue.enqueue(
                    <Endless as crate::jobs::Job>::job_name().to_string(),
                    None,
                    kind.contains("blocks"),
                    None,
                    None,
                ))
                .unwrap();
            let mut process = std::process::Command::new(env::current_exe().unwrap())
                .args(["--exact", "--test-threads=1"])
                .arg("boot::tests::a_stopping_process_returns_its_jobs_at_the_shutdown_limit")
                .env(CHILD, format!("{kind} {uri}"))
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let within = |what: &str, limit: Duration, done: &mut dyn FnMut() -> bool| {
                let since = Instant::now();
                while !done() {
                    assert!(since.elapsed() < limit, "{kind}: {what}");
                    std::thread::sleep(Duration::from_millis(20));
                }
                since.elapsed()
            };
            within("the job starts", Duration::from_secs(30), &mut || {
                status() == JobStatus::Processing
            });
            std::process::Command::new("kill")
                .args(["-TERM", &process.id().to_string()])
                .status()
                .unwrap();
            let mut exit = None;
            let took = within("the process ends", LIMIT + RETURN_JOBS_LIMIT, &mut || {
                exit = process.try_wait().unwrap();
                exit.is_some()
            });
            assert!(exit.unwrap().success(), "{kind}: {exit:?}");
            assert!(took >= LIMIT, "{kind}: stopped after {took:?}");
            assert_eq!(status(), JobStatus::Queued, "{kind}");
        };
        let check = &check;
        std::thread::scope(|scope| {
            for kind in [
                "worker",
                "server-worker",
                "worker-blocks",
                "server-worker-blocks",
            ] {
                scope.spawn(move || check(kind));
            }
        });
    }

    #[tokio::test]
    async fn jobs_have_the_shutdown_limit_to_finish() {
        let mut ctx = get_app_context().await;
        ctx.config.shutdown_timeout = 200;
        let (log, _logging) = crate::server::tests::Log::collect();
        let stop = |job| async {
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                shutdown_and_await_queue_worker(&ctx, tokio::spawn(job)),
            )
            .await
            .expect("the shutdown ends")
            .unwrap();
        };

        let (finished, finishes) = tokio::sync::oneshot::channel();
        stop(Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            finished.send(()).unwrap();
        }) as futures_util::future::BoxFuture<'static, ()>)
        .await;
        assert_eq!(finishes.await, Ok(()));
        assert!(!log.text().contains("shutdown limit"), "{}", log.text());

        stop(Box::pin(std::future::pending())).await;
        assert!(
            log.text().contains("the shutdown limit has passed"),
            "{}",
            log.text()
        );
    }

    /// An app with one route whose handler keeps its thread.
    struct BlockingHooks;

    async fn block() -> Result<axum::response::Response> {
        std::thread::sleep(std::time::Duration::from_millis(300));
        crate::controller::format::empty()
    }

    impl Hooks for BlockingHooks {
        fn app_name() -> &'static str {
            "blocking_hooks_test"
        }

        #[cfg(loco_db)]
        fn migrations() -> loco_orm::migrate::Migrations {
            loco_orm::migrate::Migrations::new()
        }

        fn routes(routes: &mut RouteSet) {
            routes.get("/block", block);
        }
    }

    #[tokio::test]
    async fn only_development_warns_about_a_blocked_thread() {
        for (environment, warns) in [
            (Environment::Development, true),
            (Environment::Production, false),
        ] {
            let mut ctx = get_app_context().await;
            ctx.environment = environment;
            let router =
                setup_routes_scoped(crate::app::object::hooks_of::<BlockingHooks>(), &ctx, &[])
                    .await
                    .unwrap();
            let (log, _logging) = crate::server::tests::Log::collect();
            let request = axum::http::Request::get("/block?token=secret")
                .header("host", "localhost")
                .body(axum::body::Body::empty())
                .unwrap();
            tower::ServiceExt::oneshot(router, request).await.unwrap();
            let log = log.text();
            assert_eq!(
                log.contains("this request blocked a server thread"),
                warns,
                "{log}"
            );
            assert_eq!(log.contains("method=GET path=\"/block\""), warns, "{log}");
        }
    }
}

#[cfg(all(test, loco_db))]
mod create_app_future {
    /// Every app awaits `create_app` in `app.rs`: its future stays under
    /// clippy's `large_futures` limit (16 KiB).
    #[test]
    fn stays_small() {
        let env = crate::environment::Environment::Test;
        let future = super::create_app::<crate::tests_cfg::db::AppHook>(
            super::StartMode::ServerOnly,
            &env,
            crate::tests_cfg::config::test_config(),
        );
        assert!(std::mem::size_of_val(&future) < 16 * 1024);
    }

    /// A server that cannot start leaves the database as it was; a worker answers no request, so
    /// the routes do not stop it.
    #[tokio::test]
    async fn a_mistake_in_the_routes_is_found_before_the_database_is_migrated() {
        use super::StartMode;

        struct Twice;
        impl crate::app::Hooks for Twice {
            fn app_name() -> &'static str {
                "twice"
            }
            fn routes(routes: &mut crate::controller::RouteSet) {
                routes.get("/a", || async { "a" });
                routes.get("/a", || async { "b" });
            }
            fn migrations() -> loco_orm::migrate::Migrations {
                loco_orm::migrate::Migrations::new().add(1, "notes", Notes)
            }
        }
        struct Notes;
        impl loco_orm::migrate::Change for Notes {
            fn change(&self, s: &mut loco_orm::migrate::Schema) {
                s.create_table("notes", |t| {
                    t.id();
                });
            }
        }

        let (mut database, _tree) = crate::tests_cfg::config::get_sqlite_test_config("boot_routes");
        database.auto_migrate = true;
        let boot = |mode| {
            let mut config = crate::tests_cfg::config::test_config();
            config.database = database.clone();
            super::create_app::<Twice>(mode, &crate::environment::Environment::Test, config)
        };
        let error = boot(StartMode::ServerAndWorker).await.err().unwrap();
        assert!(
            error.to_string().contains("GET /a is drawn twice"),
            "{error}"
        );
        let db = crate::db::open(&database, &crate::clock::Clock::system())
            .await
            .unwrap();
        let tables = "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'";
        let count = async || {
            let query = loco_orm::raw::query::<(i64,)>(tables);
            query.one().on(&db).await.unwrap().0
        };
        assert_eq!(count().await, 0);

        boot(StartMode::WorkerOnly { tags: vec![] }).await.unwrap();
        assert!(count().await > 0);
    }

    /// The database cache's table is there once the app has booted, before
    /// any request: no first use can then create it inside an app's
    /// transaction block.
    #[tokio::test]
    async fn creates_the_database_cache_table() {
        let (database, _tree) = crate::tests_cfg::config::get_sqlite_test_config("boot_cache");
        let mut config = crate::tests_cfg::config::test_config();
        config.database = database;
        config.cache = crate::config::CacheConfig::Database(Default::default());
        let boot = super::create_app::<crate::tests_cfg::db::AppHook>(
            super::StartMode::ServerOnly,
            &crate::environment::Environment::Test,
            config,
        )
        .await
        .unwrap();
        loco_orm::raw::query::<(i64,)>("SELECT COUNT(*) FROM loco_cache")
            .one()
            .on(&boot.app_context.db)
            .await
            .unwrap();
    }
}
