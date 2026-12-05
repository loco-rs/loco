//! # Database support under loco-orm
//!
//! `loco_rs::db` keeps the path it has under Sea-ORM. Everything here is a thin layer
//! over [`loco_orm`]: connecting from the app's `database:` config, running the app's
//! [`Migrations`] (from [`Hooks::migrations`]), and the boot-time convergence switches.

use std::{path::Path, time::Duration};

use loco_orm::{
    migrate::{Migrator, Status},
    Db, Writable,
};

mod clock;

pub use clock::OrmClock;

use crate::{
    app::{AppContext, Hooks},
    config, env_vars,
    errors::Error,
    Result,
};

/// Open the pool described by `config`, with the app's clock.
///
/// Applies `min/max_connections`, `acquire_timeout` (falling back to `connect_timeout`),
/// `idle_timeout` and `enable_logging` (an `on_statement` hook logging at DEBUG under the
/// target `loco_rs::db`), then runs `run_on_start`.
///
/// `sqlite.pragmas` needs loco-orm gap G3 (`ConnectOptions::pragma`); until then a
/// non-empty map is an error, and the WAL defaults Loco applies under Sea-ORM are not set.
///
/// # Errors
///
/// When the URI is not usable, the pool cannot be opened, or `run_on_start` fails.
pub async fn connect(config: &config::Database, clock: &crate::clock::Clock) -> Result<Db> {
    if !config.sqlite.pragmas.is_empty() {
        return Err(Error::string(
            "sqlite.pragmas needs loco-orm ConnectOptions::pragma (G3)",
        ));
    }
    let mut options = loco_orm::ConnectOptions::new(config.uri.clone())
        .max_connections(config.max_connections)
        .min_connections(config.min_connections)
        .acquire_timeout(Duration::from_millis(
            config.acquire_timeout.unwrap_or(config.connect_timeout),
        ))
        .idle_timeout(Some(Duration::from_millis(config.idle_timeout)))
        .clock(OrmClock(clock.clone()));
    if config.enable_logging {
        options = options.on_statement(|event| {
            tracing::debug!(
                target: "loco_rs::db",
                sql = event.sql(),
                elapsed_ms = u64::try_from(event.elapsed().as_millis()).unwrap_or(u64::MAX),
                "statement"
            );
        });
    }
    let db = Db::connect_with(options).await?;
    if let Some(run_on_start) = &config.run_on_start {
        loco_orm::raw::execute(run_on_start).run(&db).await?;
    }
    Ok(db)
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
        .rsplit_once('/')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::string("could not extract db_name"))
}

/// `CREATE DATABASE` for the URI's database on PostgreSQL (through the `postgres` admin
/// database); a no-op on SQLite (the file is created on connect).
///
/// The statement's options come from `LOCO_POSTGRES_DB_OPTIONS` (default
/// `ENCODING='UTF8'`).
///
/// # Errors
///
/// When the database already exists, the URI has no database name, or the server refuses.
pub async fn create(db_uri: &str) -> Result<()> {
    if db_uri.starts_with("sqlite:") {
        return Ok(());
    }
    if !db_uri.starts_with("postgres://") && !db_uri.starts_with("postgresql://") {
        return Err(Error::string(
            "Only Postgres databases are supported for table creation",
        ));
    }
    let db_name = extract_db_name(db_uri).map_err(|_| {
        Error::string("The specified table name was not found in the given Postgres database URI")
    })?;
    let mut url = url::Url::parse(db_uri)
        .map_err(|err| Error::string(&format!("could not parse Postgres database URI: {err}")))?;
    url.set_path("/postgres");
    let admin = Db::connect(url.as_str()).await?;

    let with_options = std::env::var(env_vars::POSTGRES_DB_OPTIONS)
        .unwrap_or_else(|_| "ENCODING='UTF8'".to_string());
    let quoted = format!("\"{}\"", db_name.replace('"', "\"\""));
    let query = format!("CREATE DATABASE {quoted} WITH {with_options}");
    tracing::info!(query, "creating postgres database");
    let outcome = loco_orm::raw::execute(&query).run(&admin).await;
    admin.close().await;
    match outcome {
        // 42P04: duplicate_database
        Err(loco_orm::Error::Database(err)) if err.code.as_deref() == Some("42P04") => {
            tracing::info!(db_name, "database already exists");
            Err(Error::string("database already exists"))
        }
        other => other.map(|_| ()).map_err(Into::into),
    }
}

/// The app's migrator: `Migrator::new(db, H::migrations())`, logging each migration at INFO.
pub fn migrator<H: Hooks>(db: &Db) -> Migrator<'_> {
    use loco_orm::migrate::Event;
    Migrator::new(db, H::migrations()).on_event(|event| match event {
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
        _ => {}
    })
}

/// Apply every pending migration.
///
/// # Errors
///
/// When a migration fails or another process holds the migration lock.
pub async fn migrate<H: Hooks>(db: &Db) -> Result<()> {
    migrator::<H>(db).up().await?;
    Ok(())
}

/// Roll back the last `steps` migrations.
///
/// # Errors
///
/// When a migration cannot be reversed or fails.
pub async fn down<H: Hooks>(db: &Db, steps: u32) -> Result<()> {
    migrator::<H>(db).down(steps).await?;
    Ok(())
}

/// Roll back the last `steps` migrations and apply them again.
///
/// # Errors
///
/// When a migration cannot be reversed or fails.
pub async fn redo<H: Hooks>(db: &Db, steps: u32) -> Result<()> {
    migrator::<H>(db).redo(steps).await?;
    Ok(())
}

/// Drop every table, then apply every migration.
///
/// # Errors
///
/// When dropping or a migration fails.
pub async fn reset<H: Hooks>(db: &Db) -> Result<()> {
    migrator::<H>(db).reset().await?;
    Ok(())
}

/// Every migration in the code or the database, in version order.
///
/// # Errors
///
/// When the migration table cannot be read.
pub async fn status<H: Hooks>(db: &Db) -> Result<Vec<Status>> {
    Ok(migrator::<H>(db).status().await?)
}

/// `status` as the table `cargo loco db status` prints.
#[must_use]
pub fn format_status(rows: &[Status]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for row in rows {
        let _ = writeln!(
            out,
            "{:<16} {:<8} {}{}",
            row.version,
            format!("{:?}", row.state),
            row.name,
            row.applied_at
                .map_or_else(String::new, |at| format!("  ({})", at.to_rfc3339())),
        );
    }
    out
}

/// Boot-time convergence, with the config switches Loco has always had:
/// `dangerously_recreate` resets the schema; otherwise `auto_migrate` migrates and
/// `dangerously_truncate` calls [`Hooks::truncate`].
///
/// # Errors
///
/// When a migration or the app's `truncate` fails.
pub async fn converge<H: Hooks>(ctx: &AppContext, config: &config::Database) -> Result<()> {
    if config.dangerously_recreate {
        tracing::info!("recreating schema");
        reset::<H>(&ctx.db).await?;
        return Ok(());
    }

    if config.auto_migrate {
        tracing::info!("auto migrating");
        migrate::<H>(&ctx.db).await?;
    }

    if config.dangerously_truncate {
        tracing::info!("truncating tables");
        H::truncate(ctx).await?;
    }
    Ok(())
}

/// Delete every row of `M` with one `DELETE` (no hooks, no callbacks) and say how many.
///
/// # Errors
///
/// When the statement fails.
pub async fn truncate<M: Writable>(db: &Db) -> Result<u64>
where
    Db: loco_orm::exec::Suits<<M as loco_orm::Model>::Write>,
{
    Ok(M::query().all_rows().delete_all(db).await?)
}

/// Load a YAML fixture (a list of rows) into `M`, then move the key sequence past the
/// largest key on PostgreSQL.
///
/// Not available yet: it needs loco-orm gap G4 (insert whole records, keys and timestamps
/// as given; `Db::reset_key_sequence`). Seed in `Hooks::seed` with `M::new()....create(db)`.
///
/// # Errors
///
/// Always, until G4 lands.
pub async fn seed<M>(_db: &Db, _path: &Path) -> Result<()>
where
    M: Writable + loco_orm::Keyed + serde::de::DeserializeOwned,
{
    Err(Error::string(
        "db::seed needs loco-orm gap G4 (insert whole records from data); seed in `Hooks::seed` with `M::new()…create(db)`",
    ))
}
