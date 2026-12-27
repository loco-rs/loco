#[cfg(feature = "postgres")]
use crate::hash;
use crate::{db, Error, Result};
#[cfg(feature = "postgres")]
use sqlx::AssertSqlSafe;
#[cfg(all(feature = "postgres", not(loco_db)))]
use sqlx::{Pool, Postgres};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
#[cfg(feature = "postgres")]
use url::Url;

#[cfg(all(loco_db, feature = "postgres"))]
pub(crate) mod as_prepared;
#[cfg(loco_db)]
pub(crate) mod prepare;
mod stale;

pub(crate) use stale::remove_stale;

/// Initializes a test database connection.
///
/// # Errors
/// Returns an error if could not create a new test db.
pub fn init_test_db_creation(conn_str: &str) -> Result<Box<dyn TestSupport>> {
    #[cfg(feature = "postgres")]
    if is_postgres(conn_str) {
        return PostgresTest::new(conn_str).map(|test| Box::new(test) as Box<dyn TestSupport>);
    }
    if conn_str.starts_with("sqlite://") {
        SqliteTest::new(conn_str).map(|test| Box::new(test) as Box<dyn TestSupport>)
    } else {
        Ok(Box::new(Any::new(conn_str)))
    }
}

#[cfg(feature = "postgres")]
fn is_postgres(uri: &str) -> bool {
    uri.starts_with("postgres://") || uri.starts_with("postgresql://")
}

pub trait TestSupport: Send + Sync {
    /// Initializes the database.
    fn init_db<'a>(&'a self) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
    /// Returns the connection string.
    fn get_connection_str(&self) -> &str;
    /// Cleans up the database.
    fn cleanup_db(&self);
}

#[cfg(feature = "postgres")]
pub struct PostgresTest {
    root_connection_string: String,
    connection_string: String,
    schema_name: String,
}

#[cfg(feature = "postgres")]
impl PostgresTest {
    /// Creates a new `PostgreSQL` test database.
    ///
    /// # Errors
    /// Returns an error if could not create DB schema.
    pub fn new(conn_str: &str) -> Result<Self> {
        // Validate that a db name is present in the connection string, matching
        // prior behavior. The name itself is not used for string replacement
        // below (see the `Url`-based rewrite), only the connection string's
        // parsed `path` is.
        let _db_name = db::extract_db_name(conn_str)?;

        let current_timestamp = chrono::Utc::now().timestamp();
        let test_schema_name: String = hash::random_string(10).to_lowercase();
        let run = stale::run_name();
        let test_schema_name = format!("_loco_test_{run}_{test_schema_name}_{current_timestamp}");

        // Rewrite only the URI path (the db name) via `url::Url`, rather than a
        // naive whole-string `.replace(db_name, ..)`, which would corrupt the
        // URI whenever the db name is also a substring of the host or
        // credentials (e.g. db "loco" with user/host containing "loco").
        let mut root_url = Url::parse(conn_str).map_err(|err| {
            Error::string(&format!(
                "could not parse Postgres connection string: {err}"
            ))
        })?;
        root_url.set_path("/postgres");

        let mut test_url = Url::parse(conn_str).map_err(|err| {
            Error::string(&format!(
                "could not parse Postgres connection string: {err}"
            ))
        })?;
        test_url.set_path(&format!("/{test_schema_name}"));

        Ok(Self {
            root_connection_string: root_url.to_string(),
            connection_string: test_url.to_string(),
            schema_name: test_schema_name,
        })
    }
}

#[cfg(feature = "postgres")]
impl TestSupport for PostgresTest {
    fn get_connection_str(&self) -> &str {
        &self.connection_string
    }

    fn init_db<'a>(&'a self) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            #[cfg(loco_db)]
            {
                stale::mark_run(&self.root_connection_string)
                    .await
                    .expect("mark the test run as in progress");
                loco_orm::Db::create_database(&self.connection_string, None)
                    .await
                    .expect("create DB schema");
            }
            #[cfg(not(loco_db))]
            {
                let pool = Pool::<Postgres>::connect(&self.root_connection_string)
                    .await
                    .expect("db connection should success");
                let query = format!("CREATE DATABASE {};", self.schema_name);

                sqlx::query(AssertSqlSafe(query))
                    .execute(&pool)
                    .await
                    .expect("create DB schema");
            }
        })
    }

    fn cleanup_db(&self) {
        let root = self.root_connection_string.clone();
        let name = self.schema_name.clone();

        // Run the drop on a dedicated OS thread with its own runtime (not
        // `tokio::task::spawn_blocking`, which schedules onto the ambient
        // runtime and cannot be awaited from a sync/Drop context) and `.join()`
        // it so cleanup fully completes before `cleanup_db` returns. This is
        // safe to call from `Drop::drop` since nothing here is `.await`ed on
        // the caller's runtime.
        let dropped = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(sqlx::Error::Io)?
                .block_on(drop_database(&root, &name))
        })
        .join();
        // The test is over and passed or failed on its own: a database that is
        // still in use is not its fault. The next run removes it.
        let error = match dropped {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(_) => "the cleanup thread panicked".to_string(),
        };
        tracing::warn!(
            error,
            database = self.schema_name,
            "test database not dropped: the next test run removes it"
        );
    }
}

/// How long [`drop_database`] goes on trying. The server itself waits 5 seconds
/// for the sessions of a database, so one that stays in use costs about that.
#[cfg(feature = "postgres")]
const DROP_PATIENCE: std::time::Duration = std::time::Duration::from_secs(3);

/// Drop the database `name` on the server of `root`, with whatever is connected
/// to it. A database in use is tried again a few times.
#[cfg(feature = "postgres")]
async fn drop_database(root: &str, name: &str) -> sqlx::Result<()> {
    use sqlx::Connection as _;

    let mut server = sqlx::PgConnection::connect(root).await?;
    let started = std::time::Instant::now();
    let dropped = loop {
        let Err(error) = try_drop_database(&mut server, name).await else {
            break Ok(());
        };
        // `insufficient_privilege`, `object_in_use`
        let in_use = error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .is_some_and(|code| matches!(&*code, "42501" | "55006"));
        if !in_use || started.elapsed() > DROP_PATIENCE {
            break Err(error);
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    server.close().await.ok();
    dropped
}

#[cfg(feature = "postgres")]
async fn try_drop_database(server: &mut sqlx::PgConnection, name: &str) -> sqlx::Result<()> {
    // `WITH (FORCE)`: the booted app's pool may still hold connections while
    // the wrapper is dropped.
    let forced = format!("drop database if exists \"{name}\" with (force)");
    let Err(error) = sqlx::query(AssertSqlSafe(forced))
        .execute(&mut *server)
        .await
    else {
        return Ok(());
    };
    let refused = error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| code == "42501");
    if !refused {
        return Err(error);
    }
    // `FORCE` refuses as a whole when one of the sessions is not ours to end,
    // and an autovacuum worker is a superuser's. The plain drop sends such
    // workers away itself, so only our own sessions are ended here.
    sqlx::query(
        "select pg_terminate_backend(pid) from pg_stat_activity \
         where datname = $1 and usename = current_user and pid <> pg_backend_pid()",
    )
    .bind(name)
    .execute(&mut *server)
    .await?;
    sqlx::query(AssertSqlSafe(format!("drop database if exists \"{name}\"")))
        .execute(&mut *server)
        .await?;
    Ok(())
}

pub struct SqliteTest {
    connection_string: String,
    db_folder: PathBuf,
    _lock: std::fs::File, // Says that the test runs
}

impl SqliteTest {
    /// Prepare new `SQLite` connection string.
    ///
    /// # Errors
    /// Returns an error if could not prepare the connection string
    pub fn new(conn_str: &str) -> Result<Self> {
        db::extract_db_name(conn_str)?;

        let (db_folder, lock) = stale::folder().map_err(|err| {
            Error::string(&format!(
                "could not create test database directory. err: {err}"
            ))
        })?;

        // Swap the whole path (not just the file name, which may also appear in
        // a directory of an absolute path) and keep the query (`?mode=rwc`).
        let query = conn_str.find('?').map_or("", |at| &conn_str[at..]);
        Ok(Self {
            connection_string: format!(
                "sqlite://{}{query}",
                db_folder.join("test.sqlite").display()
            ),
            db_folder,
            _lock: lock,
        })
    }
}

impl TestSupport for SqliteTest {
    fn get_connection_str(&self) -> &str {
        &self.connection_string
    }
    fn init_db<'a>(&'a self) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {})
    }

    fn cleanup_db(&self) {
        // Windows refuses to delete a file that is open, and `SQLite` closes
        // its own on another thread shortly after the app is dropped. What is
        // still open by the end stays in the temp folder: a test must not fail
        // over it.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.db_folder).is_ok() || !self.db_folder.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        tracing::debug!(folder = %self.db_folder.display(), "test database not deleted");
    }
}

pub struct Any {
    connection_string: String,
}
impl Any {
    #[must_use]
    pub fn new(conn_str: &str) -> Self {
        Self {
            connection_string: conn_str.to_string(),
        }
    }
}

impl TestSupport for Any {
    fn get_connection_str(&self) -> &str {
        &self.connection_string
    }
    fn init_db<'a>(&'a self) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {})
    }

    fn cleanup_db(&self) {}
}

#[cfg(test)]
mod tests {

    use super::*;
    #[cfg(feature = "postgres")]
    use sqlx::{Pool, Postgres, Row};

    #[cfg(feature = "postgres")]
    async fn schema_exists(pool: &sqlx::PgPool, schema_name: &str) -> bool {
        let row =
            sqlx::query("SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_database  WHERE datname = $1)")
                .bind(schema_name)
                .fetch_one(pool)
                .await
                .expect("check if table exists");

        println!("schema_name: {row:#?}");
        row.get(0)
    }

    #[tokio::test]
    async fn sqlite_test_support() {
        let conn = "sqlite://test.sqlite?mode=rwc";
        let sqlite = SqliteTest::new(conn).expect("create Sqlite test support");

        sqlite.init_db().await;

        assert!(sqlite.db_folder.exists());
        sqlite.cleanup_db();
        assert!(!sqlite.db_folder.exists());
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_test_support() {
        let (conn, _container) = crate::tests_cfg::postgres::setup_postgres_database().await;
        let pg: PostgresTest = PostgresTest::new(&conn).expect("create Postgres test support");

        pg.init_db().await;

        let pool = Pool::<Postgres>::connect(&conn)
            .await
            .expect("db connection should success");

        assert!(schema_exists(&pool, &pg.schema_name).await);

        pg.cleanup_db();

        // `cleanup_db` joins its cleanup thread before returning, so the drop
        // is guaranteed complete here with no sleep needed.
        assert!(!schema_exists(&pool, &pg.schema_name).await);
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_test_new_does_not_corrupt_host_or_user_when_db_name_is_substring() {
        // The db name "loco" is also a substring of the user ("loco") and the
        // host ("loco-db.host"). A naive `conn_str.replace(db_name, ..)` would
        // corrupt those occurrences too. Assert only the path changes.
        let conn_str = "postgres://loco:pass@loco-db.host:5432/loco";

        let pg = PostgresTest::new(conn_str).expect("create Postgres test support");

        let root =
            Url::parse(&pg.root_connection_string).expect("root connection string is a valid URL");
        assert_eq!(root.path(), "/postgres");
        assert_eq!(root.username(), "loco");
        assert_eq!(root.password(), Some("pass"));
        assert_eq!(root.host_str(), Some("loco-db.host"));
        assert_eq!(root.port(), Some(5432));

        let test_conn =
            Url::parse(&pg.connection_string).expect("test connection string is a valid URL");
        assert_eq!(test_conn.path(), format!("/{}", pg.schema_name));
        assert_eq!(test_conn.username(), "loco");
        assert_eq!(test_conn.password(), Some("pass"));
        assert_eq!(test_conn.host_str(), Some("loco-db.host"));
        assert_eq!(test_conn.port(), Some(5432));
    }

    /// A server login that may create databases and is not a superuser: the
    /// connection string of `conn` as that role.
    #[cfg(feature = "postgres")]
    async fn plain_role(server: &sqlx::PgPool, conn: &str) -> (String, String) {
        let role = format!("loco_plain_{}", hash::random_string(8).to_lowercase());
        sqlx::query(AssertSqlSafe(format!(
            "create role {role} login createdb nosuperuser password 'plain'"
        )))
        .execute(server)
        .await
        .expect("create the role");
        let mut url = Url::parse(conn).expect("the connection string is a URL");
        url.set_username(&role).expect("set the user");
        url.set_password(Some("plain")).expect("set the password");
        (role, url.to_string())
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn a_test_database_in_use_by_a_superuser_does_not_fail_the_test() {
        use sqlx::Connection as _;

        let (conn, _container) = crate::tests_cfg::postgres::setup_postgres_database().await;
        let server = Pool::<Postgres>::connect(&conn).await.expect("connect");
        let (role, plain) = plain_role(&server, &conn).await;
        let of_superuser = |name: &str| {
            let mut url = Url::parse(&conn).expect("the connection string is a URL");
            url.set_path(&format!("/{name}"));
            url.to_string()
        };

        // Gone shortly after, as an autovacuum worker is: the drop is tried again.
        let pg = PostgresTest::new(&plain).expect("create Postgres test support");
        pg.init_db().await;
        let mut other = sqlx::PgConnection::connect(&of_superuser(&pg.schema_name))
            .await
            .expect("connect as a superuser");
        let (closed, is_closed) = std::sync::mpsc::channel();
        let leaves = std::thread::spawn({
            let handle = tokio::runtime::Handle::current();
            move || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                handle.spawn(async move {
                    sqlx::query("select 1").execute(&mut other).await.ok();
                    other.close().await.ok();
                    closed.send(()).ok();
                });
            }
        });
        // Off the runtime, which has to close the other connection meanwhile.
        let pg = tokio::task::spawn_blocking(move || {
            pg.cleanup_db();
            pg
        })
        .await
        .expect("the cleanup does not panic");
        leaves.join().expect("the other session's thread");
        is_closed.recv().expect("the other session is closed");
        assert!(!schema_exists(&server, &pg.schema_name).await);

        // There to stay: the database is left to the next run.
        let pg = PostgresTest::new(&plain).expect("create Postgres test support");
        pg.init_db().await;
        let other = sqlx::PgConnection::connect(&of_superuser(&pg.schema_name))
            .await
            .expect("connect as a superuser");
        let pg = tokio::task::spawn_blocking(move || {
            pg.cleanup_db();
            pg
        })
        .await
        .expect("the cleanup does not panic");
        assert!(schema_exists(&server, &pg.schema_name).await);
        other.close().await.ok();
        drop_database(&pg.root_connection_string, &pg.schema_name)
            .await
            .expect("drop the database once nobody uses it");
        sqlx::query(AssertSqlSafe(format!("drop owned by {role}")))
            .execute(&server)
            .await
            .ok();
        sqlx::query(AssertSqlSafe(format!("drop role if exists {role}")))
            .execute(&server)
            .await
            .ok();
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn a_server_that_is_gone_does_not_fail_the_test() {
        let pg = PostgresTest::new("postgres://loco:loco@127.0.0.1:1/loco")
            .expect("create Postgres test support");
        pg.cleanup_db();
    }
}
