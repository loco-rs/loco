//! # Cache Module
//!
//! This module provides a generic cache interface for various cache drivers.
pub mod drivers;

use std::{future::Future, time::Duration};

use serde::{de::DeserializeOwned, Serialize};

pub use self::drivers::CacheDriver;
use crate::config;
use crate::Result as LocoResult;
use std::sync::Arc;

/// Errors related to cache operations
#[derive(thiserror::Error, Debug)]
#[allow(clippy::module_name_repetitions)]
#[non_exhaustive]
pub enum CacheError {
    #[error(transparent)]
    Any(#[from] Box<dyn std::error::Error + Send + Sync>),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Deserialization error: {0}")]
    Deserialization(String),

    /// The driver does not implement the operation. The `Null` cache
    /// supports none of `increment`, `lock` and their relatives.
    #[error(
        "the cache driver does not support `{0}`: set `cache.kind` to InMem, Database or \
         Redis in config/<env>.yaml"
    )]
    Unsupported(&'static str),

    /// `increment` or `decrement` on a key that holds something other than
    /// an integer, or a result that does not fit an `i64`.
    #[error("cache key `{0}` does not hold an integer that can take the increment")]
    NotAnInteger(String),

    #[cfg(loco_db)]
    #[error(transparent)]
    Database(#[from] loco_orm::Error),

    #[cfg(feature = "redis")]
    #[error(transparent)]
    Redis(#[from] bb8_redis::redis::RedisError),

    #[cfg(feature = "redis")]
    #[error(transparent)]
    RedisConnectionError(#[from] bb8_redis::bb8::RunError<bb8_redis::redis::RedisError>),
}

pub type CacheResult<T> = std::result::Result<T, CacheError>;

/// Names of the configured framework features that read or write `ctx.cache`.
///
/// Empty today: no framework code uses the cache besides the health check.
/// Features that start to use it add their name here so a `Null` cache is
/// reported at boot instead of failing on first use. That includes anything
/// built on [`Cache::lock`] or [`Cache::increment`], which the `Null` cache
/// answers with [`CacheError::Unsupported`].
#[must_use]
pub(crate) fn needs_real_cache(_config: &config::Config) -> Vec<&'static str> {
    Vec::new()
}

/// Create a provider
///
/// # Errors
///
/// This function will return an error if fails to build
#[allow(clippy::unused_async)]
pub async fn create_cache_provider(config: &config::Config) -> crate::Result<Arc<Cache>> {
    match &config.cache {
        #[cfg(loco_db)]
        config::CacheConfig::Database(_) => Err(crate::Error::string(
            "cache.kind `Database` needs the app's database connection; use \
             `create_cache_provider_with_db`",
        )),
        #[cfg(feature = "redis")]
        config::CacheConfig::Redis(config) => {
            let cache = Arc::new(crate::cache::drivers::redis::new(config).await?);
            // Other processes share it.
            #[cfg(feature = "cli")]
            if let Some(held) = crate::held::held() {
                return Ok(held.cache(cache));
            }
            Ok(cache)
        }
        config::CacheConfig::InMem(config) => {
            let cache = crate::cache::drivers::inmem::new(config);
            Ok(Arc::new(cache))
        }
        config::CacheConfig::Null => {
            let needing = needs_real_cache(config);
            if !needing.is_empty() {
                tracing::warn!(
                    features = ?needing,
                    "cache.kind is Null but these features need a cache (the Null cache stores nothing and cannot `lock` or `increment`): add `cache: {{kind: InMem}}` (or Database/Redis) to config/<env>.yaml"
                );
            }
            let driver = crate::cache::drivers::null::new();
            Ok(Arc::new(Cache::new(driver)))
        }
    }
}

/// Create a provider, giving the database cache the app's connection.
///
/// # Errors
///
/// This function will return an error if fails to build
#[cfg(loco_db)]
pub async fn create_cache_provider_with_db(
    config: &config::Config,
    db: &loco_orm::Db,
) -> crate::Result<Arc<Cache>> {
    match &config.cache {
        config::CacheConfig::Database(cfg) => Ok(Arc::new(drivers::db::new(cfg, db))),
        _ => create_cache_provider(config).await,
    }
}

/// Create a provider whose expiry reads `clock`, so a test that travels the
/// app's clock also expires cache entries. Used by the boot sequence; the
/// drivers it does not cover (Redis expires server-side, Null stores nothing)
/// come from [`create_cache_provider`].
///
/// # Errors
///
/// This function will return an error if fails to build
pub(crate) async fn create_cache_provider_with_clock(
    config: &config::Config,
    #[cfg(loco_db)] db: &loco_orm::Db,
    clock: &crate::clock::Clock,
) -> crate::Result<Arc<Cache>> {
    #[cfg(loco_db)]
    if let config::CacheConfig::Database(cfg) = &config.cache {
        let driver = drivers::db::Database::new(db.clone(), cfg.sweep_every, cfg.sweep_batch)
            .with_clock(clock.clone());
        return Ok(Arc::new(Cache::new(Box::new(driver))));
    }
    if let config::CacheConfig::InMem(cfg) = &config.cache {
        let driver = drivers::inmem::Inmem::new(cfg.max_capacity).with_clock(clock.clone());
        return Ok(Arc::new(Cache::new(Box::new(driver))));
    }
    create_cache_provider(config).await
}

/// Creates the database cache's table at boot, after the database has
/// converged (a `dangerously_recreate` reset drops every table), where no
/// transaction block can be open. The driver still creates it on first use if
/// it goes missing later. A no-op for the other cache kinds.
///
/// # Errors
///
/// When the table cannot be created.
#[cfg(loco_db)]
#[doc(hidden)]
pub async fn converge(ctx: &crate::app::AppContext) -> crate::Result<()> {
    if matches!(ctx.config.cache, config::CacheConfig::Database(_)) {
        ctx.cache.ping().await.map_err(|err| {
            crate::Error::coded(
                "cache_table",
                format!("the database cache cannot use its table `loco_cache`: {err}"),
                "if the app's database user may not create tables, run `db prepare --write` first \
                 as one that may",
            )
        })?;
    }
    Ok(())
}

/// Where [`Cache::lock`] keeps a lock, so that it never collides with a
/// cached value of the same name.
fn lock_key(key: &str) -> String {
    format!("loco:lock:{key}")
}

/// Where [`Cache::get_or_refresh`] keeps the lock of a refresh in progress.
fn refresh_lock_key(key: &str) -> String {
    format!("loco:refresh:{key}")
}

/// The shortest lifetime of a refresh lock.
const REFRESH_LOCK_FLOOR: Duration = Duration::from_secs(30);

/// How long [`Cache::get_or_refresh`] treats a value as fresh, and for how
/// long after that it may still be served while one caller recomputes it.
///
/// ```rust
/// use std::time::Duration;
/// use loco_rs::cache::Refresh;
///
/// // Fresh for a minute, then served stale for up to ten more.
/// let policy = Refresh::fresh(Duration::from_secs(60)).stale(Duration::from_secs(600));
/// assert_eq!(policy.fresh, Duration::from_secs(60));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Refresh {
    /// How long a stored value is returned without recomputing.
    pub fresh: Duration,
    /// How long past `fresh` the old value is still served to the callers
    /// that did not win the refresh.
    pub stale: Duration,
}

impl Refresh {
    /// A value that is fresh for `fresh` and has no stale window: once it is
    /// no longer fresh it is gone, and the next caller recomputes it.
    #[must_use]
    pub const fn fresh(fresh: Duration) -> Self {
        Self {
            fresh,
            stale: Duration::ZERO,
        }
    }

    /// Keeps the value for `stale` after it stops being fresh. During that
    /// window one caller recomputes it and the others get the old value.
    #[must_use]
    pub const fn stale(mut self, stale: Duration) -> Self {
        self.stale = stale;
        self
    }
}

/// What [`Cache::get_or_refresh`] stores: the value and the Unix millisecond
/// until which it is fresh.
#[derive(serde::Deserialize)]
struct Envelope<T> {
    v: T,
    f: i64,
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    v: &'a T,
    f: i64,
}

/// A held lock, returned by [`Cache::lock`]. It carries the owner token, so
/// only this guard can extend or release the lock.
///
/// Call [`release`](Self::release) when the work is done. Rust has no async
/// `Drop`, so a guard that is simply dropped leaves the lock in place until
/// its TTL runs out (and says so at `debug` level).
#[must_use = "a lock that is dropped without `release` stays held until its TTL"]
pub struct CacheLock<'a> {
    cache: &'a Cache,
    key: String,
    /// Where the driver stores the lock: [`lock_key`], or the refresh namespace.
    storage_key: String,
    token: String,
    released: bool,
}

impl std::fmt::Debug for CacheLock<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheLock")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl CacheLock<'_> {
    /// The name the lock was taken under.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The owner token stored in the cache for this lock.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Gives the lock a new TTL of `ttl` from now. Returns `false`, changing
    /// nothing, when this guard no longer owns the lock: it expired, or it
    /// expired and someone else took it.
    ///
    /// # Errors
    ///
    /// A [`CacheError`] when the driver fails.
    pub async fn extend(&self, ttl: Duration) -> CacheResult<bool> {
        self.cache
            .driver
            .extend_lock(&self.storage_key, &self.token, ttl)
            .await
    }

    /// Releases the lock. Returns `false`, deleting nothing, when this guard
    /// no longer owns it; that is not an error, and it never removes a lock
    /// someone else now holds.
    ///
    /// # Errors
    ///
    /// A [`CacheError`] when the driver fails; the lock then lasts until its
    /// TTL.
    pub async fn release(mut self) -> CacheResult<bool> {
        self.released = true;
        self.cache
            .driver
            .unlock(&self.storage_key, &self.token)
            .await
    }
}

impl Drop for CacheLock<'_> {
    fn drop(&mut self) {
        if !self.released {
            tracing::debug!(
                key = %self.key,
                "cache lock dropped without release; it stays held until its TTL"
            );
        }
    }
}

/// Represents a cache instance
pub struct Cache {
    /// The cache driver used for underlying operations
    pub driver: Box<dyn CacheDriver>,
}

impl Cache {
    /// Creates a new cache instance with the specified cache driver.
    #[must_use]
    pub fn new(driver: Box<dyn CacheDriver>) -> Self {
        Self { driver }
    }

    /// Pings the cache to check if it is reachable.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn ping() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.ping().await
    /// }
    /// ```
    ///
    /// # Errors
    /// A [`CacheResult`] indicating whether the cache is reachable.
    pub async fn ping(&self) -> CacheResult<()> {
        self.driver.ping().await
    }

    /// Checks if a key exists in the cache.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn contains_key() -> CacheResult<bool> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.contains_key("key").await
    /// }
    /// ```
    ///
    /// # Errors
    /// A [`CacheResult`] indicating whether the key exists in the cache.
    pub async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        self.driver.contains_key(key).await
    }

    /// Retrieves a value from the cache based on the provided key and deserializes it.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize)]
    /// struct User {
    ///     name: String,
    ///     age: u32,
    /// }
    ///
    /// pub async fn get_user() -> CacheResult<Option<User>> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.get::<User>("user:1").await
    /// }
    /// ```
    ///
    /// # Example with String
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn get_string() -> CacheResult<Option<String>> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.get::<String>("key").await
    /// }
    /// ```
    ///
    /// # Errors
    /// A [`CacheResult`] containing an `Option` representing the retrieved
    /// and deserialized value.
    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> CacheResult<Option<T>> {
        let result = self.driver.get(key).await?;
        if let Some(value) = result {
            let deserialized = serde_json::from_str::<T>(&value)
                .map_err(|e| CacheError::Deserialization(e.to_string()))?;
            Ok(Some(deserialized))
        } else {
            Ok(None)
        }
    }

    /// Inserts a serializable value into the cache with the provided key.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct User {
    ///     name: String,
    ///     age: u32,
    /// }
    ///
    /// pub async fn insert() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     let user = User { name: "Alice".to_string(), age: 30 };
    ///     cache.insert("user:1", &user).await
    /// }
    /// ```
    ///
    /// # Example with String
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn insert_string() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.insert("key", &"value".to_string()).await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CacheResult`] indicating the success of the operation.
    pub async fn insert<T: Serialize + Sync + ?Sized>(
        &self,
        key: &str,
        value: &T,
    ) -> CacheResult<()> {
        let serialized =
            serde_json::to_string(value).map_err(|e| CacheError::Serialization(e.to_string()))?;
        self.driver.insert(key, &serialized).await
    }

    /// Inserts a serializable value into the cache with the provided key and expiry duration.
    ///
    /// # Example
    /// ```
    /// use std::time::Duration;
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct User {
    ///     name: String,
    ///     age: u32,
    /// }
    ///
    /// pub async fn insert() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     let user = User { name: "Alice".to_string(), age: 30 };
    ///     cache.insert_with_expiry("user:1", &user, Duration::from_secs(300)).await
    /// }
    /// ```
    ///
    /// # Example with String
    /// ```
    /// use std::time::Duration;
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn insert_string() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.insert_with_expiry("key", &"value".to_string(), Duration::from_secs(300)).await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CacheResult`] indicating the success of the operation.
    pub async fn insert_with_expiry<T: Serialize + Sync + ?Sized>(
        &self,
        key: &str,
        value: &T,
        duration: Duration,
    ) -> CacheResult<()> {
        let serialized =
            serde_json::to_string(value).map_err(|e| CacheError::Serialization(e.to_string()))?;
        self.driver
            .insert_with_expiry(key, &serialized, duration)
            .await
    }

    /// Retrieves and deserializes the value associated with the given key from the cache,
    /// or inserts it if it does not exist, using the provided closure to
    /// generate the value.
    ///
    /// # Example
    /// ```
    /// use loco_rs::{app::AppContext};
    /// use loco_rs::tests_cfg::app::*;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, PartialEq, Debug)]
    /// struct User {
    ///     name: String,
    ///     age: u32,
    /// }
    ///
    /// pub async fn get_or_insert(){
    ///    let app_ctx = get_app_context().await;
    ///    let user = app_ctx.cache.get_or_insert::<User, _>("user:1", async {
    ///            Ok(User { name: "Alice".to_string(), age: 30 })
    ///     }).await.unwrap();
    ///    assert_eq!(user.name, "Alice");
    /// }
    /// ```
    ///
    /// # Example with String
    /// ```
    /// use loco_rs::{app::AppContext};
    /// use loco_rs::tests_cfg::app::*;
    ///
    /// pub async fn get_or_insert_string(){
    ///    let app_ctx = get_app_context().await;
    ///    let res = app_ctx.cache.get_or_insert::<String, _>("key", async {
    ///            Ok("value".to_string())
    ///     }).await.unwrap();
    ///    assert_eq!(res, "value");
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`LocoResult`] indicating the success of the operation.
    pub async fn get_or_insert<T, F>(&self, key: &str, f: F) -> LocoResult<T>
    where
        T: Serialize + DeserializeOwned + Send + Sync,
        F: Future<Output = LocoResult<T>> + Send,
    {
        if let Some(value) = self.get::<T>(key).await? {
            Ok(value)
        } else {
            let value = f.await?;
            self.insert(key, &value).await?;
            Ok(value)
        }
    }

    /// Retrieves and deserializes the value associated with the given key from the cache,
    /// or inserts it (with expiry after provided duration) if it does not
    /// exist, using the provided closure to generate the value.
    ///
    /// # Example
    /// ```
    /// use std::time::Duration;
    /// use loco_rs::{app::AppContext};
    /// use loco_rs::tests_cfg::app::*;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, PartialEq, Debug)]
    /// struct User {
    ///     name: String,
    ///     age: u32,
    /// }
    ///
    /// pub async fn get_or_insert(){
    ///    let app_ctx = get_app_context().await;
    ///    let user = app_ctx.cache.get_or_insert_with_expiry::<User, _>("user:1", Duration::from_secs(300), async {
    ///            Ok(User { name: "Alice".to_string(), age: 30 })
    ///     }).await.unwrap();
    ///    assert_eq!(user.name, "Alice");
    /// }
    /// ```
    ///
    /// # Example with String
    /// ```
    /// use std::time::Duration;
    /// use loco_rs::{app::AppContext};
    /// use loco_rs::tests_cfg::app::*;
    ///
    /// pub async fn get_or_insert_string(){
    ///    let app_ctx = get_app_context().await;
    ///    let res = app_ctx.cache.get_or_insert_with_expiry::<String, _>("key", Duration::from_secs(300), async {
    ///            Ok("value".to_string())
    ///     }).await.unwrap();
    ///    assert_eq!(res, "value");
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`LocoResult`] indicating the success of the operation.
    pub async fn get_or_insert_with_expiry<T, F>(
        &self,
        key: &str,
        duration: Duration,
        f: F,
    ) -> LocoResult<T>
    where
        T: Serialize + DeserializeOwned + Send + Sync,
        F: Future<Output = LocoResult<T>> + Send,
    {
        if let Some(value) = self.get::<T>(key).await? {
            Ok(value)
        } else {
            let value = f.await?;
            self.insert_with_expiry(key, &value, duration).await?;
            Ok(value)
        }
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn remove() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.remove("key").await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CacheResult`] indicating the success of the operation.
    pub async fn remove(&self, key: &str) -> CacheResult<()> {
        self.driver.remove(key).await
    }

    /// Clears all key-value pairs from the cache.
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn clear() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.clear().await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CacheResult`] indicating the success of the operation.
    pub async fn clear(&self) -> CacheResult<()> {
        self.driver.clear().await
    }

    /// Adds `delta` to the counter under `key` and returns the new value. A
    /// missing or expired key counts as `0`. The counter is a plain integer:
    /// read it with `get::<i64>(key)`.
    ///
    /// Use this instead of `get` followed by `insert`, which loses updates
    /// when two requests run at once.
    ///
    /// # Atomicity
    ///
    /// | Driver | Guarantee |
    /// |---|---|
    /// | `InMem` | Atomic: read, parse and write in one critical section of the store mutex. One process only. |
    /// | `Redis` | Atomic: one Lua script (`INCRBY`, plus `PEXPIRE` when the call created the key). |
    /// | `Database` | Atomic: one `INSERT ... ON CONFLICT DO UPDATE ... RETURNING` statement, across every process sharing the database. |
    /// | `Null` | [`CacheError::Unsupported`]. |
    ///
    /// # Example
    /// ```
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn count() -> CacheResult<i64> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     cache.increment("visits", 1).await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// [`CacheError::NotAnInteger`] when the key holds something other than
    /// an integer or the result does not fit an `i64`;
    /// [`CacheError::Unsupported`] when the driver cannot increment.
    pub async fn increment(&self, key: &str, delta: i64) -> CacheResult<i64> {
        self.driver.increment(key, delta, None).await
    }

    /// Like [`increment`](Self::increment), and the counter expires `ttl`
    /// after the call that creates it. Later calls do not move the expiry,
    /// which makes this a fixed window: "5 attempts per 10 minutes" is
    /// `increment_with_expiry(key, 1, ten_minutes) > 5`.
    ///
    /// On `InMem` and `Database` the expiry follows the app's clock
    /// (`ctx.clock`); on `Redis` the server keeps time.
    ///
    /// # Errors
    ///
    /// As [`increment`](Self::increment).
    pub async fn increment_with_expiry(
        &self,
        key: &str,
        delta: i64,
        ttl: Duration,
    ) -> CacheResult<i64> {
        self.driver.increment(key, delta, Some(ttl)).await
    }

    /// Subtracts `delta` from the counter under `key` and returns the new
    /// value. A missing key counts as `0`, so the result can be negative.
    ///
    /// # Errors
    ///
    /// As [`increment`](Self::increment).
    pub async fn decrement(&self, key: &str, delta: i64) -> CacheResult<i64> {
        self.driver.increment(key, negate(key, delta)?, None).await
    }

    /// Like [`decrement`](Self::decrement), and the counter expires `ttl`
    /// after the call that creates it.
    ///
    /// # Errors
    ///
    /// As [`increment`](Self::increment).
    pub async fn decrement_with_expiry(
        &self,
        key: &str,
        delta: i64,
        ttl: Duration,
    ) -> CacheResult<i64> {
        self.driver
            .increment(key, negate(key, delta)?, Some(ttl))
            .await
    }

    /// Tries to take the lock named `key` for at most `ttl`, without
    /// waiting. `Ok(None)` means someone else holds it.
    ///
    /// The lock is stored under `loco:lock:{key}`, apart from any cached
    /// value called `key`, with a random owner token that only the returned
    /// guard knows. Every lock has a TTL, so a holder that crashes frees it
    /// when the TTL runs out. The lock is not reentrant: a second `lock` for
    /// the same key gets `None`, also from the holder.
    ///
    /// # Atomicity
    ///
    /// | Driver | Guarantee |
    /// |---|---|
    /// | `InMem` | Atomic within this process only. Two instances of the app do not exclude each other: use `Redis` or `Database` when more than one runs. |
    /// | `Redis` | `SET key token NX PX ttl`: atomic on one node. Not Redlock; a failover can lose the lock. Release and extend are Lua compare-and-delete / compare-and-expire. |
    /// | `Database` | One `INSERT ... ON CONFLICT DO UPDATE ... WHERE expired` statement; exclusive across every process sharing the database. Release and extend are single statements that match on the token. |
    /// | `Null` | [`CacheError::Unsupported`]. |
    ///
    /// On every driver this is an efficiency lock: it stops duplicate work.
    /// A TTL can run out while the holder is still working, so anything that
    /// must never happen twice also needs a database constraint.
    ///
    /// On `InMem` and `Database` the TTL follows the app's clock
    /// (`ctx.clock`); on `Redis` the server keeps time.
    ///
    /// # Example
    /// ```
    /// use std::time::Duration;
    /// use loco_rs::cache::{self, CacheResult};
    /// use loco_rs::config::InMemCacheConfig;
    ///
    /// pub async fn rebuild() -> CacheResult<()> {
    ///     let config = InMemCacheConfig { max_capacity: 100 };
    ///     let cache = cache::Cache::new(cache::drivers::inmem::new(&config).driver);
    ///     if let Some(lock) = cache.lock("rebuild:report", Duration::from_secs(30)).await? {
    ///         // ... the work only one caller should do ...
    ///         lock.release().await?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CacheError`] when the driver fails, or
    /// [`CacheError::Unsupported`] when it cannot lock.
    pub async fn lock(&self, key: &str, ttl: Duration) -> CacheResult<Option<CacheLock<'_>>> {
        self.lock_in(key, lock_key(key), ttl).await
    }

    /// [`lock`](Self::lock) with the driver-side name given, so that
    /// internal locks can live in a namespace of their own.
    async fn lock_in(
        &self,
        key: &str,
        storage_key: String,
        ttl: Duration,
    ) -> CacheResult<Option<CacheLock<'_>>> {
        let token = uuid::Uuid::new_v4().to_string();
        if !self.driver.try_lock(&storage_key, &token, ttl).await? {
            return Ok(None);
        }
        Ok(Some(CacheLock {
            cache: self,
            key: key.to_string(),
            storage_key,
            token,
            released: false,
        }))
    }

    /// Runs `f` while holding the lock named `key`, and releases the lock
    /// whether `f` returns `Ok` or `Err`. `Ok(None)` means someone else holds
    /// the lock and `f` did not run.
    ///
    /// If `f` panics the lock stays until its TTL. See [`lock`](Self::lock)
    /// for what each driver guarantees.
    ///
    /// # Errors
    ///
    /// The error of `f`, or a [`CacheError`] (as `E`) when the lock cannot
    /// be tried. A failure to release after `f` ran is logged, not returned:
    /// the work is done and the lock expires on its own.
    pub async fn with_lock<F, Fut, T, E>(
        &self,
        key: &str,
        ttl: Duration,
        f: F,
    ) -> std::result::Result<Option<T>, E>
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = std::result::Result<T, E>> + Send,
        T: Send,
        E: From<CacheError> + Send,
    {
        let Some(lock) = self.lock(key, ttl).await? else {
            return Ok(None);
        };
        let out = f().await;
        release_quietly(lock).await;
        out.map(Some)
    }

    /// Stale-while-revalidate (Rails: `fetch(race_condition_ttl:)`). Returns
    /// the value under `key`, computing it with `f` when needed:
    ///
    /// - **Fresh** (younger than `refresh.fresh`): the stored value.
    /// - **Stale** (older, but within `refresh.stale` after that): one
    ///   caller wins a lock, runs `f` inline, stores the result and returns
    ///   it. Everyone else gets the old value immediately. If `f` fails, the
    ///   winner gets the error and the old value stays until the stale
    ///   window ends.
    /// - **Missing**: the caller runs `f` and stores the result. Nothing
    ///   stale exists to serve, so concurrent callers on a cold key all run
    ///   `f`.
    ///
    /// Nothing runs in the background: the refresh happens inside the call
    /// of whoever won.
    ///
    /// The key holds an envelope (`{"v": value, "f": fresh_until}`), so read
    /// it only through `get_or_refresh`; `get::<T>` on it is a
    /// deserialization error. With a `Refresh` that has no stale window this
    /// behaves like `get_or_insert_with_expiry`.
    ///
    /// Time is read from the driver's clock on `InMem` and `Database` (the
    /// app's `ctx.clock`), and from [`crate::clock::now`] on `Redis`. On
    /// Redis, freshness is judged on the app's clock while the entry's
    /// lifetime is the server's TTL, so skew between the two shifts the
    /// stale window by the same amount.
    ///
    /// The refresh lock is stored as `loco:refresh:{key}` and lasts the
    /// `fresh` period, at least 30 seconds.
    ///
    /// # Errors
    ///
    /// The error of `f`, or a [`CacheError`] (as `E`) when the cache fails.
    pub async fn get_or_refresh<T, F, Fut, E>(
        &self,
        key: &str,
        refresh: Refresh,
        f: F,
    ) -> std::result::Result<T, E>
    where
        T: Serialize + DeserializeOwned + Send + Sync,
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = std::result::Result<T, E>> + Send,
        E: From<CacheError> + Send,
    {
        let Some(found) = self.get::<Envelope<T>>(key).await? else {
            let value = f().await?;
            self.store_envelope(key, &value, refresh).await?;
            return Ok(value);
        };
        if self.now_ms() < found.f {
            return Ok(found.v);
        }
        // Stale. The lock lasts as long as a value stays fresh (at least
        // `REFRESH_LOCK_FLOOR`, so a tiny `fresh` cannot expire it under a
        // refresh in progress): if the refresher dies, the next attempt comes
        // one such period later. It has a namespace of its own, so an app's
        // `cache.lock(key, ..)` on the same name neither blocks nor is
        // blocked by a refresh.
        let ttl = refresh.fresh.max(REFRESH_LOCK_FLOOR);
        let lock = match self.lock_in(key, refresh_lock_key(key), ttl).await {
            Ok(Some(lock)) => lock,
            Ok(None) => return Ok(found.v),
            Err(err) => return Err(E::from(err)),
        };
        // Someone may have refreshed between our read and our lock.
        let current = match self.get::<Envelope<T>>(key).await {
            Ok(current) => current,
            Err(err) => {
                release_quietly(lock).await;
                return Err(E::from(err));
            }
        };
        if let Some(current) = current
            && self.now_ms() < current.f
        {
            release_quietly(lock).await;
            return Ok(current.v);
        }
        let out = match f().await {
            Ok(value) => match self.store_envelope(key, &value, refresh).await {
                Ok(()) => Ok(value),
                Err(err) => Err(E::from(err)),
            },
            Err(err) => Err(err),
        };
        release_quietly(lock).await;
        out
    }

    async fn store_envelope<T: Serialize + Sync>(
        &self,
        key: &str,
        value: &T,
        refresh: Refresh,
    ) -> CacheResult<()> {
        let fresh = i64::try_from(refresh.fresh.as_millis()).unwrap_or(i64::MAX);
        let envelope = EnvelopeRef {
            v: value,
            f: self.now_ms().saturating_add(fresh),
        };
        self.insert_with_expiry(key, &envelope, refresh.fresh.saturating_add(refresh.stale))
            .await
    }

    /// Unix milliseconds on the driver's clock when it has one, else on the
    /// clock of the current request.
    fn now_ms(&self) -> i64 {
        self.driver
            .clock()
            .map_or_else(crate::clock::now, crate::clock::Clock::now)
            .timestamp_millis()
    }
}

/// Releases a lock whose work is over; a failure is logged, because the lock
/// expires on its own.
async fn release_quietly(lock: CacheLock<'_>) {
    let key = lock.key().to_string();
    if let Err(err) = lock.release().await {
        tracing::warn!(key = %key, error = %err, "could not release cache lock; it expires with its TTL");
    }
}

/// `-delta`, which does not exist for `i64::MIN`.
fn negate(key: &str, delta: i64) -> CacheResult<i64> {
    delta
        .checked_neg()
        .ok_or_else(|| CacheError::NotAnInteger(key.to_string()))
}

#[cfg(test)]
mod tests {

    use crate::tests_cfg;
    use serde::{Deserialize, Serialize};

    #[test]
    fn refresh_has_no_stale_window_unless_asked() {
        use std::time::Duration;

        use super::Refresh;

        let policy = Refresh::fresh(Duration::from_secs(60));
        assert_eq!(policy.fresh, Duration::from_secs(60));
        assert_eq!(policy.stale, Duration::ZERO);
        let policy = policy.stale(Duration::from_secs(600));
        assert_eq!(policy.fresh, Duration::from_secs(60));
        assert_eq!(policy.stale, Duration::from_secs(600));
        assert_eq!(super::lock_key("report"), "loco:lock:report");
        assert_eq!(super::refresh_lock_key("report"), "loco:refresh:report");
    }

    #[test]
    fn needs_real_cache_is_empty_by_default() {
        assert!(super::needs_real_cache(&tests_cfg::config::test_config()).is_empty());
    }

    #[tokio::test]
    async fn can_get_or_insert() {
        let app_ctx = tests_cfg::app::get_app_context().await;
        let get_key = "loco";

        assert_eq!(app_ctx.cache.get::<String>(get_key).await.unwrap(), None);

        let result = app_ctx
            .cache
            .get_or_insert::<String, _>(get_key, async { Ok("loco-cache-value".to_string()) })
            .await
            .unwrap();

        assert_eq!(result, "loco-cache-value".to_string());
        assert_eq!(
            app_ctx.cache.get::<String>(get_key).await.unwrap(),
            Some("loco-cache-value".to_string())
        );
    }

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct TestUser {
        name: String,
        age: u32,
    }

    #[tokio::test]
    async fn can_serialize_deserialize() {
        let app_ctx = tests_cfg::app::get_app_context().await;
        let key = "user:test";

        // Test user data
        let user = TestUser {
            name: "Test User".to_string(),
            age: 42,
        };

        // Insert serialized user
        app_ctx.cache.insert(key, &user).await.unwrap();

        // Retrieve and deserialize user
        let retrieved: Option<TestUser> = app_ctx.cache.get(key).await.unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap(), user);
    }

    #[tokio::test]
    async fn can_get_or_insert_generic() {
        let app_ctx = tests_cfg::app::get_app_context().await;
        let key = "user:get_or_insert";

        // The key should not exist initially
        let no_user: Option<TestUser> = app_ctx.cache.get(key).await.unwrap();
        assert!(no_user.is_none());

        // Get or insert should create the user
        let user = app_ctx
            .cache
            .get_or_insert::<TestUser, _>(key, async {
                Ok(TestUser {
                    name: "Alice".to_string(),
                    age: 30,
                })
            })
            .await
            .unwrap();

        assert_eq!(user.name, "Alice");
        assert_eq!(user.age, 30);

        // Verify the user was stored in the cache
        let retrieved: TestUser = app_ctx
            .cache
            .get_or_insert::<TestUser, _>(key, async {
                // This should not be called
                Ok(TestUser {
                    name: "Bob".to_string(),
                    age: 25,
                })
            })
            .await
            .unwrap();

        // Should retrieve Alice, not Bob
        assert_eq!(retrieved.name, "Alice");
        assert_eq!(retrieved.age, 30);
    }
}
