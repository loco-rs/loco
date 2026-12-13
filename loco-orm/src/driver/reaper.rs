//! Rails' `ConnectionPool::Reaper` (D2312): the background maintenance of pools. One task per
//! frequency (and runtime) looks after every pool registered at that frequency; a pool that is
//! gone or discarded is dropped from it, and the task ends with its last pool
//! (`abstract/connection_pool/reaper.rb`).

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

/// A boxed future.
pub type BoxFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// What the reaper does to a pool (Rails: the methods it calls on `ConnectionPool`).
pub trait Maintainable: Send + Sync {
    /// Return the leases of tasks that are gone.
    fn reap(&self) -> BoxFuture<'_>;
    /// Close the idle slots idle too long.
    fn flush(&self) -> BoxFuture<'_>;
    /// Open slots up to the minimum.
    fn prepopulate(&self) -> BoxFuture<'_>;
    /// Disconnect slots past their maximum age.
    fn retire_old_connections(&self) -> BoxFuture<'_>;
    /// Ping the quiet slots.
    fn keep_alive(&self) -> BoxFuture<'_>;
    /// Connect the slots that may preconnect.
    fn preconnect(&self) -> BoxFuture<'_>;
    /// A discarded pool is no longer looked after.
    fn discarded(&self) -> bool;
    /// Whether there is anything to look after.
    fn maintainable(&self) -> bool;
}

type Key = (tokio::runtime::Id, u64);

struct Entry {
    alive: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
    pools: Vec<Weak<dyn Maintainable>>,
}

fn registry() -> MutexGuard<'static, HashMap<Key, Entry>> {
    static REGISTRY: OnceLock<Mutex<HashMap<Key, Entry>>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn key(frequency: f64) -> Option<Key> {
    let id = tokio::runtime::Handle::try_current().ok()?.id();
    Some((id, frequency.to_bits()))
}

/// The task of one frequency, as `Reaper.threads[frequency]` is in Rails.
#[derive(Clone)]
pub struct ReaperThread {
    alive: Arc<AtomicBool>,
}

impl ReaperThread {
    /// Rails `thread.alive?`.
    #[must_use]
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

/// A pool's reaper (Rails `pool.reaper`).
pub struct Reaper {
    pool: Arc<dyn Maintainable>,
    frequency: Option<f64>,
}

impl Reaper {
    /// A reaper for `pool` running every `frequency` seconds (`None`: never).
    #[must_use]
    pub fn new(pool: Arc<dyn Maintainable>, frequency: Option<f64>) -> Self {
        Self { pool, frequency }
    }

    /// `reaper.frequency`.
    #[must_use]
    pub const fn frequency(&self) -> Option<f64> {
        self.frequency
    }

    /// Register the pool with the task of its frequency, which starts if it is not running (Rails `Reaper#run`).
    /// Needs a runtime; without a frequency, or a positive one, nothing happens.
    pub fn run(&self) {
        let Some(frequency) = self.frequency.filter(|f| *f > 0.0 && f.is_finite()) else {
            return;
        };
        let Some(key) = key(frequency) else { return };
        let mut reg = registry();
        let running = reg
            .get(&key)
            .is_some_and(|e| e.alive.load(Ordering::SeqCst) && !e.task.is_finished());
        if !running {
            let alive = Arc::new(AtomicBool::new(true));
            let task = tokio::spawn(reap_loop(key, frequency, Arc::clone(&alive)));
            reg.insert(
                key,
                Entry {
                    alive,
                    task,
                    pools: Vec::new(),
                },
            );
        }
        if let Some(entry) = reg.get_mut(&key) {
            entry.pools.push(Arc::downgrade(&self.pool));
        }
    }

    /// Whether `pool` is registered with a reaper of this runtime (Rails `Reaper.@pools`).
    #[must_use]
    pub fn registered(pool: &Arc<dyn Maintainable>) -> bool {
        let Some(id) = tokio::runtime::Handle::try_current().ok().map(|h| h.id()) else {
            return false;
        };
        registry()
            .iter()
            .filter(|((rid, _), _)| *rid == id)
            .any(|(_, e)| e.pools.iter().any(|w| ptr_is(w, pool)))
    }

    /// The task running at `frequency` seconds in this runtime (Rails `Reaper.@threads[frequency]`).
    #[must_use]
    pub fn thread(frequency: f64) -> Option<ReaperThread> {
        let key = key(frequency)?;
        registry().get(&key).map(|e| ReaperThread {
            alive: Arc::clone(&e.alive),
        })
    }

    /// Rails `Reaper.discard_pool`: forget `pool`; a frequency left with no pool loses its task.
    pub fn discard_pool(pool: &Arc<dyn Maintainable>) {
        let mut reg = registry();
        let mut empty = Vec::new();
        for (key, entry) in reg.iter_mut() {
            entry
                .pools
                .retain(|w| w.strong_count() > 0 && !ptr_is(w, pool));
            if entry.pools.is_empty() {
                empty.push(*key);
            }
        }
        for key in empty {
            if let Some(entry) = reg.remove(&key) {
                entry.alive.store(false, Ordering::SeqCst);
                entry.task.abort();
            }
        }
    }
}

fn ptr_is(weak: &Weak<dyn Maintainable>, pool: &Arc<dyn Maintainable>) -> bool {
    std::ptr::addr_eq(weak.as_ptr(), Arc::as_ptr(pool))
}

async fn reap_loop(key: Key, frequency: f64, alive: Arc<AtomicBool>) {
    let every = Duration::from_secs_f64(frequency);
    loop {
        tokio::time::sleep(every).await;
        let pools: Vec<Arc<dyn Maintainable>> = {
            let mut reg = registry();
            let Some(entry) = reg.get_mut(&key) else {
                alive.store(false, Ordering::SeqCst);
                return;
            };
            // Pools that are gone or discarded drop out; the last one takes the task with it.
            entry
                .pools
                .retain(|w| w.upgrade().is_some_and(|p| !p.discarded()));
            if entry.pools.is_empty() {
                reg.remove(&key);
                alive.store(false, Ordering::SeqCst);
                return;
            }
            let live: Vec<Arc<dyn Maintainable>> = entry
                .pools
                .iter()
                .filter_map(Weak::upgrade)
                .filter(|p| p.maintainable())
                .collect();
            drop(reg);
            live
        };
        for pool in pools {
            pool.reap().await;
            pool.flush().await;
            pool.prepopulate().await;
            pool.retire_old_connections().await;
            pool.keep_alive().await;
            pool.preconnect().await;
        }
    }
}
