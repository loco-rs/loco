//! # Cache Drivers Module
//!
//! This module defines traits and implementations for cache drivers.
use std::time::Duration;

use async_trait::async_trait;

use super::{CacheError, CacheResult};
use crate::clock::Clock;

// The shared behavior every real driver is tested against.
#[cfg(all(
    test,
    any(feature = "cache_inmem", feature = "cache_redis", feature = "with-db")
))]
pub(crate) mod contract;
#[cfg(feature = "with-db")]
pub mod db;
#[cfg(feature = "cache_inmem")]
pub mod inmem;
pub mod null;
#[cfg(feature = "cache_redis")]
pub mod redis;

/// Trait representing a cache driver.
#[async_trait]
pub trait CacheDriver: Sync + Send {
    /// Pings the cache to check if it is reachable.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn ping(&self) -> CacheResult<()>;

    /// Checks if a key exists in the cache.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn contains_key(&self, key: &str) -> CacheResult<bool>;

    /// Retrieves a value from the cache based on the provided key.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn get(&self, key: &str) -> CacheResult<Option<String>>;

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn insert(&self, key: &str, value: &str) -> CacheResult<()>;

    /// Inserts a key-value pair into the cache that expires after the
    /// specified duration.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn insert_with_expiry(
        &self,
        key: &str,
        value: &str,
        duration: Duration,
    ) -> CacheResult<()>;

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn remove(&self, key: &str) -> CacheResult<()>;

    /// Clears all key-value pairs from the cache.
    ///
    /// # Errors
    ///
    /// Returns a [`super::CacheError`] if there is an error during the
    /// operation.
    async fn clear(&self) -> CacheResult<()>;

    /// Adds `delta` to the integer stored under `key` and returns the new
    /// value, as one atomic step. A missing or expired key counts as `0`.
    /// `ttl_on_create` is applied only when this call creates the key; an
    /// existing counter keeps the expiry it has.
    ///
    /// The value is stored as its decimal text (`5`), which is also its JSON,
    /// so [`get`](Self::get) reads it back.
    ///
    /// There is no default emulation on top of `get` and `insert`: that would
    /// lose updates under concurrency, so a driver that does not implement
    /// this reports [`CacheError::Unsupported`].
    ///
    /// # Errors
    ///
    /// [`CacheError::NotAnInteger`] when the key holds something else or the
    /// sum does not fit an `i64`; [`CacheError::Unsupported`] by default.
    async fn increment(
        &self,
        key: &str,
        delta: i64,
        ttl_on_create: Option<Duration>,
    ) -> CacheResult<i64> {
        let _ = (key, delta, ttl_on_create);
        Err(CacheError::Unsupported("increment"))
    }

    /// Stores `token` under the lock `key` for `ttl` unless a live lock is
    /// already there, as one atomic step. Returns whether the lock was
    /// taken. Locks are kept apart from cached values by the caller's key
    /// prefix ([`crate::cache::Cache::lock`] adds it).
    ///
    /// # Errors
    ///
    /// [`CacheError::Unsupported`] by default.
    async fn try_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let _ = (key, token, ttl);
        Err(CacheError::Unsupported("lock"))
    }

    /// Gives the lock `key` a new `ttl`, only if it is live and still holds
    /// `token` (compare-and-expire). Returns whether it did.
    ///
    /// # Errors
    ///
    /// [`CacheError::Unsupported`] by default.
    async fn extend_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        let _ = (key, token, ttl);
        Err(CacheError::Unsupported("extend_lock"))
    }

    /// Removes the lock `key`, only if it is live and still holds `token`
    /// (compare-and-delete). Returns whether it did; `false` is not an
    /// error.
    ///
    /// # Errors
    ///
    /// [`CacheError::Unsupported`] by default.
    async fn unlock(&self, key: &str, token: &str) -> CacheResult<bool> {
        let _ = (key, token);
        Err(CacheError::Unsupported("unlock"))
    }

    /// The clock this driver expires entries by, when it keeps time itself.
    /// `None` (Redis: the server keeps time) makes
    /// [`crate::cache::Cache::get_or_refresh`] read [`crate::clock::now`].
    #[doc(hidden)]
    fn clock(&self) -> Option<&Clock> {
        None
    }
}
