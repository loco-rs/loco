//! # Null Cache Driver
//!
//! The Null Cache Driver is the default cache driver implemented when the Loco
//! framework is initialized. The primary purpose of this driver is to simplify
//! the user workflow by avoiding the need for feature flags or optional cache
//! driver configurations.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use async_trait::async_trait;

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};

/// What a failing operation tells the developer. Names the config key and the
/// fix, because a discarded `Result` is easy to miss.
const NULL_CACHE_MESSAGE: &str = "cache.kind is Null, which stores nothing: add `cache: {kind: InMem}` (or Database/Redis) to config/<env>.yaml";

/// Set once the first read or write has been logged.
static WARNED: AtomicBool = AtomicBool::new(false);

/// The error returned by every operation the null cache cannot perform.
fn unsupported() -> CacheError {
    CacheError::Any(NULL_CACHE_MESSAGE.into())
}

/// Logs [`NULL_CACHE_MESSAGE`] at `warn` the first time per process.
fn warn_once() {
    if !WARNED.swap(true, Ordering::Relaxed) {
        tracing::warn!("{NULL_CACHE_MESSAGE}");
    }
}

/// Like [`unsupported`], and logged. Used by the writes, whose discarded
/// `Result` is the silent-failure case.
fn unsupported_write() -> CacheError {
    warn_once();
    unsupported()
}

/// Represents the in-memory cache driver.
#[derive(Debug)]
pub struct Null {}

/// Creates a new null cache instance
///
/// # Returns
///
/// A boxed [`CacheDriver`] instance.
#[must_use]
pub fn new() -> Box<dyn CacheDriver> {
    Box::new(Null {})
}

#[async_trait]
impl CacheDriver for Null {
    /// Pings the cache to check if it is reachable.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn ping(&self) -> CacheResult<()> {
        Err(unsupported())
    }

    /// Checks if a key exists in the cache.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn contains_key(&self, _key: &str) -> CacheResult<bool> {
        Err(unsupported())
    }

    /// Always a miss. The first one is logged, since nothing else tells it
    /// from a cache that is empty.
    async fn get(&self, _key: &str) -> CacheResult<Option<String>> {
        warn_once();
        Ok(None)
    }

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn insert(&self, _key: &str, _value: &str) -> CacheResult<()> {
        Err(unsupported_write())
    }

    /// Inserts a key-value pair into the cache that expires after the
    /// provided duration.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn insert_with_expiry(
        &self,
        _key: &str,
        _value: &str,
        _duration: Duration,
    ) -> CacheResult<()> {
        Err(unsupported_write())
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn remove(&self, _key: &str) -> CacheResult<()> {
        Err(unsupported_write())
    }

    /// Clears all key-value pairs from the cache.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn clear(&self) -> CacheResult<()> {
        Err(unsupported_write())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn insert_error_names_the_config_key_and_the_fix() {
        let driver = new();
        let err = driver
            .insert("key", "value")
            .await
            .expect_err("the null cache cannot store");
        let message = err.to_string();
        assert!(message.contains("cache.kind"), "{message}");
        assert!(message.contains("kind: InMem"), "{message}");
    }

    #[tokio::test]
    async fn get_is_always_a_miss_that_is_logged_once() {
        assert_eq!(new().get("key").await.expect("get"), None);
        assert!(WARNED.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn counters_and_locks_are_unsupported() {
        use std::time::Duration;

        use crate::cache::{Cache, CacheError, Refresh};

        let ttl = Duration::from_secs(1);
        let driver = new();
        assert!(matches!(
            driver.increment("key", 1, None).await,
            Err(CacheError::Unsupported("increment"))
        ));
        assert!(matches!(
            driver.try_lock("key", "token", ttl).await,
            Err(CacheError::Unsupported("lock"))
        ));
        assert!(matches!(
            driver.extend_lock("key", "token", ttl).await,
            Err(CacheError::Unsupported("extend_lock"))
        ));
        assert!(matches!(
            driver.unlock("key", "token").await,
            Err(CacheError::Unsupported("unlock"))
        ));
        assert!(driver.clock().is_none());

        // And so is everything `Cache` builds on them.
        let cache = Cache::new(driver);
        for result in [
            cache.increment("key", 1).await,
            cache.increment_with_expiry("key", 1, ttl).await,
            cache.decrement("key", 1).await,
            cache.decrement_with_expiry("key", 1, ttl).await,
        ] {
            assert!(matches!(result, Err(CacheError::Unsupported("increment"))));
        }
        assert!(matches!(
            cache.lock("key", ttl).await,
            Err(CacheError::Unsupported("lock"))
        ));
        let ran = cache
            .with_lock("key", ttl, || async { Ok::<_, CacheError>(1) })
            .await;
        assert!(matches!(ran, Err(CacheError::Unsupported("lock"))));
        let message = CacheError::Unsupported("lock").to_string();
        assert!(message.contains("cache.kind"), "{message}");
        // A miss computes, but the value cannot be stored.
        let refreshed = cache
            .get_or_refresh("key", Refresh::fresh(ttl), || async {
                Ok::<_, CacheError>(1)
            })
            .await;
        assert!(refreshed.is_err());
    }
}
