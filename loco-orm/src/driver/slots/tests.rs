//! The slot pool's rules, over a fake connection.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is the failing test"
)]
#![allow(clippy::collection_is_never_read, reason = "test checks drop order")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::error::{ConnectFailure, ConnectReason};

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

/// A caller that comes later never gets a connection before the ones already waiting, whether the
/// place comes free by a return or by a connection that is closed.
#[tokio::test]
async fn nobody_overtakes_the_callers_already_waiting() {
    let mut settings = small();
    settings.max = Some(1);
    settings.checkout_timeout = Duration::from_secs(60);
    let (pool, _w) = pool(settings);
    let order = Arc::new(Mutex::new(Vec::new()));
    let queue = |n: usize| {
        let (p, order) = (pool.clone(), Arc::clone(&order));
        tokio::spawn(async move {
            let lease = p.checkout().await.unwrap();
            order.lock().unwrap().push(n);
            lease
        })
    };
    let mut held = pool.checkout().await.unwrap();
    let mut waiting = std::collections::VecDeque::new();
    for n in 0..4 {
        waiting.push_back(queue(n));
        while pool.stat().waiting < n + 1 {
            tokio::task::yield_now().await;
        }
    }
    for n in 4..12 {
        // The place comes free and a newcomer asks at once, before the first waiter has run.
        if n % 2 == 0 {
            drop(held);
        } else {
            held.discard();
            drop(held);
        }
        {
            let mut newcomer = std::pin::pin!(pool.checkout());
            assert!(
                futures_util::poll!(newcomer.as_mut()).is_pending(),
                "a newcomer took the place of a caller already waiting"
            );
        }
        waiting.push_back(queue(n));
        held = waiting.pop_front().unwrap().await.unwrap();
        assert_eq!(*order.lock().unwrap(), (0..=n - 4).collect::<Vec<_>>());
        while pool.stat().waiting < 4 {
            tokio::task::yield_now().await;
        }
    }
    drop(held);
    for t in waiting {
        drop(t.await.unwrap());
    }
    assert_eq!(*order.lock().unwrap(), (0..12).collect::<Vec<_>>());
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

/// A connection to a pretend server: a statement on it runs until it is cancelled.
struct Remote {
    key: i64,
    server: Arc<Server>,
}

#[derive(Default)]
struct Server {
    /// The connections with a statement running.
    running: Mutex<Vec<i64>>,
    /// Open connections, and the most there ever were.
    open: Mutex<(usize, usize)>,
    keys: AtomicUsize,
    /// Cancels do nothing.
    deaf: AtomicBool,
    /// Cancels do not arrive (with `deaf`).
    unreachable: AtomicBool,
    /// Reads of a connection with a statement running.
    early: AtomicUsize,
}

impl Server {
    fn runs(&self, key: i64) -> bool {
        self.running.lock().unwrap().contains(&key)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.server.open.lock().unwrap().0 -= 1;
    }
}

impl SlotConn for Remote {
    fn ping(&mut self) -> Fut<'_, bool> {
        Box::pin(async move {
            if self.server.runs(self.key) {
                self.server.early.fetch_add(1, Ordering::SeqCst);
            }
            while self.server.runs(self.key) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            true
        })
    }
    fn close(self) -> Fut<'static, ()> {
        Box::pin(async move { drop(self) })
    }
    fn cancel_key(&self) -> Option<i64> {
        Some(self.key)
    }
}

fn remote(settings: Settings) -> (SlotPool<Remote>, Arc<Server>) {
    let server = Arc::new(Server::default());
    let at = Arc::clone(&server);
    let connect: Connector<Remote> = Arc::new(move || {
        let server = Arc::clone(&at);
        Box::pin(async move {
            {
                let mut open = server.open.lock().unwrap();
                open.0 += 1;
                open.1 = open.1.max(open.0);
            }
            let key = i64::try_from(server.keys.fetch_add(1, Ordering::SeqCst)).unwrap();
            Ok(Remote { key, server })
        })
    });
    let at = Arc::clone(&server);
    let wire = Wire {
        no_answer: Some(Arc::new(|_| Error::PoolClosed)),
        cancel: Some(Arc::new(move |key| {
            let server = Arc::clone(&at);
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                if !server.deaf.load(Ordering::SeqCst) {
                    server.running.lock().unwrap().retain(|k| *k != key);
                }
                !server.unreachable.load(Ordering::SeqCst)
            })
        })),
        cancel_limit: Duration::from_secs(1),
        lost: None,
        file: false,
    };
    let clock: Clock = Arc::new(|| 1000.0);
    (SlotPool::wired(settings, connect, wire, clock), server)
}

/// Long enough that only a place that never comes free runs into it.
fn patient() -> Settings {
    Settings {
        checkout_timeout: Duration::from_secs(30),
        ..small()
    }
}

fn start(lease: &mut Lease<Remote>, server: &Server) {
    let flight = lease.flight();
    server.running.lock().unwrap().push(flight.key);
    drop(flight);
}

/// The caller goes away with its statement running: the statement ends before anyone else gets
/// the place, on another connection, and the pool is as large as before and never larger.
#[tokio::test]
async fn a_connection_with_a_running_statement_is_never_handed_out() {
    let (pool, server) = remote(patient());
    for _ in 0..5 {
        let (mut a, mut b) = (
            pool.checkout().await.unwrap(),
            pool.checkout().await.unwrap(),
        );
        let keys = [a.key, b.key];
        start(&mut a, &server);
        start(&mut b, &server);
        drop((a, b));
        let (c, d) = (
            pool.checkout().await.unwrap(),
            pool.checkout().await.unwrap(),
        );
        for next in [&c, &d] {
            assert!(!keys.contains(&next.key), "a busy connection came back");
        }
        assert!(server.running.lock().unwrap().is_empty());
    }
    assert_eq!(server.open.lock().unwrap().1, 2, "the pool grew");
}

/// The caller stays and runs another statement: the first one is over by then.
#[tokio::test]
async fn a_held_connection_recovers_after_its_statement_was_cancelled() {
    let (pool, server) = remote(patient());
    let mut lease = pool.checkout().await.unwrap();
    let key = lease.key;
    start(&mut lease, &server);
    assert!(lease.is_adrift());
    assert!(lease.recover().await);
    assert!(!lease.is_adrift());
    assert!(!server.runs(key));
    drop(lease);
    assert_eq!(
        pool.checkout().await.unwrap().key,
        key,
        "it is clean: reused"
    );
}

/// A server that ignores the cancel does not keep the place for ever.
#[tokio::test]
async fn a_statement_that_cannot_be_stopped_frees_its_place_after_the_limit() {
    let (pool, server) = remote(Settings {
        max: Some(1),
        ..patient()
    });
    server.deaf.store(true, Ordering::SeqCst);
    let mut lease = pool.checkout().await.unwrap();
    let key = lease.key;
    start(&mut lease, &server);
    drop(lease);
    let next = pool.checkout().await.unwrap();
    assert_ne!(next.key, key);
}

/// Rows may still be coming: the connection is not read before the server was told to stop, and not
/// at all when it cannot be told.
#[tokio::test]
async fn a_running_statement_is_not_read_before_it_was_cancelled() {
    let (pool, server) = remote(Settings {
        max: Some(1),
        ..patient()
    });
    for unreachable in [false, true] {
        server.deaf.store(unreachable, Ordering::SeqCst);
        server.unreachable.store(unreachable, Ordering::SeqCst);
        let mut lease = pool.checkout().await.unwrap();
        let key = lease.key;
        start(&mut lease, &server);
        drop(lease);
        assert_ne!(pool.checkout().await.unwrap().key, key);
        let mut lease = pool.checkout().await.unwrap();
        start(&mut lease, &server);
        assert_eq!(lease.recover().await, !unreachable);
        drop(lease);
    }
    assert_eq!(server.early.load(Ordering::SeqCst), 0);
}

/// The server missed the client deadline and still holds the only place: a waiter is told that,
/// not that every connection is in use.
#[tokio::test]
async fn a_silent_server_is_the_reason_for_the_wait() {
    let (pool, server) = remote(Settings {
        max: Some(1),
        ..small()
    });
    server.deaf.store(true, Ordering::SeqCst);
    let mut lease = pool.checkout().await.unwrap();
    server.running.lock().unwrap().push(lease.key);
    lease.flight().land(End::Expired);
    drop(lease);
    let err = pool.checkout().await.err().unwrap();
    assert!(matches!(err, Error::PoolClosed), "{err:?}");
}

/// The same when that connection is given up just before the wait ends; a wait that began later has
/// nothing to do with it.
#[tokio::test]
async fn a_server_silent_until_just_now_is_still_the_reason() {
    let (pool, server) = remote(Settings {
        max: Some(1),
        ..small()
    });
    server.deaf.store(true, Ordering::SeqCst);
    let mut lease = pool.checkout().await.unwrap();
    server.running.lock().unwrap().push(lease.key);
    let started = Instant::now();
    lease.flight().land(End::Expired);
    drop(lease);
    while pool.inner.closing.load(Ordering::Acquire) > 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let short = Duration::from_millis(2);
    let err = pool.timeout_error(short, started);
    assert!(matches!(err, Error::PoolClosed), "{err:?}");
    let err = pool.timeout_error(short, Instant::now());
    assert!(matches!(err, Error::PoolTimeout { .. }), "{err:?}");
}

/// The check of a released connection gets no answer and holds the only place: a waiter is told
/// that the server is silent.
#[tokio::test]
async fn an_unanswered_check_after_release_is_the_reason_for_the_wait() {
    let (pool, _server) = remote(Settings {
        max: Some(1),
        ..small()
    });
    pool.set_after_release(Arc::new(|_| Box::pin(std::future::pending())));
    drop(pool.checkout().await.unwrap());
    let err = pool.checkout().await.err().unwrap();
    assert!(matches!(err, Error::PoolClosed), "{err:?}");
}

/// The caller goes away when the server has finished and only the answer was unread: the connection
/// is closed at once, and the cancel, which would need a connection of its own, is taken back.
#[tokio::test]
async fn a_statement_that_has_ended_needs_no_cancel() {
    let (pool, _server) = remote(Settings {
        max: Some(1),
        ..patient()
    });
    let mut lease = pool.checkout().await.unwrap();
    let key = lease.key;
    drop(lease.flight().brief(true));
    let taken_back = Arc::new(AtomicBool::new(false));
    let never = NotifyOnDrop(Arc::clone(&taken_back));
    lease.adrift.as_mut().unwrap().cancel = Some(tokio::spawn(async move {
        let _never = never;
        std::future::pending::<bool>().await
    }));
    drop(lease);
    let next = pool.checkout().await.unwrap();
    assert_ne!(next.key, key);
    assert!(taken_back.load(Ordering::SeqCst));
}

struct NotifyOnDrop(Arc<AtomicBool>);

impl Drop for NotifyOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A pool whose first connections fail for the reasons in `failures`, in order.
fn failing(settings: Settings, failures: &[ConnectReason]) -> (SlotPool<Fake>, Arc<AtomicUsize>) {
    let tried = Arc::new(AtomicUsize::new(0));
    let (count, failures) = (Arc::clone(&tried), failures.to_vec());
    let connect: Connector<Fake> = Arc::new(move || {
        let failure = failures.get(count.fetch_add(1, Ordering::SeqCst)).copied();
        Box::pin(async move {
            match failure {
                Some(reason) => Err(Error::ConnectionNotEstablished(Box::new(ConnectFailure {
                    reason,
                    host: "db".to_owned(),
                    port: 5432,
                    database: "shop".to_owned(),
                    message: String::new(),
                }))),
                None => Ok(Fake {
                    alive: Arc::new(AtomicBool::new(true)),
                    closed: Arc::default(),
                }),
            }
        })
    });
    (SlotPool::new(settings, connect, Arc::new(|| 0.0)), tried)
}

/// Rails' `checkout_timeout` is for a free place: a server that is not there fails the checkout now.
#[tokio::test]
async fn a_checkout_does_not_wait_for_a_server_that_is_not_there() {
    for reason in [ConnectReason::Refused, ConnectReason::Unreachable] {
        let (pool, tried) = failing(
            Settings {
                checkout_timeout: Duration::from_secs(5),
                ..small()
            },
            &[reason],
        );
        let err = pool.checkout().await.err().unwrap();
        assert!(
            matches!(&err, Error::ConnectionNotEstablished(f) if f.reason == reason),
            "{err:?}"
        );
        assert_eq!(tried.load(Ordering::SeqCst), 1, "{reason:?}");
        assert_eq!(pool.size(), 0, "the place is free again");
    }
}

#[tokio::test]
async fn a_checkout_tries_again_what_passes_by_itself() {
    for reason in [
        ConnectReason::NotReady,
        ConnectReason::TooManyClients,
        ConnectReason::Interrupted,
    ] {
        let (pool, tried) = failing(
            Settings {
                checkout_timeout: Duration::from_secs(5),
                ..small()
            },
            &[reason],
        );
        pool.checkout().await.unwrap();
        assert_eq!(tried.load(Ordering::SeqCst), 2, "{reason:?}");
    }
}

/// A busy disk is not a server that does not answer: only the latter is given up.
#[tokio::test(start_paused = true)]
async fn opening_a_file_takes_as_long_as_it_takes() {
    for file in [true, false] {
        let connect: Connector<Fake> = Arc::new(|| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok(Fake {
                    alive: Arc::new(AtomicBool::new(true)),
                    closed: Arc::new(AtomicUsize::new(0)),
                })
            })
        });
        let wire = Wire {
            file,
            ..Wire::default()
        };
        let clock: Clock = Arc::new(|| 1000.0);
        let pool = SlotPool::wired(small(), connect, wire, clock);
        let opened = pool.checkout().await;
        assert_eq!(opened.is_ok(), file, "{:?}", opened.err());
        if let Ok(mut lease) = opened {
            lease.reopen().await.unwrap();
        }
    }
}
