//! # In-Memory Cache Driver
//!
//! This module implements a cache driver that keeps entries in a map inside
//! the process. Entries can expire, and once the cache holds `max_capacity`
//! entries it evicts the least recently used one to make room.
//!
//! A cache for 16,384 entries or more is split by key into 16 parts with a
//! lock each, so threads seldom wait for each other. Each part holds its share
//! of `max_capacity` and evicts for itself.
use std::{
    collections::{hash_map::RandomState, HashMap},
    hash::BuildHasher,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;

use super::CacheDriver;
use crate::cache::{CacheError, CacheResult};
use crate::clock::Clock;
use crate::config::InMemCacheConfig;

/// How many parts a large cache has.
const PARTS: usize = 16;

/// The capacity from which a cache is split. In a smaller one the parts would
/// be too small to fill evenly, and one lock is enough.
const SPLIT_FROM: u64 = 16 * 1024;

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
    /// One part, or [`PARTS`] of them; `hasher` says which one holds a key.
    parts: Box<[Mutex<Store>]>,
    hasher: RandomState,
    /// How many entries each part holds at most.
    part_capacity: u64,
    /// Where expiry reads the time; the app's clock when built at boot.
    clock: Clock,
}

#[derive(Debug, Default)]
struct Store {
    /// Where each key is in `entries`.
    places: HashMap<Arc<str>, usize>,
    /// Linked by when they were last used. `None` is a free place, listed in `free`.
    entries: Vec<Option<Entry>>,
    free: Vec<usize>,
    oldest: Option<usize>,
    newest: Option<usize>,
    /// Held locks: key to owner token and expiry. They are kept out of
    /// `entries` so that neither a value with the same name nor the LRU
    /// eviction at `max_capacity` can drop a held lock.
    locks: HashMap<String, (String, Option<Instant>)>,
}

#[derive(Debug)]
struct Entry {
    key: Arc<str>,
    value: String,
    expires_at: Option<Instant>,
    /// The entries used just before and just after this one.
    older: Option<usize>,
    newer: Option<usize>,
}

impl Inmem {
    /// Constructs an empty cache that holds at most `max_capacity` entries.
    #[must_use]
    pub fn new(max_capacity: u64) -> Self {
        let parts = if max_capacity < SPLIT_FROM { 1 } else { PARTS };
        Self {
            parts: std::iter::repeat_with(Mutex::default).take(parts).collect(),
            hasher: RandomState::new(),
            part_capacity: max_capacity / parts as u64,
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

    #[allow(clippy::cast_possible_truncation)] // any bits of the hash will do
    fn part(&self, key: &str) -> usize {
        match self.parts.len() {
            1 => 0,
            parts => self.hasher.hash_one(key) as usize % parts,
        }
    }

    /// Runs `f` on the part that holds `key`.
    fn with_store<T>(&self, key: &str, f: impl FnOnce(&mut Store, Instant) -> T) -> T {
        let now = self.clock.instant();
        f(
            &mut self.parts[self.part(key)]
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            now,
        )
    }
}

impl Store {
    /// The live entry for `key`, marked as just used. An expired entry is
    /// removed.
    fn get(&mut self, key: &str, now: Instant) -> Option<&mut Entry> {
        let place = *self.places.get(key)?;
        let entry = self.entries[place].as_ref()?;
        if entry.expires_at.is_some_and(|at| at <= now) {
            self.remove(key);
            return None;
        }
        if self.newest != Some(place) {
            self.unlink(place);
            self.link_newest(place);
        }
        self.entries[place].as_mut()
    }

    fn insert(
        &mut self,
        key: &str,
        value: &str,
        ttl: Option<Duration>,
        max_capacity: u64,
        now: Instant,
    ) {
        let expires_at = ttl.and_then(|ttl| now.checked_add(ttl));
        if let Some(entry) = self.get(key, now) {
            entry.value.clear();
            entry.value.push_str(value);
            entry.value.shrink_to(2 * value.len());
            entry.expires_at = expires_at;
            return;
        }
        if max_capacity == 0 {
            return;
        }
        while self.places.len() as u64 >= max_capacity {
            let oldest = self.oldest.and_then(|at| self.entries[at].as_ref());
            let Some(key) = oldest.map(|entry| entry.key.clone()) else {
                break;
            };
            self.remove(&key);
        }
        let key: Arc<str> = key.into();
        let entry = Some(Entry {
            key: key.clone(),
            value: value.to_string(),
            expires_at,
            older: None,
            newer: None,
        });
        let place = if let Some(place) = self.free.pop() {
            self.entries[place] = entry;
            place
        } else {
            self.entries.push(entry);
            self.entries.len() - 1
        };
        self.places.insert(key, place);
        self.link_newest(place);
    }

    fn remove(&mut self, key: &str) {
        if let Some(place) = self.places.remove(key) {
            self.unlink(place);
            self.entries[place] = None;
            self.free.push(place);
        }
    }

    fn entry(&mut self, place: Option<usize>) -> Option<&mut Entry> {
        self.entries.get_mut(place?)?.as_mut()
    }

    fn unlink(&mut self, place: usize) {
        let Some(entry) = self.entry(Some(place)) else {
            return;
        };
        let (older, newer) = (entry.older.take(), entry.newer.take());
        match self.entry(older) {
            Some(entry) => entry.newer = newer,
            None => self.oldest = newer,
        }
        match self.entry(newer) {
            Some(entry) => entry.older = older,
            None => self.newest = older,
        }
    }

    fn link_newest(&mut self, place: usize) {
        let before = self.newest.replace(place);
        match self.entry(before) {
            Some(entry) => entry.newer = Some(place),
            None => self.oldest = Some(place),
        }
        if let Some(entry) = self.entry(Some(place)) {
            entry.older = before;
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
        Ok(self.with_store(key, |store, now| store.get(key, now).is_some()))
    }

    /// Retrieves a value from the cache based on the provided key.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        Ok(self.with_store(key, |store, now| {
            store.get(key, now).map(|entry| entry.value.clone())
        }))
    }

    /// Inserts a key-value pair into the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn insert(&self, key: &str, value: &str) -> CacheResult<()> {
        self.with_store(key, |store, now| {
            store.insert(key, value, None, self.part_capacity, now);
        });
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
        self.with_store(key, |store, now| {
            store.insert(key, value, Some(duration), self.part_capacity, now);
        });
        Ok(())
    }

    /// Removes a key-value pair from the cache.
    ///
    /// # Errors
    ///
    /// Returns a `CacheError` if there is an error during the operation.
    async fn remove(&self, key: &str) -> CacheResult<()> {
        self.with_store(key, |store, _| store.remove(key));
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
        for part in &self.parts {
            *part.lock().unwrap_or_else(PoisonError::into_inner) = Store::default();
        }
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
        self.with_store(key, |store, now| {
            let Some(entry) = store.get(key, now) else {
                // Missing or expired: the counter starts at `delta`, and this
                // is the only place the TTL is set.
                store.insert(
                    key,
                    &delta.to_string(),
                    ttl_on_create,
                    self.part_capacity,
                    now,
                );
                return Ok(delta);
            };
            let next = entry
                .value
                .parse::<i64>()
                .ok()
                .and_then(|current| current.checked_add(delta))
                .ok_or_else(|| not_an_integer(key))?;
            // Written in place, so the entry keeps its expiry.
            entry.value = next.to_string();
            Ok(next)
        })
    }

    /// Atomic in this process only: check-and-set under the store `Mutex`.
    /// Another instance of the app has its own map and its own locks; use
    /// the Redis or Database cache when more than one instance runs.
    async fn try_lock(&self, key: &str, token: &str, ttl: Duration) -> CacheResult<bool> {
        Ok(self.with_store(key, |store, now| {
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
        Ok(self.with_store(key, |store, now| {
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
        Ok(self.with_store(key, |store, now| {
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
    use futures_util::FutureExt;

    use super::*;
    use crate::config::InMemCacheConfig;

    fn create_test_config() -> InMemCacheConfig {
        InMemCacheConfig { max_capacity: 100 }
    }

    #[tokio::test]
    async fn a_large_cache_holds_no_more_than_its_capacity_and_takes_a_lock_for_each_part() {
        let mem = Inmem::new(SPLIT_FROM);
        assert_eq!(mem.parts.len(), PARTS);
        for i in 0..2 * SPLIT_FROM {
            let key = i.to_string();
            mem.insert(&key, &key).await.unwrap();
            assert_eq!(mem.get(&key).await.unwrap(), Some(key));
        }
        let held: Vec<_> = mem
            .parts
            .iter()
            .map(|part| part.lock().unwrap().places.len() as u64)
            .collect();
        assert_eq!(held, [SPLIT_FROM / PARTS as u64; PARTS]);

        // Somebody busy in one part does not keep another part's keys waiting.
        let elsewhere = (0..)
            .map(|i: u32| i.to_string())
            .find(|key| mem.part(key) != 0)
            .unwrap();
        {
            let _busy = mem.parts[0].lock().unwrap();
            let insert = mem.insert(&elsewhere, "1").now_or_never();
            insert.unwrap().unwrap();
        }

        mem.clear().await.unwrap();
        assert_eq!(mem.get(&elsewhere).await.unwrap(), None);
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
        assert!(mem.with_store("long", |store, now| store
            .get("long", now)
            .unwrap()
            .expires_at
            .is_none()));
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
        assert_eq!(mem.with_store("", |store, _| store.locks.len()), 5);
        clock.travel(chrono::Duration::seconds(2));
        assert!(mem
            .try_lock("fresh", "t", Duration::from_secs(1))
            .await
            .unwrap());
        assert_eq!(mem.with_store("", |store, _| store.locks.len()), 1);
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

    /// The same as a plain list of what was used last, whatever the order of the calls.
    #[test]
    fn keeps_what_was_used_last_and_nothing_else() {
        const CAPACITY: usize = 7;
        let mut store = Store::default();
        let mut used: Vec<(String, String)> = Vec::new();
        let now = Instant::now();
        let mut random = 1_u32;
        for step in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let key = format!("key{}", (random >> 16) % 12);
            let known = used.iter().position(|(of, _)| *of == key);
            match (random >> 24) % 8 {
                0 => {
                    store.remove(&key);
                    known.map(|at| used.remove(at));
                }
                1..=3 => {
                    let value = step.to_string();
                    store.insert(&key, &value, None, CAPACITY as u64, now);
                    known.map(|at| used.remove(at));
                    used.push((key, value));
                    if used.len() > CAPACITY {
                        used.remove(0);
                    }
                }
                _ => {
                    let value = store.get(&key, now).map(|entry| entry.value.clone());
                    let expected = known.map(|at| used.remove(at));
                    assert_eq!(value, expected.as_ref().map(|(_, value)| value.clone()));
                    used.extend(expected);
                }
            }
            let mut at = store.oldest;
            let mut stored = Vec::new();
            while let Some(entry) = store.entry(at) {
                stored.push((entry.key.to_string(), entry.value.clone()));
                at = entry.newer;
            }
            assert_eq!(stored, used);
            assert_eq!(store.places.len(), used.len());
            assert!(store.entries.len() <= CAPACITY);
        }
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
