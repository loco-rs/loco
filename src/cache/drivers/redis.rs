//! # Redis Cache Driver
//!
//! This module implements a cache driver using Redis.
use std::{sync::LazyLock, time::Duration};

use async_trait::async_trait;
use bb8::Pool;
use bb8_redis::{
    bb8,
    redis::{cmd, AsyncCommands, RedisError, Script},
    RedisConnectionManager,
};

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};
use crate::config::RedisCacheConfig;

/// Creates a new instance of the Redis cache driver with a default configuration.
///
/// # Returns
///
/// A [`crate::cache::Cache`] instance.
///
/// # Errors
///
/// Returns a `CacheError` if there is an error connecting to Redis.
pub async fn new(config: &RedisCacheConfig) -> CacheResult<crate::cache::Cache> {
    let manager = RedisConnectionManager::new(config.uri.clone())?;
    let pool = Pool::builder()
        .max_size(config.max_size)
        .build(manager)
        .await?;

    Ok(crate::cache::Cache::new(Redis::from(pool)))
}

/// `INCRBY`, and a TTL only when this call created the key. Redis runs a
/// script as one step, so no other command can land between the two.
/// `KEYS[1]` the counter, `ARGV[1]` the delta, `ARGV[2]` the TTL in
/// milliseconds or an empty string for none.
const INCREMENT: &str = r"
local created = redis.call('EXISTS', KEYS[1]) == 0
local value = redis.call('INCRBY', KEYS[1], ARGV[1])
if created and ARGV[2] ~= '' then
  redis.call('PEXPIRE', KEYS[1], ARGV[2])
end
return value
";

/// Compare-and-delete: remove the lock only while it still holds our token.
/// `KEYS[1]` the lock, `ARGV[1]` the token.
const UNLOCK: &str = r"
if redis.call('GET', KEYS[1]) == ARGV[1] then
  return redis.call('DEL', KEYS[1])
end
return 0
";

/// Compare-and-expire: a new TTL only while the lock still holds our token.
/// `KEYS[1]` the lock, `ARGV[1]` the token, `ARGV[2]` the TTL in
/// milliseconds.
const EXTEND: &str = r"
if redis.call('GET', KEYS[1]) == ARGV[1] then
  return redis.call('PEXPIRE', KEYS[1], ARGV[2])
end
return 0
";

// Built once: a `Script` hashes its source on construction, and the `EVALSHA`
// it sends is the same for every call.
static INCREMENT_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(INCREMENT));
static UNLOCK_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(UNLOCK));
static EXTEND_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(EXTEND));

/// A TTL as the whole milliseconds `PX`/`PEXPIRE` take; at least 1, because
/// Redis rejects 0.
fn millis(ttl: Duration) -> u64 {
    u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX).max(1)
}

/// `INCRBY` on a value that is not an integer, or past the `i64` range.
fn increment_error(key: &str, err: RedisError) -> CacheError {
    let message = err.to_string();
    if message.contains("not an integer")
        || message.contains("would overflow")
        || message.contains("WRONGTYPE")
    {
        CacheError::NotAnInteger(key.to_string())
    } else {
        CacheError::Redis(err)
    }
}

/// Represents the Redis cache driver.
#[derive(Clone, Debug)]
pub struct Redis {
    pool: Pool<RedisConnectionManager>,
}

impl Redis {
    /// Constructs a new [`Redis`] instance from a given connection pool.
    ///
    /// # Returns
    ///
    /// A boxed [`CacheDriver`] instance.
    #[must_use]
    pub fn from(pool: Pool<RedisConnectionManager>) -> Box<dyn CacheDriver> {
        Box::new(Self { pool })
    }
}

#[async_trait]
impl CacheDriver for Redis {
    /// Sends a ping to Redis to check if it is reachable.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn ping(&self) -> CacheResult<()> {
        let mut conn = self.pool.get().await?;
        match conn.ping::<Option<String>>().await? {
            Some(_) => Ok(()),
            None => Err(CacheError::Any("Redis ping failed".into())),
        }
    }

    /// Checks if a key exists in the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        let mut connection = self.pool.get().await?;
        Ok(connection.exists(key).await?)
    }

    /// Retrieves a value from the cache based on the provided key.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        let mut conn = self.pool.get().await?;
        let result: Option<String> = conn.get(key).await?;
        Ok(result)
    }

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn insert(&self, key: &str, value: &str) -> CacheResult<()> {
        let mut conn = self.pool.get().await?;
        conn.set::<_, _, ()>(key, value).await?;
        Ok(())
    }

    /// Inserts a key-value pair into the cache that expires after the specified
    /// number of seconds.
    ///
    /// # Errors
    ///
    /// Returns a [`crate::cache::CacheError`] if there is an error during the
    /// operation.
    async fn insert_with_expiry(
        &self,
        key: &str,
        value: &str,
        duration: Duration,
    ) -> CacheResult<()> {
        let mut conn = self.pool.get().await?;
        // Redis expects the expiry in seconds as a u64. `Duration::as_secs`
        // truncates toward zero, so any sub-second TTL would round down to `0`,
        // which Redis rejects (`SETEX 0` -> "invalid expire time"). Clamp to at
        // least 1 second so short-lived entries are still cached.
        conn.set_ex::<_, _, ()>(key, value, duration.as_secs().max(1))
            .await?;
        Ok(())
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn remove(&self, key: &str) -> CacheResult<()> {
        let mut conn = self.pool.get().await?;
        conn.del::<_, ()>(key).await?;
        Ok(())
    }

    /// Clears all key-value pairs from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn clear(&self) -> CacheResult<()> {
        let mut conn = self.pool.get().await?;
        cmd("FLUSHDB").query_async::<()>(&mut *conn).await?;
        Ok(())
    }

    /// Atomic: one Lua script (`INCREMENT`), which Redis runs as a single
    /// step. Expiry is kept by the Redis server, so it does not follow
    /// `ctx.clock.travel`.
    async fn increment(
        &self,
        key: &str,
        delta: i64,
        ttl_on_create: Option<Duration>,
    ) -> CacheResult<i64> {
        let mut conn = self.pool.get().await?;
        let ttl = ttl_on_create.map_or_else(String::new, |ttl| millis(ttl).to_string());
        INCREMENT_SCRIPT
            .key(key)
            .arg(delta)
            .arg(ttl)
            .invoke_async::<i64>(&mut *conn)
            .await
            .map_err(|err| increment_error(key, err))
    }

    /// Atomic on one Redis node: `SET key token NX PX ttl` sets the key only
    /// if it is absent, with its expiry, in one command.
    ///
    /// This is not Redlock. With replication, a failover can promote a
    /// replica that never saw the `SET`, and a second holder gets in. Use the
    /// lock to avoid duplicate work, and keep a database constraint for
    /// anything that must not happen twice.
    async fn try_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let mut conn = self.pool.get().await?;
        let set: Option<String> = cmd("SET")
            .arg(key)
            .arg(token)
            .arg("NX")
            .arg("PX")
            .arg(millis(ttl))
            .query_async(&mut *conn)
            .await?;
        Ok(set.is_some())
    }

    /// Atomic: the Lua script `EXTEND` compares the token and sets the new
    /// expiry in one step.
    async fn extend_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let mut conn = self.pool.get().await?;
        let extended = EXTEND_SCRIPT
            .key(key)
            .arg(token)
            .arg(millis(ttl))
            .invoke_async::<i64>(&mut *conn)
            .await?;
        Ok(extended == 1)
    }

    /// Atomic: the Lua script `UNLOCK` compares the token and deletes in
    /// one step, so a release that arrives after the TTL can never delete
    /// the lock of whoever took over.
    async fn unlock(&self, key: &str, token: &str) -> CacheResult<bool> {
        let mut conn = self.pool.get().await?;
        let deleted = UNLOCK_SCRIPT
            .key(key)
            .arg(token)
            .invoke_async::<i64>(&mut *conn)
            .await?;
        Ok(deleted == 1)
    }
}

#[cfg(test)]
mod tests {
    use crate::tests_cfg::redis::setup_redis_container;
    use std::time::Duration;
    use testcontainers::{ContainerAsync, GenericImage};

    use super::*;

    async fn setup_redis_driver() -> (Box<dyn CacheDriver>, ContainerAsync<GenericImage>) {
        let (redis_url, container) = setup_redis_container().await;

        let redis_config = crate::config::RedisCacheConfig {
            uri: redis_url,
            max_size: 10,
        };

        let cache = new(&redis_config)
            .await
            .expect("Failed to create Redis driver");

        // Extract the driver from the Cache
        let driver = cache.driver;

        (driver, container)
    }

    #[tokio::test]
    async fn ping_returns_pong_when_redis_is_reachable() {
        let (redis, _container) = setup_redis_driver().await;

        assert!(redis.ping().await.is_ok());
    }

    #[tokio::test]
    async fn test_contains_key() {
        let (redis, _container) = setup_redis_driver().await;

        assert!(!redis
            .contains_key("test_key")
            .await
            .expect("Failed to check if key exists"));

        redis
            .insert("test_key", "test_value")
            .await
            .expect("Failed to insert key");

        assert!(redis
            .contains_key("test_key")
            .await
            .expect("Failed to check if key exists after insertion"));
    }

    #[tokio::test]
    async fn test_get_key_value() {
        let (redis, _container) = setup_redis_driver().await;

        redis
            .insert("test_key", "test_value")
            .await
            .expect("Failed to insert key");

        assert_eq!(
            redis
                .get("test_key")
                .await
                .expect("Failed to get value for key"),
            Some("test_value".to_string())
        );

        assert_eq!(
            redis
                .get("non_existent_key")
                .await
                .expect("Failed to get value for non-existent key"),
            None
        );
    }

    #[tokio::test]
    async fn test_remove_key() {
        let (redis, _container) = setup_redis_driver().await;

        redis
            .insert("test_key", "test_value")
            .await
            .expect("Failed to insert key");

        assert!(redis
            .contains_key("test_key")
            .await
            .expect("Failed to check if key exists"));

        redis
            .remove("test_key")
            .await
            .expect("Failed to remove key");

        assert!(!redis
            .contains_key("test_key")
            .await
            .expect("Failed to check if key exists after removal"));
    }

    #[tokio::test]
    async fn test_clear() {
        let (redis, _container) = setup_redis_driver().await;

        let keys = vec!["key1", "key2", "key3"];
        for key in &keys {
            redis
                .insert(key, "test_value")
                .await
                .expect("Failed to insert key");
        }

        for key in &keys {
            assert!(redis
                .contains_key(key)
                .await
                .expect("Failed to check if key exists"));
        }

        redis.clear().await.expect("Failed to clear cache");

        for key in &keys {
            assert!(!redis
                .contains_key(key)
                .await
                .expect("Failed to check if key exists after clear"));
        }
    }

    #[tokio::test]
    async fn test_expiry() {
        let (redis, _container) = setup_redis_driver().await;

        redis
            .insert_with_expiry("expiring_key", "test_value", Duration::from_secs(1))
            .await
            .expect("Failed to insert key with expiry");

        assert!(redis
            .contains_key("expiring_key")
            .await
            .expect("Failed to check if key exists"));

        tokio::time::sleep(Duration::from_secs(2)).await;

        assert!(!redis
            .contains_key("expiring_key")
            .await
            .expect("Failed to check if key exists after expiry"));
    }

    mod contract {
        use testcontainers::{ContainerAsync, GenericImage};

        use crate::cache::{drivers::contract, Cache};
        use crate::tests_cfg::redis::setup_redis_container;

        async fn setup() -> (Cache, ContainerAsync<GenericImage>) {
            let (uri, container) = setup_redis_container().await;
            let config = crate::config::RedisCacheConfig { uri, max_size: 10 };
            let cache = super::super::new(&config)
                .await
                .expect("Failed to create Redis driver");
            (cache, container)
        }

        contract::cache_contract!(setup());
    }
}
