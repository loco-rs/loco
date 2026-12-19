//! # In-Memory Cache Driver
//!
//! This module implements a cache driver that keeps entries in a map inside
//! the process. Entries can expire, and once the cache holds `max_capacity`
//! entries it evicts the least recently used one to make room.
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};
use crate::clock::Clock;
use crate::config::InMemCacheConfig;

/// Creates a new instance of the in-memory cache driver, with a default Loco
/// configuration.
///
/// # Returns
///
/// A [`crate::cache::Cache`] instance.
#[must_use]
pub fn new(config: &InMemCacheConfig) -> crate::cache::Cache {
    crate::cache::Cache::new(Box::new(Inmem::new(config.max_capacity)))
}

/// Represents the in-memory cache driver.
#[derive(Debug)]
pub struct Inmem {
    store: Mutex<Store>,
    max_capacity: u64,
    /// Where expiry reads the time; the app's clock when built at boot.
    clock: Clock,
}

#[derive(Debug, Default)]
struct Store {
    entries: HashMap<String, Entry>,
    /// Keys by when they were last used, oldest first.
    by_use: BTreeMap<u64, String>,
    clock: u64,
    /// Held locks: key to owner token and expiry. They are kept out of
    /// `entries` so that neither a value with the same name nor the LRU
    /// eviction at `max_capacity` can drop a held lock.
    locks: HashMap<String, (String, Option<Instant>)>,
}

#[derive(Debug)]
struct Entry {
    value: String,
    expires_at: Option<Instant>,
    used: u64,
}

impl Inmem {
    /// Constructs an empty cache that holds at most `max_capacity` entries.
    #[must_use]
    pub fn new(max_capacity: u64) -> Self {
        Self {
            store: Mutex::default(),
            max_capacity,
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

    fn with_store<T>(&self, f: impl FnOnce(&mut Store, Instant) -> T) -> T {
        let now = self.clock.instant();
        f(
            &mut self.store.lock().unwrap_or_else(PoisonError::into_inner),
            now,
        )
    }
}

impl Store {
    /// The live value for `key`, marked as just used. An expired entry is
    /// removed.
    fn get(&mut self, key: &str, now: Instant) -> Option<&String> {
        let expired = self
            .entries
            .get(key)?
            .expires_at
            .is_some_and(|at| at <= now);
        if expired {
            self.remove(key);
            return None;
        }
        self.clock += 1;
        let entry = self.entries.get_mut(key)?;
        let key = self.by_use.remove(&entry.used)?;
        entry.used = self.clock;
        self.by_use.insert(self.clock, key);
        Some(&entry.value)
    }

    fn insert(
        &mut self,
        key: &str,
        value: &str,
        ttl: Option<Duration>,
        max_capacity: u64,
        now: Instant,
    ) {
        self.remove(key);
        if max_capacity == 0 {
            return;
        }
        while self.entries.len() as u64 >= max_capacity {
            let Some((_, oldest)) = self.by_use.pop_first() else {
                break;
            };
            self.entries.remove(&oldest);
        }
        self.clock += 1;
        self.by_use.insert(self.clock, key.to_string());
        self.entries.insert(
            key.to_string(),
            Entry {
                value: value.to_string(),
                expires_at: ttl.and_then(|ttl| now.checked_add(ttl)),
                used: self.clock,
            },
        );
    }

    fn remove(&mut self, key: &str) {
        if let Some(entry) = self.entries.remove(key) {
            self.by_use.remove(&entry.used);
        }
    }

    /// Whether `token` owns the live lock `key`.
    fn owns_lock(&self, key: &str, token: &str, now: Instant) -> bool {
        self.locks.get(key).is_some_and(|(owner, expires_at)| {
            owner == token && expires_at.is_none_or(|at| at > now)
        })
    }
}

fn not_an_integer(key: &str) -> CacheError {
    CacheError::NotAnInteger(key.to_string())
}

#[async_trait]
impl CacheDriver for Inmem {
    /// Pings the cache to check if it is reachable.
    ///
    /// # Errors
    ///
    /// Returns always error
    async fn ping(&self) -> CacheResult<()> {
        Ok(())
    }

    /// Checks if a key exists in the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        Ok(self.with_store(|store, now| store.get(key, now).is_some()))
    }

    /// Retrieves a value from the cache based on the provided key.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        Ok(self.with_store(|store, now| store.get(key, now).cloned()))
    }

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn insert(&self, key: &str, value: &str) -> CacheResult<()> {
        self.with_store(|store, now| store.insert(key, value, None, self.max_capacity, now));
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
        self.with_store(|store, now| {
            store.insert(key, value, Some(duration), self.max_capacity, now);
        });
        Ok(())
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn remove(&self, key: &str) -> CacheResult<()> {
        self.with_store(|store, _| store.remove(key));
        Ok(())
    }

    /// Clears all key-value pairs from the cache. Held locks go too: after
    /// `clear`, a lock that was held can be taken again, and its old guard no
    /// longer owns it.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn clear(&self) -> CacheResult<()> {
        self.with_store(|store, _| *store = Store::default());
        Ok(())
    }

    /// Atomic: the read, the parse and the write happen in one critical
    /// section of the store `Mutex`, so two callers can never both read the
    /// same old value. Time is the driver's clock (`clock.instant()`).
    async fn increment(
        &self,
        key: &str,
        delta: i64,
        ttl_on_create: Option<Duration>,
    ) -> CacheResult<i64> {
        self.with_store(|store, now| {
            let current = match store.get(key, now) {
                Some(value) => Some(value.parse::<i64>().map_err(|_| not_an_integer(key))?),
                None => None,
            };
            let Some(current) = current else {
                // Missing or expired: the counter starts at `delta`, and this
                // is the only place the TTL is set.
                store.insert(
                    key,
                    &delta.to_string(),
                    ttl_on_create,
                    self.max_capacity,
                    now,
                );
                return Ok(delta);
            };
            let next = current
                .checked_add(delta)
                .ok_or_else(|| not_an_integer(key))?;
            // Written in place, so the entry keeps its expiry.
            if let Some(entry) = store.entries.get_mut(key) {
                entry.value = next.to_string();
            }
            Ok(next)
        })
    }

    /// Atomic in this process only: check-and-set under the store `Mutex`.
    /// Another instance of the app has its own map and its own locks; use
    /// the Redis or Database cache when more than one instance runs.
    async fn try_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        Ok(self.with_store(|store, now| {
            // Expired locks of keys nobody asks for again would otherwise
            // pile up for the life of the process.
            store
                .locks
                .retain(|_, (_, expires_at)| expires_at.is_none_or(|at| at > now));
            let held = store
                .locks
                .get(key)
                .is_some_and(|(_, expires_at)| expires_at.is_none_or(|at| at > now));
            if held {
                return false;
            }
            // An expiry too far away to represent never comes.
            store
                .locks
                .insert(key.to_string(), (token.to_string(), now.checked_add(ttl)));
            true
        }))
    }

    /// Compare-and-expire under the store `Mutex`.
    async fn extend_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        Ok(self.with_store(|store, now| {
            if !store.owns_lock(key, token, now) {
                return false;
            }
            store
                .locks
                .insert(key.to_string(), (token.to_string(), now.checked_add(ttl)));
            true
        }))
    }

    /// Compare-and-delete under the store `Mutex`.
    async fn unlock(&self, key: &str, token: &str) -> CacheResult<bool> {
        Ok(self.with_store(|store, now| {
            if !store.owns_lock(key, token, now) {
                return false;
            }
            store.locks.remove(key);
            true
        }))
    }

    fn clock(&self) -> Option<&Clock> {
        Some(&self.clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InMemCacheConfig;

    fn create_test_config() -> InMemCacheConfig {
        InMemCacheConfig { max_capacity: 100 }
    }

    #[tokio::test]
    async fn ping_returns_pong_when_cache_is_accessible() {
        let config = create_test_config();
        let mem = new(&config);
        assert!(mem.ping().await.is_ok());
    }

    #[tokio::test]
    async fn is_contains_key() {
        let config = create_test_config();
        let mem = new(&config);
        assert!(!mem.contains_key("key").await.unwrap());
        assert!(mem.insert("key", "loco").await.is_ok());
        assert!(mem.contains_key("key").await.unwrap());
    }

    #[tokio::test]
    async fn can_get_key_value() {
        let config = create_test_config();
        let mem = new(&config);
        assert!(mem.insert("key", "loco").await.is_ok());
        assert_eq!(
            mem.get::<String>("key").await.unwrap(),
            Some("loco".to_string())
        );

        //try getting key that not exists
        assert_eq!(mem.get::<String>("not-found").await.unwrap(), None);
    }

    #[tokio::test]
    async fn can_remove_key() {
        let config = create_test_config();
        let mem = new(&config);
        assert!(mem.insert("key", "loco").await.is_ok());
        assert!(mem.contains_key("key").await.unwrap());
        mem.remove("key").await.unwrap();
        assert!(!mem.contains_key("key").await.unwrap());
    }

    #[tokio::test]
    async fn can_clear() {
        let config = create_test_config();
        let mem = new(&config);

        let keys = vec!["key", "key2", "key3"];
        for key in &keys {
            assert!(mem.insert(key, "loco").await.is_ok());
        }
        for key in &keys {
            assert!(mem.contains_key(key).await.is_ok());
        }
        assert!(mem.clear().await.is_ok());
        for key in &keys {
            assert!(!mem.contains_key(key).await.unwrap());
        }
    }

    #[tokio::test]
    async fn entries_expire() {
        let clock = Clock::system();
        clock.freeze();
        let mem = Inmem::new(10).with_clock(clock.clone());
        mem.insert_with_expiry("short", "a", Duration::from_millis(20))
            .await
            .unwrap();
        mem.insert_with_expiry("long", "b", Duration::from_secs(60))
            .await
            .unwrap();
        assert_eq!(mem.get("short").await.unwrap().as_deref(), Some("a"));
        clock.travel(chrono::Duration::milliseconds(40));
        assert_eq!(mem.get("short").await.unwrap(), None);
        assert!(!mem.contains_key("short").await.unwrap());
        assert_eq!(mem.get("long").await.unwrap().as_deref(), Some("b"));
        // A plain insert over an expiring entry keeps it for good.
        mem.insert("long", "c").await.unwrap();
        assert!(mem.with_store(|store, _| store.entries["long"].expires_at.is_none()));
    }

    #[tokio::test]
    async fn expired_locks_are_purged() {
        let clock = Clock::system();
        clock.freeze();
        let mem = Inmem::new(10).with_clock(clock.clone());
        for i in 0..5 {
            assert!(mem
                .try_lock(&format!("lock{i}"), "t", Duration::from_secs(1))
                .await
                .unwrap());
        }
        assert_eq!(mem.with_store(|store, _| store.locks.len()), 5);
        clock.travel(chrono::Duration::seconds(2));
        assert!(mem
            .try_lock("fresh", "t", Duration::from_secs(1))
            .await
            .unwrap());
        assert_eq!(mem.with_store(|store, _| store.locks.len()), 1);
    }

    #[tokio::test]
    async fn entries_expire_when_the_clock_travels() {
        let clock = Clock::system();
        clock.freeze();
        let mem = Inmem::new(10).with_clock(clock.clone());
        mem.insert_with_expiry("key", "v", Duration::from_secs(10))
            .await
            .unwrap();
        clock.travel(chrono::Duration::seconds(9));
        assert_eq!(mem.get("key").await.unwrap().as_deref(), Some("v"));
        clock.travel(chrono::Duration::seconds(2));
        assert_eq!(mem.get("key").await.unwrap(), None);
        assert!(!mem.contains_key("key").await.unwrap());
    }

    #[tokio::test]
    async fn evicts_the_least_recently_used_entry_when_full() {
        let mem = Inmem::new(2);
        mem.insert("a", "1").await.unwrap();
        mem.insert("b", "2").await.unwrap();
        // Reading `a` makes `b` the oldest.
        mem.get("a").await.unwrap();
        mem.insert("c", "3").await.unwrap();
        assert!(mem.contains_key("a").await.unwrap());
        assert!(!mem.contains_key("b").await.unwrap());
        assert!(mem.contains_key("c").await.unwrap());
        // Overwriting a key does not evict another one.
        mem.insert("c", "4").await.unwrap();
        assert!(mem.contains_key("a").await.unwrap());
        assert_eq!(mem.get("c").await.unwrap().as_deref(), Some("4"));

        let none = Inmem::new(0);
        none.insert("a", "1").await.unwrap();
        assert!(!none.contains_key("a").await.unwrap());
    }

    mod contract {
        use crate::cache::{
            drivers::{contract, inmem::Inmem},
            Cache,
        };
        use crate::clock::Clock;

        #[allow(clippy::unused_async)]
        async fn setup() -> (Cache, ()) {
            (Cache::new(Box::new(Inmem::new(100))), ())
        }

        contract::cache_contract!(setup());

        fn with_clock() -> (Cache, Clock) {
            let clock = Clock::system();
            let driver = Inmem::new(100).with_clock(clock.clone());
            (Cache::new(Box::new(driver)), clock)
        }

        #[tokio::test]
        async fn lock_follows_the_clock() {
            let (cache, clock) = with_clock();
            contract::lock_follows_the_clock(&cache, &clock).await;
        }

        #[tokio::test]
        async fn get_or_refresh_follows_the_clock() {
            let (cache, clock) = with_clock();
            contract::get_or_refresh_follows_the_clock(&cache, &clock).await;
        }

        #[tokio::test]
        async fn a_full_cache_never_evicts_a_held_lock() {
            let cache = Cache::new(Box::new(Inmem::new(2)));
            let lock = cache
                .lock("job", std::time::Duration::from_secs(60))
                .await
                .unwrap()
                .expect("free");
            for i in 0..10 {
                cache.insert(&format!("key{i}"), "v").await.unwrap();
            }
            assert!(lock.release().await.unwrap(), "still held by its owner");
        }
    }
}
