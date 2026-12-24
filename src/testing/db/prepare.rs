//! One process at a time prepares the configured test database.
//!
//! `cargo nextest`, and two `cargo test` side by side, start several processes
//! that all find the database missing or behind. They take turns on a lock its
//! holder's end releases, however it ends: on `PostgreSQL` an advisory lock on
//! the server's `postgres` database, on `SQLite` a lock on a file in the
//! temporary folder.

use std::{
    fs::{File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    time::{Duration, Instant},
};

/// How long to wait for the other processes. Then the preparation goes on
/// beside theirs.
const PATIENCE: Duration = Duration::from_mins(10);
const POLL: Duration = Duration::from_millis(20);

/// The turn to prepare a database, until it is dropped.
pub enum Turn {
    #[cfg(feature = "postgres")]
    Postgres(#[allow(dead_code, reason = "held, not read")] Box<sqlx::PgConnection>),
    File(#[allow(dead_code, reason = "held, not read")] File),
    /// There is nothing to lock on: no server to ask, or a file system without
    /// locks.
    None,
}

/// Whether to keep the others out or only whoever prepares.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Prepare,
    Copy,
}

impl Turn {
    /// The turn to prepare the `PostgreSQL` database at `uri`.
    #[cfg(feature = "postgres")]
    pub async fn on_server(uri: &str) -> Self {
        match server(uri).await {
            Ok(Some(connection)) => Self::Postgres(Box::new(connection)),
            Ok(None) => Self::None,
            Err(error) => {
                tracing::debug!(%error, "the test database is prepared without a lock");
                Self::None
            }
        }
    }

    /// The turn to prepare, or to copy, the `SQLite` database `path`.
    pub async fn on_file(path: &Path, kind: Kind) -> Self {
        let mut name = DefaultHasher::new();
        std::path::absolute(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .hash(&mut name);
        let lock = std::env::temp_dir().join(format!("loco_prepare_{:016x}.lock", name.finish()));
        let opened = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock);
        let Ok(file) = opened else {
            return Self::None;
        };
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            let locked = match kind {
                Kind::Prepare => file.try_lock(),
                Kind::Copy => file.try_lock_shared(),
            };
            match locked {
                Ok(()) => return Self::File(file),
                Err(TryLockError::WouldBlock) => tokio::time::sleep(POLL).await,
                Err(TryLockError::Error(_)) => return Self::None,
            }
        }
        Self::None
    }
}

/// A connection that holds the lock named after the database of `uri`.
#[cfg(feature = "postgres")]
async fn server(uri: &str) -> crate::Result<Option<sqlx::PgConnection>> {
    use sqlx::Connection as _;

    let name = crate::db::extract_db_name(uri)?;
    let mut root =
        url::Url::parse(uri).map_err(|error| crate::Error::string(&error.to_string()))?;
    // Advisory locks belong to a database, and the one to prepare may not exist.
    root.set_path("/postgres");
    let mut connection = sqlx::PgConnection::connect(root.as_str()).await?;
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        let taken: bool =
            sqlx::query_scalar("select pg_try_advisory_lock(hashtextextended($1, 0))")
                .bind(format!("loco test database {name}"))
                .fetch_one(&mut connection)
                .await?;
        if taken {
            return Ok(Some(connection));
        }
        tokio::time::sleep(POLL).await;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn waits(turn: impl Future<Output = Turn>) -> bool {
        tokio::time::timeout(Duration::from_millis(200), turn)
            .await
            .is_err()
    }

    #[tokio::test]
    async fn a_file_is_prepared_by_one_and_copied_by_many() {
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let path = folder.root.join("test.sqlite");
        let copying = Turn::on_file(&path, Kind::Copy).await;
        assert!(matches!(copying, Turn::File(_)));
        assert!(!waits(Turn::on_file(&path, Kind::Copy)).await);
        assert!(waits(Turn::on_file(&path, Kind::Prepare)).await);
        drop(copying);

        let preparing = Turn::on_file(&path, Kind::Prepare).await;
        assert!(matches!(preparing, Turn::File(_)));
        assert!(waits(Turn::on_file(&path, Kind::Prepare)).await);
        assert!(waits(Turn::on_file(&path, Kind::Copy)).await);
        assert!(
            !waits(Turn::on_file(
                &folder.root.join("other.sqlite"),
                Kind::Prepare
            ))
            .await
        );
        drop(preparing);
        assert!(!waits(Turn::on_file(&path, Kind::Prepare)).await);
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn a_server_database_is_prepared_by_one() {
        let (uri, _container) = crate::tests_cfg::postgres::setup_postgres_database().await;
        let missing = format!("{uri}_missing");
        let preparing = Turn::on_server(&missing).await;
        assert!(matches!(preparing, Turn::Postgres(_)));
        assert!(waits(Turn::on_server(&missing)).await);
        assert!(!waits(Turn::on_server(&uri)).await);
        drop(preparing);
        assert!(!waits(Turn::on_server(&missing)).await);
    }
}
