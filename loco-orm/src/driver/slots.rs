//! Rails-shaped connection slots (D2312): the bookkeeping of `ActiveRecord::ConnectionAdapters::ConnectionPool`
//! in front of a driver connection.
//!
//! A pool holds *slots*, Rails' adapter objects: a slot exists before it is connected (a lazy connect),
//! remembers when it connected (`connected_since`), when it last talked to the server (`last_activity`),
//! when it was last returned (`idle_since`), whether a background `preconnect` may connect it
//! (`allow_preconnect`) and a jitter of its own (`pool_jitter`). A checkout takes the most recently
//! returned slot (LIFO, `test_checkout_order_is_lifo`); callers waiting for a slot are served in the
//! order they came (`test_checkout_fairness`); a pool may be unlimited (`nil` / `-1`) or hold none (`0`).
//! `flush`, `retire_old_connections`, `keep_alive`, `preconnect`, `prepopulate`, `recycle` and `stat`
//! are the methods of the same names in `abstract/connection_pool.rb`.
//!
//! The pool is generic over the connection `C` so its rules are tested without a database.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use crate::error::{Error, Result};

/// A boxed future.
pub(crate) type Fut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A slot a checkout holds before it is a [`Lease`].
struct Held<'a, C: SlotConn> {
    pool: &'a SlotPool<C>,
    id: u64,
    armed: bool,
}

impl<C: SlotConn> Drop for Held<'_, C> {
    fn drop(&mut self) {
        if self.armed {
            self.pool.remove(self.id);
        }
    }
}

/// A caller queued for a slot. If it is dropped after a slot was sent to it, the slot is not lost.
struct Queued<'a, C: SlotConn> {
    pool: &'a SlotPool<C>,
    rx: oneshot::Receiver<Grant<C>>,
}

impl<C: SlotConn> Drop for Queued<'_, C> {
    fn drop(&mut self) {
        self.rx.close();
        match self.rx.try_recv() {
            Ok(Grant::Room(id)) => self.pool.remove(id),
            Ok(Grant::Slot(id, raw)) => self.pool.checkin(id, raw),
            Err(_) => {}
        }
    }
}

/// How long a checkout may take, and since when.
#[derive(Clone, Copy)]
struct Wait {
    timeout: Duration,
    started: Instant,
}

impl Wait {
    fn left(self) -> Duration {
        self.timeout.saturating_sub(self.started.elapsed())
    }

    fn timeout_error(self) -> Error {
        Error::PoolTimeout {
            timeout: self.timeout,
            waited: self.started.elapsed(),
        }
    }
}

/// What the pool needs from a connection.
pub(crate) trait SlotConn: Send + 'static {
    /// Whether the connection still answers (Rails `active?`).
    fn ping(&mut self) -> Fut<'_, bool>;
    /// Close it (Rails `disconnect!`).
    fn close(self) -> Fut<'static, ()>;
    /// The server's process number for this connection, where the server has one (PostgreSQL).
    fn backend_pid(&mut self) -> Fut<'_, Option<i64>> {
        Box::pin(async { None })
    }
}

/// How a slot opens its connection.
pub(crate) type Connector<C> = Arc<dyn Fn() -> Fut<'static, Result<C>> + Send + Sync>;

/// Run when a lease is returned, on the connection: `false` closes it instead of pooling it.
pub(crate) type AfterRelease<C> = Arc<dyn for<'a> Fn(&'a mut C) -> Fut<'a, bool> + Send + Sync>;

/// The clock the pool reads, in seconds from an arbitrary start (Rails' `CLOCK_MONOTONIC`).
pub(crate) type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// A clock on the process's monotonic time.
pub(crate) fn monotonic() -> Clock {
    let start = Instant::now();
    Arc::new(move || start.elapsed().as_secs_f64())
}

/// The pool's settings; read on every operation, so they may change while it runs.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    /// Most slots; `None` is unlimited. `Some(0)` holds none.
    pub max: Option<usize>,
    /// Slots `prepopulate` keeps, and `flush` does not go below.
    pub min: usize,
    pub checkout_timeout: Duration,
    /// `flush` closes slots idle at least this long; `None` disables.
    pub idle_timeout: Option<Duration>,
    /// `retire_old_connections` closes a slot connected this long; `None` is forever.
    pub max_age: Option<Duration>,
    /// `keep_alive` pings a slot silent this long; `None` disables.
    pub keepalive: Option<Duration>,
    /// Each slot draws its own `rand * max_jitter` (clamped to 0..=1) and counts a duration as
    /// `duration * (1 - jitter)`.
    pub max_jitter: f64,
    /// Ping a slot on every checkout (sqlx `test_before_acquire`); otherwise only one idle a while.
    pub always_verify: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max: Some(5),
            min: 0,
            checkout_timeout: Duration::from_secs(5),
            idle_timeout: Some(Duration::from_secs(300)),
            max_age: None,
            keepalive: Some(Duration::from_secs(600)),
            max_jitter: 0.2,
            always_verify: false,
        }
    }
}

/// Rails' `pool.stat`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stat {
    /// The pool's size; `None` is unlimited.
    pub size: Option<usize>,
    pub connections: usize,
    pub busy: usize,
    pub dead: usize,
    pub idle: usize,
    pub waiting: usize,
    pub checkout_timeout: Duration,
}

/// What a maintenance step did to a slot's connection.
enum Touch {
    /// Nothing the slot's times should show.
    Nothing,
    /// It was just connected.
    Connected,
    /// It answered a ping.
    Pinged,
}

/// A bookkeeping field of a slot a test may set (Rails `instance_variable_set`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Tweak {
    IdleSince(f64),
    LastActivity(f64),
    ConnectedSince(f64),
    Jitter(f64),
}

/// What the pool knows of one slot.
#[derive(Clone, Debug)]
pub(crate) struct SlotInfo {
    pub id: u64,
    pub in_use: bool,
    pub connected: bool,
    /// Seconds since it connected; `-inf` age is `f64::INFINITY` after a forced retirement.
    pub connection_age: Option<f64>,
    pub seconds_since_last_activity: Option<f64>,
    pub seconds_idle: f64,
    pub allow_preconnect: bool,
    pub verified: bool,
    pub pool_jitter: f64,
}

struct Meta {
    id: u64,
    in_use: bool,
    /// The owner of a lease that its task abandoned without returning it (Rails: a dead thread).
    abandoned: bool,
    connected_since: Option<f64>,
    last_activity: Option<f64>,
    idle_since: f64,
    allow_preconnect: bool,
    verified: bool,
    jitter: f64,
    /// Held while the slot is idle and connected.
    raw: Option<Box<dyn std::any::Any + Send>>,
}

/// What a waiter is given.
enum Grant<C> {
    /// A returned slot, connected or not.
    Slot(u64, Option<C>),
    /// A new slot, already counted: connect it.
    Room(u64),
}

struct State<C> {
    metas: Vec<Meta>,
    /// Idle slot ids, the most recently returned last.
    available: Vec<u64>,
    waiters: VecDeque<(u64, oneshot::Sender<Grant<C>>)>,
    /// Slots taken out for maintenance: they count as in use.
    maintaining: usize,
    next_waiter: u64,
    activated: bool,
}

struct Inner<C: SlotConn> {
    state: Mutex<State<C>>,
    settings: Mutex<Settings>,
    connect: Connector<C>,
    after_release: Mutex<Option<AfterRelease<C>>>,
    clock: Mutex<Clock>,
    closed: AtomicBool,
    /// Connections being closed in the background.
    closing: std::sync::atomic::AtomicUsize,
    next_id: AtomicU64,
    rng: AtomicU64,
}

/// The pool.
pub(crate) struct SlotPool<C: SlotConn> {
    inner: Arc<Inner<C>>,
}

impl<C: SlotConn> Clone for SlotPool<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl<C: SlotConn> Inner<C> {
    fn now(&self) -> f64 {
        let clock = lock(&self.clock).clone();
        clock()
    }

    fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// A number in `0.0..1.0`: splitmix64 over a counter, seeded from the clock once.
    fn random(&self) -> f64 {
        let mut x = self
            .rng
            .fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)
            .wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn new_meta(&self, max_jitter: f64) -> Meta {
        Meta {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            in_use: true,
            abandoned: false,
            connected_since: None,
            last_activity: None,
            idle_since: self.now(),
            allow_preconnect: false,
            verified: false,
            jitter: self.random() * max_jitter.clamp(0.0, 1.0),
            raw: None,
        }
    }

    fn info(&self, m: &Meta) -> SlotInfo {
        let now = self.now();
        let connected = m.connected_since.is_some();
        SlotInfo {
            id: m.id,
            in_use: m.in_use,
            connected,
            connection_age: m.connected_since.map(|t| now - t),
            seconds_since_last_activity: m.last_activity.filter(|_| connected).map(|t| now - t),
            seconds_idle: if m.in_use { 0.0 } else { now - m.idle_since },
            allow_preconnect: m.allow_preconnect,
            verified: m.verified,
            pool_jitter: m.jitter,
        }
    }
}

impl<C: SlotConn> SlotPool<C> {
    pub(crate) fn new(settings: Settings, connect: Connector<C>, clock: Clock) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x5DEE_CE66, |d| d.as_nanos() as u64);
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(State {
                    metas: Vec::new(),
                    available: Vec::new(),
                    waiters: VecDeque::new(),
                    maintaining: 0,
                    next_waiter: 0,
                    activated: false,
                }),
                settings: Mutex::new(settings),
                connect,
                after_release: Mutex::new(None),
                clock: Mutex::new(clock),
                closed: AtomicBool::new(false),
                closing: std::sync::atomic::AtomicUsize::new(0),
                next_id: AtomicU64::new(1),
                rng: AtomicU64::new(seed),
            }),
        }
    }

    pub(crate) fn settings(&self) -> Settings {
        self.inner.settings()
    }

    /// Change the settings (tests, `ConnectOptions` applied later).
    #[allow(dead_code)]
    pub(crate) fn configure(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut lock(&self.inner.settings));
    }

    pub(crate) fn now(&self) -> f64 {
        self.inner.now()
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Slots, connected or not (sqlx `size`, for the driver's counters).
    pub(crate) fn size(&self) -> usize {
        lock(&self.inner.state).metas.len()
    }

    /// Slots idle in the pool.
    pub(crate) fn num_idle(&self) -> usize {
        lock(&self.inner.state).available.len()
    }

    /// The hook a returned connection passes before it is pooled.
    pub(crate) fn set_after_release(&self, hook: AfterRelease<C>) {
        *lock(&self.inner.after_release) = Some(hook);
    }

    /// Rails' `Reaper`: every `every`, return abandoned leases and close old and idle slots, keep
    /// the minimum, connect the ones that may, and ping the quiet ones. It ends with the pool.
    pub(crate) fn start_reaper(&self, every: Duration) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let Some(inner) = weak.upgrade() else { return };
                let pool = Self { inner };
                if pool.is_closed() {
                    return;
                }
                pool.maintain_once().await;
            }
        });
    }

    /// One pass of the reaper.
    pub(crate) async fn maintain_once(&self) {
        let settings = self.inner.settings();
        self.reap();
        self.flush(settings.idle_timeout.map(|d| d.as_secs_f64()))
            .await;
        self.retire_old_connections(settings.max_age).await;
        let _ = self.prepopulate().await;
        self.preconnect().await;
        self.keep_alive(settings.keepalive).await;
    }

    /// Rails `pool.activate`: the pool is wanted, so `prepopulate` may keep its minimum.
    pub(crate) fn activate(&self) {
        lock(&self.inner.state).activated = true;
    }

    pub(crate) fn activated(&self) -> bool {
        lock(&self.inner.state).activated
    }

    pub(crate) fn set_activated(&self, on: bool) {
        lock(&self.inner.state).activated = on;
    }

    /// Every slot, leased or not (Rails `pool.connections`).
    pub(crate) fn slots(&self) -> Vec<SlotInfo> {
        let state = lock(&self.inner.state);
        state.metas.iter().map(|m| self.inner.info(m)).collect()
    }

    /// Rails `pool.stat`.
    pub(crate) fn stat(&self) -> Stat {
        let settings = self.inner.settings();
        let state = lock(&self.inner.state);
        let busy = state
            .metas
            .iter()
            .filter(|m| m.in_use && !m.abandoned)
            .count();
        Stat {
            size: settings.max,
            connections: state.metas.len(),
            busy,
            dead: state
                .metas
                .iter()
                .filter(|m| m.in_use && m.abandoned)
                .count(),
            idle: state.metas.iter().filter(|m| !m.in_use).count(),
            waiting: state.waiters.len(),
            checkout_timeout: settings.checkout_timeout,
        }
    }

    /// Slots open: connected ones, leased or idle.
    #[allow(dead_code)]
    pub(crate) fn connected_count(&self) -> usize {
        let state = lock(&self.inner.state);
        state
            .metas
            .iter()
            .filter(|m| m.connected_since.is_some())
            .count()
    }

    /// Set a bookkeeping field of slot `id`.
    pub(crate) fn tweak(&self, id: u64, what: Tweak) {
        if let Some(m) = lock(&self.inner.state)
            .metas
            .iter_mut()
            .find(|m| m.id == id)
        {
            match what {
                Tweak::IdleSince(t) => m.idle_since = t,
                Tweak::LastActivity(t) => m.last_activity = Some(t),
                Tweak::ConnectedSince(t) => m.connected_since = Some(t),
                Tweak::Jitter(j) => m.jitter = j,
            }
        }
    }

    /// Set what a test needs to age a slot (Rails `idle_since` is writable through `instance_variable_set`).
    pub(crate) fn set_idle_since(&self, id: u64, at: f64) {
        if let Some(m) = lock(&self.inner.state)
            .metas
            .iter_mut()
            .find(|m| m.id == id)
        {
            m.idle_since = at;
        }
    }

    /// An idle connected slot if there is one right now, else `None` (sqlx `try_acquire`).
    pub(crate) async fn try_checkout(&self) -> Option<Lease<C>> {
        let (id, raw) = {
            let mut state = lock(&self.inner.state);
            if self.is_closed() {
                return None;
            }
            let pick = state
                .available
                .iter()
                .rev()
                .copied()
                .find(|id| state.metas.iter().any(|m| m.id == *id && m.raw.is_some()))?;
            state.available.retain(|a| *a != pick);
            (pick, Self::take_raw(&mut state, pick))
        };
        Some(Lease {
            pool: self.clone(),
            id,
            conn: raw,
            discard: false,
        })
    }

    /// Close a connection in the background, counted until it is done.
    fn close_later(&self, handle: tokio::runtime::Handle, conn: C) {
        let inner = Arc::clone(&self.inner);
        inner.closing.fetch_add(1, Ordering::AcqRel);
        handle.spawn(async move {
            conn.close().await;
            inner.closing.fetch_sub(1, Ordering::AcqRel);
        });
    }

    /// Wait until the connections given up have finished closing (bounded).
    pub(crate) async fn settle_closing(&self) {
        let started = Instant::now();
        while self.inner.closing.load(Ordering::Acquire) > 0
            && started.elapsed() < Duration::from_secs(5)
        {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Rails `pool.checkout`.
    pub(crate) async fn checkout(&self) -> Result<Lease<C>> {
        let timeout = self.inner.settings().checkout_timeout;
        self.checkout_within(timeout).await
    }

    pub(crate) async fn checkout_within(&self, timeout: Duration) -> Result<Lease<C>> {
        let started = Instant::now();
        let mut lease = self.checkout_lazy_within(timeout, started).await?;
        lease.connect_within(Wait { timeout, started }).await?;
        Ok(lease)
    }

    /// Rails `pool.checkout`: the slot, not yet connected (Rails' `clean!`); [`Lease::connect`] connects it.
    pub(crate) async fn checkout_lazy(&self) -> Result<Lease<C>> {
        let timeout = self.inner.settings().checkout_timeout;
        self.checkout_lazy_within(timeout, Instant::now()).await
    }

    async fn checkout_lazy_within(&self, timeout: Duration, started: Instant) -> Result<Lease<C>> {
        let grant = self.acquire(timeout, started).await?;
        let (id, raw) = match grant {
            Grant::Slot(id, raw) => (id, raw),
            Grant::Room(id) => (id, None),
        };
        Ok(Lease {
            pool: self.clone(),
            id,
            conn: raw,
            discard: false,
        })
    }

    fn timeout_error(timeout: Duration, started: Instant) -> Error {
        Error::PoolTimeout {
            timeout,
            waited: started.elapsed(),
        }
    }

    /// Take an idle slot, make room for a new one, or queue.
    async fn acquire(&self, timeout: Duration, started: Instant) -> Result<Grant<C>> {
        let (waiter, rx) = {
            let settings = self.inner.settings();
            let mut state = lock(&self.inner.state);
            if self.is_closed() {
                return Err(Error::PoolClosed);
            }
            state.activated = true;
            if let Some(id) = state.available.pop() {
                let raw = Self::take_raw(&mut state, id);
                return Ok(Grant::Slot(id, raw));
            }
            let size = state.metas.len() + state.maintaining;
            if settings.max.is_none_or(|max| size < max) {
                let meta = self.inner.new_meta(settings.max_jitter);
                let id = meta.id;
                state.metas.push(meta);
                return Ok(Grant::Room(id));
            }
            let (tx, rx) = oneshot::channel();
            let waiter = state.next_waiter;
            state.next_waiter += 1;
            state.waiters.push_back((waiter, tx));
            (waiter, rx)
        };
        let mut queued = Queued { pool: self, rx };
        match tokio::time::timeout(timeout, &mut queued.rx).await {
            Ok(Ok(grant)) => Ok(grant),
            Ok(Err(_)) => Err(Error::PoolClosed),
            Err(_) => {
                lock(&self.inner.state)
                    .waiters
                    .retain(|(id, _)| *id != waiter);
                Err(Self::timeout_error(timeout, started))
            }
        }
    }

    fn take_raw(state: &mut State<C>, id: u64) -> Option<C> {
        let m = state.metas.iter_mut().find(|m| m.id == id)?;
        m.in_use = true;
        m.raw
            .take()
            .and_then(|b| b.downcast::<C>().ok())
            .map(|b| *b)
    }

    /// Connect, retrying a connection that fails until the checkout's time is up (sqlx's pool
    /// did the same): a server that is down or a path that is dead ends in `PoolTimeout`, a login
    /// or configuration error ends at once.
    async fn connect_until(&self, wait: Wait) -> Result<C> {
        let mut pause = Duration::from_millis(50);
        loop {
            let left = wait.left();
            if left.is_zero() {
                return Err(wait.timeout_error());
            }
            match tokio::time::timeout(left, (self.inner.connect)()).await {
                Err(_) => return Err(wait.timeout_error()),
                Ok(Ok(conn)) => return Ok(conn),
                Ok(Err(e @ Error::ConnectionLost { .. })) => {
                    if wait.left() <= pause {
                        // Out of time: the last failure says why.
                        let _ = e;
                        tokio::time::sleep(wait.left()).await;
                        return Err(wait.timeout_error());
                    }
                    tokio::time::sleep(pause).await;
                    pause = (pause * 2).min(Duration::from_secs(1));
                }
                Ok(Err(e)) => return Err(e),
            }
        }
    }

    /// Rails `checkout_and_verify`: a connected slot is pinged when it was idle a while, an
    /// unconnected one connects.
    async fn verify_raw(&self, id: u64, raw: Option<C>, wait: Wait) -> Result<Option<C>> {
        let mut raw = raw;
        let (idle_for, too_old) = {
            let max_age = self.inner.settings().max_age.map(|d| d.as_secs_f64());
            let now = self.inner.now();
            lock(&self.inner.state)
                .metas
                .iter()
                .find(|m| m.id == id)
                .map_or((0.0, false), |m| {
                    let old = max_age.zip(m.connected_since).is_some_and(|(max, since)| {
                        raw.is_some() && now - since >= max * (1.0 - m.jitter)
                    });
                    (now - m.idle_since, old)
                })
        };
        // A slot past `max_age` is replaced as it is handed out, as sqlx's `max_lifetime` did.
        if too_old {
            if let Some(old) = raw.take() {
                old.close().await;
            }
        }
        if let Some(conn) = raw.as_mut() {
            if (self.inner.settings().always_verify
                || idle_for >= super::VERIFY_AFTER_IDLE.as_secs_f64())
                && !matches!(
                    tokio::time::timeout(wait.left(), conn.ping()).await,
                    Ok(true)
                )
            {
                if let Some(dead) = raw.take() {
                    dead.close().await;
                }
            }
        }
        if raw.is_none() {
            match self.connect_until(wait).await {
                Ok(conn) => {
                    raw = Some(conn);
                    let now = self.inner.now();
                    if let Some(m) = lock(&self.inner.state)
                        .metas
                        .iter_mut()
                        .find(|m| m.id == id)
                    {
                        m.connected_since = Some(now);
                        m.allow_preconnect = true;
                    }
                }
                Err(e) => {
                    self.remove(id);
                    return Err(e);
                }
            }
        }
        let now = self.inner.now();
        if let Some(m) = lock(&self.inner.state)
            .metas
            .iter_mut()
            .find(|m| m.id == id)
        {
            m.last_activity = Some(now);
            m.verified = true;
        }
        Ok(raw)
    }

    /// Rails `pool.remove`: forget a slot, and give a waiter room for a new one.
    pub(crate) fn remove(&self, id: u64) {
        let mut state = lock(&self.inner.state);
        state.metas.retain(|m| m.id != id);
        state.available.retain(|a| *a != id);
        self.make_room(&mut state);
    }

    /// A slot left the pool; the first waiter may make one.
    fn make_room(&self, state: &mut State<C>) {
        let settings = self.inner.settings();
        while let Some((_, tx)) = state.waiters.pop_front() {
            let size = state.metas.len() + state.maintaining;
            if !settings.max.is_none_or(|max| size < max) {
                state.waiters.push_front((u64::MAX, tx));
                break;
            }
            let meta = self.inner.new_meta(settings.max_jitter);
            let id = meta.id;
            state.metas.push(meta);
            if tx.send(Grant::Room(id)).is_ok() {
                break;
            }
            state.metas.pop();
        }
    }

    /// Return a slot (Rails `checkin`): to the first waiter, else to the idle stack. A pool that was
    /// closed takes nothing back.
    fn checkin(&self, id: u64, conn: Option<C>) {
        let hook = lock(&self.inner.after_release).clone();
        match (hook, conn) {
            (Some(hook), Some(mut conn)) => {
                let Ok(handle) = tokio::runtime::Handle::try_current() else {
                    self.settle(id, Some(conn));
                    return;
                };
                let pool = self.clone();
                handle.spawn(async move {
                    if hook(&mut conn).await {
                        pool.settle(id, Some(conn));
                    } else {
                        pool.remove(id);
                        conn.close().await;
                    }
                });
            }
            (_, conn) => self.settle(id, conn),
        }
    }

    fn settle(&self, id: u64, conn: Option<C>) {
        let mut state = lock(&self.inner.state);
        let now = self.inner.now();
        if self.is_closed() {
            state.metas.retain(|m| m.id != id);
            if let Some(conn) = conn {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    self.close_later(handle, conn);
                }
            }
            return;
        }
        let Some(pos) = state.metas.iter().position(|m| m.id == id) else {
            // Removed while it was leased: nothing keeps it.
            if let Some(conn) = conn {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    self.close_later(handle, conn);
                }
            }
            return;
        };
        state.metas[pos].idle_since = now;
        let mut conn = conn;
        // A waiter takes the slot as it is.
        while let Some((_, tx)) = state.waiters.pop_front() {
            match tx.send(Grant::Slot(id, conn.take())) {
                Ok(()) => return,
                Err(Grant::Slot(_, back)) => conn = back,
                Err(Grant::Room(_)) => {}
            }
        }
        state.metas[pos].in_use = false;
        state.metas[pos].raw = conn.map(|c| Box::new(c) as Box<dyn std::any::Any + Send>);
        state.available.push(id);
    }

    /// Close idle slots idle at least `minimum_idle` (Rails `flush`), keeping `min` slots unless
    /// `minimum_idle` is zero or less. Returns how many closed.
    pub(crate) async fn flush(&self, minimum_idle: Option<f64>) -> usize {
        let Some(minimum_idle) = minimum_idle else {
            return 0;
        };
        let min = self.inner.settings().min;
        let removed: Vec<Option<C>> = {
            let mut state = lock(&self.inner.state);
            if self.is_closed() {
                return 0;
            }
            let now = self.inner.now();
            let mut idle: Vec<(u64, f64)> = state
                .metas
                .iter()
                .filter(|m| !m.in_use && now - m.idle_since >= minimum_idle)
                .map(|m| (m.id, now - m.idle_since))
                .collect();
            idle.sort_by(|a, b| b.1.total_cmp(&a.1));
            let total = state.metas.len();
            let retain = if minimum_idle > 0.0 {
                (min as i64) - (total as i64 - idle.len() as i64)
            } else {
                0
            };
            for _ in 0..retain.max(0) {
                idle.pop();
            }
            let mut out = Vec::new();
            for (id, _) in idle {
                state.available.retain(|a| *a != id);
                if let Some(pos) = state.metas.iter().position(|m| m.id == id) {
                    let m = state.metas.remove(pos);
                    out.push(m.raw.and_then(|b| b.downcast::<C>().ok()).map(|b| *b));
                }
            }
            self.make_room(&mut state);
            out
        };
        let closed = removed.len();
        for conn in removed.into_iter().flatten() {
            conn.close().await;
        }
        closed
    }

    /// Rails `flush!`: close every idle slot, and stop keeping the minimum until reactivated.
    pub(crate) async fn flush_all(&self) -> usize {
        self.reap();
        let closed = self.flush(Some(-1.0)).await;
        lock(&self.inner.state).activated = false;
        closed
    }

    /// Rails `reap`: a lease its owner abandoned is returned or removed.
    pub(crate) fn reap(&self) {
        let mut state = lock(&self.inner.state);
        let stale: Vec<u64> = state
            .metas
            .iter()
            .filter(|m| m.in_use && m.abandoned)
            .map(|m| m.id)
            .collect();
        for id in stale {
            state.metas.retain(|m| m.id != id);
        }
        self.make_room(&mut state);
    }

    /// Rails `prepopulate`: open slots until the pool has `min`, each allowed to preconnect.
    pub(crate) async fn prepopulate(&self) -> Result<usize> {
        let min = self.inner.settings().min;
        if self.is_closed() || !self.activated() {
            return Ok(0);
        }
        let mut made = 0;
        loop {
            let id = {
                let mut state = lock(&self.inner.state);
                let settings = self.inner.settings();
                let size = state.metas.len() + state.maintaining;
                if state.metas.len() >= min || !settings.max.is_none_or(|max| size < max) {
                    break;
                }
                let mut meta = self.inner.new_meta(settings.max_jitter);
                meta.allow_preconnect = true;
                let id = meta.id;
                meta.in_use = false;
                state.metas.push(meta);
                state.available.push(id);
                id
            };
            let _ = id;
            made += 1;
        }
        Ok(made)
    }

    /// Slots matching `select` are taken out one at a time, given to `work`, and returned
    /// (Rails `sequential_maintenance`). `work` returns whether to keep the connection.
    async fn maintain<S, W>(&self, select: S, work: W) -> usize
    where
        S: Fn(&SlotInfo) -> bool,
        W: for<'a> Fn(&'a mut Option<C>) -> Fut<'a, Touch>,
    {
        let mut done = Vec::new();
        loop {
            let (id, mut conn) = {
                let mut state = lock(&self.inner.state);
                if self.is_closed() {
                    break;
                }
                let pick = state.available.iter().rev().copied().find(|id| {
                    !done.contains(id)
                        && state
                            .metas
                            .iter()
                            .find(|m| m.id == *id)
                            .is_some_and(|m| select(&self.inner.info(m)))
                });
                let Some(id) = pick else {
                    break;
                };
                state.available.retain(|a| *a != id);
                state.maintaining += 1;
                let conn = Self::take_raw(&mut state, id);
                (id, conn)
            };
            let touched = work(&mut conn).await;
            done.push(id);
            let now = self.inner.now();
            let mut state = lock(&self.inner.state);
            state.maintaining -= 1;
            if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
                match conn {
                    Some(c) => {
                        m.raw = Some(Box::new(c));
                        match touched {
                            Touch::Connected => {
                                m.connected_since = Some(now);
                                m.last_activity = Some(now);
                                m.verified = true;
                                m.allow_preconnect = true;
                            }
                            Touch::Pinged => {
                                m.last_activity = Some(now);
                                m.verified = true;
                            }
                            Touch::Nothing => {}
                        }
                    }
                    None => {
                        m.connected_since = None;
                        m.last_activity = None;
                        m.verified = false;
                    }
                }
                m.in_use = false;
            }
            state.available.push(id);
        }
        done.len()
    }

    /// Rails `retire_old_connections`: disconnect slots connected longer than `max_age`
    /// (jittered per slot). The slots stay in the pool, unconnected.
    pub(crate) async fn retire_old_connections(&self, max_age: Option<Duration>) -> usize {
        let max_age = max_age.map_or(f64::INFINITY, |d| d.as_secs_f64());
        self.maintain(
            move |s| {
                s.connection_age
                    .is_some_and(|age| age >= max_age * (1.0 - s.pool_jitter))
            },
            |conn| {
                Box::pin(async move {
                    if let Some(c) = conn.take() {
                        c.close().await;
                    }
                    Touch::Nothing
                })
            },
        )
        .await
    }

    /// Rails `preconnect`: connect the slots that may preconnect and are not connected or verified.
    pub(crate) async fn preconnect(&self) -> usize {
        let connect = Arc::clone(&self.inner.connect);
        self.maintain(
            |s| (!s.connected || !s.verified) && s.allow_preconnect,
            move |conn| {
                let connect = Arc::clone(&connect);
                Box::pin(async move {
                    if conn.is_none() {
                        if let Ok(c) = connect().await {
                            *conn = Some(c);
                            return Touch::Connected;
                        }
                    }
                    Touch::Nothing
                })
            },
        )
        .await
    }

    /// Rails `keep_alive`: ping slots silent longer than `threshold` (jittered per slot) and
    /// disconnect the ones that fail.
    pub(crate) async fn keep_alive(&self, threshold: Option<Duration>) -> usize {
        let Some(threshold) = threshold.map(|d| d.as_secs_f64()) else {
            return 0;
        };
        self.maintain(
            move |s| {
                s.seconds_since_last_activity.unwrap_or(0.0) > threshold * (1.0 - s.pool_jitter)
            },
            |conn| {
                Box::pin(async move {
                    let alive = match conn.as_mut() {
                        Some(c) => c.ping().await,
                        None => return Touch::Nothing,
                    };
                    if alive {
                        Touch::Pinged
                    } else {
                        if let Some(c) = conn.take() {
                            c.close().await;
                        }
                        Touch::Nothing
                    }
                })
            },
        )
        .await
    }

    /// Rails `recycle!`: every slot counts as having reached `max_age`, then old slots retire.
    pub(crate) async fn recycle(&self) -> usize {
        {
            let mut state = lock(&self.inner.state);
            if self.is_closed() {
                return 0;
            }
            for m in &mut state.metas {
                if m.connected_since.is_some() {
                    m.connected_since = Some(f64::NEG_INFINITY);
                }
            }
        }
        let max_age = self.inner.settings().max_age;
        self.retire_old_connections(max_age).await
    }

    /// Rails `disconnect!` of the idle slots, then the pool refuses new checkouts.
    pub(crate) async fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        let removed: Vec<Option<C>> = {
            let mut state = lock(&self.inner.state);
            state.available.clear();
            state.waiters.clear();
            let mut out = Vec::new();
            let metas = std::mem::take(&mut state.metas);
            for m in metas {
                if !m.in_use {
                    out.push(m.raw.and_then(|b| b.downcast::<C>().ok()).map(|b| *b));
                } else {
                    state.metas.push(m);
                }
            }
            out
        };
        for conn in removed.into_iter().flatten() {
            conn.close().await;
        }
    }
}

/// A checked-out slot (Rails: a leased adapter). Returned to the pool when dropped.
pub(crate) struct Lease<C: SlotConn> {
    pool: SlotPool<C>,
    id: u64,
    conn: Option<C>,
    discard: bool,
}

impl<C: SlotConn> Lease<C> {
    pub(crate) const fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn pool(&self) -> &SlotPool<C> {
        &self.pool
    }

    /// Rails `verify!`: connect the slot if it is not connected, ping it if it was idle a while, and
    /// replace it if it is past `max_age`.
    pub(crate) async fn connect(&mut self) -> Result<()> {
        let timeout = self.pool.inner.settings().checkout_timeout;
        self.connect_within(Wait {
            timeout,
            started: Instant::now(),
        })
        .await
    }

    async fn connect_within(&mut self, wait: Wait) -> Result<()> {
        let raw = self.conn.take();
        let id = self.id;
        // The pool is told the slot is checked out: a cancelled connect leaves it returned, not lost.
        self.conn = self.pool.verify_raw(id, raw, wait).await?;
        Ok(())
    }

    /// Whether the slot holds a live connection (Rails `connected?`).
    pub(crate) fn connected(&self) -> bool {
        self.conn.is_some()
    }

    /// Give the slot up instead of returning it: a connection that is known dead (sqlx `detach`,
    /// `close_on_drop`): its place is free at once and the connection closes in the background.
    pub(crate) fn discard(&mut self) {
        self.discard = true;
    }

    /// Mark the slot's last server contact now (Rails sets `@last_activity` on every statement).
    pub(crate) fn touched(&self) {
        let now = self.pool.inner.now();
        if let Some(m) = lock(&self.pool.inner.state)
            .metas
            .iter_mut()
            .find(|m| m.id == self.id)
        {
            m.last_activity = Some(now);
        }
    }

    /// The task that leased it is gone without returning it: `stat` counts the slot as dead
    /// until `reap`.
    pub(crate) fn abandon(mut self) {
        if let Some(m) = lock(&self.pool.inner.state)
            .metas
            .iter_mut()
            .find(|m| m.id == self.id)
        {
            m.abandoned = true;
        }
        if let Some(conn) = self.conn.take() {
            // The raw connection is parked on the slot until the reaper returns it.
            if let Some(m) = lock(&self.pool.inner.state)
                .metas
                .iter_mut()
                .find(|m| m.id == self.id)
            {
                m.raw = Some(Box::new(conn));
            }
        }
        std::mem::forget(self);
    }
}

impl<C: SlotConn> std::ops::Deref for Lease<C> {
    type Target = C;
    fn deref(&self) -> &C {
        self.conn.as_ref().expect("a leased slot is connected")
    }
}

impl<C: SlotConn> std::ops::DerefMut for Lease<C> {
    fn deref_mut(&mut self) -> &mut C {
        self.conn.as_mut().expect("a leased slot is connected")
    }
}

impl<C: SlotConn> Drop for Lease<C> {
    fn drop(&mut self) {
        let conn = self.conn.take();
        if self.discard {
            self.pool.remove(self.id);
            if let Some(conn) = conn {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    self.pool.close_later(handle, conn);
                }
            }
        } else {
            self.pool.checkin(self.id, conn);
        }
    }
}

/// The pool without its connection type: what the public handle and the driver's `Pool` enum call.
pub(crate) trait PoolOps: Send + Sync {
    fn slots(&self) -> Vec<SlotInfo>;
    fn stat(&self) -> Stat;
    fn settings(&self) -> Settings;
    fn configure(&self, change: Box<dyn FnOnce(&mut Settings) + Send>);
    fn flush(&self, minimum_idle: Option<f64>) -> Fut<'_, usize>;
    fn flush_all(&self) -> Fut<'_, usize>;
    fn prepopulate(&self) -> Fut<'_, usize>;
    fn preconnect(&self) -> Fut<'_, usize>;
    fn retire_old_connections(&self, max_age: Option<Duration>) -> Fut<'_, usize>;
    fn keep_alive(&self, threshold: Option<Duration>) -> Fut<'_, usize>;
    fn recycle(&self) -> Fut<'_, usize>;
    fn reap(&self);
    fn activate(&self);
    fn activated(&self) -> bool;
    fn set_idle_since(&self, id: u64, at: f64);
    fn tweak(&self, id: u64, what: Tweak);
    fn set_clock(&self, clock: Clock);
    fn now(&self) -> f64;
    fn checkout(&self) -> Fut<'_, Result<Box<dyn LeaseOps>>>;
    fn checkout_within(&self, timeout: Duration) -> Fut<'_, Result<Box<dyn LeaseOps>>>;
}

impl<C: SlotConn> PoolOps for SlotPool<C> {
    fn slots(&self) -> Vec<SlotInfo> {
        Self::slots(self)
    }
    fn stat(&self) -> Stat {
        Self::stat(self)
    }
    fn settings(&self) -> Settings {
        Self::settings(self)
    }
    fn configure(&self, change: Box<dyn FnOnce(&mut Settings) + Send>) {
        Self::configure(self, change);
    }
    fn flush(&self, minimum_idle: Option<f64>) -> Fut<'_, usize> {
        Box::pin(Self::flush(self, minimum_idle))
    }
    fn flush_all(&self) -> Fut<'_, usize> {
        Box::pin(Self::flush_all(self))
    }
    fn prepopulate(&self) -> Fut<'_, usize> {
        Box::pin(async move { Self::prepopulate(self).await.unwrap_or(0) })
    }
    fn preconnect(&self) -> Fut<'_, usize> {
        Box::pin(Self::preconnect(self))
    }
    fn retire_old_connections(&self, max_age: Option<Duration>) -> Fut<'_, usize> {
        Box::pin(Self::retire_old_connections(self, max_age))
    }
    fn keep_alive(&self, threshold: Option<Duration>) -> Fut<'_, usize> {
        Box::pin(Self::keep_alive(self, threshold))
    }
    fn recycle(&self) -> Fut<'_, usize> {
        Box::pin(Self::recycle(self))
    }
    fn reap(&self) {
        Self::reap(self);
    }
    fn activate(&self) {
        Self::activate(self);
    }
    fn activated(&self) -> bool {
        Self::activated(self)
    }
    fn set_idle_since(&self, id: u64, at: f64) {
        Self::set_idle_since(self, id, at);
    }
    fn tweak(&self, id: u64, what: Tweak) {
        Self::tweak(self, id, what);
    }
    fn set_clock(&self, clock: Clock) {
        *lock(&self.inner.clock) = clock;
    }
    fn now(&self) -> f64 {
        Self::now(self)
    }
    fn checkout(&self) -> Fut<'_, Result<Box<dyn LeaseOps>>> {
        Box::pin(async move { Ok(Box::new(self.checkout_lazy().await?) as Box<dyn LeaseOps>) })
    }
    fn checkout_within(&self, timeout: Duration) -> Fut<'_, Result<Box<dyn LeaseOps>>> {
        Box::pin(async move {
            Ok(
                Box::new(self.checkout_lazy_within(timeout, Instant::now()).await?)
                    as Box<dyn LeaseOps>,
            )
        })
    }
}

#[cfg(test)]
mod tests;

/// A lease without its connection type, for the public pool handle.
pub(crate) trait LeaseOps: Send {
    fn id(&self) -> u64;
    fn connect(&mut self) -> Fut<'_, Result<()>>;
    fn connected(&self) -> bool;
    fn discard(&mut self);
    fn info(&self) -> Option<SlotInfo>;
    fn ping(&mut self) -> Fut<'_, bool>;
    fn backend_pid(&mut self) -> Fut<'_, Option<i64>>;
    fn abandon(self: Box<Self>);
}

impl<C: SlotConn> LeaseOps for Lease<C> {
    fn id(&self) -> u64 {
        self.id
    }
    fn connect(&mut self) -> Fut<'_, Result<()>> {
        Box::pin(Self::connect(self))
    }
    fn connected(&self) -> bool {
        Self::connected(self)
    }
    fn discard(&mut self) {
        Self::discard(self);
    }
    fn info(&self) -> Option<SlotInfo> {
        self.pool.slots().into_iter().find(|s| s.id == self.id)
    }
    fn ping(&mut self) -> Fut<'_, bool> {
        Box::pin(async move {
            match self.conn.as_mut() {
                Some(c) => c.ping().await,
                None => false,
            }
        })
    }
    fn backend_pid(&mut self) -> Fut<'_, Option<i64>> {
        Box::pin(async move {
            match self.conn.as_mut() {
                Some(c) => c.backend_pid().await,
                None => None,
            }
        })
    }
    fn abandon(self: Box<Self>) {
        Lease::abandon(*self);
    }
}
