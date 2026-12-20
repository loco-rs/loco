//! The slot pool's rules, over a fake connection (D2312).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is the failing test"
)]
#![allow(
    clippy::collection_is_never_read,
    reason = "the collection exists to be dropped in order, which is what the test checks"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;

struct Fake {
    alive: Arc<AtomicBool>,
    closed: Arc<AtomicUsize>,
}

impl SlotConn for Fake {
    fn ping(&mut self) -> Fut<'_, bool> {
        let alive = self.alive.load(Ordering::SeqCst);
        Box::pin(async move { alive })
    }
    fn close(self) -> Fut<'static, ()> {
        self.closed.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {})
    }
}

struct World {
    clock: Arc<Mutex<f64>>,
    made: Arc<AtomicUsize>,
    closed: Arc<AtomicUsize>,
    alive: Arc<AtomicBool>,
}

fn pool(settings: Settings) -> (SlotPool<Fake>, World) {
    let world = World {
        clock: Arc::new(Mutex::new(1000.0)),
        made: Arc::new(AtomicUsize::new(0)),
        closed: Arc::new(AtomicUsize::new(0)),
        alive: Arc::new(AtomicBool::new(true)),
    };
    let (made, closed, alive) = (
        Arc::clone(&world.made),
        Arc::clone(&world.closed),
        Arc::clone(&world.alive),
    );
    let connect: Connector<Fake> = Arc::new(move || {
        made.fetch_add(1, Ordering::SeqCst);
        let conn = Fake {
            alive: Arc::clone(&alive),
            closed: Arc::clone(&closed),
        };
        Box::pin(async move { Ok(conn) })
    });
    let clock = Arc::clone(&world.clock);
    let tick: Clock = Arc::new(move || *clock.lock().unwrap());
    (SlotPool::new(settings, connect, tick), world)
}

fn small() -> Settings {
    Settings {
        max: Some(2),
        checkout_timeout: Duration::from_millis(100),
        max_jitter: 0.0,
        ..Settings::default()
    }
}

impl World {
    fn advance(&self, secs: f64) {
        *self.clock.lock().unwrap() += secs;
    }
}

#[tokio::test]
async fn checkout_is_lifo() {
    let (pool, _w) = pool(small());
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    let (ia, ib) = (a.id(), b.id());
    drop(a);
    drop(b);
    let first = pool.checkout().await.unwrap();
    assert_eq!(first.id(), ib, "the last returned is the first out");
    let second = pool.checkout().await.unwrap();
    assert_eq!(second.id(), ia);
}

#[tokio::test]
async fn a_full_pool_times_out_then_serves_in_order() {
    let (pool, _w) = pool(small());
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    let err = pool.checkout().await.err().unwrap();
    assert!(matches!(err, Error::PoolTimeout { .. }));
    assert_eq!(pool.stat().busy, 2);
    pool.configure(|s| s.checkout_timeout = Duration::from_secs(5));
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut tasks = Vec::new();
    for n in 0..2 {
        let (p, order) = (pool.clone(), Arc::clone(&order));
        tasks.push(tokio::spawn(async move {
            let lease = p.checkout().await.unwrap();
            order.lock().unwrap().push(n);
            drop(lease);
        }));
        // The next one queues only once this one is in the queue: no wall-clock guess.
        while pool.stat().waiting < n + 1 {
            tokio::task::yield_now().await;
        }
    }
    assert_eq!(pool.stat().waiting, 2);
    drop(a);
    drop(b);
    for t in tasks {
        t.await.unwrap();
    }
    assert_eq!(
        *order.lock().unwrap(),
        vec![0, 1],
        "first come, first served"
    );
}

#[tokio::test]
async fn unlimited_and_zero_pools() {
    let mut settings = small();
    settings.max = None;
    let (pool, _w) = pool(settings);
    let mut held = Vec::new();
    for _ in 0..12 {
        held.push(pool.checkout().await.unwrap());
    }
    assert_eq!(pool.stat().size, None);
    assert_eq!(pool.stat().busy, 12);
    let mut zero = small();
    zero.max = Some(0);
    let (pool, _w) = self::pool(zero);
    assert!(matches!(
        pool.checkout().await.err().unwrap(),
        Error::PoolTimeout { .. }
    ));
}

#[tokio::test]
async fn flush_closes_idle_slots_but_keeps_the_minimum() {
    let mut settings = small();
    settings.max = Some(4);
    settings.min = 1;
    let (pool, w) = pool(settings);
    let leases = [
        pool.checkout().await.unwrap(),
        pool.checkout().await.unwrap(),
        pool.checkout().await.unwrap(),
    ];
    drop(leases);
    w.advance(10.0);
    assert_eq!(pool.flush(Some(5.0)).await, 2, "one stays: min_connections");
    assert_eq!(pool.stat().connections, 1);
    assert_eq!(
        pool.flush(Some(-1.0)).await,
        1,
        "flush(0 or less) goes below the minimum"
    );
    assert_eq!(pool.stat().connections, 0);
    assert_eq!(w.closed.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_slot_in_use_is_not_flushed() {
    let (pool, w) = pool(small());
    let held = pool.checkout().await.unwrap();
    w.advance(1000.0);
    assert_eq!(pool.flush(Some(0.0)).await, 0);
    drop(held);
    assert_eq!(pool.flush(Some(0.0)).await, 1);
}

#[tokio::test]
async fn retire_old_connections_disconnects_but_keeps_the_slot() {
    let (pool, w) = pool(small());
    drop(pool.checkout().await.unwrap());
    w.advance(100.0);
    assert_eq!(
        pool.retire_old_connections(Some(Duration::from_secs(50)))
            .await,
        1
    );
    let slots = pool.slots();
    assert_eq!(slots.len(), 1);
    assert!(!slots[0].connected);
    assert_eq!(slots[0].connection_age, None);
    assert_eq!(w.closed.load(Ordering::SeqCst), 1);
    // The next checkout connects it again.
    let again = pool.checkout().await.unwrap();
    assert_eq!(w.made.load(Ordering::SeqCst), 2);
    drop(again);
}

#[tokio::test]
async fn recycle_retires_everything_even_without_a_max_age() {
    let (pool, w) = pool(small());
    drop(pool.checkout().await.unwrap());
    assert_eq!(pool.recycle().await, 1);
    assert!(!pool.slots()[0].connected);
    assert_eq!(w.closed.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn preconnect_connects_slots_that_may() {
    let mut settings = small();
    settings.min = 2;
    let (pool, w) = pool(settings);
    pool.activate();
    assert_eq!(pool.prepopulate().await.unwrap(), 2);
    assert_eq!(
        w.made.load(Ordering::SeqCst),
        0,
        "prepopulate makes slots, not connections"
    );
    assert!(pool
        .slots()
        .iter()
        .all(|s| s.allow_preconnect && !s.connected));
    assert_eq!(pool.preconnect().await, 2);
    assert_eq!(w.made.load(Ordering::SeqCst), 2);
    assert!(pool.slots().iter().all(|s| s.connected && s.verified));
}

#[tokio::test]
async fn keep_alive_disconnects_a_dead_connection() {
    let (pool, w) = pool(small());
    drop(pool.checkout().await.unwrap());
    w.advance(700.0);
    w.alive.store(false, Ordering::SeqCst);
    assert_eq!(pool.keep_alive(Some(Duration::from_secs(600))).await, 1);
    assert!(!pool.slots()[0].connected);
}

#[tokio::test]
async fn keep_alive_leaves_a_recently_active_connection() {
    let (pool, w) = pool(small());
    drop(pool.checkout().await.unwrap());
    w.advance(10.0);
    assert_eq!(pool.keep_alive(Some(Duration::from_secs(600))).await, 0);
}

#[tokio::test]
async fn stat_counts_busy_idle_dead_and_waiting() {
    let (pool, _w) = pool(small());
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    drop(b);
    a.abandon();
    let stat = pool.stat();
    assert_eq!(
        (stat.connections, stat.busy, stat.dead, stat.idle),
        (2, 0, 1, 1)
    );
    pool.reap();
    let stat = pool.stat();
    assert_eq!((stat.connections, stat.dead), (1, 0));
}

#[tokio::test]
async fn a_failed_connect_leaves_no_slot() {
    let connect: Connector<Fake> =
        Arc::new(|| Box::pin(async { Err(Error::Configuration("refused".to_owned())) }));
    let tick: Clock = Arc::new(|| 0.0);
    let pool = SlotPool::new(small(), connect, tick);
    assert!(pool.checkout().await.is_err());
    assert_eq!(pool.stat().connections, 0);
}

#[tokio::test]
async fn a_discarded_lease_frees_its_place_for_a_waiter() {
    let (pool, _w) = pool(Settings {
        max: Some(1),
        checkout_timeout: Duration::from_secs(5),
        max_jitter: 0.0,
        ..Settings::default()
    });
    let mut held = pool.checkout().await.unwrap();
    let waiting = {
        let pool = pool.clone();
        tokio::spawn(async move { pool.checkout().await.map(|l| l.id()) })
    };
    while pool.stat().waiting < 1 {
        tokio::task::yield_now().await;
    }
    held.discard();
    drop(held);
    let id = waiting.await.unwrap().unwrap();
    assert_eq!(pool.stat().connections, 1);
    assert!(id > 1, "a new slot, not the discarded one");
}

#[tokio::test]
async fn jitter_shortens_each_slots_durations() {
    let mut settings = small();
    settings.max_jitter = 1.0;
    let (pool, _w) = pool(settings);
    let a = pool.checkout().await.unwrap();
    let jitter = pool.slots()[0].pool_jitter;
    assert!((0.0..=1.0).contains(&jitter));
    drop(a);
}

#[tokio::test]
async fn disconnect_waits_for_leases_and_times_out() {
    let (pool, world) = pool(small());
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    drop(b);
    // `a` never returns: the plain form fails and leaves the pool as it was.
    let err = pool.disconnect_all(false, false).await.unwrap_err();
    assert!(matches!(err, Error::ExclusiveConnectionTimeout { .. }));
    assert_eq!(pool.stat().connections, 2);
    assert_eq!(world.closed.load(Ordering::SeqCst), 0);
    // A lease returned meanwhile lets it finish.
    let p = pool.clone();
    let waiter = tokio::spawn(async move { p.disconnect_all(false, false).await });
    // The group action is queued (it counts among the waiting) before the lease comes back.
    while pool.stat().waiting < 1 {
        tokio::task::yield_now().await;
    }
    drop(a);
    waiter.await.unwrap().unwrap();
    assert_eq!(pool.stat().connections, 0);
    assert_eq!(world.closed.load(Ordering::SeqCst), 2);
    // The bang form takes a lease that stays out.
    let held = pool.checkout().await.unwrap();
    pool.disconnect_all(true, false).await.unwrap();
    assert_eq!(pool.stat().connections, 0);
    drop(held);
}

#[tokio::test]
async fn gauge_tracks_the_pool_with_no_lock() {
    let (pool, _w) = pool(small());
    let g = pool.gauge();
    assert_eq!(
        (
            g.closed,
            g.size,
            g.connections,
            g.connected,
            g.busy,
            g.waiting
        ),
        (false, Some(2), 0, 0, 0, 0)
    );
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    let g = pool.gauge();
    assert_eq!((g.connections, g.connected, g.busy), (2, 2, 2));
    pool.configure(|s| s.checkout_timeout = Duration::from_secs(5));
    let p = pool.clone();
    let waiter = tokio::spawn(async move { p.checkout().await.map(|l| l.id()) });
    while pool.gauge().waiting < 1 {
        tokio::task::yield_now().await;
    }
    assert_eq!(pool.stat().waiting, 1);
    drop(a);
    waiter.await.unwrap().unwrap();
    drop(b);
    let g = pool.gauge();
    assert_eq!(
        (g.connections, g.connected, g.busy, g.waiting),
        (2, 2, 0, 0)
    );
    pool.set_max(None);
    assert_eq!(pool.gauge().size, None);
    pool.disconnect_all(false, false).await.unwrap();
    let g = pool.gauge();
    assert_eq!((g.connections, g.connected, g.busy), (0, 0, 0));
    pool.discard().await;
    assert!(pool.gauge().closed);
}
