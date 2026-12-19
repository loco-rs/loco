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
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use async_trait::async_trait;
use loco_orm::{raw, Db, Dialect};

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};
use crate::clock::Clock;
use crate::config::DatabaseCacheConfig;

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

    /// Runs SQL written with `?` placeholders (numbered for Postgres).
    async fn exec(&self, sql: &str, args: Vec<Arg>) -> CacheResult<u64> {
        self.ensure_table().await?;
        let stmt = args
            .into_iter()
            .fold(raw::execute(sql).portable(), |stmt, arg| arg.exec(stmt));
        Ok(stmt.run().on(&self.db).await?)
    }

    /// Fetches the `value` column of the first row, if any.
    async fn fetch_value(&self, sql: &str, args: Vec<Arg>) -> loco_orm::Result<Option<Vec<u8>>> {
        let stmt = args
            .into_iter()
            .fold(raw::query::<(Vec<u8>,)>(sql).portable(), |stmt, arg| {
                arg.query(stmt)
            });
        Ok(stmt.first().on(&self.db).await?.map(|(value,)| value))
    }

    /// Creates the table if it is not there. Runs once per driver and again
    /// only if the first attempt failed; the statements are idempotent, so a
    /// race between two first calls is harmless.
    ///
    /// It happens on first use rather than at boot so that a
    /// `dangerously_recreate` reset, which drops every table after the
    /// context is built, cannot leave the cache without its table.
    async fn ensure_table(&self) -> CacheResult<()> {
        if self.ready.load(Ordering::Acquire) {
            return Ok(());
        }
        let blob = if self.is_postgres() { "BYTEA" } else { "BLOB" };
        raw::execute(&format!(
            "CREATE TABLE IF NOT EXISTS {TABLE} (\"key\" TEXT PRIMARY KEY NOT NULL, \
             value {blob} NOT NULL, expires_at BIGINT, created_at BIGINT NOT NULL)"
        ))
        .run()
        .on(&self.db)
        .await?;
        raw::execute(&format!(
            "CREATE INDEX IF NOT EXISTS idx_{TABLE}_expires_at ON {TABLE} (expires_at)"
        ))
        .run()
        .on(&self.db)
        .await?;
        self.ready.store(true, Ordering::Release);
        Ok(())
    }

    async fn put(&self, key: &str, value: &str, expires_at: Option<i64>) -> CacheResult<()> {
        self.exec(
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
        self.sweep_if_due().await;
        Ok(())
    }
    /// Sweeps when this write makes it due. The write that triggered it has
    /// already been committed, so a failed sweep is logged, never returned:
    /// reporting an error for a write that took effect would invite a retry
    /// (a double increment, a lock that is already held).
    async fn sweep_if_due(&self) {
        if self.sweep_every == 0 {
            return;
        }
        let writes = self.writes.fetch_add(1, Ordering::Relaxed) + 1;
        if writes.is_multiple_of(self.sweep_every)
            && let Err(err) = self.sweep().await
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
        let limit = i64::try_from(self.sweep_batch).unwrap_or(i64::MAX);
        self.exec(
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
        self.ensure_table().await?;
        self.db.ping().await?;
        Ok(())
    }

    async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        Ok(self.get(key).await?.is_some())
    }

    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        self.ensure_table().await?;
        let value = self
            .fetch_value(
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
        self.exec(
            &format!("DELETE FROM {TABLE} WHERE \"key\" = ?"),
            vec![Arg::Text(key.to_string())],
        )
        .await?;
        Ok(())
    }

    async fn clear(&self) -> CacheResult<()> {
        self.exec(&format!("DELETE FROM {TABLE}"), vec![]).await?;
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
        self.ensure_table().await?;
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
        self.sweep_if_due().await;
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
        let now = self.now_ms();
        let acquired = self
            .exec(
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
        self.sweep_if_due().await;
        Ok(acquired)
    }

    /// Compare-and-expire in one `UPDATE`: the row changes only while it
    /// still holds this token and has not expired.
    async fn extend_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let now = self.now_ms();
        Ok(self
            .exec(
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
        Ok(self
            .exec(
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
