//! Which environment a database belongs to: the `environment` in its `ar_internal_metadata`.
//!
//! The environment a command runs in is only a name (`-e development`). What the command may do
//! goes by the database it reaches.

#[cfg(any(feature = "cli", test))]
use loco_orm::migrate::reflect::Reflect as _;
use loco_orm::{migrate::InternalMetadata, Db};

#[cfg(any(feature = "cli", test))]
use super::DbConfig;
use super::{environment_check_disabled, queue_database};
use crate::{config::Config, environment::Environment, Result};

/// Why a database is taken for one of production.
#[cfg(any(feature = "cli", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Belongs {
    /// It is marked so. Holds its name.
    Marked(String),
    /// It has tables and no mark, as one of Loco 1.x, and `LOCO_ENV` says production. Holds its
    /// name.
    Unmarked(String),
}

/// The database of production that a command run with `config` reaches, the app's own or the
/// queue's; `None` when there is none.
///
/// One read for each. A database that is not there has nothing to lose. One that cannot be read
/// is an error: the command does not run then.
///
/// `named` says that the process is told to run in production, and only the command line says
/// otherwise. A database without a mark is then taken for one of production.
///
/// # Errors
///
/// When a database cannot be connected to or read.
#[cfg(any(feature = "cli", test))]
pub(crate) async fn production_database(config: &Config, named: bool) -> Result<Option<Belongs>> {
    if environment_check_disabled() {
        return Ok(None);
    }
    if let Some(found) = belongs(open_app(config).await?, &config.database.uri, named).await? {
        return Ok(Some(found));
    }
    let used = config.workers.mode == crate::config::WorkerMode::BackgroundQueue;
    let Some(uri) = queue_database(config).filter(|_| used) else {
        return Ok(None);
    };
    let db = open_queue(config, uri)
        .await
        .map_err(|err| crate::bgworker::unreachable::QueueUnreachable::wrap(uri, err))?;
    belongs(db, uri, named).await
}

#[cfg(any(feature = "cli", test))]
async fn belongs(db: Option<Db>, uri: &str, named: bool) -> Result<Option<Belongs>> {
    let Some(db) = db else { return Ok(None) };
    let name = DbConfig::primary(uri).database().to_string();
    let found =
        match stored(&db).await? {
            Some(environment) => (environment == Environment::Production.to_string())
                .then_some(Belongs::Marked(name)),
            None => (named && !db.schema().tables().await?.is_empty())
                .then_some(Belongs::Unmarked(name)),
        };
    db.close().await;
    Ok(found)
}

/// The environment `db` is marked with. One statement: the table is not asked for first.
#[cfg(any(feature = "cli", test))]
async fn stored(db: &Db) -> Result<Option<String>> {
    let sql = format!(
        "SELECT value FROM {} WHERE key = 'environment'",
        InternalMetadata::new().name()
    );
    match loco_orm::raw::query::<(Option<String>,)>(&sql)
        .first()
        .on(db)
        .await
    {
        Ok(row) => Ok(row.and_then(|(value,)| value)),
        Err(err) if super::names_missing_table(&err.to_string()) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

/// The app's database on one connection; `None` when it does not exist.
#[cfg(any(feature = "cli", test))]
async fn open_app(config: &Config) -> Result<Option<Db>> {
    open(config.database.clone()).await
}

/// The queue's own database at `uri`, as the app's, with the settings of the queue.
async fn open_queue(config: &Config, uri: &str) -> Result<Option<Db>> {
    let mut database = config.database.clone();
    database.uri = uri.to_string();
    #[cfg(feature = "sqlite")]
    {
        database.sqlite.pragmas = match &config.queue {
            Some(crate::config::QueueConfig::Sqlite(queue)) => queue.pragmas.clone(),
            _ => std::collections::BTreeMap::new(),
        };
    }
    open(database).await
}

async fn open(mut config: crate::config::Database) -> Result<Option<Db>> {
    config.replica_uri = None;
    config.run_on_start = None;
    config.min_connections = 0;
    config.max_connections = 1;
    if config.uri.starts_with("sqlite:") && !Db::database_exists(&config.uri).await? {
        return Ok(None);
    }
    match super::open(&config, &crate::clock::Clock::default()).await {
        Ok(db) => Ok(Some(db)),
        Err(crate::Error::Orm(err)) if matches!(*err, loco_orm::Error::NoDatabase { .. }) => {
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

/// Refuses a queue's database of production, before `db drop`.
///
/// # Errors
///
/// [`loco_orm::Error::ProtectedEnvironment`], or when it cannot be read.
#[cfg(any(feature = "cli", test))]
pub(super) async fn refuse_production_queue(config: &Config) -> Result<()> {
    let Some(uri) = queue_database(config).filter(|_| !environment_check_disabled()) else {
        return Ok(());
    };
    let marked = belongs(open_queue(config, uri).await?, uri, false).await?;
    if marked.is_some() {
        return Err(loco_orm::Error::ProtectedEnvironment {
            environment: Environment::Production.to_string(),
        }
        .into());
    }
    Ok(())
}

/// Marks the queue's own database as one of production. The migrator marks the app's, and no
/// migration runs in this one. A database that cannot be marked is a warning.
pub(crate) async fn mark_queue_database(config: &Config, environment: &Environment) {
    if *environment != Environment::Production || environment_check_disabled() {
        return;
    }
    let Some(uri) = queue_database(config) else {
        return;
    };
    if let Err(error) = mark(config, uri, environment).await {
        tracing::warn!(
            %error,
            "could not mark the queue's database as one of production: a command run in another \
             environment is not stopped from changing it"
        );
    }
}

async fn mark(config: &Config, uri: &str, environment: &Environment) -> Result<()> {
    let Some(db) = open_queue(config, uri).await? else {
        return Ok(());
    };
    let metadata = InternalMetadata::new();
    let environment = environment.to_string();
    if metadata.get(&db, "environment").await?.as_deref() != Some(&*environment) {
        metadata.create_table(&db).await?;
        metadata.set(&db, "environment", &environment).await?;
    }
    db.close().await;
    Ok(())
}
