//! # Database Cache Driver
//!
//! A cache that lives in the application's own database (the `Solid Cache`
//! idea from Rails 8): no Redis, no extra service, and the cache survives a
//! restart. Works with Postgres and `SQLite`.
//!
//! Entries are rows of the `loco_cache` table, which the driver creates on
//! first use (`CREATE TABLE IF NOT EXISTS`, like the SQL job queues do). A row
//! past its `expires_at` counts as missing, and every `sweep_every` writes the
//! driver deletes a batch of expired rows.
//!
//! Every operation runs on a connection of its own, in autocommit: a cache
//! write never commits or rolls back with the app's transaction block, and a
//! failed cache statement never aborts it. Inside a block on the same database
//! that takes a second connection; where one cannot work (a one-connection
//! pool, or a write to `SQLite`, whose write lock the block holds) the call
//! fails at once and says so.
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use async_trait::async_trait;
use loco_orm::{raw, Connection, Db, Dialect};

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};
use crate::clock::Clock;
use crate::config::DatabaseCacheConfig;
use crate::db::own::{self, Access};

/// Name of the table holding the cache entries.
pub const TABLE: &str = "loco_cache";

/// Creates a new instance of the database cache driver on top of `db`.
#[must_use]
pub fn new(config: &DatabaseCacheConfig, db: &Db) -> crate::cache::Cache {
    crate::cache::Cache::new(Box::new(Database::new(
        db.clone(),
        config.sweep_every,
        config.sweep_batch,
    )))
}

/// Represents the database cache driver.
#[derive(Debug)]
pub struct Database {
    db: Db,
    ready: AtomicBool,
    writes: AtomicU64,
    sweep_every: u64,
    sweep_batch: u64,
    /// Where expiry reads the time; the app's clock when built at boot.
    clock: Clock,
}

/// One bound value of a cache statement.
enum Arg {
    Text(String),
    Bytes(Vec<u8>),
    Int(i64),
    OptInt(Option<i64>),
}

impl Arg {
    fn exec(self, stmt: raw::RawExecute) -> raw::RawExecute {
        match self {
            Self::Text(v) => stmt.bind(v),
            Self::Bytes(v) => stmt.bind(v),
            Self::Int(v) | Self::OptInt(Some(v)) => stmt.bind(v),
            Self::OptInt(None) => stmt.bind_null::<i64>(),
        }
    }

    fn query<T: raw::FromRow>(self, stmt: raw::RawQuery<T>) -> raw::RawQuery<T> {
        match self {
            Self::Text(v) => stmt.bind(v),
            Self::Bytes(v) => stmt.bind(v),
            Self::Int(v) | Self::OptInt(Some(v)) => stmt.bind(v),
            Self::OptInt(None) => stmt.bind_null::<i64>(),
        }
    }
}

impl Database {
    /// Constructs the driver. `sweep_every` is the number of writes between
    /// sweeps of expired rows (`0` never sweeps); each sweep deletes at most
    /// `sweep_batch` rows.
    #[must_use]
    pub fn new(db: Db, sweep_every: u64, sweep_batch: u64) -> Self {
        Self {
            db,
            ready: AtomicBool::new(false),
            writes: AtomicU64::new(0),
            sweep_every,
            sweep_batch,
            clock: Clock::system(),
        }
    }

    /// Reads expiry off `clock` instead of the system clock. Pass
    /// `ctx.clock` when building this driver yourself, so entries expire
    /// when a test travels it (the cache Loco builds from config already
    /// does).
    #[must_use]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// Unix milliseconds on the driver's clock.
    fn now_ms(&self) -> i64 {
        self.clock.now().timestamp_millis()
    }

    fn is_postgres(&self) -> bool {
        self.db.dialect() == Dialect::Postgres
    }

    /// A connection of the cache's own for one operation, with the table
    /// in place. Until the table is known to exist, every operation counts
    /// as a write: it may have to create it.
    async fn connection(&self, access: Access) -> CacheResult<Connection> {
        let access = if self.ready.load(Ordering::Acquire) {
            access
        } else {
            Access::Write
        };
        let conn = own::connection(&self.db, "the database cache", access).await?;
        self.ensure_table(&conn).await?;
        Ok(conn)
    }

    /// Runs SQL written with `?` placeholders (numbered for Postgres).
    async fn exec(&self, conn: &Connection, sql: &str, args: Vec<Arg>) -> CacheResult<u64> {
        let stmt = args
            .into_iter()
            .fold(raw::execute(sql).portable(), |stmt, arg| arg.exec(stmt));
        self.failed_if_err(stmt.run().on(conn).await)
            .map_err(Into::into)
    }

    /// Fetches the `value` column of the first row, if any.
    async fn fetch_value(
        &self,
        conn: &Connection,
        sql: &str,
        args: Vec<Arg>,
    ) -> loco_orm::Result<Option<Vec<u8>>> {
        let stmt = args
            .into_iter()
            .fold(raw::query::<(Vec<u8>,)>(sql).portable(), |stmt, arg| {
                arg.query(stmt)
            });
        self.failed_if_err(stmt.first().on(conn).await)
            .map(|row| row.map(|(value,)| value))
    }

    /// Passes `result` through. On an error the table is no longer taken
    /// for granted: the next call runs the idempotent `CREATE` again, so a
    /// table dropped behind the driver's back (a reset while the app runs)
    /// costs one failed call, not every call until a restart.
    fn failed_if_err<T>(&self, result: loco_orm::Result<T>) -> loco_orm::Result<T> {
        if result.is_err() {
            self.ready.store(false, Ordering::Release);
        }
        result
    }

    /// Creates the table if it is not there. Boot calls it once the database
    /// has converged (`crate::cache::converge`, after a `dangerously_recreate`
    /// reset has dropped every table); here it is the fallback for a driver
    /// built by hand and for a table dropped later. It runs again only after a
    /// failed call; the statements are idempotent, so a race between two
    /// first calls is harmless.
    ///
    /// `conn` is the cache's own connection in autocommit, never the app's
    /// transaction, so once both statements return the table is committed
    /// and `ready` cannot outlive it.
    async fn ensure_table(&self, conn: &Connection) -> CacheResult<()> {
        if self.ready.load(Ordering::Acquire) {
            return Ok(());
        }
        let blob = if self.is_postgres() { "BYTEA" } else { "BLOB" };
        raw::execute(&format!(
            "CREATE TABLE IF NOT EXISTS {TABLE} (\"key\" TEXT PRIMARY KEY NOT NULL, \
             value {blob} NOT NULL, expires_at BIGINT, created_at BIGINT NOT NULL)"
        ))
        .run()
        .on(conn)
        .await?;
        raw::execute(&format!(
            "CREATE INDEX IF NOT EXISTS idx_{TABLE}_expires_at ON {TABLE} (expires_at)"
        ))
        .run()
        .on(conn)
        .await?;
        self.ready.store(true, Ordering::Release);
        Ok(())
    }

    async fn put(&self, key: &str, value: &str, expires_at: Option<i64>) -> CacheResult<()> {
        let conn = self.connection(Access::Write).await?;
        self.exec(
            &conn,
            &format!(
                "INSERT INTO {TABLE} (\"key\", value, expires_at, created_at) VALUES (?, ?, ?, ?) \
                 ON CONFLICT (\"key\") DO UPDATE SET value = excluded.value, \
                 expires_at = excluded.expires_at, created_at = excluded.created_at"
            ),
            vec![
                Arg::Text(key.to_string()),
                Arg::Bytes(value.as_bytes().to_vec()),
                Arg::OptInt(expires_at),
                Arg::Int(self.now_ms()),
            ],
        )
        .await?;
        self.sweep_if_due(&conn).await;
        Ok(())
    }
    /// Sweeps when this write makes it due. The write that triggered it has
    /// already been committed, so a failed sweep is logged, never returned:
    /// reporting an error for a write that took effect would invite a retry
    /// (a double increment, a lock that is already held).
    async fn sweep_if_due(&self, conn: &Connection) {
        if self.sweep_every == 0 {
            return;
        }
        let writes = self.writes.fetch_add(1, Ordering::Relaxed) + 1;
        if writes.is_multiple_of(self.sweep_every)
            && let Err(err) = self.sweep_on(conn).await
        {
            tracing::warn!(error = %err, "cache sweep of expired rows failed");
        }
    }

    /// Deletes up to `sweep_batch` expired rows and returns how many went.
    ///
    /// # Errors
    ///
    /// Returns a [`CacheError`] when the database fails.
    pub async fn sweep(&self) -> CacheResult<u64> {
        let conn = self.connection(Access::Write).await?;
        self.sweep_on(&conn).await
    }

    async fn sweep_on(&self, conn: &Connection) -> CacheResult<u64> {
        let limit = i64::try_from(self.sweep_batch).unwrap_or(i64::MAX);
        self.exec(
            conn,
            &format!(
                "DELETE FROM {TABLE} WHERE \"key\" IN (SELECT \"key\" FROM {TABLE} \
                 WHERE expires_at IS NOT NULL AND expires_at <= ? LIMIT ?)"
            ),
            vec![Arg::Int(self.now_ms()), Arg::Int(limit)],
        )
        .await
    }
}

#[async_trait]
impl CacheDriver for Database {
    async fn ping(&self) -> CacheResult<()> {
        // On the connection already held: `Db::ping` would take a second
        // one, which a one-connection pool does not have.
        let conn = self.connection(Access::Read).await?;
        raw::query::<(i64,)>("SELECT 1").one().on(&conn).await?;
        Ok(())
    }

    async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        Ok(self.get(key).await?.is_some())
    }

    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        let conn = self.connection(Access::Read).await?;
        let value = self
            .fetch_value(
                &conn,
                &format!(
                    "SELECT value FROM {TABLE} WHERE \"key\" = ? \
                     AND (expires_at IS NULL OR expires_at > ?)"
                ),
                vec![Arg::Text(key.to_string()), Arg::Int(self.now_ms())],
            )
            .await?;
        value
            .map(|value| {
                String::from_utf8(value).map_err(|e| CacheError::Deserialization(e.to_string()))
            })
            .transpose()
    }

    async fn insert(&self, key: &str, value: &str) -> CacheResult<()> {
        self.put(key, value, None).await
    }

    async fn insert_with_expiry(
        &self,
        key: &str,
        value: &str,
        duration: Duration,
    ) -> CacheResult<()> {
        let ttl = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
        self.put(key, value, Some(self.now_ms().saturating_add(ttl)))
            .await
    }

    async fn remove(&self, key: &str) -> CacheResult<()> {
        let conn = self.connection(Access::Write).await?;
        self.exec(
            &conn,
            &format!("DELETE FROM {TABLE} WHERE \"key\" = ?"),
            vec![Arg::Text(key.to_string())],
        )
        .await?;
        Ok(())
    }

    async fn clear(&self) -> CacheResult<()> {
        let conn = self.connection(Access::Write).await?;
        self.exec(&conn, &format!("DELETE FROM {TABLE}"), vec![])
            .await?;
        Ok(())
    }

    /// Atomic: one `INSERT ... ON CONFLICT ("key") DO UPDATE ... RETURNING`
    /// statement. The database serializes it against every other writer of
    /// the row (Postgres row lock, `SQLite` single writer), in this process
    /// or any other that shares the database.
    ///
    /// - No row: the insert stores `delta` with the TTL.
    /// - Expired row (`expires_at <= now`, where now is the driver's clock
    ///   and travels into the statement as `excluded.created_at`): reset to
    ///   `delta` with the TTL, as if it were missing.
    /// - Live row: `value + delta`, and the expiry is left alone.
    ///
    /// The `WHERE` of the update refuses a live value that is not an integer
    /// (and, on `SQLite`, a sum that overflows), so the statement then
    /// returns no row; that is reported as `NotAnInteger`. Postgres raises
    /// on a `bigint` overflow instead, which maps to the same error.
    async fn increment(
        &self,
        key: &str,
        delta: i64,
        ttl_on_create: Option<Duration>,
    ) -> CacheResult<i64> {
        let conn = self.connection(Access::Write).await?;
        let now = self.now_ms();
        let expires_at = ttl_on_create.map(|ttl| now.saturating_add(millis(ttl)));
        let expired = format!(
            "({TABLE}.expires_at IS NOT NULL AND {TABLE}.expires_at <= excluded.created_at)"
        );
        let mut values = vec![
            Arg::Text(key.to_string()),
            Arg::Bytes(delta.to_string().into_bytes()),
            Arg::OptInt(expires_at),
            Arg::Int(now),
            Arg::Int(delta),
        ];
        let (sum, is_integer) = if self.is_postgres() {
            // `{0,1}` and not `?`: a portable statement turns every `?`
            // into a placeholder.
            (
                format!(
                    "convert_to((convert_from({TABLE}.value, 'UTF8')::bigint + ?)::text, 'UTF8')"
                ),
                format!("convert_from({TABLE}.value, 'UTF8') ~ '^-{{0,1}}[0-9]+$'"),
            )
        } else {
            // `SQLite` casts any text to an integer (`'abc'` is 0) and turns
            // an overflowing sum into a float, so both are checked: the text
            // must survive the round trip, and the sum must stay an integer.
            values.push(Arg::Int(delta));
            let int = format!("CAST(CAST({TABLE}.value AS TEXT) AS INTEGER)");
            (
                format!("CAST(CAST({int} + ? AS TEXT) AS BLOB)"),
                format!(
                    "(CAST({int} AS TEXT) = CAST({TABLE}.value AS TEXT) \
                     AND typeof({int} + ?) = 'integer')"
                ),
            )
        };
        let row = self
            .fetch_value(
                &conn,
                &format!(
                    "INSERT INTO {TABLE} (\"key\", value, expires_at, created_at) \
                 VALUES (?, ?, ?, ?) ON CONFLICT (\"key\") DO UPDATE SET \
                 value = CASE WHEN {expired} THEN excluded.value ELSE {sum} END, \
                 expires_at = CASE WHEN {expired} THEN excluded.expires_at \
                 ELSE {TABLE}.expires_at END, \
                 created_at = CASE WHEN {expired} THEN excluded.created_at \
                 ELSE {TABLE}.created_at END \
                 WHERE {expired} OR {is_integer} RETURNING value"
                ),
                values,
            )
            .await
            .map_err(|err| {
                // Postgres: `bigint out of range` (22003), a value past 19 digits
                // (22P02), or a value that is not UTF-8 text (22021).
                let message = err.to_string();
                let code = match &err {
                    loco_orm::Error::Database(e) => e.code.as_deref(),
                    _ => None,
                };
                if matches!(err, loco_orm::Error::ValueOutOfRange { .. })
                    || matches!(code, Some("22021" | "22003" | "22P02"))
                    || message.contains("out of range")
                    || message.contains("invalid input syntax")
                {
                    CacheError::NotAnInteger(key.to_string())
                } else {
                    CacheError::Database(err)
                }
            })?;
        let value = row
            .and_then(|value| String::from_utf8(value).ok())
            .and_then(|text| text.parse::<i64>().ok())
            .ok_or_else(|| CacheError::NotAnInteger(key.to_string()))?;
        self.sweep_if_due(&conn).await;
        Ok(value)
    }

    /// Atomic: one `INSERT ... ON CONFLICT ("key") DO UPDATE ... WHERE`
    /// statement. The insert wins when no row is there; the update replaces
    /// the row only when the lock in it has expired on the driver's clock.
    /// A live lock makes the `WHERE` false, nothing is written, and
    /// `rows_affected` is 0. The primary key plus the row lock (Postgres) or
    /// the single writer (`SQLite`) make this exclusive across every process
    /// that shares the database.
    async fn try_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let conn = self.connection(Access::Write).await?;
        let now = self.now_ms();
        let acquired = self
            .exec(
                &conn,
                &format!(
                    "INSERT INTO {TABLE} (\"key\", value, expires_at, created_at) \
                     VALUES (?, ?, ?, ?) ON CONFLICT (\"key\") DO UPDATE SET \
                     value = excluded.value, expires_at = excluded.expires_at, \
                     created_at = excluded.created_at \
                     WHERE {TABLE}.expires_at IS NOT NULL AND {TABLE}.expires_at <= ?"
                ),
                vec![
                    Arg::Text(key.to_string()),
                    Arg::Bytes(token.as_bytes().to_vec()),
                    Arg::Int(now.saturating_add(millis(ttl))),
                    Arg::Int(now),
                    Arg::Int(now),
                ],
            )
            .await?
            == 1;
        self.sweep_if_due(&conn).await;
        Ok(acquired)
    }

    /// Compare-and-expire in one `UPDATE`: the row changes only while it
    /// still holds this token and has not expired.
    async fn extend_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let conn = self.connection(Access::Write).await?;
        let now = self.now_ms();
        Ok(self
            .exec(
                &conn,
                &format!(
                    "UPDATE {TABLE} SET expires_at = ? \
                     WHERE \"key\" = ? AND value = ? AND expires_at > ?"
                ),
                vec![
                    Arg::Int(now.saturating_add(millis(ttl))),
                    Arg::Text(key.to_string()),
                    Arg::Bytes(token.as_bytes().to_vec()),
                    Arg::Int(now),
                ],
            )
            .await?
            == 1)
    }

    /// Compare-and-delete in one `DELETE`: the row goes only while it still
    /// holds this token and has not expired, so a late release can never
    /// remove the lock of whoever took over.
    async fn unlock(&self, key: &str, token: &str) -> CacheResult<bool> {
        let conn = self.connection(Access::Write).await?;
        Ok(self
            .exec(
                &conn,
                &format!("DELETE FROM {TABLE} WHERE \"key\" = ? AND value = ? AND expires_at > ?"),
                vec![
                    Arg::Text(key.to_string()),
                    Arg::Bytes(token.as_bytes().to_vec()),
                    Arg::Int(self.now_ms()),
                ],
            )
            .await?
            == 1)
    }

    fn clock(&self) -> Option<&Clock> {
        Some(&self.clock)
    }
}

/// A TTL as whole milliseconds.
fn millis(ttl: Duration) -> i64 {
    i64::try_from(ttl.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_cfg::{config::get_sqlite_test_config, postgres::setup_postgres_database};

    async fn connect(config: &crate::config::Database) -> Db {
        crate::db::connect(config, &Clock::system()).await.unwrap()
    }

    async fn sqlite() -> (Database, tree_fs::Tree) {
        let (config, tree) = get_sqlite_test_config("cache");
        let db = connect(&config).await;
        (Database::new(db, 100, 1000), tree)
    }

    async fn count(cache: &Database) -> i64 {
        raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {TABLE}"))
            .one()
            .on(&cache.db)
            .await
            .unwrap()
            .0
    }

    /// The same behaviors the in-memory and Redis drivers are tested for.
    async fn behaves_like_a_cache(cache: &Database, clock: &Clock) {
        cache.ping().await.unwrap();

        assert!(!cache.contains_key("key").await.unwrap());
        assert_eq!(cache.get("key").await.unwrap(), None);
        cache.insert("key", "loco").await.unwrap();
        assert!(cache.contains_key("key").await.unwrap());
        assert_eq!(cache.get("key").await.unwrap().as_deref(), Some("loco"));
        cache.insert("key", "again").await.unwrap();
        assert_eq!(cache.get("key").await.unwrap().as_deref(), Some("again"));
        cache.insert("uni", "héllo ✓").await.unwrap();
        assert_eq!(cache.get("uni").await.unwrap().as_deref(), Some("héllo ✓"));

        cache.remove("key").await.unwrap();
        assert!(!cache.contains_key("key").await.unwrap());
        cache.remove("never-existed").await.unwrap();

        cache
            .insert_with_expiry("short", "a", Duration::from_secs(1))
            .await
            .unwrap();
        cache
            .insert_with_expiry("long", "b", Duration::from_secs(60))
            .await
            .unwrap();
        assert_eq!(cache.get("short").await.unwrap().as_deref(), Some("a"));
        clock.travel(chrono::Duration::milliseconds(1500));
        assert_eq!(cache.get("short").await.unwrap(), None);
        assert!(!cache.contains_key("short").await.unwrap());
        assert_eq!(cache.get("long").await.unwrap().as_deref(), Some("b"));
        // A plain insert over an expiring entry keeps it for good.
        cache
            .insert_with_expiry("temp", "x", Duration::from_secs(1))
            .await
            .unwrap();
        cache.insert("temp", "y").await.unwrap();
        clock.travel(chrono::Duration::milliseconds(1500));
        assert_eq!(cache.get("temp").await.unwrap().as_deref(), Some("y"));

        cache.clear().await.unwrap();
        for key in ["uni", "long", "temp"] {
            assert!(!cache.contains_key(key).await.unwrap());
        }
        assert_eq!(count(cache).await, 0);
    }

    async fn sweeps_expired_rows(db: Db) {
        // Sweep after every write, at most two rows at a time.
        let cache = Database::new(db, 1, 2);
        cache.clear().await.unwrap();
        for i in 0..5 {
            cache
                .insert_with_expiry(&format!("old{i}"), "v", Duration::ZERO)
                .await
                .unwrap();
        }
        assert!(count(&cache).await < 5, "writes sweep expired rows");
        cache.insert("keep", "v").await.unwrap();
        cache
            .insert_with_expiry("later", "v", Duration::from_secs(60))
            .await
            .unwrap();
        while cache.sweep().await.unwrap() > 0 {}
        assert_eq!(count(&cache).await, 2, "sweep leaves live rows alone");
        assert!(cache.contains_key("keep").await.unwrap());
        assert!(cache.contains_key("later").await.unwrap());
    }

    #[tokio::test]
    async fn sqlite_behaves_like_a_cache() {
        let (cache, _tree) = sqlite().await;
        let clock = Clock::system();
        clock.freeze();
        let cache = cache.with_clock(clock.clone());
        behaves_like_a_cache(&cache, &clock).await;
    }

    #[tokio::test]
    async fn sqlite_entries_expire_when_the_clock_travels() {
        let (cache, _tree) = sqlite().await;
        let clock = Clock::system();
        clock.freeze();
        let cache = cache.with_clock(clock.clone());
        cache
            .insert_with_expiry("key", "v", Duration::from_secs(10))
            .await
            .unwrap();
        clock.travel(chrono::Duration::seconds(9));
        assert_eq!(cache.get("key").await.unwrap().as_deref(), Some("v"));
        clock.travel(chrono::Duration::seconds(2));
        assert_eq!(cache.get("key").await.unwrap(), None);
        // The sweep reads the same clock.
        assert_eq!(cache.sweep().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn sqlite_sweeps_expired_rows() {
        let (cache, _tree) = sqlite().await;
        sweeps_expired_rows(cache.db.clone()).await;
    }

    #[tokio::test]
    async fn sqlite_creates_the_table_on_first_use_and_again_after_a_reset() {
        let (cache, _tree) = sqlite().await;
        cache.insert("a", "1").await.unwrap();
        raw::execute(&format!("DROP TABLE {TABLE}"))
            .run()
            .on(&cache.db)
            .await
            .unwrap();
        // A fresh driver (a restart) finds no table and makes one.
        let fresh = Database::new(cache.db.clone(), 100, 1000);
        assert_eq!(fresh.get("a").await.unwrap(), None);
        fresh.insert("a", "2").await.unwrap();
        assert_eq!(fresh.get("a").await.unwrap().as_deref(), Some("2"));
    }

    #[tokio::test]
    async fn sqlite_recreates_a_table_dropped_while_running() {
        let (cache, _tree) = sqlite().await;
        cache.insert("a", "1").await.unwrap();
        raw::execute(&format!("DROP TABLE {TABLE}"))
            .run()
            .on(&cache.db)
            .await
            .unwrap();
        // One call fails on the missing table; the same driver then makes it again.
        assert!(cache.get("a").await.is_err());
        assert_eq!(cache.get("a").await.unwrap(), None);
        cache.insert("a", "2").await.unwrap();
        assert_eq!(cache.get("a").await.unwrap().as_deref(), Some("2"));
    }

    // A task outside every scope (no request, no `Db::scope`; `Current::get`
    // errors, or resolves to a default pool outside any block) is in no
    // transaction block: the cache just runs, even on a one-connection pool.
    #[tokio::test]
    async fn a_task_with_no_scope_is_not_in_a_block() {
        let (db, _tree) = sqlite_pool("no_scope", 1).await;
        let cache = std::sync::Arc::new(Database::new(db, 1, 10));
        let task = std::sync::Arc::clone(&cache);
        tokio::spawn(async move {
            task.insert("a", "1").await.unwrap();
            task.get("a").await.unwrap()
        })
        .await
        .map(|got| assert_eq!(got.as_deref(), Some("1")))
        .unwrap();
    }

    #[tokio::test]
    async fn sqlite_cache_survives_a_restart() {
        let (config, _tree) = get_sqlite_test_config("restart");
        let first = Database::new(connect(&config).await, 100, 1000);
        first.insert("k", "v").await.unwrap();
        drop(first);
        let second = Database::new(connect(&config).await, 100, 1000);
        assert_eq!(second.get("k").await.unwrap().as_deref(), Some("v"));
    }

    #[tokio::test]
    async fn postgres_behaves_like_a_cache() {
        let (url, _container) = setup_postgres_database().await;
        let mut config = crate::tests_cfg::config::get_database_config();
        config.uri = url;
        let db = connect(&config).await;
        let clock = Clock::system();
        clock.freeze();
        let cache = Database::new(db.clone(), 100, 1000).with_clock(clock.clone());
        behaves_like_a_cache(&cache, &clock).await;
        sweeps_expired_rows(db).await;
    }

    /// A sqlite database file with a pool of `max` connections.
    async fn sqlite_pool(name: &str, max: u32) -> (Db, tree_fs::Tree) {
        let (mut config, tree) = get_sqlite_test_config(name);
        config.max_connections = max;
        (connect(&config).await, tree)
    }

    /// A Postgres database with a pool of `max` connections.
    async fn postgres_pool(max: u32) -> (Db, crate::tests_cfg::postgres::TestPostgres) {
        let (url, guard) = setup_postgres_database().await;
        let mut config = crate::tests_cfg::config::get_database_config();
        config.uri = url;
        config.max_connections = max;
        (connect(&config).await, guard)
    }

    /// The app's own table, written inside the blocks below.
    async fn app_table(db: &Db) {
        raw::execute("CREATE TABLE IF NOT EXISTS app_rows (id BIGINT NOT NULL)")
            .run()
            .on(db)
            .await
            .unwrap();
    }

    async fn app_rows(db: &Db) -> i64 {
        raw::query::<(i64,)>("SELECT COUNT(*) FROM app_rows")
            .one()
            .on(db)
            .await
            .unwrap()
            .0
    }

    /// The error a call fails fast with where a second connection cannot work.
    fn refused(err: &CacheError) -> bool {
        err.to_string()
            .contains("cannot run inside a transaction block on the same database")
    }

    /// `block` runs inside a transaction that writes an app row and then
    /// rolls back; returns what `block` returned and how long it took.
    async fn in_rolled_back_block<T: Send>(
        db: &Db,
        block: impl AsyncFnOnce() -> T + Send,
    ) -> (T, Duration) {
        let mut out = None;
        let result: Result<(), CacheError> = db
            .transaction(async |_tx| {
                raw::execute("INSERT INTO app_rows (id) VALUES (1)")
                    .run()
                    .await?;
                let started = std::time::Instant::now();
                let value = block().await;
                out = Some((value, started.elapsed()));
                Err(CacheError::Any("the app's block fails".into()))
            })
            .await;
        assert!(result.is_err());
        assert_eq!(app_rows(db).await, 0, "the app's block rolled back");
        out.unwrap()
    }

    /// A pool that can hand out a second connection: cache writes inside the
    /// app's block run on it and stay when the block rolls back, the table
    /// the first of them created stays too, and later calls keep working.
    async fn writes_in_a_rolled_back_block_persist(db: Db) {
        app_table(&db).await;
        let cache = Database::new(db.clone(), 1, 10);
        let (inserted, _) = in_rolled_back_block(&db, async || cache.insert("a", "1").await).await;
        inserted.unwrap();
        assert!(cache.ready.load(Ordering::Acquire));
        assert_eq!(cache.get("a").await.unwrap().as_deref(), Some("1"));
        cache.insert("b", "2").await.unwrap();
        assert_eq!(cache.get("b").await.unwrap().as_deref(), Some("2"));
        // A restart (a fresh driver) finds the table the block did not take with it.
        let fresh = Database::new(db.clone(), 1, 10);
        assert_eq!(fresh.get("a").await.unwrap().as_deref(), Some("1"));

        // Counters and locks are not undone by a failed request either.
        let (n, _) =
            in_rolled_back_block(&db, async || cache.increment("hits", 1, None).await).await;
        assert_eq!(n.unwrap(), 1);
        assert_eq!(cache.increment("hits", 1, None).await.unwrap(), 2);
        let ttl = Duration::from_secs(60);
        let (taken, _) =
            in_rolled_back_block(&db, async || cache.try_lock("job", "t1", ttl).await).await;
        assert!(taken.unwrap());
        assert!(!cache.try_lock("job", "t2", ttl).await.unwrap());
    }

    /// Where a second connection cannot work, a cache call inside the app's
    /// block fails at once (not after `acquire_timeout` or `busy_timeout`),
    /// leaves the block alone, and the cache works once the block is over.
    async fn refused_in_a_block_then_works(db: Db, access: Access) {
        app_table(&db).await;
        let cache = Database::new(db.clone(), 1, 10);
        if access == Access::Read {
            cache.insert("a", "1").await.unwrap();
        }
        let (got, elapsed) = in_rolled_back_block(&db, async || match access {
            Access::Read => cache.get("a").await.map(|_| ()),
            Access::Write => cache.insert("a", "1").await,
        })
        .await;
        let err = got.unwrap_err();
        assert!(refused(&err), "{err}");
        assert!(
            elapsed < Duration::from_millis(250),
            "failed fast: {elapsed:?}"
        );
        cache.insert("a", "2").await.unwrap();
        assert_eq!(cache.get("a").await.unwrap().as_deref(), Some("2"));
    }

    // The case that used to break the cache for good: the first insert ran
    // inside the app's block and joined it, the block rolled the CREATE TABLE
    // back, and every later call failed with "no such table".
    #[tokio::test]
    async fn sqlite_first_use_inside_a_rolled_back_block_keeps_the_cache_working() {
        let (db, _tree) = sqlite_pool("first_use", 1).await;
        refused_in_a_block_then_works(db, Access::Write).await;
    }

    #[tokio::test]
    async fn sqlite_writes_inside_a_block_are_refused_on_any_pool() {
        let (db, _tree) = sqlite_pool("writes", 5).await;
        refused_in_a_block_then_works(db, Access::Write).await;
    }

    #[tokio::test]
    async fn sqlite_reads_inside_a_block_need_a_second_connection() {
        let (db, _tree) = sqlite_pool("reads_one", 1).await;
        refused_in_a_block_then_works(db, Access::Read).await;

        let (db, _tree) = sqlite_pool("reads_five", 5).await;
        app_table(&db).await;
        let cache = Database::new(db.clone(), 1, 10);
        cache.insert("a", "1").await.unwrap();
        let (got, _) = in_rolled_back_block(&db, async || cache.get("a").await).await;
        assert_eq!(got.unwrap().as_deref(), Some("1"));
    }

    #[tokio::test]
    async fn postgres_writes_inside_a_rolled_back_block_persist() {
        let (db, _guard) = postgres_pool(5).await;
        writes_in_a_rolled_back_block_persist(db).await;
    }

    #[tokio::test]
    async fn postgres_one_connection_pool_refuses_inside_a_block() {
        let (db, _guard) = postgres_pool(1).await;
        refused_in_a_block_then_works(db.clone(), Access::Write).await;
        refused_in_a_block_then_works(db, Access::Read).await;
    }

    // On Postgres a failed statement aborts the transaction it runs in. The
    // cache's runs in none of the app's, so the app's block carries on.
    #[tokio::test]
    async fn postgres_failed_cache_statement_does_not_abort_the_block() {
        let (db, _guard) = postgres_pool(5).await;
        app_table(&db).await;
        let cache = Database::new(db.clone(), 1, 10);
        cache.insert("big", &i64::MAX.to_string()).await.unwrap();
        let result: Result<(), CacheError> = db
            .transaction(async |_tx| {
                let err = cache.increment("big", 1, None).await.unwrap_err();
                assert!(matches!(err, CacheError::NotAnInteger(_)), "{err}");
                raw::execute("INSERT INTO app_rows (id) VALUES (1)")
                    .run()
                    .await?;
                Ok(())
            })
            .await;
        result.unwrap();
        assert_eq!(app_rows(&db).await, 1);
    }

    mod sqlite_contract {
        use super::super::Database;
        use crate::cache::{drivers::contract, Cache};
        use crate::clock::Clock;
        use crate::tests_cfg::config::get_sqlite_test_config;

        async fn connect(config: &crate::config::Database) -> loco_orm::Db {
            crate::db::connect(config, &Clock::system()).await.unwrap()
        }

        async fn setup() -> (Cache, tree_fs::Tree) {
            let (config, tree) = get_sqlite_test_config("contract");
            let db = connect(&config).await;
            (Cache::new(Box::new(Database::new(db, 100, 1000))), tree)
        }

        contract::cache_contract!(setup());

        async fn with_clock() -> (Cache, Clock, tree_fs::Tree) {
            let (config, tree) = get_sqlite_test_config("contract_clock");
            let db = connect(&config).await;
            let clock = Clock::system();
            let driver = Database::new(db, 100, 1000).with_clock(clock.clone());
            (Cache::new(Box::new(driver)), clock, tree)
        }

        #[tokio::test]
        async fn lock_follows_the_clock() {
            let (cache, clock, _tree) = with_clock().await;
            contract::lock_follows_the_clock(&cache, &clock).await;
        }

        #[tokio::test]
        async fn get_or_refresh_follows_the_clock() {
            let (cache, clock, _tree) = with_clock().await;
            contract::get_or_refresh_follows_the_clock(&cache, &clock).await;
        }
    }

    mod postgres_contract {
        use super::super::Database;
        use crate::cache::{drivers::contract, Cache};
        use crate::clock::Clock;
        use crate::tests_cfg::postgres::{setup_postgres_database, TestPostgres};

        async fn connect() -> (loco_orm::Db, TestPostgres) {
            let (url, guard) = setup_postgres_database().await;
            let mut config = crate::tests_cfg::config::get_database_config();
            config.uri = url;
            (
                crate::db::connect(&config, &Clock::system()).await.unwrap(),
                guard,
            )
        }

        async fn setup() -> (Cache, TestPostgres) {
            let (db, guard) = connect().await;
            (Cache::new(Box::new(Database::new(db, 100, 1000))), guard)
        }

        contract::cache_contract!(setup());

        #[tokio::test]
        async fn lock_follows_the_clock() {
            let (db, _guard) = connect().await;
            let clock = Clock::system();
            let driver = Database::new(db, 100, 1000).with_clock(clock.clone());
            contract::lock_follows_the_clock(&Cache::new(Box::new(driver)), &clock).await;
        }

        #[tokio::test]
        async fn get_or_refresh_follows_the_clock() {
            let (db, _guard) = connect().await;
            let clock = Clock::system();
            let driver = Database::new(db, 100, 1000).with_clock(clock.clone());
            contract::get_or_refresh_follows_the_clock(&Cache::new(Box::new(driver)), &clock).await;
        }
    }
}
