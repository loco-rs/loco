//! # Redis Cache Driver
//!
//! This module implements a cache driver using Redis.
use std::{sync::LazyLock, time::Duration};

use async_trait::async_trait;
use bb8::Pool;
use bb8_redis::{
    bb8,
    redis::{aio::MultiplexedConnection, cmd, Cmd, FromRedisValue, RedisError, Script},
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
        // The driver finds out itself when a connection is dead: see `Redis::run`.
        .test_on_check_out(false)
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
redis.call('INCRBY', KEYS[1], ARGV[1])
if created and ARGV[2] ~= '' then
  redis.call('PEXPIRE', KEYS[1], ARGV[2])
end
-- As text: a number in Lua is rounded above 2^53.
return redis.call('GET', KEYS[1])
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

/// How long to go on trying to replace a dead connection, as long as the pool
/// itself does.
const RECONNECT_LIMIT: Duration = Duration::from_secs(30);

type Connection<'a> = bb8::PooledConnection<'a, RedisConnectionManager>;

impl Redis {
    /// Runs a command that does no harm when it runs twice. The connection is not
    /// tested first, which would be a second round trip for every call: when it
    /// turns out to be dead, the command runs again on a new one.
    async fn run<T: FromRedisValue>(&self, cmd: &Cmd) -> CacheResult<T> {
        let mut conn = self.pool.get().await?;
        match cmd.query_async(&mut *conn).await {
            Err(err) if err.is_io_error() || err.is_unrecoverable_error() => {
                *conn = self.reconnect().await?;
                Ok(cmd.query_async(&mut *conn).await?)
            }
            result => Ok(result?),
        }
    }

    /// A connection that has just answered, for a command that must not run twice.
    async fn tested(&self) -> CacheResult<Connection<'_>> {
        let mut conn = self.pool.get().await?;
        if cmd("PING").query_async::<()>(&mut *conn).await.is_err() {
            *conn = self.reconnect().await?;
        }
        Ok(conn)
    }

    /// A new connection to a server that answers, waiting for one that restarts.
    async fn reconnect(&self) -> CacheResult<MultiplexedConnection> {
        let start = tokio::time::Instant::now();
        let mut pause = Duration::from_millis(10);
        loop {
            let attempt = async {
                let mut conn = self.pool.dedicated_connection().await?;
                cmd("PING").query_async::<()>(&mut conn).await?;
                Ok::<_, RedisError>(conn)
            };
            match attempt.await {
                Ok(conn) => return Ok(conn),
                Err(err) if start.elapsed() + pause > RECONNECT_LIMIT => return Err(err.into()),
                Err(_) => tokio::time::sleep(pause).await,
            }
            pause = (pause * 2).min(Duration::from_secs(1));
        }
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
        match self.run::<Option<String>>(&cmd("PING")).await? {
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
        self.run(&Cmd::exists(key)).await
    }

    /// Retrieves a value from the cache based on the provided key.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        self.run(&Cmd::get(key)).await
    }

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn insert(&self, key: &str, value: &str) -> CacheResult<()> {
        self.run(&Cmd::set(key, value)).await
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
        self.run(&Cmd::set_ex(key, value, duration.as_secs().max(1)))
            .await
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn remove(&self, key: &str) -> CacheResult<()> {
        self.run(&Cmd::del(key)).await
    }

    /// Clears all key-value pairs from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn clear(&self) -> CacheResult<()> {
        self.run(&cmd("FLUSHDB")).await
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
        let mut conn = self.tested().await?;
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
        let mut conn = self.tested().await?;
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
        let mut conn = self.tested().await?;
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
        let mut conn = self.tested().await?;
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
    use crate::tests_cfg::redis::{setup_redis_container, TestRedis};
    use std::time::Duration;

    use super::*;

    async fn setup_redis_driver() -> (Box<dyn CacheDriver>, TestRedis) {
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

    async fn direct(url: &str) -> MultiplexedConnection {
        bb8_redis::redis::Client::open(url)
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn reading_and_writing_take_one_round_trip() {
        let (url, _server) = setup_redis_container().await;
        let config = RedisCacheConfig {
            uri: url.clone(),
            max_size: 1,
        };
        let cache = new(&config).await.unwrap().driver;
        let mut admin = direct(&url).await;
        cmd("CONFIG")
            .arg("RESETSTAT")
            .query_async::<()>(&mut admin)
            .await
            .unwrap();
        for _ in 0..5 {
            cache.insert("key", "value").await.unwrap();
            assert_eq!(cache.get("key").await.unwrap().as_deref(), Some("value"));
        }
        let stats: String = cmd("INFO")
            .arg("commandstats")
            .query_async(&mut admin)
            .await
            .unwrap();
        assert!(stats.contains("cmdstat_get:calls=5,"), "{stats}");
        assert!(!stats.contains("cmdstat_ping"), "{stats}");
    }

    #[tokio::test]
    async fn a_connection_the_server_closed_is_replaced() {
        let (url, _server) = setup_redis_container().await;
        let config = RedisCacheConfig {
            uri: url.clone(),
            max_size: 1,
        };
        let cache = new(&config).await.unwrap().driver;
        let mut admin = direct(&url).await;
        let mut hits = 0;
        for i in 0..5 {
            let value = i.to_string();
            let mut close = cmd("CLIENT");
            close.arg("KILL").arg("TYPE").arg("normal");
            close.query_async::<()>(&mut admin).await.unwrap();
            cache.insert("key", &value).await.unwrap();
            close.query_async::<()>(&mut admin).await.unwrap();
            assert_eq!(cache.get("key").await.unwrap(), Some(value));
            close.query_async::<()>(&mut admin).await.unwrap();
            hits += 1;
            assert_eq!(cache.increment("hits", 1, None).await.unwrap(), hits);
        }
        // Past 2^53 a number in Lua is rounded.
        let big = 9_007_199_254_740_993;
        assert_eq!(cache.increment("big", big, None).await.unwrap(), big);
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
        use crate::cache::{drivers::contract, Cache};
        use crate::tests_cfg::redis::{setup_redis_container, TestRedis};

        async fn setup() -> (Cache, TestRedis) {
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
