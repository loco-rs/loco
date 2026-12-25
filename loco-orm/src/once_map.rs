//! A map that only grows, read without a lock.
//!
//! For what a process works out once per key and then reads on every statement: the text of a finder, a label, the
//! SQL name of a type. An entry is never changed or dropped, so a reader needs no lock and gets a reference that
//! lives as long as the map. The keys must be a finite set (a model's type, a column); never a value of a query.

use std::hash::{BuildHasher, Hash};
use std::sync::OnceLock;

use crate::error::fx::FxHasher;

/// Enough that the keys of an application's models rarely share a chain.
const BUCKETS: usize = 256;

type Link<K, V> = OnceLock<Box<Entry<K, V>>>;

struct Entry<K, V> {
    key: K,
    value: V,
    next: Link<K, V>,
}

pub struct OnceMap<K, V> {
    buckets: [Link<K, V>; BUCKETS],
}

impl<K: Hash + Eq, V> OnceMap<K, V> {
    pub(crate) const fn new() -> Self {
        Self {
            buckets: [const { OnceLock::new() }; BUCKETS],
        }
    }

    fn bucket(&self, key: &K) -> &Link<K, V> {
        let hash = std::hash::BuildHasherDefault::<FxHasher>::default().hash_one(key);
        // The high bits: the hasher ends in a multiplication, which mixes upwards.
        &self.buckets[(hash >> 56) as usize % BUCKETS]
    }

    pub(crate) fn get(&self, key: &K) -> Option<&V> {
        let mut link = self.bucket(key);
        while let Some(entry) = link.get() {
            if entry.key == *key {
                return Some(&entry.value);
            }
            link = &entry.next;
        }
        None
    }

    /// The value of `key`, made by `make` when there is none yet. `make` runs at most once per key however many
    /// threads ask, and must not use this map.
    pub(crate) fn get_or_insert_with(&self, key: K, make: impl FnOnce() -> V) -> &V {
        &self.entry(key, make).value
    }

    fn entry(&self, key: K, make: impl FnOnce() -> V) -> &Entry<K, V> {
        let mut link = self.bucket(&key);
        let mut new = Some((key, make));
        loop {
            let mut added = false;
            let entry = link.get_or_init(|| {
                added = true;
                #[allow(clippy::expect_used, reason = "taken once: the loop ends when it is")]
                let (key, make) = new.take().expect("one entry is added");
                Box::new(Entry {
                    key,
                    value: make(),
                    next: OnceLock::new(),
                })
            });
            if added || new.as_ref().is_some_and(|(key, _)| *key == entry.key) {
                return entry;
            }
            link = &entry.next;
        }
    }
}

impl<K: Hash + Eq> OnceMap<K, ()> {
    /// The one copy of `key`.
    pub(crate) fn key(&self, key: K) -> &K {
        &self.entry(key, || ()).key
    }
}

#[cfg(test)]
mod tests {
    use super::OnceMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn keys_that_share_a_bucket_keep_their_own_values() {
        let map = OnceMap::new();
        for n in 0..2000_u64 {
            assert_eq!(map.get(&n), None);
            assert_eq!(*map.get_or_insert_with(n, || n * 2), n * 2);
        }
        for n in 0..2000_u64 {
            assert_eq!(map.get(&n), Some(&(n * 2)));
            assert_eq!(*map.get_or_insert_with(n, || 0), n * 2);
        }
    }

    #[test]
    fn a_value_is_made_once_however_many_threads_ask() {
        let (map, made) = (OnceMap::new(), AtomicUsize::new(0));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for n in 0..500_u64 {
                        let value = map.get_or_insert_with(n, || {
                            made.fetch_add(1, Ordering::Relaxed);
                            n + 1
                        });
                        assert_eq!(*value, n + 1);
                    }
                });
            }
        });
        assert_eq!(made.load(Ordering::Relaxed), 500);
    }
}
