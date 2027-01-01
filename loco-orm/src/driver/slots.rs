//! Rails-shaped connection slots: the bookkeeping of `ActiveRecord::ConnectionAdapters::ConnectionPool`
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

use super::reaper::{BoxFuture, Maintainable, Reaper};

/// A boxed future.
pub type Fut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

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
    /// The pool is being opened: a server that is not there yet is waited for. A checkout does not.
    opening: bool,
}

impl Wait {
    const fn since(timeout: Duration, started: Instant) -> Self {
        Self {
            timeout,
            started,
            opening: false,
        }
    }

    /// Whether to connect again after `error` while there is time left.
    fn again(self, error: &Error) -> bool {
        match error {
            Error::ConnectionLost { .. } => true,
            Error::ConnectionNotEstablished(failure) => {
                failure.reason.passes_by_itself() || (self.opening && failure.reason.is_transient())
            }
            _ => false,
        }
    }

    fn left(self) -> Duration {
        self.timeout.saturating_sub(self.started.elapsed())
    }

    fn timeout_error(self) -> Error {
        Error::PoolTimeout {
            timeout: self.timeout,
            waited: self.started.elapsed(),
            pool: crate::error::NamedPool::default(),
        }
    }
}

/// What the pool needs from a connection.
pub trait SlotConn: Send + 'static {
    /// Whether the connection still answers (Rails `active?`).
    fn ping(&mut self) -> Fut<'_, bool>;
    /// Close it (Rails `disconnect!`).
    fn close(self) -> Fut<'static, ()>;
    /// Run one statement that returns no rows (Rails `execute`): the pin's `BEGIN`, `SAVEPOINT`, `ROLLBACK`.
    fn execute<'a>(&'a mut self, _sql: &'a str) -> Fut<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    /// What [`Wire::cancel`] needs to stop a statement on this connection.
    fn cancel_key(&self) -> Option<i64> {
        None
    }
    /// The server's process number for this connection, where the server has one (PostgreSQL).
    fn backend_pid(&mut self) -> Fut<'_, Option<i64>> {
        Box::pin(async { None })
    }
    /// [`SlotConn::cancel_key`], asked of the connection where it does not keep it (SQLite).
    fn ask_cancel_key(&mut self) -> Fut<'_, Option<i64>> {
        let key = self.cancel_key();
        Box::pin(async move { key })
    }
}

/// How a slot opens its connection.
pub type Connector<C> = Arc<dyn Fn() -> Fut<'static, Result<C>> + Send + Sync>;

/// Run when a lease is returned, on the connection: `false` closes it instead of pooling it.
pub type AfterRelease<C> = Arc<dyn for<'a> Fn(&'a mut C) -> Fut<'a, bool> + Send + Sync>;

/// The error for a connection that did not open in time: only the backend knows the address.
pub type NoAnswer = Arc<dyn Fn(Duration) -> Error + Send + Sync>;

/// Stop what the connection with this [`SlotConn::cancel_key`] is running, from outside it. `false`:
/// the server could not be told.
pub type Canceller = Arc<dyn Fn(i64) -> Fut<'static, bool> + Send + Sync>;

/// What a backend gives its pool besides connections.
#[derive(Clone)]
pub struct Wire {
    pub no_answer: Option<NoAnswer>,
    pub cancel: Option<Canceller>,
    /// How long to try to stop a statement nobody waits for before its connection is given up.
    pub cancel_limit: Duration,
    /// Set when a connection did not answer within `cancel_limit`: the path may be dead.
    pub lost: Option<Arc<AtomicBool>>,
    /// The database is a file: opening it waits for no server, so the time is not limited. As in
    /// Rails, `checkout_timeout` is for a free place, and a busy disk is not a lost connection.
    pub file: bool,
}

impl Default for Wire {
    fn default() -> Self {
        Self {
            no_answer: None,
            cancel: None,
            cancel_limit: Duration::from_secs(5),
            lost: None,
            file: false,
        }
    }
}

/// Connections that hold a place in the pool while their server owes them an answer: a statement
/// that missed the client deadline, or the check of a released connection.
#[derive(Default)]
struct Silence {
    /// The slot and since when.
    open: Vec<(u64, Instant)>,
    /// From when to when the last one that never answered was waited for.
    last: Option<(Instant, Instant)>,
}

impl Silence {
    fn end(&mut self, id: u64, answered: bool) {
        if let Some(at) = self.open.iter().position(|(open, _)| *open == id) {
            let (_, since) = self.open.swap_remove(at);
            if !answered {
                self.last = Some((since, Instant::now()));
            }
        }
    }

    /// Whether such a connection is why `wait` ran out: it was silent for at least half of it. The
    /// connection can be given up at the very moment the wait ends, so the last one counts too.
    fn explains(&self, wait: Wait) -> bool {
        let now = Instant::now();
        let open = self.open.iter().map(|(_, since)| (*since, now));
        open.chain(self.last).any(|(since, until)| {
            until.saturating_duration_since(since.max(wait.started)) * 2 >= wait.timeout
        })
    }
}

/// How long a connection has to answer after a cancel before the cancel is sent again: one that
/// arrives just before its statement does stops nothing.
const CANCEL_AGAIN: Duration = Duration::from_millis(250);

/// The clock the pool reads, in seconds from an arbitrary start (Rails' `CLOCK_MONOTONIC`).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// When [`monotonic`] time starts: the first time the process asks for it.
fn monotonic_start() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// A clock on the process's monotonic time. Every call returns the same clock, so a pool can tell
/// it from a test's and read the time without taking its clock lock.
pub fn monotonic() -> Clock {
    static CLOCK: std::sync::OnceLock<Clock> = std::sync::OnceLock::new();
    Arc::clone(CLOCK.get_or_init(|| {
        let start = monotonic_start();
        Arc::new(move || start.elapsed().as_secs_f64())
    }))
}

/// The pool's settings; read on every operation, so they may change while it runs.
#[derive(Clone, Debug)]
pub struct Settings {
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
    /// Rails `automatic_reconnect`: a pool that was disconnected serves checkouts again. Off, a leased connection
    /// is `ConnectionLost`.
    pub automatic_reconnect: bool,
}

impl Settings {
    /// The settings `config` asks for.
    pub(crate) fn for_config(config: &super::PoolConfig) -> Self {
        Self {
            max: (!config.unlimited).then_some(config.max_connections as usize),
            min: config.min_connections as usize,
            checkout_timeout: config.acquire_timeout,
            idle_timeout: config.idle_timeout,
            max_age: config.max_lifetime,
            keepalive: config.keepalive,
            max_jitter: config.max_age_jitter,
            always_verify: config.test_before_acquire,
            automatic_reconnect: true,
        }
    }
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
            automatic_reconnect: true,
        }
    }
}

/// Rails' `pool.stat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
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
pub enum Tweak {
    LastActivity(f64),
    ConnectedSince(f64),
    Jitter(f64),
    Reloadable(bool),
}

/// What the pool knows of one slot.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct SlotInfo {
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

#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
struct Meta<C> {
    id: u64,
    in_use: bool,
    /// The owner of a lease that its task abandoned without returning it (Rails: a dead thread).
    abandoned: bool,
    /// Rails `requires_reloading?`: `clear_reloadable_connections` removes it.
    reloadable: bool,
    connected_since: Option<f64>,
    last_activity: Option<f64>,
    idle_since: f64,
    allow_preconnect: bool,
    verified: bool,
    jitter: f64,
    /// [`SlotConn::cancel_key`], read at checkout while the pool [tracks](SlotPool::track) them.
    cancel_key: Option<i64>,
    /// Held while the slot is idle and connected.
    raw: Option<C>,
}

/// What a waiter is given.
enum Grant<C> {
    /// A returned slot, connected or not.
    Slot(u64, Option<C>),
    /// A new slot, already counted: connect it.
    Room(u64),
}

/// A group action (`disconnect`, `clear_reloadable_connections`) collecting every connection: returned ones go to it,
/// ahead of any waiting checkout.
struct Exclusive<C> {
    collected: Vec<(u64, Option<C>)>,
    notify: Arc<tokio::sync::Notify>,
}

struct State<C> {
    metas: Vec<Meta<C>>,
    exclusive: Option<Exclusive<C>>,
    /// Group actions blocked waiting for connections to come back: Rails queues them like a checkout.
    group_waiting: usize,
    /// Idle slot ids, the most recently returned last.
    available: Vec<u64>,
    waiters: VecDeque<(u64, oneshot::Sender<Grant<C>>)>,
    /// Slots taken out for maintenance: they count as in use.
    maintaining: usize,
    next_waiter: u64,
    activated: bool,
}

/// A task's lease: sticky once `lease_connection` asked for it (it stays until released); `with_connection` makes one
/// that is given back when its block ends.
/// The pinned connection and the transaction it holds open.
struct Pinned<C: SlotConn> {
    /// `None` while an operation has the lease out.
    lease: Option<Lease<C>>,
    id: u64,
    depth: usize,
    txn_open: bool,
    /// The lock number, set by the first pin that asked for one and kept until the last unpin.
    lock: Option<u64>,
}

/// What a connection's `current_transaction` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionKind {
    /// No transaction (`NullTransaction`).
    Null,
    /// The outermost transaction (`RealTransaction`).
    Real,
    /// A nested one (`SavepointTransaction`).
    Savepoint,
}

/// Makes the error a sealed pool answers a checkout with.
pub type Seal = Arc<dyn Fn() -> Error + Send + Sync>;
pub type AfterCheckout = Arc<dyn Fn() -> Result<()> + Send + Sync>;
pub type ConnectGate = Arc<dyn Fn() -> Fut<'static, ()> + Send + Sync>;
pub type IdHook = Arc<dyn Fn(u64) -> Result<()> + Send + Sync>;
/// Rails' `ActiveSupport.error_reporter`: an error the pool handled, and where it came from.
pub type Reporter = Arc<dyn Fn(&Error, &str) + Send + Sync>;

/// Rails' `PoolConfig`: the environment, role and shard a pool was made for.
#[derive(Clone, Debug)]
pub struct Identity {
    pub env_name: String,
    pub role: String,
    pub shard: String,
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            env_name: "development".to_owned(),
            role: "writing".to_owned(),
            shard: "default".to_owned(),
        }
    }
}

struct LeaseEntry<C: SlotConn> {
    lease: Lease<C>,
    sticky: bool,
}

struct Inner<C: SlotConn> {
    state: Mutex<State<C>>,
    settings: Mutex<Settings>,
    connect: Connector<C>,
    wire: Wire,
    after_release: Mutex<Option<AfterRelease<C>>>,
    clock: Mutex<Clock>,
    /// Whether `clock` is a test's, not [`monotonic`]: the monotonic time is read with no lock.
    custom_clock: AtomicBool,
    /// Rails' per-thread leases (`lease_connection`): the slot each task holds, keyed by the task.
    leases: Mutex<std::collections::HashMap<u64, LeaseEntry<C>>>,
    /// Rails' `@pinned_connection`: one connection every checkout and lease returns, inside a transaction.
    pinned: Mutex<Option<Pinned<C>>>,
    /// The tasks whose `lease_connection` is the pinned connection.
    pinned_owners: Mutex<std::collections::HashSet<u64>>,
    next_lock: AtomicU64,
    /// What the reaper calls on this pool; the registry holds it weakly, the pool owns it.
    maint: Arc<dyn Maintainable>,
    reaper: Mutex<Option<Reaper>>,
    /// The task that made the pool (Rails `@original_context`).
    original_context: AtomicU64,
    /// Awaited before each new connection is opened (a test's seam: Rails patches `new_connection`).
    before_connect: Mutex<Option<ConnectGate>>,
    /// Rails' `:checkout, :after` callback; an error leaves the lease unmade.
    after_checkout: Mutex<Option<AfterCheckout>>,
    before_checkin: Mutex<Option<AfterCheckout>>,
    on_disconnect: Mutex<Option<IdHook>>,
    reporter: Mutex<Option<Reporter>>,
    identity: Mutex<Identity>,
    closed: AtomicBool,
    /// [`SlotPool::seal`]: `sealed` is read first, with no lock.
    sealed: AtomicBool,
    /// [`SlotPool::track`].
    tracked: AtomicBool,
    seal: Mutex<Option<Seal>>,
    /// Counts read with no lock (`SlotPool::gauge`), refreshed whenever `state` is changed.
    gauge: Gauge,
    /// Connections being closed in the background.
    closing: std::sync::atomic::AtomicUsize,
    silence: Mutex<Silence>,
    next_id: AtomicU64,
    rng: AtomicU64,
    /// Bits the driver keeps about what the pool's connections have been asked to do
    /// ([`SlotPool::marks`]). They belong to this pool, never to the process.
    #[cfg_attr(not(feature = "sqlite"), allow(dead_code))]
    marks: std::sync::atomic::AtomicU8,
}

/// The pool.
pub struct SlotPool<C: SlotConn> {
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

/// The pool's counts as last stored: read with no lock, for a caller that only needs to know whether the pool is
/// closed, exhausted or contended (a read that skips the pool checks this first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolGauge {
    pub closed: bool,
    /// Rails `@max_connections` (`None` is unlimited).
    pub size: Option<usize>,
    /// Slots, connected or not ([`Stat::connections`]).
    pub connections: usize,
    /// Slots holding an open connection, leased or idle.
    pub connected: usize,
    /// [`Stat::busy`]: leased by a live owner.
    pub busy: usize,
    /// [`Stat::waiting`]: checkouts and group actions queued.
    pub waiting: usize,
}

/// Stored copies of the counts [`State`] would otherwise be locked and walked for.
struct Gauge {
    max: std::sync::atomic::AtomicUsize,
    connections: std::sync::atomic::AtomicUsize,
    connected: std::sync::atomic::AtomicUsize,
    busy: std::sync::atomic::AtomicUsize,
    waiting: std::sync::atomic::AtomicUsize,
}

impl Gauge {
    const UNLIMITED: usize = usize::MAX;

    fn new(max: Option<usize>) -> Self {
        use std::sync::atomic::AtomicUsize;
        Self {
            max: AtomicUsize::new(max.unwrap_or(Self::UNLIMITED)),
            connections: AtomicUsize::new(0),
            connected: AtomicUsize::new(0),
            busy: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
        }
    }

    fn set_max(&self, max: Option<usize>) {
        self.max
            .store(max.unwrap_or(Self::UNLIMITED), Ordering::Release);
    }

    /// Recount from `state`; called with the state lock held, so stores never race each other.
    fn store<C>(&self, state: &State<C>) {
        let (mut connected, mut busy) = (0, 0);
        for m in &state.metas {
            connected += usize::from(m.connected_since.is_some());
            busy += usize::from(m.in_use && !m.abandoned);
        }
        self.connections.store(state.metas.len(), Ordering::Release);
        self.connected.store(connected, Ordering::Release);
        self.busy.store(busy, Ordering::Release);
        self.waiting
            .store(state.waiters.len() + state.group_waiting, Ordering::Release);
    }
}

/// The state lock: a change made through it refreshes [`Gauge`] when the lock is let go.
struct StateGuard<'a, C> {
    guard: MutexGuard<'a, State<C>>,
    gauge: &'a Gauge,
    changed: bool,
}

impl<C> std::ops::Deref for StateGuard<'_, C> {
    type Target = State<C>;
    fn deref(&self) -> &State<C> {
        &self.guard
    }
}

impl<C> std::ops::DerefMut for StateGuard<'_, C> {
    fn deref_mut(&mut self) -> &mut State<C> {
        self.changed = true;
        &mut self.guard
    }
}

impl<C> Drop for StateGuard<'_, C> {
    fn drop(&mut self) {
        if self.changed {
            self.gauge.store(&self.guard);
        }
    }
}

impl<C: SlotConn> Inner<C> {
    /// Lock the pool state; see [`StateGuard`].
    fn state(&self) -> StateGuard<'_, C> {
        StateGuard {
            guard: lock(&self.state),
            gauge: &self.gauge,
            changed: false,
        }
    }

    fn now(&self) -> f64 {
        if !self.custom_clock.load(Ordering::Acquire) {
            return monotonic_start().elapsed().as_secs_f64();
        }
        // Cloned out: a test's clock may call back into the pool.
        let clock = lock(&self.clock).clone();
        clock()
    }

    fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// A number in `0.0..1.0`: splitmix64 over a counter, seeded from the clock once.
    #[allow(clippy::cast_precision_loss, reason = "f64 rounding is the semantics")]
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

    fn new_meta(&self, max_jitter: f64) -> Meta<C> {
        Meta {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            in_use: true,
            abandoned: false,
            reloadable: false,
            connected_since: None,
            last_activity: None,
            idle_since: self.now(),
            allow_preconnect: false,
            verified: false,
            jitter: self.random() * max_jitter.clamp(0.0, 1.0),
            cancel_key: None,
            raw: None,
        }
    }

    fn info(&self, m: &Meta<C>) -> SlotInfo {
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
    #[cfg(test)]
    pub(crate) fn new(settings: Settings, connect: Connector<C>, clock: Clock) -> Self {
        Self::wired(settings, connect, Wire::default(), clock)
    }

    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    pub(crate) fn wired(
        settings: Settings,
        connect: Connector<C>,
        wire: Wire,
        clock: Clock,
    ) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x5DEE_CE66, |d| d.as_nanos() as u64);
        let settings_max = settings.max;
        Self {
            inner: Arc::new_cyclic(|weak| Inner {
                maint: Arc::new(Maint {
                    inner: weak.clone(),
                }) as Arc<dyn Maintainable>,
                reaper: Mutex::new(None),
                state: Mutex::new(State {
                    metas: Vec::new(),
                    exclusive: None,
                    group_waiting: 0,
                    available: Vec::new(),
                    waiters: VecDeque::new(),
                    maintaining: 0,
                    next_waiter: 0,
                    activated: false,
                }),
                settings: Mutex::new(settings),
                connect,
                wire,
                after_release: Mutex::new(None),
                custom_clock: AtomicBool::new(!Arc::ptr_eq(&clock, &monotonic())),
                clock: Mutex::new(clock),
                leases: Mutex::new(std::collections::HashMap::new()),
                pinned: Mutex::new(None),
                pinned_owners: Mutex::new(std::collections::HashSet::new()),
                next_lock: AtomicU64::new(1),
                original_context: AtomicU64::new(Self::owner()),
                before_connect: Mutex::new(None),
                after_checkout: Mutex::new(None),
                before_checkin: Mutex::new(None),
                on_disconnect: Mutex::new(None),
                reporter: Mutex::new(None),
                identity: Mutex::new(Identity::default()),
                closed: AtomicBool::new(false),
                sealed: AtomicBool::new(false),
                tracked: AtomicBool::new(false),
                seal: Mutex::new(None),
                gauge: Gauge::new(settings_max),
                closing: std::sync::atomic::AtomicUsize::new(0),
                silence: Mutex::default(),
                next_id: AtomicU64::new(1),
                rng: AtomicU64::new(seed),
                marks: std::sync::atomic::AtomicU8::new(0),
            }),
        }
    }

    /// The driver's pool for `config`. The first connection opens now, so a bad URL or a refused
    /// login fails here (a pool of size zero has nothing to open); a lazy pool closes it again
    /// unless `keep_first`. An eager pool makes `min_connections` slots (Rails `prepopulate`).
    /// `started` is when the caller began waiting, for a timeout's `waited`.
    pub(crate) async fn open(
        settings: Settings,
        connect: Connector<C>,
        wire: Wire,
        config: &super::PoolConfig,
        keep_first: bool,
        started: Instant,
    ) -> Result<Self> {
        let pool = Self::wired(settings, connect, wire, monotonic());
        if config.max_connections > 0 {
            let probe = config.acquire_timeout.max(Duration::from_secs(5));
            // An app may start before its database: only here is a server that is down waited for.
            let wait = Wait {
                opening: true,
                ..Wait::since(probe, Instant::now())
            };
            match pool.checkout_for(wait).await {
                Ok(mut first) => {
                    if config.lazy && !keep_first {
                        first.discard();
                    }
                }
                Err(e) => {
                    return Err(super::with_wait(
                        e,
                        config.acquire_timeout,
                        started.elapsed(),
                    ));
                }
            }
        }
        pool.set_activated(!config.lazy);
        if !config.lazy {
            pool.prepopulate().await.ok();
        }
        pool.start_reaper(config);
        Ok(pool)
    }

    pub(crate) fn settings(&self) -> Settings {
        self.inner.settings()
    }

    #[cfg(test)]
    /// Change the settings (tests, `ConnectOptions` applied later).
    pub(crate) fn configure(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = lock(&self.inner.settings);
        change(&mut settings);
        self.inner.gauge.set_max(settings.max);
    }

    pub(crate) fn now(&self) -> f64 {
        self.inner.now()
    }

    /// From now on the pool hands out no connection: every checkout is answered with `seal`'s
    /// error. The ones already out stay with their holders. `None` takes the seal off.
    pub(crate) fn seal(&self, seal: Option<Seal>) {
        let on = seal.is_some();
        *lock(&self.inner.seal) = seal;
        self.inner.sealed.store(on, Ordering::Release);
    }

    /// From now on every checkout notes how the connection's statement can be stopped, which
    /// costs it a query: for a console, not for a server.
    pub(crate) fn track(&self) {
        self.inner.tracked.store(true, Ordering::Release);
    }

    pub(crate) fn is_tracked(&self) -> bool {
        self.inner.tracked.load(Ordering::Acquire)
    }

    async fn note_cancel_key(&self, lease: &mut Lease<C>) {
        if !self.is_tracked() {
            return;
        }
        let Some(conn) = lease.conn.as_mut() else {
            return;
        };
        let key = conn.ask_cancel_key().await;
        let mut state = self.inner.state();
        if let Some(meta) = state.metas.iter_mut().find(|m| m.id == lease.id) {
            meta.cancel_key = key;
        }
    }

    /// Stops what the connection with this key is running, where the backend can.
    #[cfg(feature = "postgres")]
    pub(crate) async fn cancel(&self, key: i64) {
        if let Some(cancel) = &self.inner.wire.cancel {
            cancel(key).await;
        }
    }

    /// The keys of the connections checked out now.
    pub(crate) fn busy_keys(&self) -> Vec<i64> {
        self.inner
            .state()
            .metas
            .iter()
            .filter(|m| m.in_use)
            .filter_map(|m| m.cancel_key)
            .collect()
    }

    pub(crate) fn is_sealed(&self) -> bool {
        self.inner.sealed.load(Ordering::Acquire)
    }

    fn sealed(&self) -> Option<Error> {
        if !self.is_sealed() {
            return None;
        }
        let seal = lock(&self.inner.seal).clone();
        seal.map(|error| error())
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Slots, connected or not (sqlx `size`, for the driver's counters).
    pub(crate) fn size(&self) -> usize {
        self.inner.state().metas.len()
    }

    /// Slots idle in the pool.
    pub(crate) fn num_idle(&self) -> usize {
        self.inner.state().available.len()
    }

    /// The hook a returned connection passes before it is pooled.
    #[cfg_attr(not(feature = "postgres"), allow(dead_code))]
    pub(crate) fn set_after_release(&self, hook: AfterRelease<C>) {
        *lock(&self.inner.after_release) = Some(hook);
    }

    /// Rails' `Reaper`: every `reaping_frequency` (unset: the least of 20 s, `idle_timeout`, `max_age`,
    /// `keepalive`; `nil`: none), return abandoned leases and close old and idle slots, keep
    /// the minimum, connect the ones that may, and ping the quiet ones. The pool is registered with the
    /// reaper of its frequency, which forgets it when the pool is gone or discarded.
    pub(crate) fn start_reaper(&self, config: &super::PoolConfig) {
        let idle = [config.idle_timeout, config.max_lifetime, config.keepalive];
        let least = idle
            .into_iter()
            .flatten()
            .fold(Duration::from_secs(20), Duration::min);
        let Some(every) = config.reaping.unwrap_or(Some(least)) else {
            return;
        };
        let reaper = Reaper::new(Arc::clone(&self.inner.maint), Some(every.as_secs_f64()));
        reaper.run();
        *lock(&self.inner.reaper) = Some(reaper);
    }

    /// Rails `pool.reaper.frequency`, in seconds; `None` when the pool has no reaper.
    pub(crate) fn reaper_frequency(&self) -> Option<f64> {
        lock(&self.inner.reaper)
            .as_ref()
            .and_then(Reaper::frequency)
    }

    /// Rails `pool.discard!`: the pool is done: every connection is closed, the reaper forgets it.
    pub(crate) async fn discard(&self) {
        Reaper::discard_pool(&self.inner.maint);
        self.close().await;
        let leases: Vec<_> = lock(&self.inner.leases).drain().collect();
        drop(leases);
        drop(lock(&self.inner.pinned).take());
    }

    /// The pool as the reaper sees it.
    pub(crate) fn maintainable(&self) -> Arc<dyn Maintainable> {
        Arc::clone(&self.inner.maint)
    }

    /// Rails `pool.activate`: the pool is wanted, so `prepopulate` may keep its minimum.
    pub(crate) fn activate(&self) {
        self.inner.state().activated = true;
    }

    pub(crate) fn activated(&self) -> bool {
        self.inner.state().activated
    }

    pub(crate) fn set_activated(&self, on: bool) {
        self.inner.state().activated = on;
    }

    /// Every slot, leased or not (Rails `pool.connections`).
    pub(crate) fn slots(&self) -> Vec<SlotInfo> {
        let state = self.inner.state();
        state.metas.iter().map(|m| self.inner.info(m)).collect()
    }

    /// Rails `pool.stat`.
    #[allow(clippy::significant_drop_tightening, reason = "guard scope kept")]
    pub(crate) fn stat(&self) -> Stat {
        let settings = self.inner.settings();
        let state = self.inner.state();
        let busy = state
            .metas
            .iter()
            .filter(|m| m.in_use && !m.abandoned)
            .count();
        let stat = Stat {
            size: settings.max,
            connections: state.metas.len(),
            busy,
            dead: state
                .metas
                .iter()
                .filter(|m| m.in_use && m.abandoned)
                .count(),
            idle: state.metas.iter().filter(|m| !m.in_use).count(),
            waiting: state.waiters.len() + state.group_waiting,
            checkout_timeout: settings.checkout_timeout,
        };
        // Every test that reads `stat` also checks the lock-free copy kept by `StateGuard`.
        if cfg!(debug_assertions) {
            let connected = state
                .metas
                .iter()
                .filter(|m| m.connected_since.is_some())
                .count();
            let g = self.gauge();
            assert_eq!(
                (g.size, g.connections, g.connected, g.busy, g.waiting),
                (
                    stat.size,
                    stat.connections,
                    connected,
                    stat.busy,
                    stat.waiting
                ),
                "SlotPool::gauge drifted from stat"
            );
        }
        stat
    }

    /// Driver bits shared by every lease of this pool (SQLite: connection-local state was seen).
    #[cfg_attr(not(feature = "sqlite"), allow(dead_code))]
    pub(crate) fn marks(&self) -> &std::sync::atomic::AtomicU8 {
        &self.inner.marks
    }

    /// The pool's counts with no lock taken: as of the last change to the pool, so a caller racing a checkout sees
    /// the counts just before or just after it.
    pub(crate) fn gauge(&self) -> PoolGauge {
        let g = &self.inner.gauge;
        let max = g.max.load(Ordering::Acquire);
        PoolGauge {
            closed: self.inner.closed.load(Ordering::Acquire),
            size: (max != Gauge::UNLIMITED).then_some(max),
            connections: g.connections.load(Ordering::Acquire),
            connected: g.connected.load(Ordering::Acquire),
            busy: g.busy.load(Ordering::Acquire),
            waiting: g.waiting.load(Ordering::Acquire),
        }
    }

    /// Rails `pool.checkout_timeout = ..`.
    pub(crate) fn set_checkout_timeout(&self, timeout: Duration) {
        lock(&self.inner.settings).checkout_timeout = timeout;
    }

    /// Rails `@max_connections` (`None` is unlimited).
    #[allow(clippy::significant_drop_tightening, reason = "guard scope kept")]
    pub(crate) fn set_max(&self, max: Option<usize>) {
        let mut settings = lock(&self.inner.settings);
        settings.max = max;
        self.inner.gauge.set_max(max);
    }

    /// Rails `pool.automatic_reconnect = ..`.
    pub(crate) fn set_automatic_reconnect(&self, on: bool) {
        lock(&self.inner.settings).automatic_reconnect = on;
    }

    /// Set a bookkeeping field of slot `id`.
    pub(crate) fn tweak(&self, id: u64, what: Tweak) {
        if let Some(m) = self.inner.state().metas.iter_mut().find(|m| m.id == id) {
            match what {
                Tweak::LastActivity(t) => m.last_activity = Some(t),
                Tweak::ConnectedSince(t) => m.connected_since = Some(t),
                Tweak::Jitter(j) => m.jitter = j,
                Tweak::Reloadable(r) => m.reloadable = r,
            }
        }
    }

    /// Set what a test needs to age a slot (Rails `idle_since` is writable through `instance_variable_set`).
    pub(crate) fn set_idle_since(&self, id: u64, at: f64) {
        if let Some(m) = self.inner.state().metas.iter_mut().find(|m| m.id == id) {
            m.idle_since = at;
        }
    }

    /// The task asking, as Rails' `IsolatedExecutionState.context`.
    fn owner() -> u64 {
        tokio::task::try_id().map_or(0, |id| id.to_string().parse().unwrap_or(0))
    }

    /// Rails `lease_connection`: the slot this task holds, checked out (not connected) on first ask, and kept
    /// until [`release_connection`](Self::release_connection) or the connection's `close`.
    pub(crate) async fn lease_connection(&self) -> Result<u64> {
        self.check_reconnect()?;
        let owner = Self::owner();
        if let Some(id) = self.pinned_id() {
            self.ensure_pinned_connected().await?;
            lock(&self.inner.pinned_owners).insert(owner);
            return Ok(id);
        }
        if let Some(entry) = lock(&self.inner.leases).get_mut(&owner) {
            entry.sticky = true;
            return Ok(entry.lease.id);
        }
        self.lease_new(owner, true).await
    }

    /// A disconnected pool without `automatic_reconnect` refuses a lease.
    fn check_reconnect(&self) -> Result<()> {
        if !self.inner.settings().automatic_reconnect && self.inner.state().metas.is_empty() {
            return Err(Error::ConnectionLost {
                phase: crate::error::Phase::BeforeSend,
            });
        }
        Ok(())
    }

    /// Check out a slot (not connected) and lease it to `owner`.
    async fn lease_new(&self, owner: u64, sticky: bool) -> Result<u64> {
        let lease = self.checkout_lazy().await?;
        self.run_after_checkout()?;
        let id = lease.id;
        lock(&self.inner.leases).insert(owner, LeaseEntry { lease, sticky });
        Ok(id)
    }

    /// Take the lease of slot `id` from whoever holds it, with its holder.
    fn take_lease_of(&self, id: u64) -> Option<(u64, LeaseEntry<C>)> {
        let mut leases = lock(&self.inner.leases);
        let owner = leases
            .iter()
            .find(|(_, e)| e.lease.id == id)
            .map(|(owner, _)| *owner)?;
        leases.remove(&owner).map(|e| (owner, e))
    }

    /// Rails `with_connection`, the first half: the slot this task holds, leased for the block if it holds none.
    /// Returns its id and whether this call leased it.
    pub(crate) async fn begin_with_connection(&self) -> Result<(u64, bool)> {
        let owner = Self::owner();
        self.check_reconnect()?;
        if let Some(id) = self.pinned_id() {
            self.ensure_pinned_connected().await?;
            return Ok((id, false));
        }
        if let Some(entry) = lock(&self.inner.leases).get(&owner) {
            return Ok((entry.lease.id, false));
        }
        Ok((self.lease_new(owner, false).await?, true))
    }

    /// Rails `with_connection`, the second half: a lease the block made and did not make sticky goes back.
    pub(crate) fn end_with_connection(&self, leased_here: bool) {
        if !leased_here {
            return;
        }
        let owner = Self::owner();
        let entry = {
            let mut leases = lock(&self.inner.leases);
            match leases.get(&owner) {
                Some(e) if !e.sticky => leases.remove(&owner),
                _ => None,
            }
        };
        drop(entry);
    }

    fn run_after_checkout(&self) -> Result<()> {
        let hook = lock(&self.inner.after_checkout).clone();
        hook.map_or(Ok(()), |f| f())
    }

    pub(crate) fn set_after_checkout(&self, hook: Option<AfterCheckout>) {
        *lock(&self.inner.after_checkout) = hook;
    }

    pub(crate) fn set_before_connect(&self, gate: Option<ConnectGate>) {
        *lock(&self.inner.before_connect) = gate;
    }

    pub(crate) fn set_before_checkin(&self, hook: Option<AfterCheckout>) {
        *lock(&self.inner.before_checkin) = hook;
    }

    pub(crate) fn set_on_disconnect(&self, hook: Option<IdHook>) {
        *lock(&self.inner.on_disconnect) = hook;
    }

    pub(crate) fn set_reporter(&self, reporter: Option<Reporter>) {
        *lock(&self.inner.reporter) = reporter;
    }

    pub(crate) fn identity(&self) -> Identity {
        lock(&self.inner.identity).clone()
    }

    pub(crate) fn set_identity(&self, identity: Identity) {
        *lock(&self.inner.identity) = identity;
    }

    /// The pinned connection's slot, if the pool is pinned.
    pub(crate) fn pinned_id(&self) -> Option<u64> {
        lock(&self.inner.pinned).as_ref().map(|p| p.id)
    }

    /// Run `f` on the pinned lease, which is out of its cell while `f` runs.
    async fn with_pinned<R>(&self, f: impl AsyncFnOnce(&mut Lease<C>) -> R) -> Option<R> {
        let mut lease = lock(&self.inner.pinned).as_mut()?.lease.take()?;
        let out = f(&mut lease).await;
        if let Some(p) = lock(&self.inner.pinned).as_mut() {
            p.lease = Some(lease);
        }
        Some(out)
    }

    /// Rails `checkout_and_verify` of the pinned connection: reconnect it if it was disconnected.
    pub(crate) async fn ensure_pinned_connected(&self) -> Result<()> {
        self.with_pinned(async |lease| lease.connect().await)
            .await
            .unwrap_or(Ok(()))
    }

    /// Rails `pin_connection!(lock_thread)`: the connection every checkout and lease returns from now on, with a
    /// transaction (a savepoint when already pinned) open on it.
    pub(crate) async fn pin_connection(&self, lock_thread: bool) -> Result<()> {
        if lock(&self.inner.pinned).is_none() {
            let owner = Self::owner();
            let taken = lock(&self.inner.leases).remove(&owner);
            let lease = match taken {
                Some(entry) => {
                    lock(&self.inner.pinned_owners).insert(owner);
                    entry.lease
                }
                None => self.checkout_lazy().await?,
            };
            let id = lease.id;
            *lock(&self.inner.pinned) = Some(Pinned {
                lease: Some(lease),
                id,
                depth: 0,
                txn_open: false,
                lock: None,
            });
        }
        let depth = {
            let mut guard = lock(&self.inner.pinned);
            let Some(pinned) = guard.as_mut() else {
                return Ok(());
            };
            pinned.depth += 1;
            if lock_thread && pinned.lock.is_none() {
                pinned.lock = Some(self.inner.next_lock.fetch_add(1, Ordering::Relaxed));
            }
            let depth = pinned.depth;
            drop(guard);
            depth
        };
        let sql = if depth == 1 {
            "BEGIN".to_owned()
        } else {
            format!("SAVEPOINT active_record_{}", depth - 1)
        };
        self.with_pinned(async |lease| lease.run(&sql).await)
            .await
            .unwrap_or(Ok(()))?;
        if depth == 1
            && let Some(p) = lock(&self.inner.pinned).as_mut()
        {
            p.txn_open = true;
        }
        Ok(())
    }

    /// Rails `unpin_connection!`: roll the pin's transaction back; `false` when something already ended it.
    pub(crate) async fn unpin_connection(&self) -> Result<bool> {
        let (depth, open) = {
            let mut guard = lock(&self.inner.pinned);
            let Some(pinned) = guard.as_mut() else {
                return Err(Error::Configuration(
                    "There isn't a pinned connection".to_owned(),
                ));
            };
            let before = pinned.depth;
            pinned.depth -= 1;
            let state = (before, pinned.txn_open);
            drop(guard);
            state
        };
        let clean = open;
        if open {
            let sql = if depth == 1 {
                "ROLLBACK".to_owned()
            } else {
                format!("ROLLBACK TO SAVEPOINT active_record_{}", depth - 1)
            };
            self.with_pinned(async |lease| lease.run(&sql).await)
                .await
                .unwrap_or(Ok(()))?;
        }
        if depth == 1 {
            let done = lock(&self.inner.pinned).take();
            lock(&self.inner.pinned_owners).clear();
            drop(done);
        }
        Ok(clean)
    }

    /// Rails `connection.commit_transaction` / `rollback_transaction` of the pinned connection's outermost transaction.
    pub(crate) async fn end_pinned_transaction(&self, id: u64, commit: bool) -> Result<()> {
        let open = lock(&self.inner.pinned)
            .as_ref()
            .is_some_and(|p| p.id == id && p.txn_open && p.depth == 1);
        if !open {
            return Ok(());
        }
        let sql = if commit { "COMMIT" } else { "ROLLBACK" };
        self.with_pinned(async |lease| lease.run(sql).await)
            .await
            .unwrap_or(Ok(()))?;
        if let Some(p) = lock(&self.inner.pinned).as_mut() {
            p.txn_open = false;
        }
        Ok(())
    }

    /// Rails `connection.current_transaction`.
    pub(crate) fn transaction_kind(&self, id: u64) -> TransactionKind {
        match lock(&self.inner.pinned).as_ref() {
            Some(p) if p.id == id && p.txn_open => {
                if p.depth <= 1 {
                    TransactionKind::Real
                } else {
                    TransactionKind::Savepoint
                }
            }
            _ => TransactionKind::Null,
        }
    }

    /// Rails `connection.lock`: the lock's number, `None` for the `NullLock`.
    pub(crate) fn lock_of(&self, id: u64) -> Option<u64> {
        lock(&self.inner.pinned)
            .as_ref()
            .filter(|p| p.id == id)
            .and_then(|p| p.lock)
    }

    /// Rails `release_connection`: this task's lease goes back to the pool.
    pub(crate) fn release_connection(&self) {
        let owner = Self::owner();
        lock(&self.inner.pinned_owners).remove(&owner);
        let entry = lock(&self.inner.leases).remove(&owner);
        drop(entry);
    }

    /// Rails `active_connection?`: this task holds a lease.
    pub(crate) fn active_connection(&self) -> bool {
        let owner = Self::owner();
        lock(&self.inner.leases).contains_key(&owner)
            || lock(&self.inner.pinned_owners).contains(&owner)
    }

    /// Whether this task's lease is sticky (`lease_connection` kept it); `None` when it holds no lease.
    pub(crate) fn lease_sticky(&self) -> Option<bool> {
        lock(&self.inner.leases)
            .get(&Self::owner())
            .map(|e| e.sticky)
    }

    /// Set this task's lease sticky or not (`with_connection(prevent_permanent_checkout: true)` puts it back as it was).
    pub(crate) fn set_lease_sticky(&self, sticky: bool) {
        if let Some(entry) = lock(&self.inner.leases).get_mut(&Self::owner()) {
            entry.sticky = sticky;
        }
    }

    /// Rails `permanent_lease?`: this task has no lease that is a block's, or an error's, to give back.
    pub(crate) fn permanent_lease(&self) -> bool {
        !lock(&self.inner.leases).contains_key(&Self::owner())
    }

    /// Rails `connection.close` of a leased connection: the lease of slot `id` goes back, whoever holds it.
    pub(crate) fn close_leased(&self, id: u64) {
        drop(self.take_lease_of(id));
    }

    /// Rails `pool.remove(conn)` of a leased slot: it leaves the pool and its holder loses the lease.
    pub(crate) fn remove_leased(&self, id: u64) {
        self.remove(id);
        drop(self.take_lease_of(id));
    }

    /// Rails `connect!` on a leased connection.
    pub(crate) async fn connect_leased(&self, id: u64) -> Result<()> {
        let Some((owner, mut entry)) = self.take_lease_of(id) else {
            return Ok(());
        };
        let out = entry.lease.connect().await;
        lock(&self.inner.leases).insert(owner, entry);
        out
    }

    /// An idle connected slot if there is one right now, else `None` (sqlx `try_acquire`).
    #[allow(clippy::unused_async, reason = "kept async: callers `.await` it")]
    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    pub(crate) async fn try_checkout(&self) -> Option<Lease<C>> {
        let (id, raw) = {
            let mut state = self.inner.state();
            if self.is_closed() || self.is_sealed() {
                return None;
            }
            let pick = state
                .available
                .iter()
                .rev()
                .copied()
                .find(|id| state.metas.iter().any(|m| m.id == *id && m.raw.is_some()))?;
            state.available.retain(|a| *a != pick);
            let raw = Self::take_raw(&mut state, pick);
            drop(state);
            (pick, raw)
        };
        Some(Lease {
            pool: self.clone(),
            id,
            conn: raw,
            discard: false,
            unfinished: false,
            adrift: None,
        })
    }

    /// Close a connection in the background, counted until it is done.
    fn close_later(&self, handle: &tokio::runtime::Handle, conn: C) {
        let closing = Closing::new(self.clone(), None);
        handle.spawn(async move {
            conn.close().await;
            drop(closing);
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
        // The common case, an idle live slot that needs no ping: no settings copy, no await.
        let mut lease = if let Some(lease) = self.checkout_idle() {
            lease
        } else {
            let timeout = self.inner.settings().checkout_timeout;
            self.checkout_within(timeout).await?
        };
        self.note_cancel_key(&mut lease).await;
        Ok(lease)
    }

    /// The slot [`acquire`](Self::acquire) and `verify_raw` would hand out for an idle, connected,
    /// recently used slot (no ping, not past `max_age`), taken under one lock. `None` when any other
    /// case applies: the slow path then does what it always did.
    fn checkout_idle(&self) -> Option<Lease<C>> {
        let (always_verify, max_age) = {
            let settings = lock(&self.inner.settings);
            (settings.always_verify, settings.max_age)
        };
        if always_verify || self.is_closed() || self.is_sealed() {
            return None;
        }
        let now = self.inner.now();
        let mut state = self.inner.state();
        if state.exclusive.is_some() {
            return None;
        }
        let id = *state.available.last()?;
        let meta = state.metas.iter_mut().find(|m| m.id == id)?;
        let since = meta.connected_since?;
        meta.raw.as_ref()?;
        let too_old =
            max_age.is_some_and(|max| now - since >= max.as_secs_f64() * (1.0 - meta.jitter));
        if too_old || now - meta.idle_since >= super::VERIFY_AFTER_IDLE.as_secs_f64() {
            return None;
        }
        meta.in_use = true;
        meta.last_activity = Some(now);
        meta.verified = true;
        let raw = meta.raw.take()?;
        state.available.pop();
        drop(state);
        Some(Lease {
            pool: self.clone(),
            id,
            conn: Some(raw),
            discard: false,
            unfinished: false,
            adrift: None,
        })
    }

    pub(crate) async fn checkout_within(&self, timeout: Duration) -> Result<Lease<C>> {
        self.checkout_for(Wait::since(timeout, Instant::now()))
            .await
    }

    async fn checkout_for(&self, wait: Wait) -> Result<Lease<C>> {
        let mut lease = self
            .checkout_lazy_within(wait.timeout, wait.started)
            .await?;
        lease.connect_within(wait).await?;
        Ok(lease)
    }

    /// `checkout` with one attempt to connect: a failure is returned, not retried until the
    /// checkout times out (Rails `reconnect!` raises what `configure_connection` raised).
    pub(crate) async fn checkout_once(&self) -> Result<Lease<C>> {
        let mut lease = self.checkout_lazy().await?;
        Box::pin(lease.reopen()).await?;
        Ok(lease)
    }

    /// Rails `pool.checkout`: the slot, not yet connected (Rails' `clean!`); [`Lease::connect`] connects it.
    pub(crate) async fn checkout_lazy(&self) -> Result<Lease<C>> {
        let timeout = self.inner.settings().checkout_timeout;
        self.checkout_lazy_within(timeout, Instant::now()).await
    }

    async fn checkout_lazy_within(&self, timeout: Duration, started: Instant) -> Result<Lease<C>> {
        let grant = self.acquire(timeout, started).await?;
        if matches!(grant, Grant::Room(_)) {
            // A new slot is being made (Rails `new_connection`): concurrent checkouts make theirs side by side.
            let gate = lock(&self.inner.before_connect).clone();
            if let Some(gate) = gate {
                gate().await;
            }
        }
        let (id, raw) = match grant {
            Grant::Slot(id, raw) => (id, raw),
            Grant::Room(id) => (id, None),
        };
        Ok(Lease {
            pool: self.clone(),
            id,
            conn: raw,
            discard: false,
            unfinished: false,
            adrift: None,
        })
    }

    /// No place came free in time. When a server that stopped answering holds one, that is the
    /// reason, not a pool whose connections are all in use.
    fn timeout_error(&self, timeout: Duration, started: Instant) -> Error {
        let wait = Wait::since(timeout, started);
        if lock(&self.inner.silence).explains(wait) {
            return self.no_answer(wait);
        }
        wait.timeout_error()
    }

    /// Take an idle slot, make room for a new one, or queue.
    async fn acquire(&self, timeout: Duration, started: Instant) -> Result<Grant<C>> {
        if let Some(error) = self.sealed() {
            return Err(error);
        }
        let (waiter, rx) = {
            let settings = self.inner.settings();
            let mut state = self.inner.state();
            if self.is_closed() {
                return Err(Error::PoolClosed);
            }
            // A group action holds the pool: this checkout waits for it, behind any caller already queued.
            if state.exclusive.is_none() {
                if let Some(id) = state.available.pop() {
                    let raw = Self::take_raw(&mut state, id);
                    return Ok(Grant::Slot(id, raw));
                }
                let size = state.metas.len();
                // Connections in maintenance come back soon: wait for one rather than open another (Rails
                // `try_to_queue_for_background_connection`).
                let behind_maintenance = state.maintaining > state.waiters.len();
                if !behind_maintenance && settings.max.is_none_or(|max| size < max) {
                    // Rails: the pool wakes up when a thread other than its creator uses it, or it has connections.
                    if !state.metas.is_empty()
                        || Self::owner() != self.inner.original_context.load(Ordering::Relaxed)
                    {
                        state.activated = true;
                    }
                    let meta = self.inner.new_meta(settings.max_jitter);
                    let id = meta.id;
                    state.metas.push(meta);
                    return Ok(Grant::Room(id));
                }
            }
            let (tx, rx) = oneshot::channel();
            let waiter = state.next_waiter;
            state.next_waiter += 1;
            state.waiters.push_back((waiter, tx));
            drop(state);
            (waiter, rx)
        };
        let mut queued = Queued { pool: self, rx };
        // Rails' queue reaps while it waits: a lease whose task is gone comes back to the waiter.
        let deadline = started + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.inner.state().waiters.retain(|(id, _)| *id != waiter);
                return Err(self.timeout_error(timeout, started));
            }
            match tokio::time::timeout(left.min(Duration::from_millis(20)), &mut queued.rx).await {
                Ok(Ok(grant)) => return Ok(grant),
                Ok(Err(_)) => return Err(Error::PoolClosed),
                Err(_) => self.reap(),
            }
        }
    }

    fn take_raw(state: &mut State<C>, id: u64) -> Option<C> {
        let m = state.metas.iter_mut().find(|m| m.id == id)?;
        m.in_use = true;
        m.raw.take()
    }

    /// Connect. What passes by itself (the server is starting, has no connection left, or cut the
    /// login) is tried again until the time is up, and then ends in the last attempt's failure. A
    /// server that is not there ends the checkout at once, as in Rails, whose `checkout_timeout`
    /// is only for a free place; [`open`](Self::open) waits for it.
    async fn connect_until(&self, wait: Wait) -> Result<C> {
        let mut pause = Duration::from_millis(50);
        let mut last = None;
        loop {
            let left = wait.left();
            if left.is_zero() {
                return Err(last.unwrap_or_else(|| self.no_answer(wait)));
            }
            match self.attempt(left).await {
                Err(_) => return Err(last.unwrap_or_else(|| self.no_answer(wait))),
                Ok(Ok(conn)) => return Ok(conn),
                Ok(Err(e)) => {
                    if !wait.again(&e) {
                        return Err(e);
                    }
                    if wait.left() <= pause {
                        tokio::time::sleep(wait.left()).await;
                        return Err(e);
                    }
                    last = Some(e);
                    tokio::time::sleep(pause).await;
                    pause = (pause * 2).min(Duration::from_secs(1));
                }
            }
        }
    }

    /// One connect, for as long as `limit` ([`Wire::file`]: as long as it takes).
    async fn attempt(
        &self,
        limit: Duration,
    ) -> std::result::Result<Result<C>, tokio::time::error::Elapsed> {
        let connect = (self.inner.connect)();
        if self.inner.wire.file {
            return Ok(connect.await);
        }
        tokio::time::timeout(limit, connect).await
    }

    /// A connection was being opened when the time ran out: not a pool whose connections are all
    /// in use.
    fn no_answer(&self, wait: Wait) -> Error {
        self.inner
            .wire
            .no_answer
            .as_ref()
            .map_or_else(|| wait.timeout_error(), |f| f(wait.timeout))
    }

    /// End what `conn` is still running: `cancel` is the cancel already on its way, if any. `true`
    /// once the connection answers again and has nothing left to read, `false` when it is dead.
    ///
    /// Nothing is read before the server was told to stop. A read that finds data never waits, so
    /// what a server keeps sending is read in a single poll: that would hold the thread, and with
    /// it every timeout and the cancel itself, until the statement ends.
    async fn quieten(
        &self,
        conn: &mut C,
        cancel: &mut Option<tokio::task::JoinHandle<bool>>,
    ) -> bool {
        let mut stopped = false;
        loop {
            let told = if let Some(sent) = cancel.as_mut() {
                let told = matches!(sent.await, Ok(true));
                *cancel = None;
                told
            } else if stopped {
                true
            } else if let (Some(cancel), Some(key)) = (&self.inner.wire.cancel, conn.cancel_key()) {
                cancel(key).await
            } else {
                return false;
            };
            if !told {
                tokio::time::sleep(CANCEL_AGAIN).await;
                continue;
            }
            match tokio::time::timeout(CANCEL_AGAIN, conn.ping()).await {
                Ok(true) => return true,
                // The first refusal can be the stopped statement's own error, read late.
                Ok(false) if !stopped => stopped = true,
                Ok(false) => return false,
                Err(_) => {}
            }
        }
    }

    /// Close a connection whose statement nobody waits for any more. The slot counts as in use until
    /// the server is done with it, so the pool never has more connections than its limit; then a
    /// waiter gets the room.
    fn put_down(&self, handle: &tokio::runtime::Handle, id: u64, mut conn: C, adrift: Adrift) {
        let pool = self.clone();
        let closing = Closing::new(self.clone(), Some(id));
        if adrift.silent {
            // It has missed one deadline already.
            let now = Instant::now();
            let since = now.checked_sub(pool.inner.wire.cancel_limit).unwrap_or(now);
            lock(&pool.inner.silence).open.push((id, since));
        }
        handle.spawn(async move {
            let mut limit = pool.inner.wire.cancel_limit;
            if adrift.fatal {
                // A server left waiting for the rest of a `COPY` ends it when the connection closes.
                limit = limit.min(CANCEL_AGAIN * 4);
            }
            let mut cancel = adrift.cancel;
            let quiet = async {
                // Often the server had finished already and only its answer was unread: it answers at
                // once, and the cancel is not needed.
                if adrift.brief
                    && matches!(
                        tokio::time::timeout(CANCEL_AGAIN, conn.ping()).await,
                        Ok(true)
                    )
                {
                    if let Some(sent) = cancel.take() {
                        sent.abort();
                    }
                    return true;
                }
                pool.quieten(&mut conn, &mut cancel).await
            };
            let ended = tokio::time::timeout(limit, quiet).await;
            if ended.is_err()
                && !adrift.fatal
                && let Some(lost) = &pool.inner.wire.lost
            {
                lost.store(true, Ordering::Release);
            }
            let _ = tokio::time::timeout(CANCEL_AGAIN, conn.close()).await;
            if adrift.silent {
                lock(&pool.inner.silence).end(id, false);
            }
            drop(closing);
        });
    }

    /// Rails `checkout_and_verify`: a connected slot is pinged when it was idle a while, an
    /// unconnected one connects.
    async fn verify_raw(&self, id: u64, raw: Option<C>, wait: Wait) -> Result<Option<C>> {
        let mut raw = raw;
        let (idle_for, too_old) = {
            let max_age = self.inner.settings().max_age.map(|d| d.as_secs_f64());
            let now = self.inner.now();
            self.inner
                .state()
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
        if too_old && let Some(old) = raw.take() {
            old.close().await;
        }
        if let Some(conn) = raw.as_mut()
            && (self.inner.settings().always_verify
                || idle_for >= super::VERIFY_AFTER_IDLE.as_secs_f64())
            && !matches!(
                tokio::time::timeout(wait.left(), conn.ping()).await,
                Ok(true)
            )
            && let Some(dead) = raw.take()
        {
            dead.close().await;
        }
        if raw.is_none() {
            match self.connect_until(wait).await {
                Ok(conn) => {
                    raw = Some(conn);
                    let now = self.inner.now();
                    if let Some(m) = self.inner.state().metas.iter_mut().find(|m| m.id == id) {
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
        if let Some(m) = self.inner.state().metas.iter_mut().find(|m| m.id == id) {
            m.last_activity = Some(now);
            m.verified = true;
        }
        Ok(raw)
    }

    /// Rails `pool.remove`: forget a slot, and give a waiter room for a new one.
    pub(crate) fn remove(&self, id: u64) {
        let mut state = self.inner.state();
        state.metas.retain(|m| m.id != id);
        state.available.retain(|a| *a != id);
        self.make_room(&mut state);
        drop(state);
    }

    /// A slot left the pool; the first waiter may make one.
    fn make_room(&self, state: &mut State<C>) {
        if state.exclusive.is_some() {
            return;
        }
        let settings = self.inner.settings();
        // Waiters that a connection in maintenance will serve when it returns do not get a new slot.
        while state.waiters.len() > state.maintaining {
            let Some((wid, tx)) = state.waiters.pop_front() else {
                break;
            };
            let size = state.metas.len();
            if settings.max.is_some_and(|max| size >= max) {
                state.waiters.push_front((wid, tx));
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
                    lock(&pool.inner.silence).open.push((id, Instant::now()));
                    let keep = hook(&mut conn).await;
                    lock(&pool.inner.silence).end(id, keep);
                    if keep {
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
        // The clock is read before the pool lock: the lock is held only for the bookkeeping, and a
        // clock that calls back into the pool cannot deadlock on it.
        let now = self.inner.now();
        let mut state = self.inner.state();
        if self.is_closed() {
            state.metas.retain(|m| m.id != id);
            if let Some(conn) = conn
                && let Ok(handle) = tokio::runtime::Handle::try_current()
            {
                self.close_later(&handle, conn);
            }
            return;
        }
        let Some(pos) = state.metas.iter().position(|m| m.id == id) else {
            // Removed while it was leased: nothing keeps it.
            if let Some(conn) = conn
                && let Ok(handle) = tokio::runtime::Handle::try_current()
            {
                self.close_later(&handle, conn);
            }
            return;
        };
        state.metas[pos].idle_since = now;
        // A group action collecting the pool takes the connection before any waiter does.
        if state.exclusive.is_some() {
            let notify = state.exclusive.as_ref().map(|e| Arc::clone(&e.notify));
            if let Some(ex) = state.exclusive.as_mut() {
                ex.collected.push((id, conn));
            }
            drop(state);
            if let Some(n) = notify {
                n.notify_waiters();
            }
            return;
        }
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
        state.metas[pos].raw = conn;
        state.available.push(id);
    }

    /// Close idle slots idle at least `minimum_idle` (Rails `flush`), keeping `min` slots unless
    /// `minimum_idle` is zero or less. Returns how many closed.
    #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
    pub(crate) async fn flush(&self, minimum_idle: Option<f64>) -> usize {
        let Some(minimum_idle) = minimum_idle else {
            return 0;
        };
        let min = self.inner.settings().min;
        let removed: Vec<Option<C>> = {
            let mut state = self.inner.state();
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
                    out.push(m.raw);
                }
            }
            self.make_room(&mut state);
            drop(state);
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
        self.inner.state().activated = false;
        closed
    }

    /// Rails `disconnect` / `disconnect!` / `clear_reloadable_connections(!)`: hold the pool exclusively, wait up to the
    /// checkout timeout for every matching leased connection to come back, then close them all. `force` (the bang
    /// forms) proceeds after the timeout, taking the leases that did not return; otherwise the pool is restored and
    /// [`Error::ExclusiveConnectionTimeout`] is returned (Rails `with_exclusively_acquired_all_connections`).
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    pub(crate) async fn disconnect_all(&self, force: bool, reloadable_only: bool) -> Result<()> {
        // Rails waits twice the checkout timeout for the other holders (`attempt_to_checkout_all_existing_connections`).
        let timeout = self.inner.settings().checkout_timeout * 2;
        let started = Instant::now();
        self.reap();
        // The caller's own connections are taken at once: it cannot return them while it waits.
        let pinned = self.pinned_id();
        let own: Vec<u64> = {
            let owner = Self::owner();
            lock(&self.inner.leases)
                .get(&owner)
                .map(|e| e.lease.id)
                .into_iter()
                .chain(pinned)
                .collect()
        };
        let notify = Arc::new(tokio::sync::Notify::new());
        // One group action at a time.
        loop {
            {
                let mut state = self.inner.state();
                if state.exclusive.is_none() {
                    state.exclusive = Some(Exclusive {
                        collected: Vec::new(),
                        notify: Arc::clone(&notify),
                    });
                    break;
                }
                drop(state);
            }
            if started.elapsed() >= timeout {
                return Err(Error::ExclusiveConnectionTimeout {
                    timeout,
                    pool: crate::error::NamedPool::default(),
                });
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let matches = |m: &Meta<C>| !reloadable_only || m.reloadable;
        let mut timed_out = false;
        let mut counted = false;
        loop {
            let notified = notify.notified();
            tokio::pin!(notified);
            // Register interest before looking, so a return between the look and the wait is not lost.
            notified.as_mut().enable();
            {
                let mut state = self.inner.state();
                // Idle slots are collected at once.
                let idle: Vec<u64> = state
                    .available
                    .iter()
                    .copied()
                    .filter(|id| {
                        state
                            .metas
                            .iter()
                            .find(|m| m.id == *id)
                            .is_some_and(matches)
                    })
                    .collect();
                for id in idle {
                    state.available.retain(|a| *a != id);
                    let mut raw = None;
                    if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
                        m.in_use = true;
                        raw = m.raw.take();
                    }
                    if let Some(ex) = state.exclusive.as_mut() {
                        ex.collected.push((id, raw));
                    }
                }
                let collected: Vec<u64> = state
                    .exclusive
                    .as_ref()
                    .map(|e| e.collected.iter().map(|(id, _)| *id).collect())
                    .unwrap_or_default();
                let pending = state
                    .metas
                    .iter()
                    .any(|m| !collected.contains(&m.id) && !own.contains(&m.id));
                drop(state);
                if !pending {
                    break;
                }
            }
            let left = timeout.saturating_sub(started.elapsed());
            if left.is_zero() {
                timed_out = true;
                break;
            }
            if !counted {
                counted = true;
                self.inner.state().group_waiting += 1;
            }
            let _ = tokio::time::timeout(left.min(Duration::from_millis(20)), notified).await;
            self.reap();
        }
        // Take the group action's hold off, and decide what happens to what it collected.
        let (collected, stranded, order) = {
            let mut state = self.inner.state();
            if counted {
                state.group_waiting -= 1;
            }
            let order: Vec<u64> = state.metas.iter().map(|m| m.id).collect();
            let ex = state.exclusive.take();
            let collected = ex.map(|e| e.collected).unwrap_or_default();
            let ids: Vec<u64> = collected.iter().map(|(id, _)| *id).collect();
            let stranded: Vec<u64> = state
                .metas
                .iter()
                .filter(|m| !ids.contains(&m.id) && Some(m.id) != pinned)
                .map(|m| m.id)
                .collect();
            drop(state);
            (collected, stranded, order)
        };
        if timed_out && !force {
            // Restore the pool as it was, and report.
            for (id, conn) in collected {
                let mut state = self.inner.state();
                if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
                    m.in_use = false;
                    m.raw = conn;
                    Self::park_or_serve(&mut state, id);
                }
            }
            let mut state = self.inner.state();
            self.make_room(&mut state);
            drop(state);
            return Err(Error::ExclusiveConnectionTimeout {
                timeout,
                pool: crate::error::NamedPool::default(),
            });
        }
        let mut closing: Vec<(u64, C)> = Vec::new();
        let mut removed: Vec<u64> = Vec::new();
        {
            let mut state = self.inner.state();
            for (id, conn) in collected {
                let keep = state
                    .metas
                    .iter()
                    .find(|m| m.id == id)
                    .is_some_and(|m| !matches(m));
                if keep {
                    // Not part of this action: back where it was.
                    if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
                        m.in_use = false;
                        m.raw = conn;
                    }
                    Self::park_or_serve(&mut state, id);
                } else {
                    state.metas.retain(|m| m.id != id);
                    removed.push(id);
                    closing.extend(conn.map(|c| (id, c)));
                }
            }
            // Leases that did not come back are taken from their holders (Rails `steal!`).
            state.metas.retain(|m| !stranded.contains(&m.id));
            removed.extend(stranded.iter().copied());
            if !reloadable_only {
                // Stop maintaining the minimum size until reactivated.
                state.activated = false;
            }
            self.make_room(&mut state);
            drop(state);
        }
        let taken: Vec<_> = {
            let mut leases = lock(&self.inner.leases);
            let owners: Vec<u64> = leases
                .iter()
                .filter(|(_, e)| stranded.contains(&e.lease.id))
                .map(|(o, _)| *o)
                .collect();
            let taken: Vec<_> = owners
                .into_iter()
                .filter_map(|o| leases.remove(&o))
                .collect();
            drop(leases);
            taken
        };
        drop(taken);
        // The pinned connection stays the pool's, disconnected: the next checkout reconnects it (Rails `disconnect!`).
        if let Some(id) = pinned {
            if let Some(conn) = self
                .with_pinned(async |lease| lease.conn.take())
                .await
                .flatten()
            {
                closing.push((id, conn));
            }
            if let Some(m) = self.inner.state().metas.iter_mut().find(|m| m.id == id) {
                m.connected_since = None;
                m.last_activity = None;
            }
        }
        // Each connection, in the pool's order: one that was in use is checked in (its holder loses it), then all are
        // disconnected. A failure is reported and the rest go on (Rails `error_reporter.handle`).
        let before_checkin = lock(&self.inner.before_checkin).clone();
        let on_disconnect = lock(&self.inner.on_disconnect).clone();
        let reporter = lock(&self.inner.reporter).clone();
        let report = |e: &Error| {
            if let Some(r) = &reporter {
                r(e, "active_record.connection_pool");
            }
        };
        for id in order {
            let was_removed = removed.contains(&id);
            if !was_removed && Some(id) != pinned {
                continue;
            }
            if stranded.contains(&id)
                && let Some(hook) = &before_checkin
                && let Err(e) = hook()
            {
                report(&e);
            }
            if let Some(hook) = &on_disconnect
                && let Err(e) = hook(id)
            {
                report(&e);
            }
            let pos = closing.iter().position(|(cid, _)| *cid == id);
            if let Some(pos) = pos {
                closing.remove(pos).1.close().await;
            }
        }
        for (_, conn) in closing {
            conn.close().await;
        }
        Ok(())
    }

    /// Rails `reap`: a lease its owner abandoned is returned or removed.
    #[allow(clippy::similar_names, reason = "names kept as written")]
    pub(crate) fn reap(&self) {
        let mut state = self.inner.state();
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
        drop(state);
    }

    /// Rails `prepopulate`: open slots until the pool has `min`, each allowed to preconnect.
    #[allow(clippy::unused_async, reason = "kept async: callers `.await` it")]
    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    pub(crate) async fn prepopulate(&self) -> Result<usize> {
        let min = self.inner.settings().min;
        if self.is_closed() || !self.activated() {
            return Ok(0);
        }
        let mut made = 0;
        loop {
            let id = {
                let mut state = self.inner.state();
                let settings = self.inner.settings();
                let size = state.metas.len();
                if state.metas.len() >= min || settings.max.is_some_and(|max| size >= max) {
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
        S: Fn(&SlotInfo, usize) -> bool + Sync,
        W: for<'a> Fn(&'a mut Option<C>) -> Fut<'a, Touch> + Sync,
    {
        let mut done = Vec::new();
        while self.maintain_step(&select, &work, &mut done, None).await {}
        done.len()
    }

    /// One round of Rails' `sequential_maintenance`: the idle slots `select` (given the slot and how many slots are
    /// available) accepts, least idle first, minus those `done` already; the first is taken out as in use, shown to `visit`
    /// (with the number of slots then available), given to `work`, and returned, to the first waiting checkout when
    /// there is one. `false` when nothing was left to do.
    async fn maintain_step<S, W>(
        &self,
        select: &S,
        work: &W,
        done: &mut Vec<u64>,
        visit: Option<&(dyn Fn(SlotInfo, usize) -> Fut<'static, ()> + Sync)>,
    ) -> bool
    where
        S: Fn(&SlotInfo, usize) -> bool + Sync,
        W: for<'a> Fn(&'a mut Option<C>) -> Fut<'a, Touch> + Sync,
    {
        let (id, mut conn, seen) = {
            let mut state = self.inner.state();
            if self.is_closed() {
                return false;
            }
            let available = state.available.len();
            let mut candidates: Vec<(u64, f64)> = state
                .available
                .iter()
                .copied()
                .filter_map(|id| {
                    let m = state.metas.iter().find(|m| m.id == id)?;
                    let info = self.inner.info(m);
                    select(&info, available).then_some((id, info.seconds_idle))
                })
                .collect();
            candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
            let Some(id) = candidates
                .into_iter()
                .map(|(id, _)| id)
                .find(|id| !done.contains(id))
            else {
                return false;
            };
            state.available.retain(|a| *a != id);
            state.maintaining += 1;
            let conn = Self::take_raw(&mut state, id);
            let seen = state
                .metas
                .iter()
                .find(|m| m.id == id)
                .map(|m| (self.inner.info(m), state.available.len()));
            drop(state);
            (id, conn, seen)
        };
        if let (Some(visit), Some((info, available))) = (visit, seen) {
            visit(info, available).await;
        }
        let touched = work(&mut conn).await;
        done.push(id);
        let now = self.inner.now();
        let mut state = self.inner.state();
        state.maintaining -= 1;
        if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
            if let Some(c) = conn {
                m.raw = Some(c);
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
            } else {
                m.connected_since = None;
                m.last_activity = None;
                m.verified = false;
            }
            m.in_use = false;
        }
        // A checkout that queued behind the maintenance gets the slot first (Rails `return_from_maintenance`).
        Self::park_or_serve(&mut state, id);
        drop(state);
        true
    }

    /// The slot `id` (idle, its connection in the meta) goes to the first waiting checkout, else to the idle stack.
    fn park_or_serve(state: &mut State<C>, id: u64) {
        while let Some((_, tx)) = state.waiters.pop_front() {
            let raw = Self::take_raw(state, id);
            match tx.send(Grant::Slot(id, raw)) {
                Ok(()) => return,
                Err(Grant::Slot(_, back)) => {
                    if let Some(m) = state.metas.iter_mut().find(|m| m.id == id) {
                        m.in_use = false;
                        m.raw = back;
                    }
                }
                Err(Grant::Room(_)) => {}
            }
        }
        state.available.push(id);
    }

    /// Rails `retire_old_connections`: disconnect slots connected longer than `max_age`
    /// (jittered per slot). The slots stay in the pool, unconnected.
    pub(crate) async fn retire_old_connections(&self, max_age: Option<Duration>) -> usize {
        let max_age = max_age.map_or(f64::INFINITY, |d| d.as_secs_f64());
        self.maintain(
            move |s, _| {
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
            |s, _| (!s.connected || !s.verified) && s.allow_preconnect,
            move |conn| {
                let connect = Arc::clone(&connect);
                Box::pin(async move {
                    if conn.is_none()
                        && let Ok(c) = connect().await
                    {
                        *conn = Some(c);
                        return Touch::Connected;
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
            move |s, _| {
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
            let mut state = self.inner.state();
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
    #[allow(clippy::significant_drop_tightening, reason = "guard scope kept")]
    pub(crate) async fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        let removed: Vec<Option<C>> = {
            let mut state = self.inner.state();
            state.available.clear();
            state.waiters.clear();
            let mut out = Vec::new();
            let metas = std::mem::take(&mut state.metas);
            for m in metas {
                if m.in_use {
                    state.metas.push(m);
                } else {
                    out.push(m.raw);
                }
            }
            out
        };
        for conn in removed.into_iter().flatten() {
            conn.close().await;
        }
    }
}

/// A connection closing in the background. Its end is noted when this is dropped, so also when the
/// runtime shuts down and drops the task that closes it.
struct Closing<C: SlotConn> {
    pool: SlotPool<C>,
    /// The slot that leaves the pool with the connection, if it has not yet.
    slot: Option<u64>,
}

impl<C: SlotConn> Closing<C> {
    fn new(pool: SlotPool<C>, slot: Option<u64>) -> Self {
        pool.inner.closing.fetch_add(1, Ordering::AcqRel);
        Self { pool, slot }
    }
}

impl<C: SlotConn> Drop for Closing<C> {
    fn drop(&mut self) {
        self.pool.inner.closing.fetch_sub(1, Ordering::AcqRel);
        if let Some(id) = self.slot {
            self.pool.remove(id);
        }
    }
}

/// A checked-out slot (Rails: a leased adapter). Returned to the pool when dropped.
pub struct Lease<C: SlotConn> {
    pool: SlotPool<C>,
    id: u64,
    conn: Option<C>,
    discard: bool,
    unfinished: bool,
    adrift: Option<Adrift>,
}

/// A statement whose caller went away before it finished: the connection must not run anything
/// else until it has ended.
struct Adrift {
    /// The cancel sent when the caller went.
    cancel: Option<tokio::task::JoinHandle<bool>>,
    /// The connection cannot be brought back in step, only closed (a `COPY` cut in half).
    fatal: bool,
    /// See [`Flight::brief`].
    brief: bool,
    /// The server missed the client deadline.
    silent: bool,
}

/// A statement on its way on a leased connection. Dropped before [`land`](Flight::land), as when the
/// caller's future is dropped, it cancels the statement on the server and marks the lease, which
/// then does not go back to the pool.
#[allow(clippy::struct_excessive_bools, reason = "independent marks")]
pub struct Flight<'a, C: SlotConn> {
    lease: &'a mut Lease<C>,
    armed: bool,
    fatal: bool,
    brief: bool,
    /// The server missed the client deadline.
    silent: bool,
}

/// How a statement ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The server answered, with a result or an error: the connection is ready for the next one.
    Answered,
    /// The connection is gone.
    Lost,
    /// The client stopped waiting; the server may still be working on it.
    Expired,
}

impl<C: SlotConn> Flight<'_, C> {
    /// Dropping this statement leaves the connection out of step for good.
    #[must_use]
    #[cfg(feature = "postgres")]
    pub(crate) const fn fatal(mut self) -> Self {
        self.fatal = true;
        self
    }

    /// Whether the answer is short whatever the statement does, as without rows: what is unread of
    /// it can be read before the server was told to stop.
    #[must_use]
    pub(crate) const fn brief(mut self, brief: bool) -> Self {
        self.brief = brief;
        self
    }

    pub(crate) fn land(mut self, end: End) {
        self.silent = end == End::Expired;
        self.armed &= self.silent;
        if end != End::Answered {
            self.lease.discard();
        }
    }
}

impl<C: SlotConn> std::ops::Deref for Flight<'_, C> {
    type Target = C;
    fn deref(&self) -> &C {
        self.lease
    }
}

impl<C: SlotConn> std::ops::DerefMut for Flight<'_, C> {
    fn deref_mut(&mut self) -> &mut C {
        self.lease
    }
}

impl<C: SlotConn> Drop for Flight<'_, C> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let key = self.lease.conn.as_ref().and_then(SlotConn::cancel_key);
        let cancel = match (
            &self.lease.pool.inner.wire.cancel,
            key,
            tokio::runtime::Handle::try_current(),
        ) {
            (Some(cancel), Some(key), Ok(handle)) => Some(handle.spawn(cancel(key))),
            _ => None,
        };
        self.lease.adrift = Some(Adrift {
            cancel,
            fatal: self.fatal,
            brief: self.brief,
            silent: self.silent,
        });
    }
}

impl<C: SlotConn> Lease<C> {
    /// Mark the connection as running a statement until the returned guard lands. A backend with
    /// nothing to cancel by (SQLite) needs no guard.
    pub(crate) fn flight(&mut self) -> Flight<'_, C> {
        let armed = self.conn.as_ref().is_some_and(|c| c.cancel_key().is_some());
        Flight {
            lease: self,
            armed,
            fatal: false,
            brief: false,
            silent: false,
        }
    }

    /// Whether a statement was left running on this connection.
    pub(crate) const fn is_adrift(&self) -> bool {
        self.adrift.is_some()
    }

    /// Wait until a statement left running has ended, so the next one can go out. `false`: the
    /// connection cannot be used again.
    pub(crate) async fn recover(&mut self) -> bool {
        let (Some(adrift), Some(conn)) = (self.adrift.as_mut(), self.conn.as_mut()) else {
            return true;
        };
        if self.discard || adrift.fatal {
            return false;
        }
        let limit = self.pool.inner.wire.cancel_limit;
        // On the heap: rare, and large next to the statements that hold this future.
        let quiet = Box::pin(self.pool.quieten(conn, &mut adrift.cancel));
        if matches!(tokio::time::timeout(limit, quiet).await, Ok(true)) {
            self.adrift = None;
            return true;
        }
        self.discard = true;
        false
    }

    /// The driver bits of the pool this lease came from ([`SlotPool::marks`]).
    #[cfg_attr(not(feature = "sqlite"), allow(dead_code))]
    pub(crate) fn marks(&self) -> &std::sync::atomic::AtomicU8 {
        self.pool.marks()
    }

    /// Give the slot up instead of returning it: a connection that is known dead (sqlx `detach`,
    /// `close_on_drop`): its place is free at once and the connection closes in the background.
    pub(crate) const fn discard(&mut self) {
        self.discard = true;
    }

    /// Whether a transaction is still to be rolled back on it: until it is, giving the slot back
    /// closes the connection.
    pub(crate) const fn set_unfinished(&mut self, unfinished: bool) {
        self.unfinished = unfinished;
    }

    /// Rails `verify!`: connect the slot if it is not connected, ping it if it was idle a while, and
    /// replace it if it is past `max_age`.
    pub(crate) async fn connect(&mut self) -> Result<()> {
        let timeout = self.pool.inner.settings().checkout_timeout;
        self.connect_within(Wait::since(timeout, Instant::now()))
            .await
    }

    async fn connect_within(&mut self, wait: Wait) -> Result<()> {
        if self.is_adrift() && !self.recover().await {
            return Box::pin(self.reopen()).await;
        }
        let raw = self.conn.take();
        let id = self.id;
        // The pool is told the slot is checked out: a cancelled connect leaves it returned, not lost.
        self.conn = self.pool.verify_raw(id, raw, wait).await?;
        Ok(())
    }

    /// Close the connection and open a new one in the same slot (Rails `reconnect!`): the slot
    /// is kept, so a pool of one can reconnect. On failure the slot stays unconnected.
    pub(crate) async fn reopen(&mut self) -> Result<()> {
        // A statement left running is stopped first: its server process would outlive the close.
        self.recover().await;
        self.discard = false;
        self.adrift = None;
        if let Some(old) = self.conn.take() {
            old.close().await;
        }
        // One attempt: a failure is the caller's (Rails `reconnect!` raises), not retried until the
        // checkout times out.
        let timeout = self.pool.inner.settings().checkout_timeout;
        let wait = Wait::since(timeout, Instant::now());
        let conn = match self.pool.attempt(timeout).await {
            Ok(result) => result?,
            Err(_) => return Err(self.pool.no_answer(wait)),
        };
        self.conn = Some(conn);
        Ok(())
    }

    /// Close the connection, and keep the slot without one until [`reopen`](Self::reopen).
    #[cfg_attr(not(feature = "sqlite"), allow(dead_code))]
    pub(crate) async fn close_now(&mut self) {
        // A statement left running is stopped first, as in `reopen`.
        self.recover().await;
        self.adrift = None;
        if let Some(old) = self.conn.take() {
            old.close().await;
        }
    }

    /// Run one statement on the connection, connecting it first.
    pub(crate) async fn run(&mut self, sql: &str) -> Result<()> {
        self.connect().await?;
        if self.conn.is_none() {
            return Ok(());
        }
        let mut on = self.flight().brief(true);
        let out = on.execute(sql).await;
        on.land(match &out {
            Err(Error::ConnectionLost { .. }) => End::Lost,
            _ => End::Answered,
        });
        out
    }

    /// Whether the slot holds a live connection (Rails `connected?`).
    pub(crate) const fn connected(&self) -> bool {
        self.conn.is_some()
    }

    /// The task that leased it is gone without returning it: `stat` counts the slot as dead
    /// until `reap`.
    pub(crate) fn abandon(mut self) {
        if self.is_adrift() {
            // Nothing to hand back: the drop stops the statement and closes the connection.
            return;
        }
        if let Some(m) = self
            .pool
            .inner
            .state()
            .metas
            .iter_mut()
            .find(|m| m.id == self.id)
        {
            m.abandoned = true;
        }
        if let Some(conn) = self.conn.take() {
            // The raw connection is parked on the slot until the reaper returns it.
            if let Some(m) = self
                .pool
                .inner
                .state()
                .metas
                .iter_mut()
                .find(|m| m.id == self.id)
            {
                m.raw = Some(conn);
            }
        }
        std::mem::forget(self);
    }
}

impl<C: SlotConn> std::ops::Deref for Lease<C> {
    type Target = C;
    #[allow(clippy::expect_used, reason = "`conn` taken only on drop/consume")]
    fn deref(&self) -> &C {
        // reason: a `Lease` is built connected, and `conn` is taken only by `drop` and the consuming methods.
        self.conn.as_ref().expect("a leased slot is connected")
    }
}

impl<C: SlotConn> std::ops::DerefMut for Lease<C> {
    #[allow(clippy::expect_used, reason = "as for `Deref`")]
    fn deref_mut(&mut self) -> &mut C {
        // reason: as for `Deref`.
        self.conn.as_mut().expect("a leased slot is connected")
    }
}

impl<C: SlotConn> Drop for Lease<C> {
    fn drop(&mut self) {
        let mut conn = self.conn.take();
        if let Some(adrift) = self.adrift.take() {
            if let Ok(handle) = tokio::runtime::Handle::try_current()
                && let Some(conn) = conn.take()
            {
                self.pool.put_down(&handle, self.id, conn, adrift);
                return;
            }
            self.discard = true;
        }
        if self.discard || self.unfinished {
            self.pool.remove(self.id);
            if let Some(conn) = conn
                && let Ok(handle) = tokio::runtime::Handle::try_current()
            {
                self.pool.close_later(&handle, conn);
            }
        } else {
            self.pool.checkin(self.id, conn);
        }
    }
}

/// The pool without its connection type: what the public handle and the driver's `Pool` enum call.
pub trait PoolOps: Send + Sync {
    fn slots(&self) -> Vec<SlotInfo>;
    fn stat(&self) -> Stat;
    fn settings(&self) -> Settings;
    fn flush(&self, minimum_idle: Option<f64>) -> Fut<'_, usize>;
    fn flush_all(&self) -> Fut<'_, usize>;
    fn disconnect_all(&self, force: bool, reloadable_only: bool) -> Fut<'_, Result<()>>;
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
    fn lease_connection(&self) -> Fut<'_, Result<u64>>;
    fn begin_with_connection(&self) -> Fut<'_, Result<(u64, bool)>>;
    fn end_with_connection(&self, leased_here: bool);
    fn release_connection(&self);
    fn active_connection(&self) -> bool;
    fn close_leased(&self, id: u64);
    fn remove_leased(&self, id: u64);
    fn connect_leased(&self, id: u64) -> Fut<'_, Result<()>>;
    fn set_checkout_timeout(&self, timeout: Duration);
    fn set_max(&self, max: Option<usize>);
    fn set_automatic_reconnect(&self, on: bool);
    fn checkout(&self) -> Fut<'_, Result<Box<dyn LeaseOps>>>;
    fn checkout_within(&self, timeout: Duration) -> Fut<'_, Result<Box<dyn LeaseOps>>>;
    fn permanent_lease(&self) -> bool;
    fn reaper_frequency(&self) -> Option<f64>;
    fn discard(&self) -> Fut<'_, ()>;
    fn maintainable(&self) -> Arc<dyn Maintainable>;
    fn is_closed(&self) -> bool;
    fn lease_sticky(&self) -> Option<bool>;
    fn set_lease_sticky(&self, sticky: bool);
    fn maintenance_step<'a>(
        &'a self,
        done: &'a mut Vec<u64>,
        select: &'a (dyn Fn(&SlotInfo, usize) -> bool + Sync),
        visit: &'a (dyn Fn(SlotInfo, usize) -> Fut<'static, ()> + Sync),
    ) -> Fut<'a, bool>;
    fn pin_connection(&self, lock_thread: bool) -> Fut<'_, Result<()>>;
    fn unpin_connection(&self) -> Fut<'_, Result<bool>>;
    fn end_pinned_transaction(&self, id: u64, commit: bool) -> Fut<'_, Result<()>>;
    fn transaction_kind(&self, id: u64) -> TransactionKind;
    fn lock_of(&self, id: u64) -> Option<u64>;
    /// Whether a connection is pinned (its transaction is every write's outer one).
    fn pinned(&self) -> bool;
    fn set_after_checkout(&self, hook: Option<AfterCheckout>);
    fn set_before_checkin(&self, hook: Option<AfterCheckout>);
    fn set_before_connect(&self, gate: Option<ConnectGate>);
    fn set_on_disconnect(&self, hook: Option<IdHook>);
    fn set_reporter(&self, reporter: Option<Reporter>);
    fn identity(&self) -> Identity;
    fn set_identity(&self, identity: Identity);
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
    fn flush(&self, minimum_idle: Option<f64>) -> Fut<'_, usize> {
        Box::pin(Self::flush(self, minimum_idle))
    }
    fn flush_all(&self) -> Fut<'_, usize> {
        Box::pin(Self::flush_all(self))
    }
    fn disconnect_all(&self, force: bool, reloadable_only: bool) -> Fut<'_, Result<()>> {
        Box::pin(Self::disconnect_all(self, force, reloadable_only))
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
        let custom = !Arc::ptr_eq(&clock, &monotonic());
        *lock(&self.inner.clock) = clock;
        self.inner.custom_clock.store(custom, Ordering::Release);
    }
    fn now(&self) -> f64 {
        Self::now(self)
    }
    fn lease_connection(&self) -> Fut<'_, Result<u64>> {
        Box::pin(Self::lease_connection(self))
    }
    fn begin_with_connection(&self) -> Fut<'_, Result<(u64, bool)>> {
        Box::pin(Self::begin_with_connection(self))
    }
    fn end_with_connection(&self, leased_here: bool) {
        Self::end_with_connection(self, leased_here);
    }
    fn release_connection(&self) {
        Self::release_connection(self);
    }
    fn active_connection(&self) -> bool {
        Self::active_connection(self)
    }
    fn close_leased(&self, id: u64) {
        Self::close_leased(self, id);
    }
    fn remove_leased(&self, id: u64) {
        Self::remove_leased(self, id);
    }
    fn connect_leased(&self, id: u64) -> Fut<'_, Result<()>> {
        Box::pin(Self::connect_leased(self, id))
    }
    fn set_checkout_timeout(&self, timeout: Duration) {
        Self::set_checkout_timeout(self, timeout);
    }
    fn set_max(&self, max: Option<usize>) {
        Self::set_max(self, max);
    }
    fn set_automatic_reconnect(&self, on: bool) {
        Self::set_automatic_reconnect(self, on);
    }
    fn checkout(&self) -> Fut<'_, Result<Box<dyn LeaseOps>>> {
        Box::pin(async move {
            if let Some(id) = self.pinned_id() {
                self.ensure_pinned_connected().await?;
                return Ok(Box::new(PinnedRef {
                    pool: self.clone(),
                    id,
                }) as Box<dyn LeaseOps>);
            }
            Ok(Box::new(self.checkout_lazy().await?) as Box<dyn LeaseOps>)
        })
    }
    fn permanent_lease(&self) -> bool {
        Self::permanent_lease(self)
    }
    fn reaper_frequency(&self) -> Option<f64> {
        Self::reaper_frequency(self)
    }
    fn discard(&self) -> Fut<'_, ()> {
        Box::pin(Self::discard(self))
    }
    fn maintainable(&self) -> Arc<dyn Maintainable> {
        Self::maintainable(self)
    }
    fn is_closed(&self) -> bool {
        Self::is_closed(self)
    }
    fn lease_sticky(&self) -> Option<bool> {
        Self::lease_sticky(self)
    }
    fn set_lease_sticky(&self, sticky: bool) {
        Self::set_lease_sticky(self, sticky);
    }
    fn maintenance_step<'a>(
        &'a self,
        done: &'a mut Vec<u64>,
        select: &'a (dyn Fn(&SlotInfo, usize) -> bool + Sync),
        visit: &'a (dyn Fn(SlotInfo, usize) -> Fut<'static, ()> + Sync),
    ) -> Fut<'a, bool> {
        fn nothing<C>(_: &mut Option<C>) -> Fut<'_, Touch> {
            Box::pin(async { Touch::Nothing })
        }
        Box::pin(async move {
            self.maintain_step(
                &|i: &SlotInfo, n| select(i, n),
                &nothing::<C>,
                done,
                Some(visit),
            )
            .await
        })
    }
    fn pin_connection(&self, lock_thread: bool) -> Fut<'_, Result<()>> {
        Box::pin(Self::pin_connection(self, lock_thread))
    }
    fn unpin_connection(&self) -> Fut<'_, Result<bool>> {
        Box::pin(Self::unpin_connection(self))
    }
    fn end_pinned_transaction(&self, id: u64, commit: bool) -> Fut<'_, Result<()>> {
        Box::pin(Self::end_pinned_transaction(self, id, commit))
    }
    fn transaction_kind(&self, id: u64) -> TransactionKind {
        Self::transaction_kind(self, id)
    }
    fn lock_of(&self, id: u64) -> Option<u64> {
        Self::lock_of(self, id)
    }
    fn pinned(&self) -> bool {
        self.pinned_id().is_some()
    }
    fn set_after_checkout(&self, hook: Option<AfterCheckout>) {
        Self::set_after_checkout(self, hook);
    }
    fn set_before_checkin(&self, hook: Option<AfterCheckout>) {
        Self::set_before_checkin(self, hook);
    }
    fn set_before_connect(&self, gate: Option<ConnectGate>) {
        Self::set_before_connect(self, gate);
    }
    fn set_on_disconnect(&self, hook: Option<IdHook>) {
        Self::set_on_disconnect(self, hook);
    }
    fn set_reporter(&self, reporter: Option<Reporter>) {
        Self::set_reporter(self, reporter);
    }
    fn identity(&self) -> Identity {
        Self::identity(self)
    }
    fn set_identity(&self, identity: Identity) {
        Self::set_identity(self, identity);
    }
    fn checkout_within(&self, timeout: Duration) -> Fut<'_, Result<Box<dyn LeaseOps>>> {
        Box::pin(async move {
            if let Some(id) = self.pinned_id() {
                self.ensure_pinned_connected().await?;
                return Ok(Box::new(PinnedRef {
                    pool: self.clone(),
                    id,
                }) as Box<dyn LeaseOps>);
            }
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
pub trait LeaseOps: Send {
    fn id(&self) -> u64;
    fn connect(&mut self) -> Fut<'_, Result<()>>;
    fn connected(&self) -> bool;
    /// Take the slot out of the pool; the lease keeps the connection until it is dropped.
    fn detach(&mut self);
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
    fn detach(&mut self) {
        self.pool.remove(self.id);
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
        Self::abandon(*self);
    }
}

/// What `pool.checkout` returns while the pool is pinned: the pinned connection itself, not a lease on it, so
/// returning it takes nothing from the pool.
struct PinnedRef<C: SlotConn> {
    pool: SlotPool<C>,
    id: u64,
}

impl<C: SlotConn> LeaseOps for PinnedRef<C> {
    fn id(&self) -> u64 {
        self.id
    }
    fn connect(&mut self) -> Fut<'_, Result<()>> {
        Box::pin(self.pool.ensure_pinned_connected())
    }
    fn connected(&self) -> bool {
        self.pool
            .slots()
            .iter()
            .any(|s| s.id == self.id && s.connected)
    }
    fn detach(&mut self) {}
    fn info(&self) -> Option<SlotInfo> {
        self.pool.slots().into_iter().find(|s| s.id == self.id)
    }
    fn ping(&mut self) -> Fut<'_, bool> {
        Box::pin(async move {
            self.pool
                .with_pinned(async |lease| match lease.conn.as_mut() {
                    Some(c) => c.ping().await,
                    None => false,
                })
                .await
                .unwrap_or(false)
        })
    }
    fn backend_pid(&mut self) -> Fut<'_, Option<i64>> {
        Box::pin(async move {
            self.pool
                .with_pinned(async |lease| match lease.conn.as_mut() {
                    Some(c) => c.backend_pid().await,
                    None => None,
                })
                .await
                .flatten()
        })
    }
    fn abandon(self: Box<Self>) {}
}

/// What the reaper calls on a pool: the pool, held weakly.
struct Maint<C: SlotConn> {
    inner: std::sync::Weak<Inner<C>>,
}

impl<C: SlotConn> Maint<C> {
    fn pool(&self) -> Option<SlotPool<C>> {
        self.inner.upgrade().map(|inner| SlotPool { inner })
    }
}

impl<C: SlotConn> Maintainable for Maint<C> {
    fn reap(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                pool.reap();
            }
        })
    }
    fn flush(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                let idle = pool.inner.settings().idle_timeout.map(|d| d.as_secs_f64());
                pool.flush(idle).await;
            }
        })
    }
    fn prepopulate(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                let _ = pool.prepopulate().await;
            }
        })
    }
    fn retire_old_connections(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                let max_age = pool.inner.settings().max_age;
                pool.retire_old_connections(max_age).await;
            }
        })
    }
    fn keep_alive(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                let keepalive = pool.inner.settings().keepalive;
                pool.keep_alive(keepalive).await;
            }
        })
    }
    fn preconnect(&self) -> BoxFuture<'_> {
        Box::pin(async move {
            if let Some(pool) = self.pool() {
                pool.preconnect().await;
            }
        })
    }
    fn discarded(&self) -> bool {
        self.pool().is_none_or(|pool| pool.is_closed())
    }
    fn maintainable(&self) -> bool {
        self.pool().is_some_and(|pool| {
            let state = pool.inner.state();
            !state.metas.is_empty() || (state.activated && pool.inner.settings().min > 0)
        })
    }
}
